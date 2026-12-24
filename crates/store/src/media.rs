//! Copies of the effort's images and Prototypes (ADR 0005, 0012; spec "The
//! routes", "Cross-origin"): an image on a Card or in a Document, and the
//! Prototype file a room Record names at a version. Store copies one lazily,
//! under the `Instance`'s `copies_dir(effort)`, the first time it is served,
//! and serves the copy when the live file is gone. `room.rs` copies nothing
//! (ownership decision C11).
//!
//! What is served, and from where:
//!
//! - **An image** ([`read_image`]): its id is the base64url of an absolute
//!   path ending in `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif` or `.svg`. The
//!   file must be inside the effort's repo or its scratch dir, by realpath,
//!   a regular file of at most [`MAX_MEDIA_BYTES`], whose first bytes are
//!   that type's (ADR 0012).
//! - **A Prototype** ([`read_prototype`]): the file the room's Record names
//!   as its Prototype, only at the Record's current version, inside the
//!   effort's scratch dir by realpath (ADR 0005).
//!
//! The live file wins while its path exists. A path that exists but is not
//! a regular file inside the roots (a symlink out, a FIFO, a folder) is
//! refused, never answered from the copy; only a path that no longer exists
//! falls back to the copy. A copy is a regular file in the effort's copies
//! folder, by realpath, refreshed whenever the live file it serves changed,
//! and never made for a Legacy effort (read-only, with no folder here).
//!
//! No refusal names the path (ADR 0012): outside the effort reads like gone.

use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use agent_flow_compiler::compile::{Entry, RoomSource};
use agent_flow_compiler::fold_room::fold_room;
use agent_flow_schema::model::ImageId;
use agent_flow_schema::status_record::{OpenOp, StatusOp, StatusWrite};
use agent_flow_schema::version::read_status_write;
use agent_flow_schema::vocab::{AbsPath, EffortId, PrototypeVersion, RefusalKind, RoomNumber};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::instance::Instance;
use crate::journal_read::parse_journal;
use crate::{legacy, sources};

/// The largest image or Prototype served, in bytes (ADR 0012: 25 MB).
pub const MAX_MEDIA_BYTES: u64 = 25 * 1024 * 1024;

/// `open(2)`'s `O_NONBLOCK` (the workspace's `nix` builds without `fs`).
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x0004;
/// `open(2)`'s `O_NONBLOCK` (the workspace's `nix` builds without `fs`).
#[cfg(not(target_os = "macos"))]
const O_NONBLOCK: i32 = 0o4000;

/// `errno`'s `ELOOP` (`ErrorKind::FilesystemLoop` is not stable yet).
#[cfg(target_os = "macos")]
const ELOOP: i32 = 62;
/// `errno`'s `ELOOP` (`ErrorKind::FilesystemLoop` is not stable yet).
#[cfg(not(target_os = "macos"))]
const ELOOP: i32 = 40;

/// The folder under the effort's copies that holds its media copies.
const MEDIA_COPIES: &str = "media";

/// Why an image or a Prototype cannot be served (RS-5): each one line, none
/// naming the path.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MediaError {
    /// Neither the live file nor a copy of it exists, or it is outside the
    /// effort, or not a regular file.
    #[error("no such file in effort {effort}")]
    NotFound {
        /// The effort.
        effort: EffortId,
        /// The file's live path.
        path: AbsPath,
    },
    /// No effort by that id.
    #[error("no effort {effort}")]
    NoEffort {
        /// The effort.
        effort: EffortId,
    },
    /// The image id names no absolute image path of a type served.
    #[error("no such image in effort {effort}")]
    NoImage {
        /// The effort.
        effort: EffortId,
    },
    /// The room has no Prototype at that version.
    #[error("room {room} of effort {effort} has no Prototype version {version}")]
    NoPrototype {
        /// The effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
        /// The version asked for.
        version: PrototypeVersion,
    },
    /// The file's first bytes are not its extension's type.
    #[error("the file is not a {kind} image")]
    WrongType {
        /// The type its extension names.
        kind: &'static str,
    },
    /// The file is larger than [`MAX_MEDIA_BYTES`].
    #[error("the file is larger than {} MB", MAX_MEDIA_BYTES / 1024 / 1024)]
    TooLarge,
    /// The effort's folder or a file could not be read.
    #[error("the effort's files cannot be read: {reason}")]
    Unreadable {
        /// Why, in one line, naming no path.
        reason: String,
    },
}

