//! The daemon's project cache (ADR 0043; spec "The project cache"): what
//! the daemon last saw of each T3 Project, so an effort keeps its Project's
//! name while T3 is away, across a daemon restart, and once T3 removed the
//! Project. It lives in the `Instance`'s `project_cache_dir()`, its index at
//! `project_cache_index()`. It is never a Record: no journal gains a line,
//! and it is never shown under the Scrubber as history (a Finished effort's
//! replay shows its Project's current name).
//!
//! The index is one JSON object, [`ProjectCache`]:
//!
//! ```json
//! { "projects": { "<project id>": { "title": "<T3's title>",
//!                                   "icon": <ProjectIcon> | null,
//!                                   "image": { "hash": "<sha256 hex>",
//!                                              "type": "png" },
//!                                   "scratch": true } },
//!   "machineKind": "<MachineKind>" }
//! ```
//!
//! - `title`: the Project's title as T3 last showed it.
//! - `icon`: its explicit icon as T3 last showed it (a Lucide icon, an
//!   emoji or a monogram), `null` when it had none.
//! - `image` (ticket 25), absent when there is none: the image T3 finds in
//!   the Project's root, whose bytes the daemon holds: their content hash
//!   as T3 names it, and their type's word (`media::ImageType`).
//!
//! **The icon bytes** stay on disk, one file per hash at the `Instance`'s
//! `project_icon(hash)`, and are read per request ([`read_icon`]), never held
//! in memory. They are written whole before the index names their hash
//! ([`IconWrite`]: a temp file, at most `media::MAX_MEDIA_BYTES`, the whole
//! file checked against its type with ADR 0012's content check or, when it
//! is another raster type than its name says, typed by its own bytes
//! ([`checked`]), renamed into place), and removed ([`remove_icon`]) once
//! no entry names them: one hash per Project. Bytes already held are checked the same way before another
//! file name's type is given to them ([`image_of`]). At start,
//! [`sweep_icons`] removes what a crash left: temp files, and bytes the
//! index names for no Project. Removing bytes always rests on a strict read
//! of the index ([`named_icons`]), never the tolerant one: an index that
//! could not be read names everything, so nothing goes.
//!
//! - `machineKind` (ticket 27; ADR 0050), absent until the daemon saw one:
//!   the Machine kind of the T3 on the daemon's machine, as T3 last
//!   resolved it, so it holds while T3 is unreachable and across a restart.
//!   It is read on its own ([`read_machine_kind`]); one that does not read
//!   is none, and the daemon then serves `server`.
//!
//! A reader keeps what it does not know out of its way, since each field
//! is read on its own.
//!
//! It is read tolerantly and whole, once, when the daemon starts
//! ([`read_project_cache`]): a missing file, or one that is not JSON, is
//! empty, and an entry that does not read is dropped while the rest stands.
//! The daemon is its only writer, from one task (the reach's `follow`),
//! so its two writes never cross: [`write_project_cache`] replaces the
//! Projects (temp file, sync, rename), keeping the Machine kind the index
//! on disk holds, and the daemon calls it only when what it holds
//! ([`ProjectCache::saw`]) differs from what it last wrote;
//! [`write_machine_kind`] replaces the Machine kind the same way, keeping
//! the Projects the index on disk holds, byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;

use agent_flow_schema::model::IconHash;
use agent_flow_schema::socket::{ProjectFacts, ProjectIcon, ProjectImage};
use agent_flow_schema::vocab::{Line, MachineKind, ProjectId, RefusalKind};
use serde::{Deserialize, Serialize};

use crate::display::{read_json, replace_json};
use crate::instance::Instance;
use crate::journal_write::AppendRefused;
use crate::media::{ImageType, MAX_MEDIA_BYTES};

/// The project cache's index: what the daemon last saw of each Project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCache {
    /// Each Project the daemon saw on T3's shell, by T3's id.
    #[serde(default)]
    pub projects: BTreeMap<ProjectId, CachedProject>,
}

/// What the daemon last saw of one Project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedProject {
    /// Its title in T3: the Project's name.
    pub title: Line,
    /// Its explicit icon in T3, when it had one.
    pub icon: Option<ProjectIcon>,
    /// The image T3 finds in its root, whose bytes the cache holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ProjectImage>,
    /// T3's scratch "No project" Project, as T3 last marked it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scratch: bool,
}

