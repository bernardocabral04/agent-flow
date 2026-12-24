//! Secret Cards' values (ADR 0030; spec "The Records", Secrets, "The ask
//! pipeline"): each in a 0600 file in a 0700 folder under the state
//! directory, per effort and ask, at the `Instance`'s `secret_file(effort,
//! ask)`. A value is never staged, logged or pushed; main is told only the
//! path, and the ask log holds only `stored` and later `deleted`.
//!
//! - [`secret_path`] names each file (`crate::sources` hands the compiler
//!   one for every ask with a `stored` line).
//! - [`store`] puts Bernardo's value in its file and logs `stored`: the
//!   first value, or a new one by Replace ([`Placing`]). Never for an
//!   effort its compiled model reads Finished or Abandoned (ticket 90):
//!   its secrets were purged, and nothing may be left behind.
//! - [`take`] is `agent-flow secret take`: it writes the value to its
//!   destination (a file at 0600, or a pipe with a reader; never this
//!   process's own stdout or stderr), deletes the file and logs `deleted`.
//!   A second take is refused: the log says the value was taken.
//! - [`purge`] deletes every secret the effort still holds, on abandon
//!   (ticket 58) and on finish (ticket 61).
//!
//! No error here holds the value: each names a path and an OS reason.

use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use agent_flow_compiler::compile::Entry;
use agent_flow_compiler::fold_status::FoldedStatus;
use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::logs::AskLogLine;
use agent_flow_schema::routes::SecretValue;
use agent_flow_schema::vocab::{AbsPath, AskLogNumber, AskNumber, EffortId, RefusalKind};

use crate::ask_log::{
    self, AskLogRefused, Ended, LoggedSecret, NoSecretWhy, SecretHeld, ToLog, deleted_line,
    logged_secret, secret_ask, secret_held, stored_line,
};
use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::first_line;
use crate::journal_write::{AppendRefused, with_lock};
use crate::live::effort_model;

/// A secret's file's mode: only its owner reads or writes it.
const FILE_MODE: u32 = 0o600;

/// The secrets folders' mode: only their owner lists or enters them.
const FOLDER_MODE: u32 = 0o700;

/// The streams a value never goes to: this process's own output, which an
/// agent's tool keeps.
const OWN_STREAMS: [&str; 2] = ["/dev/stdout", "/dev/stderr"];

/// Why a secret could not be named, stored, taken or purged (RS-5): each
/// one line, and never the value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// The `Instance` refused the path.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// The path is not an absolute path the schema takes.
    #[error("the secret's path: {0}")]
    Path(#[from] InvalidValue),
    /// The file or its folder could not be written, read or removed.
    #[error("{path}: {reason}")]
    Io {
        /// The file or folder.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// The ask log refused: no such Secret Card, sent already, or nothing
    /// to take. Boxed: an ask log refusal can carry a `SourcesError`,
    /// which can carry this.
    #[error("{0}")]
    Log(Box<AskLogRefused>),
    /// The value was placed in its file, but the ask log did not record it,
    /// so the file was deleted again.
    #[error(
        "the ask log did not record the value ({reason}), so its file is deleted; send it again with Replace"
    )]
    Unstored {
        /// The ask log's refusal, in one line.
        reason: String,
    },
    /// The value reached its destination and its file was deleted, but the
    /// ask log did not record the take.
    #[error(
        "the value reached its destination and its file is deleted, but the ask log did not record the take: {reason}"
    )]
    Unlogged {
        /// The ask log's refusal, in one line.
        reason: String,
    },
    /// The destination could not take the value, and the secret could not
    /// be put back either, so its file was deleted: Replace sends it again.
    #[error(
        "{reason}; the secret could not be put back, so its file is deleted: Replace sends it again"
    )]
    Lost {
        /// Why the destination failed, in one line.
        reason: String,
    },
    /// The destination cannot take the value; the secret is kept.
    #[error("the destination {path}: {reason}; the secret is kept")]
    Destination {
        /// The destination.
        path: String,
        /// Why, in one line.
        reason: String,
    },
}

impl From<AskLogRefused> for SecretError {
    fn from(err: AskLogRefused) -> SecretError {
        SecretError::Log(Box::new(err))
    }
}