impl MediaError {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NotFound { .. }
            | Self::NoEffort { .. }
            | Self::NoImage { .. }
            | Self::NoPrototype { .. } => RefusalKind::NotFound,
            Self::WrongType { .. } | Self::TooLarge => RefusalKind::Invalid,
            Self::Unreadable { .. } => RefusalKind::Internal,
        }
    }
}

/// An image type a route serves (ADR 0012, 0043): its extensions, media
/// type, word and name, and the first bytes that show it. The one image
/// type table: the effort image route takes ADR 0012's five
/// ([`ImageType::of`]), a Project's icon those and `.ico` and `.avif`
/// ([`ImageType::of_icon`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    /// `.png`.
    Png,
    /// `.jpg` or `.jpeg`.
    Jpeg,
    /// `.webp`.
    Webp,
    /// `.gif`.
    Gif,
    /// `.svg`.
    Svg,
    /// `.ico`: a Project's icon only.
    Ico,
    /// `.avif`: a Project's icon only.
    Avif,
}

impl ImageType {
    /// Every type, in the table's order.
    const ALL: [ImageType; 7] = [
        Self::Png,
        Self::Jpeg,
        Self::Webp,
        Self::Gif,
        Self::Svg,
        Self::Ico,
        Self::Avif,
    ];

    /// The type a file's extension names, case-insensitively, among ADR
    /// 0012's five: what the effort image route takes.
    fn of(path: &Path) -> Option<ImageType> {
        Self::of_extension(path).filter(|kind| !matches!(kind, Self::Ico | Self::Avif))
    }

    /// The type a Project icon's file name names, case-insensitively:
    /// ADR 0012's five, `.ico` and `.avif` (ADR 0043). An `.icns` is PNG,
    /// as T3 serves an `.icns` icon's embedded PNG (`AssetAccess.ts`).
    pub fn of_icon(file_name: &str) -> Option<ImageType> {
        let path = Path::new(file_name);
        let icns = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("icns"));
        if icns {
            return Some(Self::Png);
        }
        Self::of_extension(path)
    }

    /// The type an extension names, case-insensitively, among all seven.
    fn of_extension(path: &Path) -> Option<ImageType> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            "svg" => Self::Svg,
            "ico" => Self::Ico,
            "avif" => Self::Avif,
            _ => return None,
        })
    }

    /// The type its word names (`png`), as the project cache stores it.
    pub fn of_word(word: &str) -> Option<ImageType> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }

    /// Its word, as the project cache stores it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Svg => "svg",
            Self::Ico => "ico",
            Self::Avif => "avif",
        }
    }

    /// Its exact `Content-Type`.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
            Self::Svg => "image/svg+xml",
            Self::Ico => "image/vnd.microsoft.icon",
            Self::Avif => "image/avif",
        }
    }

    /// Its name, as a refusal says it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Gif => "GIF",
            Self::Svg => "SVG",
            Self::Ico => "ICO",
            Self::Avif => "AVIF",
        }
    }

    /// Whether `bytes` start as this type does: a raster's signature, or
    /// UTF-8 text holding an `<svg` element.
    fn holds(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => bytes.starts_with(b"\xff\xd8\xff"),
            Self::Webp => {
                bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
            }
            Self::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
            Self::Svg => std::str::from_utf8(bytes).is_ok_and(|text| text.contains("<svg")),
            Self::Ico => bytes.starts_with(b"\0\0\x01\0"),
            Self::Avif => avif_brand(bytes),
        }
    }

    /// The type a Project icon's `bytes` are, for a file whose name names
    /// `self` (ADR 0043): `self` when they are that; else the raster type
    /// whose signature they carry, since T3 serves an icon's file as it is
    /// and the browser reads its bytes (a PNG saved as `favicon.ico`);
    /// else [`MediaError::WrongType`], naming `self`. Never SVG for another
    /// name: a browser draws no SVG it was not told is one. The effort
    /// image route never asks this: its check is [`ImageType::check`].
    pub(crate) fn of_icon_bytes(self, bytes: &[u8]) -> Result<ImageType, MediaError> {
        if self.holds(bytes) {
            return Ok(self);
        }
        Self::ALL
            .into_iter()
            .find(|kind| *kind != Self::Svg && kind.holds(bytes))
            .ok_or(MediaError::WrongType { kind: self.name() })
    }

    /// `Ok` when `bytes` are this type, else [`MediaError::WrongType`].
    pub(crate) fn check(self, bytes: &[u8]) -> Result<(), MediaError> {
        if self.holds(bytes) {
            Ok(())
        } else {
            Err(MediaError::WrongType { kind: self.name() })
        }
    }
}