impl ProjectCache {
    /// Takes in the projects T3's shell shows now (`live`), each with the
    /// image the daemon holds for it: each one's title, explicit icon and
    /// image replace what was cached of it, and a Project T3 no longer
    /// shows keeps its entry. The daemon writes the index when the result
    /// differs from what it last wrote.
    pub fn saw(&mut self, live: &[ProjectFacts]) {
        for project in live {
            self.projects.insert(
                project.id.clone(),
                CachedProject {
                    title: project.title.clone(),
                    icon: project.icon.clone(),
                    image: project.image.clone(),
                    scratch: project.scratch,
                },
            );
        }
    }

    /// Every cached Project as the facts carry one, by id: what the
    /// compile takes behind T3's live projects
    /// (`agent_flow_compiler::project::known_projects`).
    pub fn facts(&self) -> Vec<ProjectFacts> {
        self.projects
            .iter()
            .map(|(id, cached)| ProjectFacts {
                id: id.clone(),
                title: cached.title.clone(),
                icon: cached.icon.clone(),
                image: cached.image.clone(),
                scratch: cached.scratch,
            })
            .collect()
    }

    /// Each Project T3 last marked as its scratch one, by id: what a verb
    /// compiles with when the daemon is down (`crate::live::live_model`).
    pub fn scratch(&self) -> Vec<ProjectId> {
        self.projects
            .iter()
            .filter(|(_, cached)| cached.scratch)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Each Project's image, by id: what the daemon's reach starts from,
    /// so a restart keeps every icon it held.
    pub fn images(&self) -> BTreeMap<ProjectId, ProjectImage> {
        self.projects
            .iter()
            .filter_map(|(id, cached)| Some((id.clone(), cached.image.clone()?)))
            .collect()
    }
}

/// The project cache's index, read tolerantly (see the module doc).
pub fn read_project_cache(instance: &Instance) -> ProjectCache {
    let Some(serde_json::Value::Object(file)) =
        read_json::<serde_json::Value>(&instance.project_cache_index())
    else {
        return ProjectCache::default();
    };
    let projects = file
        .get("projects")
        .and_then(serde_json::Value::as_object)
        .map(|projects| {
            projects
                .iter()
                .filter_map(|(id, entry)| {
                    let id = ProjectId::try_from(id.as_str()).ok()?;
                    let entry = serde_json::from_value::<CachedProject>(entry.clone()).ok()?;
                    Some((id, entry))
                })
                .collect()
        })
        .unwrap_or_default();
    ProjectCache { projects }
}

/// The index's key for the Machine kind.
const MACHINE_KIND: &str = "machineKind";

/// Replaces the project cache's Projects with `cache`'s (temp file, sync,
/// rename), so a reader never sees half of it. The Machine kind the index
/// on disk holds stays.
pub fn write_project_cache(instance: &Instance, cache: &ProjectCache) -> Result<(), AppendRefused> {
    let path = instance.project_cache_index();
    let mut index = serde_json::to_value(cache).map_err(|err| AppendRefused::Io {
        path: path.display().to_string(),
        reason: err.to_string(),
    })?;
    let kept = read_json::<serde_json::Value>(&path)
        .and_then(|mut file| file.get_mut(MACHINE_KIND).map(serde_json::Value::take));
    if let (Some(kind), Some(index)) = (kept, index.as_object_mut()) {
        index.insert(MACHINE_KIND.to_owned(), kind);
    }
    replace_json(&path, &index)
}

/// The last Machine kind the index holds; none when it holds none, or
/// one that does not read.
pub fn read_machine_kind(instance: &Instance) -> Option<MachineKind> {
    let index = read_json::<serde_json::Value>(&instance.project_cache_index())?;
    serde_json::from_value(index.get(MACHINE_KIND)?.clone()).ok()
}

/// Replaces the index's Machine kind with `kind` (temp file, sync, rename),
/// keeping every other field the index on disk holds as it is. With no
/// index yet, it holds no Project. An index that is there but is not a
/// JSON object is refused, and nothing is written: the Projects' writer
/// replaces it.
pub fn write_machine_kind(instance: &Instance, kind: MachineKind) -> Result<(), AppendRefused> {
    let path = instance.project_cache_index();
    let mut index = if path.exists() {
        match read_json::<serde_json::Value>(&path) {
            Some(serde_json::Value::Object(index)) => index,
            _ => {
                return Err(AppendRefused::Io {
                    path: path.display().to_string(),
                    reason: "the index is not a JSON object".to_owned(),
                });
            }
        }
    } else {
        serde_json::Map::from_iter([("projects".to_owned(), serde_json::json!({}))])
    };
    index.insert(MACHINE_KIND.to_owned(), serde_json::json!(kind));
    replace_json(&path, &index)
}

// ---------------------------------------------------------------------------
// The icon bytes

/// Why a Project's icon was not stored or served (RS-5): one line, naming
/// no path.
#[derive(Debug, thiserror::Error)]
pub enum IconError {
    /// The cache holds no icon of that Project at that hash, or the path
    /// named no Project or no hash: one refusal, echoing neither.
    #[error("the project cache holds no such icon")]
    NotFound,
    /// The file name names no type a Project icon takes.
    #[error("the icon's type is not one the Board serves")]
    Unsupported,
    /// The bytes are not their type's.
    #[error("the icon is not a {kind} image")]
    WrongType {
        /// The type's name.
        kind: &'static str,
    },
    /// The bytes are more than `media::MAX_MEDIA_BYTES`.
    #[error("the icon is larger than {} MB", MAX_MEDIA_BYTES / 1024 / 1024)]
    TooLarge,
    /// The cache's folder could not be read or written.
    #[error("the project cache: {reason}")]
    Io {
        /// Why, in one line, naming no path.
        reason: String,
    },
}

impl IconError {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NotFound => RefusalKind::NotFound,
            Self::Unsupported | Self::WrongType { .. } | Self::TooLarge => RefusalKind::Invalid,
            Self::Io { .. } => RefusalKind::Internal,
        }
    }
}