impl SecretError {
    /// The refusal's kind: a destination is the caller's, the log's checks
    /// are their own, and a secret's file failing is agent-flow's own fault.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::Log(err) => err.kind(),
            Self::Destination { .. } => RefusalKind::Invalid,
            Self::Instance(_)
            | Self::Path(_)
            | Self::Io { .. }
            | Self::Unstored { .. }
            | Self::Unlogged { .. }
            | Self::Lost { .. } => RefusalKind::Internal,
        }
    }

    fn io(path: &Path, err: &std::io::Error) -> SecretError {
        SecretError::Io {
            path: path.display().to_string(),
            reason: first_line(err),
        }
    }

    fn destination(path: &Path, reason: impl Into<String>) -> SecretError {
        SecretError::Destination {
            path: path.display().to_string(),
            reason: reason.into(),
        }
    }
}

/// The file of the Secret Card `ask` of `effort`, whether stored or not.
pub fn secret_path(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
) -> Result<AbsPath, SecretError> {
    Ok(AbsPath::try_from(
        secret_file(instance, effort, ask)?.display().to_string(),
    )?)
}

/// How [`store`] places a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placing {
    /// `secret`: the Card's first value; refused once one was sent.
    First,
    /// `secret-replace`: a new value, over a stored one or after a take.
    Replace,
}

/// A value stored: its `stored` line, and the path main is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// The `stored` line, read back from the log, with main's thread.
    pub logged: LoggedSecret,
    /// The file main is told.
    pub path: AbsPath,
}

/// Puts `value` in the file of main's open Secret Card `ask` of `effort` at
/// 0600, in its 0700 folder, and logs `stored` under the ask log's lock.
/// Refused with one line, nothing stored or logged, unless the ask is an
/// open Secret Card of main's, the effort is neither Finished nor Abandoned,
/// and `placing` fits what it holds.
pub fn store(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
    value: &SecretValue,
    placing: Placing,
) -> Result<Stored, SecretError> {
    // Checked first, so a refused value never touches the disk; checked
    // again under the lock, where it counts.
    let (record, lines) = ask_log::record_and_log(instance, effort)?;
    placeable(instance, &record, &lines, effort, ask, placing)?;
    let file = secret_file(instance, effort, ask)?;
    let path = AbsPath::try_from(file.display().to_string())?;
    make_folder(instance, &file)?;
    let temp = sibling(&file, "tmp");
    write_new(&temp, value.expose().as_bytes()).map_err(|err| SecretError::io(&temp, &err))?;
    let mut placed = false;
    let appended = ask_log::append(instance, effort, |record, lines| {
        placeable(instance, record, lines, effort, ask, placing)?;
        std::fs::rename(&temp, &file).map_err(|err| AppendRefused::Io {
            path: file.display().to_string(),
            reason: first_line(&err),
        })?;
        placed = true;
        Ok(stored_line(ask))
    });
    let n = match appended {
        Ok(n) => n,
        Err(err) => {
            let _ = std::fs::remove_file(&temp);
            if !placed {
                if matches!(err, AskLogRefused::Ended { .. })
                    && let Some(folder) = file.parent()
                {
                    // Ended since the first check, after a purge: the
                    // effort's folder made for this value goes too (only
                    // while empty), so nothing is left behind.
                    let _ = std::fs::remove_dir(folder);
                }
                return Err(err.into());
            }
            // Placed, but no `stored` line: no file may outlive its line.
            let _ = std::fs::remove_file(&file);
            return Err(SecretError::Unstored {
                reason: err.to_string(),
            });
        }
    };
    Ok(Stored {
        logged: logged_secret(instance, effort, n)?,
        path,
    })
}

/// Whether `placing` fits main's Secret Card `ask` as `record` and the log
/// hold it: an open Secret Card of an effort that has not ended, never sent
/// for its first value, sent before for a Replace.
fn placeable(
    instance: &Instance,
    record: &FoldedStatus,
    lines: &[Entry<AskLogLine>],
    effort: &EffortId,
    ask: AskNumber,
    placing: Placing,
) -> Result<(), AskLogRefused> {
    secret_ask(record, effort, ask, true)?;
    not_ended(instance, effort)?;
    match (placing, secret_held(lines, ask)) {
        (Placing::First, SecretHeld::Stored(n) | SecretHeld::Deleted(n)) => {
            Err(AskLogRefused::Sent { ask, n })
        }
        (Placing::Replace, SecretHeld::Empty) => Err(AskLogRefused::NothingToReplace { ask }),
        _ => Ok(()),
    }
}