/// The longest `ftyp` box whose compatible brands are read: far more
/// brands than any file lists.
const FTYP_MAX: usize = 512;

/// Whether `bytes` open with an ISO `ftyp` box naming an AVIF brand
/// (`avif`, or `avis` for a sequence), as its major brand or among its
/// compatible ones: an AVIF may lead with `mif1`.
fn avif_brand(bytes: &[u8]) -> bool {
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let is_avif = |brand: &[u8; 4]| matches!(brand, b"avif" | b"avis");
    // The box: its size and `ftyp`, the major brand, the minor version,
    // then the compatible brands, four bytes each, to the box's end.
    if bytes
        .get(8..12)
        .and_then(|major| major.as_array())
        .is_some_and(is_avif)
    {
        return true;
    }
    let size = bytes
        .get(..4)
        .and_then(|size| size.as_array())
        .map_or(0, |size| u32::from_be_bytes(*size) as usize);
    // A box that says it ends past the bytes, or past any `ftyp` box a
    // file writes, names no compatible brand here.
    if size > bytes.len() || size > FTYP_MAX {
        return false;
    }
    bytes
        .get(16..size)
        .is_some_and(|brands| brands.as_chunks::<4>().0.iter().any(is_avif))
}

/// A file, ready to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// Why its copy failed to land, in one line naming no path: the answer
    /// stands, and the daemon logs it (RS-11).
    pub copy_failed: Option<String>,
}

/// An image, ready to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Its type, from its extension, which its first bytes match.
    pub kind: ImageType,
    /// The file.
    pub served: Served,
}

/// The bytes of the image or Prototype at `path` the effort's Records name:
/// the live file, copied the first time it is served, or its copy once the
/// live file is gone. The live file must be inside the effort's repo or
/// scratch dir. The caller resolves the image or Prototype version to its
/// path from the model and checks the ticket.
pub fn read_media(
    instance: &Instance,
    effort: &EffortId,
    path: &AbsPath,
) -> Result<Vec<u8>, MediaError> {
    let roots = roots(instance, effort)?;
    serve(instance, effort, path, &roots.of_effort(), |_| Ok(())).map(|served| served.bytes)
}

/// The image `image` names in `effort` (the `image` route).
pub fn read_image(
    instance: &Instance,
    effort: &EffortId,
    image: &str,
) -> Result<Image, MediaError> {
    let no_image = || MediaError::NoImage {
        effort: effort.clone(),
    };
    let path = ImageId::try_from(image)
        .ok()
        .and_then(|id| URL_SAFE_NO_PAD.decode(id.as_str()).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| AbsPath::try_from(text).ok())
        .ok_or_else(no_image)?;
    let kind = ImageType::of(Path::new(path.as_str())).ok_or_else(no_image)?;
    let roots = roots(instance, effort)?;
    let served = serve(instance, effort, &path, &roots.of_effort(), |bytes| {
        kind.check(bytes)
    })?;
    Ok(Image { kind, served })
}

/// The Prototype room `room` names at `version`, its current one alone,
/// from inside the effort's scratch dir (the `prototype` route).
pub fn read_prototype(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    version: PrototypeVersion,
) -> Result<Served, MediaError> {
    let roots = roots(instance, effort)?;
    let source = if roots.legacy {
        legacy::find_legacy(instance, effort)
            .and_then(Result::ok)
            .and_then(|sources| {
                sources
                    .rooms
                    .into_iter()
                    .find(|source| &source.room == room)
            })
    } else {
        Some(
            sources::read_room(instance, effort, room)
                .map_err(|_| unreadable("the room's Record cannot be read"))?,
        )
    };
    let source = source.unwrap_or_else(|| RoomSource {
        room: room.clone(),
        record: Vec::new(),
        sends: Vec::new(),
    });
    let fold = fold_room(&source, effort, None);
    // A Record there but not foldable (unreadable, its create line broken)
    // is agent-flow's own fault, never a missing Prototype.
    if fold.folded.record.is_none() && !fold.broken.is_empty() {
        return Err(unreadable("the room's Record cannot be read"));
    }
    let prototype = fold
        .folded
        .record
        .and_then(|record| record.prototype)
        .filter(|prototype| prototype.version == version)
        .ok_or_else(|| MediaError::NoPrototype {
            effort: effort.clone(),
            room: room.clone(),
            version,
        })?;
    serve(
        instance,
        effort,
        &prototype.file,
        &[roots.scratch_dir.as_path()],
        |_| Ok(()),
    )
}

/// Where an effort's media may live.
struct Roots {
    repo_root: PathBuf,
    scratch_dir: PathBuf,
    /// A Legacy effort, with no folder here.
    legacy: bool,
}