fn io(err: &std::io::Error) -> IconError {
    IconError::Io {
        reason: err.kind().to_string(),
    }
}

/// The image of the bytes the cache holds at `hash`, for an icon file
/// named `file_name`: its type from the name (`ImageType::of_icon`) and
/// the whole file ([`checked`]), as the index stores it.
pub fn image_of(
    instance: &Instance,
    hash: &IconHash,
    file_name: &str,
) -> Result<ProjectImage, IconError> {
    let kind = ImageType::of_icon(file_name).ok_or(IconError::Unsupported)?;
    let bytes = std::fs::read(instance.project_icon(hash)).map_err(|err| io(&err))?;
    image_typed(hash, checked(kind, &bytes)?)
}

/// The type an icon's whole `bytes` are, for a file whose name names
/// `kind` (`media::ImageType::of_icon_bytes`): ADR 0012's content check
/// against `kind`, else the raster type the bytes themselves carry, since
/// the Board shows the icon T3 shows (ADR 0043) and T3 serves the file as
/// it is; bytes of no such type are refused.
fn checked(kind: ImageType, bytes: &[u8]) -> Result<ImageType, IconError> {
    kind.of_icon_bytes(bytes)
        .map_err(|_| IconError::WrongType { kind: kind.name() })
}

fn image_typed(hash: &IconHash, kind: ImageType) -> Result<ProjectImage, IconError> {
    Ok(ProjectImage {
        hash: hash.clone(),
        kind: Line::try_from(kind.word()).map_err(|_| IconError::Unsupported)?,
    })
}

/// Whether the cache holds the bytes of `hash`.
pub fn has_icon(instance: &Instance, hash: &IconHash) -> bool {
    instance.project_icon(hash).is_file()
}

/// Removes the bytes of `hash`, once no entry names them; a file already
/// gone is fine.
pub fn remove_icon(instance: &Instance, hash: &IconHash) -> Result<(), IconError> {
    match std::fs::remove_file(instance.project_icon(hash)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(io(&err)),
    }
}

/// An icon's bytes on their way into the cache: written to a temp file as
/// they come, at most `media::MAX_MEDIA_BYTES`, then the whole file checked
/// against its type and renamed into place by [`IconWrite::finish`].
/// Dropped unfinished, the temp file is removed.
#[derive(Debug)]
pub struct IconWrite {
    file: std::fs::File,
    temp: PathBuf,
    path: PathBuf,
    hash: IconHash,
    kind: ImageType,
    written: u64,
    finished: bool,
}

/// The temp files an [`IconWrite`] leaves while it writes.
const TEMP_SUFFIX: &str = ".tmp";