/// Refuses an effort its compiled model reads Finished or Abandoned. The
/// flags are the compiler's, never the raw facts: an Abandoned effort comes
/// back on a later `main-thread` write, and a merged fact ends even an
/// abandoned one as Finished.
///
/// It compiles the whole live model (as `crate::settled` does under the
/// same lock), once before the value touches the disk and once under the
/// lock: a store is rare, and the lock holds no longer than a settled-fact
/// write. An effort the compiler refuses stores no value either
/// ([`AskLogRefused::Live`]): whether it ended is not known.
fn not_ended(instance: &Instance, effort: &EffortId) -> Result<(), AskLogRefused> {
    let model = effort_model(instance, effort, None, None, None)
        .map_err(|err| AskLogRefused::Live(Box::new(err)))?;
    let ended = if model.flags.finished.is_some() {
        Ended::Finished
    } else if model.flags.abandoned.is_some() {
        Ended::Abandoned
    } else {
        return Ok(());
    };
    Err(AskLogRefused::Ended {
        effort: effort.clone(),
        ended,
    })
}

/// A value taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// The ask log's line for the Card after the take: its `deleted` line,
    /// or, when a Replace landed while the value was on its way, the newer
    /// value's `stored` line.
    pub n: AskLogNumber,
    /// Whether a newer value, stored meanwhile, is still held.
    pub newer: bool,
}

/// Writes the value of main's Secret Card `ask` of `effort` to `to`, then
/// deletes its file and logs `deleted`. `to` is a file, written at 0600
/// (created, or replaced whole), or a pipe that exists and has a reader (a
/// FIFO, or a `/dev/fd/N` of a process substitution), written as it is. It
/// is never this process's own stdout or stderr. On any refusal the secret
/// is kept.
///
/// The file is claimed by one rename under the ask log's lock, so no other
/// take has it; it is written to `to` outside the lock (a pipe may wait on
/// its reader). Once written, the claim is removed at once, whatever the
/// log does next, and `deleted` is logged under the lock, unless a Replace
/// stored a newer value meanwhile, which stays stored. A write that fails
/// puts the claim back under the lock ([`put_back`]).
pub fn take(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
    to: &AbsPath,
) -> Result<Taken, SecretError> {
    let (record, lines) = ask_log::record_and_log(instance, effort)?;
    secret_ask(&record, effort, ask, false)?;
    held_now(&lines, ask)?;
    let target = destination(instance, Path::new(to.as_str()))?;
    let file = secret_file(instance, effort, ask)?;
    let claim = sibling(&file, "taking");
    let claimed = locked(instance, effort, |lines| {
        let n = held_now(lines, ask)?;
        match std::fs::rename(&file, &claim) {
            Ok(()) => Ok(n),
            Err(err) if err.kind() == ErrorKind::NotFound => Err(no_secret(ask, NoSecretWhy::Gone)),
            Err(err) => Err(SecretError::io(&file, &err)),
        }
    })?;
    let delivered = std::fs::read(&claim)
        .map_err(|err| SecretError::io(&file, &err))
        .and_then(|value| deliver(target, &value));
    if let Err(err) = delivered {
        return Err(put_back(instance, effort, ask, claimed, &claim, &file, err));
    }
    // Delivered: the plaintext goes at once, whatever the log does next.
    let removed = remove_if_there(&claim, |p| std::fs::remove_file(p));
    let mut newer = false;
    let ended = ask_log::append(instance, effort, |_, lines| {
        Ok(match secret_held(lines, ask) {
            SecretHeld::Stored(n) if n == claimed => deleted_line(ask),
            // A Replace stored a newer value since the claim: it stays.
            SecretHeld::Stored(n) => {
                newer = true;
                ToLog::Logged(n)
            }
            // A purge deleted it meanwhile, and logged its own line.
            SecretHeld::Deleted(n) => ToLog::Logged(n),
            SecretHeld::Empty => deleted_line(ask),
        })
    });
    removed.map_err(|err| SecretError::io(&claim, &err))?;
    let n = ended.map_err(|err| SecretError::Unlogged {
        reason: err.to_string(),
    })?;
    Ok(Taken { n, newer })
}

/// After a write to the destination failed: under the lock, the claim goes
/// back to the secret's file while the Card's latest line is still the
/// claimed `stored` one; after a Replace or a purge it is only removed, so
/// a newer value is never overwritten. When even that cannot run, the claim
/// is removed, so no plaintext outlives the take, and the refusal says so.
fn put_back(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
    claimed: AskLogNumber,
    claim: &Path,
    file: &Path,
    failed: SecretError,
) -> SecretError {
    let back = locked(instance, effort, |lines| {
        let still = secret_held(lines, ask) == SecretHeld::Stored(claimed) && !file.exists();
        if still {
            std::fs::rename(claim, file)
        } else {
            remove_if_there(claim, |p| std::fs::remove_file(p))
        }
        .map_err(|err| SecretError::io(file, &err))
    });
    match back {
        Ok(()) => failed,
        Err(_) => {
            let _ = std::fs::remove_file(claim);
            let reason = match failed {
                SecretError::Destination { path, reason } => {
                    format!("the destination {path}: {reason}")
                }
                other => other.to_string(),
            };
            SecretError::Lost { reason }
        }
    }
}