impl Roots {
    /// The repo and the scratch dir.
    fn of_effort(&self) -> [&Path; 2] {
        [self.repo_root.as_path(), self.scratch_dir.as_path()]
    }
}

/// The effort's repo root and scratch dir, from main's `open` line: the head
/// of its Status Record (ADR 0012), or a Legacy effort's.
fn roots(instance: &Instance, effort: &EffortId) -> Result<Roots, MediaError> {
    let no_effort = || MediaError::NoEffort {
        effort: effort.clone(),
    };
    let journal = instance
        .status_journal(effort.as_str())
        .map_err(|_| no_effort())?;
    let (open, legacy) = match head(&journal).map_err(|err| unreadable(err.kind()))? {
        Some(head) => (opened(&parse_journal(&head, read_status_write)), false),
        None => {
            let sources = legacy::find_legacy(instance, effort)
                .and_then(Result::ok)
                .ok_or_else(no_effort)?;
            (opened(&sources.main.journal), true)
        }
    };
    let open = open.ok_or_else(no_effort)?;
    Ok(Roots {
        repo_root: PathBuf::from(open.repo_root.as_str()),
        scratch_dir: PathBuf::from(open.scratch_dir.as_str()),
        legacy,
    })
}

/// The first line of the journal at `path`, its newline included; `None`
/// when there is no such file.
fn head(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if names_no_file(&err) => return Ok(None),
        Err(err) => return Err(err),
    };
    let mut line = Vec::new();
    match BufReader::new(file).read_until(b'\n', &mut line) {
        Ok(_) => Ok(Some(line)),
        // A folder where the Record should be: no Record.
        Err(err) if names_no_file(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

/// The `open` op on a Status Record's first line, when it is one.
fn opened(journal: &[Entry<StatusWrite>]) -> Option<OpenOp> {
    match journal.first()? {
        Entry::Read { read, .. } => match &read.write.op {
            StatusOp::Open(open) => Some(open.clone()),
            _ => None,
        },
        Entry::Broken { .. } => None,
    }
}

/// The file at `path`, inside one of `roots`: the live file, checked by
/// `check` before it is copied and served, or the copy when the live path
/// no longer exists.
fn serve(
    instance: &Instance,
    effort: &EffortId,
    path: &AbsPath,
    roots: &[&Path],
    check: impl Fn(&[u8]) -> Result<(), MediaError>,
) -> Result<Served, MediaError> {
    let not_found = || MediaError::NotFound {
        effort: effort.clone(),
        path: path.clone(),
    };
    let live = Path::new(path.as_str());
    // A path that climbs out of every root is refused before the disk is asked.
    let lexical = normalise(live);
    if !roots
        .iter()
        .any(|root| lexical.starts_with(normalise(root)))
    {
        return Err(not_found());
    }
    let copy = copy_path(instance, effort, path);
    match std::fs::symlink_metadata(live) {
        // The path names no file any more: the copy, when there is one.
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            let copy = copy.ok_or_else(not_found)?;
            let bytes = read_copy(instance, effort, &copy)?.ok_or_else(not_found)?;
            check(&bytes)?;
            Ok(Served {
                bytes,
                copy_failed: None,
            })
        }
        // The path cannot name a file (a symlink loop, a name too long):
        // refused like one outside the effort, never from the copy.
        Err(err) if names_no_file(&err) => Err(not_found()),
        Err(err) => Err(unreadable(err.kind())),
        Ok(_) => {
            let real = live.canonicalize().map_err(|_| not_found())?;
            let inside = roots
                .iter()
                .filter_map(|root| root.canonicalize().ok())
                .any(|root| real.starts_with(root));
            if !inside {
                return Err(not_found());
            }
            let bytes = read_regular(&real)?.ok_or_else(not_found)?;
            check(&bytes)?;
            // A copy that fails to land costs only the replay of a file
            // since gone: the live answer stands, and the caller logs why.
            let copy_failed = copy
                .and_then(|copy| write_copy(instance, effort, &copy, &bytes).err())
                .map(|err| err.to_string());
            Ok(Served { bytes, copy_failed })
        }
    }
}

/// Whether an IO error says the path cannot name a file at all: gone, run
/// through a file or a folder, a symlink loop, a name too long.
fn names_no_file(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::NotFound
            | ErrorKind::NotADirectory
            | ErrorKind::IsADirectory
            | ErrorKind::InvalidFilename
            | ErrorKind::InvalidInput
    ) || err.raw_os_error() == Some(ELOOP)
}