impl IconWrite {
    /// Starts the bytes of `hash`, whose file is named `file_name` (its
    /// extension names its type, `ImageType::of_icon`).
    pub fn begin(
        instance: &Instance,
        hash: &IconHash,
        file_name: &str,
    ) -> Result<IconWrite, IconError> {
        let kind = ImageType::of_icon(file_name).ok_or(IconError::Unsupported)?;
        let path = instance.project_icon(hash);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| io(&err))?;
        }
        let temp = path.with_extension(format!("{}{TEMP_SUFFIX}", uuid::Uuid::new_v4().simple()));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|err| io(&err))?;
        Ok(IconWrite {
            file,
            temp,
            path,
            hash: hash.clone(),
            kind,
            written: 0,
            finished: false,
        })
    }

    /// Writes the next `chunk`; past `media::MAX_MEDIA_BYTES` it refuses.
    pub fn write(&mut self, chunk: &[u8]) -> Result<(), IconError> {
        self.written = self.written.saturating_add(chunk.len() as u64);
        if self.written > MAX_MEDIA_BYTES {
            return Err(IconError::TooLarge);
        }
        self.file.write_all(chunk).map_err(|err| io(&err))
    }

    /// Checks the whole file against its type and puts it in place: the
    /// image the index may now name.
    pub fn finish(mut self) -> Result<ProjectImage, IconError> {
        self.file.sync_all().map_err(|err| io(&err))?;
        let bytes = std::fs::read(&self.temp).map_err(|err| io(&err))?;
        let kind = checked(self.kind, &bytes)?;
        drop(bytes);
        std::fs::rename(&self.temp, &self.path).map_err(|err| io(&err))?;
        self.finished = true;
        image_typed(&self.hash, kind)
    }
}

impl Drop for IconWrite {
    fn drop(&mut self) {
        if !self.finished {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

/// The icon the path segments `project` and `hash` name (the
/// `project-icon` route): its type and bytes, read from disk now, when the
/// index names that hash for that Project. Any other, a segment that is no
/// Project id or no hash included, is not found (ADR 0012: a bad segment
/// reads like gone).
pub fn read_icon(
    instance: &Instance,
    project: &str,
    hash: &str,
) -> Result<(ImageType, Vec<u8>), IconError> {
    let project = ProjectId::try_from(project).map_err(|_| IconError::NotFound)?;
    let hash = IconHash::try_from(hash).map_err(|_| IconError::NotFound)?;
    let cache = read_project_cache(instance);
    let image = cache
        .projects
        .get(&project)
        .and_then(|cached| cached.image.as_ref())
        .filter(|image| image.hash == hash)
        .ok_or(IconError::NotFound)?;
    let kind = ImageType::of_word(image.kind.as_str()).ok_or(IconError::NotFound)?;
    match std::fs::read(instance.project_icon(&hash)) {
        Ok(bytes) => Ok((kind, bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(IconError::NotFound),
        Err(err) => Err(io(&err)),
    }
}

/// Every hash the index on disk names, for any Project, read strictly: a
/// missing index names none, and an index that cannot be read, is not JSON
/// or holds no `projects` is an error, never "none", so no byte is removed
/// on a failed read.
/// An entry that does not read whole still names its image's hash.
pub fn named_icons(instance: &Instance) -> Result<BTreeSet<IconHash>, IconError> {
    let bytes = match std::fs::read(instance.project_cache_index()) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(err) => return Err(io(&err)),
    };
    let index: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| IconError::Io {
        reason: "the index is not JSON".to_owned(),
    })?;
    // The daemon always writes `projects`: an index without it is not one
    // it wrote, so it names everything too.
    let projects = index
        .get("projects")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| IconError::Io {
            reason: "the index holds no projects".to_owned(),
        })?;
    Ok(projects
        .values()
        .filter_map(|entry| entry.get("image")?.get("hash")?.as_str())
        .filter_map(|hash| IconHash::try_from(hash).ok())
        .collect())
}

/// Which of `hashes` the index on disk names for no Project: the bytes
/// that may go. Read after the index was written, so bytes the index still
/// names (its write failed) stay; a failed read ([`named_icons`]) lets none
/// go.
pub fn unnamed_icons(instance: &Instance, hashes: &[IconHash]) -> Result<Vec<IconHash>, IconError> {
    let named = named_icons(instance)?;
    Ok(hashes
        .iter()
        .filter(|hash| !named.contains(*hash))
        .cloned()
        .collect())
}

/// Removes what a crash left in the icons' folder (see the module doc):
/// temp files, and bytes the index on disk names for no Project. It sweeps
/// only on an index really read, or absent ([`named_icons`]): on a failed
/// read it removes nothing and answers the error.
pub fn sweep_icons(instance: &Instance) -> Result<(), IconError> {
    let named = named_icons(instance)?;
    let entries = match std::fs::read_dir(instance.project_icons_dir()) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(io(&err)),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kept = IconHash::try_from(name.as_ref()).is_ok_and(|hash| named.contains(&hash));
        if !kept {
            std::fs::remove_file(entry.path()).map_err(|err| io(&err))?;
        }
    }
    Ok(())
}