/// Deletes every secret the effort still holds, and logs each `deleted` in
/// its ask log: on abandon (ticket 58) and on finish (ticket 61). The scan,
/// the removal of the effort's secrets folder (with anything left in it, a
/// take's claim included) and the `deleted` lines run under one hold of
/// the ask log's lock, so no store, take or Replace lands in between.
pub fn purge(instance: &Instance, effort: &EffortId) -> Result<(), SecretError> {
    let any = secret_file(instance, effort, AskNumber::try_from(1)?)?;
    let folder = any.parent().map(Path::to_path_buf);
    ask_log::append_lines(instance, effort, |_, lines| {
        let mut held: Vec<AskNumber> = Vec::new();
        for entry in lines {
            if let Entry::Read { read, .. } = entry
                && let AskLogLine::Stored { ask, .. } = read.write
                && !held.contains(&ask)
                && matches!(secret_held(lines, ask), SecretHeld::Stored(_))
            {
                held.push(ask);
            }
        }
        if let Some(folder) = &folder {
            // Not removed: no `deleted` line is logged for what is still there.
            remove_if_there(folder, |p| std::fs::remove_dir_all(p)).map_err(|err| {
                AppendRefused::Io {
                    path: folder.display().to_string(),
                    reason: first_line(&err),
                }
            })?;
        }
        Ok(held.into_iter().map(ask_log::deleted).collect())
    })?;
    Ok(())
}

/// The line of the value the Card holds now, or why it holds none.
fn held_now(lines: &[Entry<AskLogLine>], ask: AskNumber) -> Result<AskLogNumber, SecretError> {
    match secret_held(lines, ask) {
        SecretHeld::Stored(n) => Ok(n),
        SecretHeld::Empty => Err(no_secret(ask, NoSecretWhy::NeverSent)),
        SecretHeld::Deleted(n) => Err(no_secret(ask, NoSecretWhy::Taken(n))),
    }
}

fn no_secret(ask: AskNumber, why: NoSecretWhy) -> SecretError {
    SecretError::from(AskLogRefused::NoSecret { ask, why })
}

/// Runs `work` on the effort's ask log under the efforts' lock (the lock
/// every ask log append takes), appending nothing itself.
fn locked<T>(
    instance: &Instance,
    effort: &EffortId,
    work: impl FnOnce(&[Entry<AskLogLine>]) -> Result<T, SecretError>,
) -> Result<T, SecretError> {
    with_lock(instance, || {
        Ok(ask_log::read_ask_log(instance, effort)
            .map_err(SecretError::from)
            .and_then(|lines| work(&lines)))
    })
    .map_err(|err| SecretError::from(AskLogRefused::from(err)))?
}

/// The secret's file, by the `Instance` (RS-10).
fn secret_file(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
) -> Result<PathBuf, SecretError> {
    Ok(instance.secret_file(effort.as_str(), &ask.get().to_string())?)
}

/// The secrets folder and the effort's folder in it, each made 0700.
fn make_folder(instance: &Instance, file: &Path) -> Result<(), SecretError> {
    let secrets = instance.secrets_dir();
    let mut folders = vec![secrets.as_path()];
    if let Some(effort) = file.parent() {
        folders.push(effort);
    }
    for folder in folders {
        DirBuilder::new()
            .recursive(true)
            .mode(FOLDER_MODE)
            .create(folder)
            .and_then(|()| std::fs::set_permissions(folder, Permissions::from_mode(FOLDER_MODE)))
            .map_err(|err| SecretError::io(folder, &err))?;
    }
    Ok(())
}

/// A new file beside `file`, named apart from every ask's: `.<name>.<uuid>.<what>`.
fn sibling(file: &Path, what: &str) -> PathBuf {
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unique = uuid::Uuid::new_v4().simple();
    file.with_file_name(format!(".{name}.{unique}.{what}"))
}