/// `path` with `.` and `..` folded away, without asking the disk.
fn normalise(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The bytes of the regular file at `real`, at most [`MAX_MEDIA_BYTES`];
/// `None` when it is not a regular file. It is opened without blocking and
/// checked on the open handle, so a FIFO put in its place never holds a
/// thread.
fn read_regular(real: &Path) -> Result<Option<Vec<u8>>, MediaError> {
    let io = |err: std::io::Error| unreadable(err.kind());
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(real)
    {
        Ok(file) => file,
        // Gone since its realpath was read: it names no file now.
        Err(err) if names_no_file(&err) => return Ok(None),
        Err(err) => return Err(io(err)),
    };
    let meta = file.metadata().map_err(io)?;
    if !meta.is_file() {
        return Ok(None);
    }
    if meta.len() > MAX_MEDIA_BYTES {
        return Err(MediaError::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_MEDIA_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_MEDIA_BYTES {
        return Err(MediaError::TooLarge);
    }
    Ok(Some(bytes))
}

/// Where the copy of `path` lives: the effort's media copies, named by the
/// path's FNV-1a hash; `None` for a Legacy effort, which has no folder here.
fn copy_path(instance: &Instance, effort: &EffortId, path: &AbsPath) -> Option<PathBuf> {
    if !instance.effort_dir(effort.as_str()).ok()?.is_dir() {
        return None;
    }
    let name = format!("{:016x}", fnv1a(path.as_str().as_bytes()));
    Some(
        instance
            .copies_dir(effort.as_str())
            .ok()?
            .join(MEDIA_COPIES)
            .join(name),
    )
}

/// The copy's bytes, when it is a regular file whose realpath is exactly
/// where the effort's folder puts it (no symlink out, the folder's or its own).
fn read_copy(
    instance: &Instance,
    effort: &EffortId,
    copy: &Path,
) -> Result<Option<Vec<u8>>, MediaError> {
    let Ok(real) = copy.canonicalize() else {
        return Ok(None);
    };
    if !in_place(instance, effort, copy, &real) {
        return Ok(None);
    }
    read_regular(&real)
}

/// Whether `real` is `copy` with nothing between the effort's folder and it
/// redirected.
fn in_place(instance: &Instance, effort: &EffortId, copy: &Path, real: &Path) -> bool {
    let Ok(folder) = instance.effort_dir(effort.as_str()) else {
        return false;
    };
    let (Ok(real_folder), Ok(below)) = (folder.canonicalize(), copy.strip_prefix(&folder)) else {
        return false;
    };
    real == real_folder.join(below)
}

/// Writes `bytes` as the copy, unless it already holds them: whole, through
/// a temporary file renamed over it, and only while the copies folder is
/// where the effort's folder puts it.
fn write_copy(
    instance: &Instance,
    effort: &EffortId,
    copy: &Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    let same_length = std::fs::symlink_metadata(copy)
        .is_ok_and(|meta| usize::try_from(meta.len()).is_ok_and(|len| len == bytes.len()));
    if same_length && read_copy(instance, effort, copy).ok().flatten().as_deref() == Some(bytes) {
        return Ok(());
    }
    let copies = instance
        .copies_dir(effort.as_str())
        .map_err(std::io::Error::other)?;
    let folder = copy
        .parent()
        .ok_or_else(|| std::io::Error::other("a copy has a folder"))?;
    for dir in [copies.as_path(), folder] {
        folder_in_place(instance, effort, dir)?;
    }
    let next = copy.with_extension(format!("{}.next", uuid::Uuid::new_v4().simple()));
    std::fs::write(&next, bytes)?;
    std::fs::rename(&next, copy).inspect_err(|_| {
        let _ = std::fs::remove_file(&next);
    })
}

/// Makes the folder `dir` under the effort's folder, or checks the one there
/// is where the effort's folder puts it: nothing is made through a symlink
/// out of the effort.
fn folder_in_place(instance: &Instance, effort: &EffortId, dir: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => std::fs::create_dir(dir),
        Err(err) => Err(err),
        Ok(_) if in_place(instance, effort, dir, &dir.canonicalize()?) => Ok(()),
        Ok(_) => Err(std::io::Error::other(
            "the copies folder leads out of the effort",
        )),
    }
}

/// 64-bit FNV-1a: a stable name for a copy, the same on every Release.
fn fnv1a(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}

/// A read that failed, as one line naming no path: an IO error's kind, or
/// a fixed line.
fn unreadable(why: impl std::fmt::Display) -> MediaError {
    MediaError::Unreadable {
        reason: why.to_string(),
    }
}