/// Writes `bytes` to the new file `path` at 0600, synced; removed again if
/// any step fails.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path)
        .and_then(|mut out| {
            out.set_permissions(Permissions::from_mode(FILE_MODE))?;
            out.write_all(bytes)?;
            out.sync_all()
        });
    if written.is_err() {
        let _ = std::fs::remove_file(path);
    }
    written
}

/// Where [`take`] writes.
enum Target {
    /// A pipe, opened for writing while its reader waits.
    Pipe {
        /// The pipe as given.
        path: PathBuf,
        /// It, opened.
        out: File,
    },
    /// A file: written beside it at 0600, then renamed over it.
    File(PathBuf),
}

/// The destination, checked (and a pipe opened) before the secret is
/// claimed, so a destination that cannot take it never holds it up. It is
/// never inside the secrets folder, where a taken value would outlive its
/// `deleted` line.
fn destination(instance: &Instance, to: &Path) -> Result<Target, SecretError> {
    if inside_secrets(instance, to) {
        return Err(SecretError::destination(
            to,
            "is inside agent-flow's secrets folder, where a taken value never goes",
        ));
    }
    match std::fs::metadata(to) {
        Ok(found) => {
            if OWN_STREAMS
                .iter()
                .filter_map(|stream| std::fs::metadata(stream).ok())
                .any(|own| own.dev() == found.dev() && own.ino() == found.ino())
            {
                return Err(SecretError::destination(
                    to,
                    "is this command's own output, which is never given a secret",
                ));
            }
            let kind = found.file_type();
            if kind.is_fifo() {
                open_pipe(to)
            } else if kind.is_file() {
                let real = std::fs::canonicalize(to)
                    .map_err(|err| SecretError::destination(to, first_line(&err)))?;
                Ok(Target::File(real))
            } else {
                Err(SecretError::destination(to, "is not a file or a pipe"))
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            let folder = to.parent().filter(|folder| folder.is_dir());
            match folder {
                Some(_) => Ok(Target::File(to.to_path_buf())),
                None => Err(SecretError::destination(to, "its folder does not exist")),
            }
        }
        Err(err) => Err(SecretError::destination(to, first_line(&err))),
    }
}

/// Whether `to`, its links and `..` resolved as far as it exists, lies in
/// the `Instance`'s secrets folder.
fn inside_secrets(instance: &Instance, to: &Path) -> bool {
    let secrets = instance.secrets_dir();
    let secrets = std::fs::canonicalize(&secrets).unwrap_or(secrets);
    let mut resolved = PathBuf::new();
    let mut rest: Vec<_> = Vec::new();
    let mut at = Some(to);
    while let Some(path) = at {
        if let Ok(real) = std::fs::canonicalize(path) {
            resolved = real;
            break;
        }
        rest.extend(path.file_name());
        at = path.parent();
    }
    for part in rest.iter().rev() {
        resolved.push(part);
    }
    resolved.starts_with(&secrets) || to.starts_with(instance.secrets_dir())
}

/// Opens the pipe `to` for writing, refused when nothing reads it: first
/// without waiting (no reader is `ENXIO`), then, while that end holds the
/// reader, as a waiting writer, so the reader never sees the pipe close.
fn open_pipe(to: &Path) -> Result<Target, SecretError> {
    let failed = |err: std::io::Error| {
        let reason = if err.raw_os_error() == Some(nix::libc::ENXIO) {
            "is a pipe nothing reads".to_owned()
        } else {
            first_line(&err)
        };
        SecretError::destination(to, reason)
    };
    let probe = OpenOptions::new()
        .write(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(to)
        .map_err(failed)?;
    let out = OpenOptions::new().write(true).open(to).map_err(failed)?;
    drop(probe);
    Ok(Target::Pipe {
        path: to.to_path_buf(),
        out,
    })
}

/// Writes the value to the target: a pipe as it is, a file whole at 0600.
fn deliver(target: Target, value: &[u8]) -> Result<(), SecretError> {
    match target {
        Target::Pipe { path, mut out } => out
            .write_all(value)
            .map_err(|err| SecretError::destination(&path, first_line(&err))),
        Target::File(file) => {
            let temp = sibling(&file, "tmp");
            write_new(&temp, value)
                .and_then(|()| std::fs::rename(&temp, &file))
                .map_err(|err| {
                    let _ = std::fs::remove_file(&temp);
                    SecretError::destination(&file, first_line(&err))
                })
        }
    }
}

/// Removes `path` by `remove`; a path already gone is no error.
fn remove_if_there(
    path: &Path,
    remove: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    match remove(path) {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}
