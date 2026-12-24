//! The only way a Record is written (VRB-7; ADR 0002): `append_status_write`
//! and `append_room_write`. A verb hands an op; store does the rest:
//!
//! 1. takes the efforts' lock: an exclusive `flock` on the `Instance`'s
//!    efforts directory, so two writes, from any process, never check
//!    against the same Records or interleave a line. A lock held past
//!    [`LOCK_WAIT`] refuses the write. On a test instance's clock the wait
//!    is measured on that clock (RS-10), so it ends only when the test
//!    moves the clock, never because a loaded box ran slowly; otherwise on
//!    a monotonic clock, which no step of the system clock moves. The
//!    kernel drops the lock with its holder, so a killed writer leaves no
//!    stale lock;
//! 2. reads the Records the write is checked against, through the upgraders
//!    (`crate::journal_read`): the writer's own journal exactly as the next
//!    read will see it once the line is appended, so the fold the check runs
//!    on is the fold the next read computes;
//! 3. stamps the envelope: `v` is `CURRENT_VERSION`, `at` the `Instance`'s
//!    clock, never before the Record's last write, so its lines stay in time
//!    order (OP-7: no op carries either);
//! 4. refuses every write to a Legacy effort, `open` included
//!    ([`AppendRefused::Legacy`]; ADR 0032): one whose main Record opens with
//!    a line matt-board wrote, or an id with no `open` here that names a
//!    Legacy effort (`crate::legacy`), which a new `open` would hide;
//! 5. checks the Environment (ADR 0031): an effort lives for life in the
//!    Environment its `open` records, and a write from any other, an `open`
//!    stamped with another included, is refused ([`AppendRefused::OtherEnvironment`]);
//! 6. checks it through the compiler: the op's own rules
//!    (`check_status_write`, `check_room_write`), then for a Status Record
//!    the cross-Record rules over every Record folded (`fold_records`,
//!    `ownership::check_write`), then the writer's own fold
//!    (`apply_status_write`, `apply_room_write`), so the merged Record must
//!    hold, and for a room Record the files it names (a RESOLVED file and
//!    an ADR inside the effort's repo, a Prototype file inside its scratch
//!    dir);
//! 7. appends one line with one `write` on an `O_APPEND` file and syncs it.
//!    A torn last line after whole ones is followed by a newline, then the
//!    new line: it becomes a whole line, read like any other (a write, or a
//!    broken line), and step 2 folded it so. No written line is ever
//!    rewritten. A journal that is only a torn line holds no landed write,
//!    so it is cut, and step 2 folded it as empty. If the write or the sync
//!    fails, the journal is put back exactly as it was (or removed, when
//!    the write created it); if that fails too, the refusal says the
//!    journal may have changed.
//!
//! A refusal at any step is one line ([`AppendRefused`], RS-5) and leaves
//! the journal byte-for-byte unchanged. A refused write creates no effort or
//! room folder (the efforts directory itself holds the lock); a write that
//! fails in its IO may leave the folder it made.
//! Every path comes from the `Instance` (RS-10).
//!
//! The daemon's own logs (the Send log, the ask log, the operate log), whose
//! modules live in this crate, take the same lock and the same append
//! (`with_lock`, `append_line`, crate-private so no verb skips the checks).
//!
//! Ported from matt-board's `server/src/sources/journal-append.ts`, with
//! its lock directory and temp-file rename replaced by `flock` and an
//! append: a journal file is never rewritten (OP-8).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use agent_flow_compiler::compile::{Entry, RoomSource, StatusSource, fold_records};
use agent_flow_compiler::fold_room::{FoldedRoom, apply_room_write, fold_room};
use agent_flow_compiler::fold_status::{FoldedStatus, apply_status_write};
use agent_flow_compiler::ownership::check_write;
use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::journal::{Write, journal_line};
use agent_flow_schema::room_record::{
    PrototypePatch, RoomOp, RoomResolution, RoomWrite, check_room_write,
};
use agent_flow_schema::status_record::{OpenOp, StatusOp, StatusWrite, check_status_write};
use agent_flow_schema::version::{CURRENT_VERSION, read_room_write, read_status_write};
use agent_flow_schema::vocab::{
    AbsPath, AgentName, EffortId, EnvironmentId, EpochMs, RefusalKind, RoomNumber, Writer,
    WriterRole,
};
use serde::Serialize;

use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::first_line;
use crate::journal_read::{parse_journal, read_bytes};
use crate::legacy::is_legacy_id;
use crate::sources::{SourcesError, read_status_records, records_only};

/// How long a write waits for another write's lock before it refuses.
pub const LOCK_WAIT: Duration = Duration::from_secs(10);
/// How often a waiting write tries the lock again.
const LOCK_RETRY: Duration = Duration::from_millis(20);

/// A write that landed: the line as appended, and the writer's Record
/// folded with it (main's asks, for one, number an `ask-open`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appended<W, R> {
    /// The write, stamped.
    pub write: W,
    /// The writer's own Record, the write applied.
    pub record: R,
}

/// Why a write was not appended (RS-5): each one line, and the journal
/// unchanged.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppendRefused {
    /// The write breaks a rule of its op, its writer or the Records.
    #[error("{0}")]
    Refused(#[from] WriteRefused),
    /// Only `open` writes to an effort that is not open.
    #[error("effort {effort} is not open: it has no readable open line")]
    NotOpen {
        /// The effort.
        effort: EffortId,
    },
    /// A Legacy effort is read-only for good (ADR 0032).
    #[error("effort {effort} is a Legacy effort, read-only for good; nothing was written")]
    Legacy {
        /// The effort.
        effort: EffortId,
    },
    /// Another write held the efforts' lock for all of [`LOCK_WAIT`].
    #[error("another write holds the Records' lock; nothing was written")]
    Locked,
    /// The effort lives in another Environment than this one (ADR 0031).
    #[error(
        "effort {effort} lives in Environment {lives}, and this is Environment {here}; nothing was written"
    )]
    OtherEnvironment {
        /// The effort.
        effort: EffortId,
        /// The Environment its `open` recorded.
        lives: EnvironmentId,
        /// This Environment.
        here: EnvironmentId,
    },
    /// A file or folder could not be read or written.
    #[error("{path}: {reason}; nothing was written")]
    Io {
        /// The file or folder.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// The append failed, and putting the journal back failed too: it may
    /// hold the line, or have lost a torn fragment. Never retried blindly.
    #[error("{path}: {reason}; the journal may have changed")]
    Uncertain {
        /// The journal.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// The `Instance` refused a path or its clock.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// The Records could not be listed.
    #[error("{0}")]
    Sources(#[from] SourcesError),
}

impl AppendRefused {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::Refused(refused) => refused.kind(),
            Self::NotOpen { .. } => RefusalKind::NotFound,
            Self::Legacy { .. } => RefusalKind::Conflict,
            Self::Locked => RefusalKind::Unavailable,
            Self::OtherEnvironment { .. } => RefusalKind::Forbidden,
            Self::Sources(err) => err.kind(),
            Self::Io { .. } | Self::Uncertain { .. } | Self::Instance(_) => RefusalKind::Internal,
        }
    }

    fn io(path: &Path, err: &std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            reason: first_line(err),
        }
    }
}

/// Appends `op` to `writer`'s Status Record in `effort`: main's, or an
/// Orch's. Refuses a room (OP-4), an effort that is not open (but for
/// `open`), and any write the Records refuse.
pub fn append_status_write(
    instance: &Instance,
    effort: &EffortId,
    writer: &Writer,
    op: StatusOp,
) -> Result<Appended<StatusWrite, FoldedStatus>, AppendRefused> {
    let journal = match writer.role() {
        WriterRole::Main => instance.status_journal(effort.as_str())?,
        WriterRole::Orch(name) => {
            let name = AgentName::try_from(name)
                .map_err(|err| WriteRefused::invalid("writer", format!("an Orch's name: {err}")))?;
            instance.orch_status_journal(effort.as_str(), name.as_str())?
        }
        WriterRole::Room(_) => return Err(WriteRefused::RoomWritesStatus.into()),
    };
    with_lock(instance, || {
        let existing = read_bytes(&journal).map_err(|err| AppendRefused::io(&journal, &err))?;
        let (mut main, mut orchs) = read_status_records(instance, effort)?;
        refuse_legacy(instance, effort, &main.journal)?;
        // The writer's own Record as the next read will see it.
        let own = parse_journal(&as_appended(existing.as_deref()), read_status_write);
        if writer == &main.writer {
            main.journal = own;
        } else if let Some(source) = orchs.iter_mut().find(|s| &s.writer == writer) {
            source.journal = own;
        } else {
            orchs.push(StatusSource {
                writer: writer.clone(),
                journal: own,
            });
        }
        let sources = records_only(effort, main, orchs, Vec::new());
        let folds = fold_records(&sources, None);
        let mut record = folds
            .set
            .record(writer)
            .cloned()
            .unwrap_or_else(|| FoldedStatus::empty(effort.clone(), writer.clone()));
        let write = Write {
            v: CURRENT_VERSION,
            at: stamp(instance, record.last_at)?,
            effort: effort.clone(),
            writer: writer.clone(),
            op,
        };
        check_status_write(&write)?;
        let lives = match (&write.op, &folds.set.main.open) {
            (StatusOp::Open(op), _) => op.environment.as_ref(),
            (_, Some(open)) => open.op.environment.as_ref(),
            (_, None) => {
                return Err(AppendRefused::NotOpen {
                    effort: effort.clone(),
                });
            }
        };
        same_environment(instance, effort, lives)?;
        check_write(&folds.set, &write)?;
        apply_status_write(&mut record, &write)?;
        append_line(&journal, existing.as_deref(), &line_of(&journal, &write)?)?;
        Ok(Appended { write, record })
    })
}

/// Appends `op` to room `room`'s Record in `effort`, as writer `room:<NN>`.
/// Refuses an effort that is not open, and any write the Record refuses.
pub fn append_room_write(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    op: RoomOp,
) -> Result<Appended<RoomWrite, FoldedRoom>, AppendRefused> {
    let journal = instance.room_journal(effort.as_str(), room.as_str())?;
    with_lock(instance, || {
        let existing = read_bytes(&journal).map_err(|err| AppendRefused::io(&journal, &err))?;
        let (main, _) = read_status_records(instance, effort)?;
        refuse_legacy(instance, effort, &main.journal)?;
        let source = RoomSource {
            room: room.clone(),
            record: parse_journal(&as_appended(existing.as_deref()), read_room_write),
            sends: Vec::new(),
        };
        let mut record = fold_room(&source, effort, None).folded;
        let write = Write {
            v: CURRENT_VERSION,
            at: stamp(instance, record.last_at)?,
            effort: effort.clone(),
            writer: Writer::room(room),
            op,
        };
        check_room_write(&write)?;
        let folds = fold_records(&records_only(effort, main, Vec::new(), Vec::new()), None);
        let Some(open) = &folds.set.main.open else {
            return Err(AppendRefused::NotOpen {
                effort: effort.clone(),
            });
        };
        same_environment(instance, effort, open.op.environment.as_ref())?;
        apply_room_write(&mut record, &write)?;
        room_paths(&write.op, &open.op)?;
        append_line(&journal, existing.as_deref(), &line_of(&journal, &write)?)?;
        Ok(Appended { write, record })
    })
}

/// Refuses a room write whose file leads outside the effort (ADR 0005): a
/// `create`'s RESOLVED file or a resolution's ADR outside the repo, a
/// Prototype file outside the scratch dir, each by realpath as far as the
/// path exists. A file need not exist: the room writes its RESOLVED file
/// last, and a Prototype or ADR gone since is read as gone, from its copy
/// (`crate::media`, which copies lazily where matt-board copied at write).
/// Ported from matt-board's `command/src/journal-write.ts` (`appendRoomWrite`).
fn room_paths(op: &RoomOp, open: &OpenOp) -> Result<(), WriteRefused> {
    match op {
        RoomOp::Create(create) => inside(
            "resolvedPath",
            create.resolved_path.as_str(),
            &create.resolved_path,
            &open.repo_root,
            "repo",
        ),
        RoomOp::Patch(patch) => {
            if let Some(Some(RoomResolution::Adr { path })) = &patch.patch.resolution {
                let named = format!("the ADR {path}");
                inside("resolution", &named, path, &open.repo_root, "repo")?;
            }
            if let Some(Some(PrototypePatch {
                file: Some(file), ..
            })) = &patch.patch.prototype
            {
                let named = format!("its file {file}");
                inside("prototype", &named, file, &open.scratch_dir, "scratch dir")?;
            }
            Ok(())
        }
    }
}

/// Refuses `path` (`named` in the line) outside the effort's `root`.
fn inside(
    field: &'static str,
    named: &str,
    path: &AbsPath,
    root: &AbsPath,
    root_name: &str,
) -> Result<(), WriteRefused> {
    if within(path, root) {
        return Ok(());
    }
    Err(WriteRefused::invalid(
        field,
        format!("{named} is outside the effort's {root_name}"),
    ))
}

/// Whether `path` lies inside `root`, both by realpath as far as they exist.
fn within(path: &AbsPath, root: &AbsPath) -> bool {
    real_path(Path::new(path.as_str())).starts_with(real_path(Path::new(root.as_str())))
}

/// `path` with its symbolic links resolved as far as it exists, the rest
/// joined on as written.
fn real_path(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(real) = existing.canonicalize() {
            return missing.iter().rev().fold(real, |acc, part| acc.join(part));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Refuses every write to a Legacy effort (ADR 0032): main's Record here
/// opens with a line matt-board wrote, or it has no `open` and matt-board
/// kept an effort by that id (`is_legacy_id`, which opens no journal).
/// `main` is main's Record as read under the lock.
fn refuse_legacy(
    instance: &Instance,
    effort: &EffortId,
    main: &[Entry<StatusWrite>],
) -> Result<(), AppendRefused> {
    let open = main.iter().find_map(|entry| match entry {
        Entry::Read { read, .. } if matches!(read.write.op, StatusOp::Open(_)) => Some(read),
        _ => None,
    });
    let legacy = match open {
        Some(read) => read.is_legacy(),
        None => is_legacy_id(instance, effort),
    };
    if legacy {
        return Err(AppendRefused::Legacy {
            effort: effort.clone(),
        });
    }
    Ok(())
}

/// Refuses a write to an effort that lives in another Environment than the
/// `Instance`'s (ADR 0031). `lives` is the Environment the effort's `open`
/// records; only a Legacy `open` records none, and a Legacy effort was
/// refused before (`refuse_legacy`).
fn same_environment(
    instance: &Instance,
    effort: &EffortId,
    lives: Option<&EnvironmentId>,
) -> Result<(), AppendRefused> {
    let Some(lives) = lives else {
        return Ok(());
    };
    let here = instance.environment_id()?;
    if &here == lives {
        return Ok(());
    }
    Err(AppendRefused::OtherEnvironment {
        effort: effort.clone(),
        lives: lives.clone(),
        here,
    })
}

/// The write's `at`: the `Instance`'s clock, never before `last`.
fn stamp(instance: &Instance, last: Option<EpochMs>) -> Result<EpochMs, AppendRefused> {
    let now = crate::live::now(instance)?;
    Ok(last.map_or(now, |last| last.max(now)))
}

/// The write as one newline-terminated JSON line.
fn line_of<T: Serialize>(journal: &Path, write: &T) -> Result<String, AppendRefused> {
    journal_line(write).map_err(|err| AppendRefused::Io {
        path: journal.display().to_string(),
        reason: format!("the write cannot be serialised: {err}"),
    })
}

/// Runs `write` holding the efforts' lock: an exclusive `flock` on the
/// `Instance`'s efforts directory, made when absent. Waits at most
/// [`LOCK_WAIT`]: on a test clock, measured on it, so a test clock that does
/// not move never refuses a write a slow box delayed; else on a monotonic
/// clock. The lock is released when `write` returns.
pub(crate) fn with_lock<T>(
    instance: &Instance,
    write: impl FnOnce() -> Result<T, AppendRefused>,
) -> Result<T, AppendRefused> {
    let dir = instance.efforts_dir();
    std::fs::create_dir_all(&dir).map_err(|err| AppendRefused::io(&dir, &err))?;
    let lock = File::open(&dir).map_err(|err| AppendRefused::io(&dir, &err))?;
    let waited = LockWait::start(instance)?;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                if waited.elapsed(instance)? >= LOCK_WAIT {
                    return Err(AppendRefused::Locked);
                }
                std::thread::sleep(LOCK_RETRY);
            }
            Err(TryLockError::Error(err)) => return Err(AppendRefused::io(&dir, &err)),
        }
    }
    let result = write();
    // Closing the file releases the lock too; unlocking first says so.
    let _ = lock.unlock();
    result
}

/// How long a write has waited for the lock: on a test instance's clock
/// when it names one (RS-10), else on a monotonic clock.
enum LockWait {
    /// Since this reading of the test clock.
    TestClock(EpochMs),
    /// Since this instant.
    Monotonic(Instant),
}

impl LockWait {
    fn start(instance: &Instance) -> Result<Self, AppendRefused> {
        Ok(match instance.test_clock() {
            Some(_) => Self::TestClock(crate::live::now(instance)?),
            None => Self::Monotonic(Instant::now()),
        })
    }

    fn elapsed(&self, instance: &Instance) -> Result<Duration, AppendRefused> {
        Ok(match self {
            Self::TestClock(started) => {
                Duration::from_millis(crate::live::now(instance)?.0.saturating_sub(started.0))
            }
            Self::Monotonic(started) => started.elapsed(),
        })
    }
}

/// How a journal's bytes end, and so where the next line goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// Empty, absent, or ending in a newline.
    Clean,
    /// A torn last line after whole ones: the new line follows it after a
    /// newline, which makes it a whole line the next read takes.
    Torn,
    /// Only a torn line: no write landed, so it is cut on success.
    TornOnly,
}

impl Tail {
    fn of(existing: Option<&[u8]>) -> Self {
        let Some(bytes) = existing else {
            return Self::Clean;
        };
        match (bytes.last(), bytes.contains(&b'\n')) {
            (None | Some(b'\n'), _) => Self::Clean,
            (Some(_), true) => Self::Torn,
            (Some(_), false) => Self::TornOnly,
        }
    }
}

/// The journal's bytes as the next read sees them once a line is appended
/// (before that line): a torn tail after whole ones becomes a whole line,
/// a torn-only journal is cut. The check folds exactly these, so the fold
/// it runs on is the fold the next read computes.
pub(crate) fn as_appended(existing: Option<&[u8]>) -> Vec<u8> {
    let bytes = existing.unwrap_or_default();
    match Tail::of(existing) {
        Tail::Clean => bytes.to_vec(),
        Tail::Torn => [bytes, b"\n"].concat(),
        Tail::TornOnly => Vec::new(),
    }
}

/// Finishes a torn last line after whole ones on disk (its missing
/// newline), so every read takes the line [`as_appended`] counts even when
/// this call then appends nothing. Returns the journal's bytes as they now
/// stand. Call it only inside [`with_lock`], on bytes read under it.
pub(crate) fn finish_torn(
    journal: &Path,
    existing: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, AppendRefused> {
    match existing {
        Some(bytes) if Tail::of(Some(&bytes)) == Tail::Torn => {
            append_line(journal, Some(&bytes), "")?;
            Ok(Some(as_appended(Some(&bytes))))
        }
        other => Ok(other),
    }
}

/// Appends `line` to `journal`, whose bytes the caller read under the lock
/// (`None`: it did not exist) and checked as [`as_appended`] reads them.
/// One `write`, then a sync. On any failure the journal is put back exactly
/// as `existing` (or removed, when this call created it); if that fails
/// too, the refusal says the journal may have changed. Call it only inside
/// [`with_lock`].
pub(crate) fn append_line(
    journal: &Path,
    existing: Option<&[u8]>,
    line: &str,
) -> Result<(), AppendRefused> {
    let fail = |err: &std::io::Error| AppendRefused::io(journal, err);
    if let Some(parent) = journal.parent() {
        std::fs::create_dir_all(parent).map_err(|err| fail(&err))?;
    }
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(journal)
        .map_err(|err| fail(&err))?;
    let before = u64::try_from(existing.map_or(0, <[u8]>::len)).unwrap_or(u64::MAX);
    let size = file.metadata().map_err(|err| fail(&err))?.len();
    if size != before {
        return Err(AppendRefused::Io {
            path: journal.display().to_string(),
            reason: "the Record changed under this write's lock".to_owned(),
        });
    }
    let (keep, bytes) = match Tail::of(existing) {
        Tail::Clean => (before, line.to_owned()),
        Tail::Torn => (before, format!("\n{line}")),
        Tail::TornOnly => (0, line.to_owned()),
    };
    // Cut only a torn-only journal. A `set_len` to the same length still
    // moves the mtime and fires an IN_MODIFY of its own: a watcher would see
    // one append as two changes, the first before its line lands.
    let cut = if keep == before {
        Ok(())
    } else {
        file.set_len(keep)
    };
    let landed = cut
        .and_then(|()| file.write_all(bytes.as_bytes()))
        .and_then(|()| file.sync_data());
    if let Err(err) = landed {
        return Err(match restore(&mut file, journal, existing, keep) {
            Ok(()) => fail(&err),
            Err(_) => AppendRefused::Uncertain {
                path: journal.display().to_string(),
                reason: first_line(&err),
            },
        });
    }
    if existing.is_none()
        && let Some(parent) = journal.parent()
    {
        // Make the new file's name durable. The line has landed: a failed
        // sync of the folder no longer refuses it.
        let _ = File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

/// Puts a journal back exactly as `existing` after a failed append that
/// kept its first `keep` bytes: cuts what the append added, writes back
/// what it cut (a torn-only fragment), and syncs; removes a journal the
/// append created.
fn restore(
    file: &mut File,
    journal: &Path,
    existing: Option<&[u8]>,
    keep: u64,
) -> std::io::Result<()> {
    let Some(bytes) = existing else {
        return std::fs::remove_file(journal);
    };
    let kept = usize::try_from(keep).unwrap_or(usize::MAX).min(bytes.len());
    file.set_len(keep)?;
    file.write_all(&bytes[kept..])?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use agent_flow_schema::vocab::RefusalKind;
    use serde_json::{Value, json};

    use super::*;
    use crate::testing::{
        T0, TestHome, bytes, effort, next, op, open, opened, room, room_create, writer,
    };

    /// The journal's lines, each parsed.
    fn lines(path: &Path) -> Vec<Value> {
        String::from_utf8(bytes(path).unwrap())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// Only `open` writes to an effort that is not open; the refusal makes
    /// no effort folder.
    #[test]
    fn a_write_to_an_effort_not_open_is_refused_and_makes_no_folder() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = effort("acme-2026-12-12");
        let err = append_status_write(i, &e, &Writer::main(), next("x")).unwrap_err();
        assert_eq!(err.kind(), RefusalKind::NotFound);
        assert_eq!(
            err.to_string(),
            "effort acme-2026-12-12 is not open: it has no readable open line"
        );
        let err = append_room_write(i, &e, &room("04"), room_create("t-r4")).unwrap_err();
        assert_eq!(err.kind(), RefusalKind::NotFound);
        assert!(!i.effort_dir(e.as_str()).unwrap().exists());
    }

    /// An accepted write appends one line, stamped by store with `v` and
    /// `at` from the Instance's clock (OP-7).
    #[test]
    fn an_accepted_write_appends_one_line_with_v_and_at() {
        let home = TestHome::new();
        let e = opened(&home, "acme-2026-12-12");
        let journal = home.instance.status_journal(e.as_str()).unwrap();
        let got = lines(&journal);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["v"], json!(CURRENT_VERSION));
        assert_eq!(got[0]["at"], json!(T0));
        assert_eq!(got[0]["writer"], json!("main"));
        assert_eq!(got[0]["op"]["verb"], json!("open"));
    }

    /// Every refusal is one line with its kind, and leaves the journal
    /// byte-for-byte unchanged (VRB-7).
    #[test]
    fn a_refused_write_leaves_the_journal_unchanged() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        let journal = i.status_journal(e.as_str()).unwrap();
        let before = bytes(&journal);
        let table = [
            (
                Writer::main(),
                open("t-2"),
                RefusalKind::Conflict,
                "effort acme-2026-12-12 is already open",
            ),
            (
                Writer::main(),
                op(json!({ "verb": "state", "ticket": "build:04", "state": "working" })),
                RefusalKind::NotFound,
                "ticket B4 is not recorded in any Status Record",
            ),
            (
                writer("room:04"),
                next("x"),
                RefusalKind::Forbidden,
                "a room never writes a Status Record",
            ),
            (
                writer("orch:alpha"),
                next("x"),
                RefusalKind::Conflict,
                "an Orch's first write is group <title>, naming its Group (orch:alpha has none yet)",
            ),
        ];
        for (who, op, kind, line) in table {
            let err = append_status_write(i, &e, &who, op).unwrap_err();
            assert_eq!(err.kind(), kind, "{err}");
            assert_eq!(err.to_string(), line);
            assert_eq!(bytes(&journal), before, "{err}");
        }
        assert!(!i.orchs_dir(e.as_str()).unwrap().exists());
    }

    /// A clock stepped back never stamps a line before the Record's last.
    #[test]
    fn at_never_goes_before_the_records_last_write() {
        let home = TestHome::new();
        let e = opened(&home, "acme-2026-12-12");
        home.set_clock(T0 - 60_000);
        let appended =
            append_status_write(&home.instance, &e, &Writer::main(), next("first")).unwrap();
        assert_eq!(appended.write.at, EpochMs(T0));
        home.set_clock(T0 + 5);
        let appended =
            append_status_write(&home.instance, &e, &Writer::main(), next("second")).unwrap();
        assert_eq!(appended.write.at, EpochMs(T0 + 5));
    }

    /// Writes from many threads at once each land as one whole line.
    #[test]
    fn concurrent_appends_never_interleave_a_line() {
        let home = TestHome::new();
        let e = opened(&home, "acme-2026-12-12");
        let writers: Vec<_> = (0..16)
            .map(|k| {
                let i = home.instance.clone();
                let e = e.clone();
                std::thread::spawn(move || {
                    let line = format!("line {k} {}", "x".repeat(400));
                    append_status_write(&i, &e, &Writer::main(), next(&line)).unwrap();
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let got = lines(&home.instance.status_journal(e.as_str()).unwrap());
        assert_eq!(got.len(), 17);
        let mut seen: Vec<String> = got[1..]
            .iter()
            .map(|l| l["op"]["line"].as_str().unwrap()[..8].trim().to_owned())
            .collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 16);
    }

    /// A torn last line after whole ones keeps its own line; the new line
    /// never joins it.
    #[test]
    fn a_torn_last_line_keeps_its_own_line() {
        let home = TestHome::new();
        let e = opened(&home, "acme-2026-12-12");
        let journal = home.instance.status_journal(e.as_str()).unwrap();
        let mut torn = bytes(&journal).unwrap();
        torn.extend_from_slice(b"{\"v\":2,\"at\":1,\"ef");
        std::fs::write(&journal, &torn).unwrap();
        append_status_write(&home.instance, &e, &Writer::main(), next("after")).unwrap();
        let text = String::from_utf8(bytes(&journal).unwrap()).unwrap();
        let all: Vec<&str> = text.lines().collect();
        assert_eq!(all.len(), 3);
        assert_eq!(all[1], "{\"v\":2,\"at\":1,\"ef");
        let last: Value = serde_json::from_str(all[2]).unwrap();
        assert_eq!(last["op"]["line"], json!("after"));
    }

    /// A journal that is only a torn line held no write: a retried `open`
    /// becomes its line 1.
    #[test]
    fn a_torn_first_open_is_cut_before_the_retry() {
        let home = TestHome::new();
        let e = effort("acme-2026-12-12");
        let journal = home.instance.status_journal(e.as_str()).unwrap();
        home.put(&journal, "{\"v\":2,\"at\":1,\"ef");
        append_status_write(&home.instance, &e, &Writer::main(), open("t-main")).unwrap();
        let got = lines(&journal);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["op"]["verb"], json!("open"));
    }

    /// An Orch writes its own Status Record, its Group first; the write is
    /// checked across every Record.
    #[test]
    fn an_orch_writes_its_own_record_group_first() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        let alpha = writer("orch:alpha");
        let err = append_status_write(i, &e, &alpha, next("x")).unwrap_err();
        assert!(
            err.to_string()
                .starts_with("an Orch's first write is group"),
            "{err}"
        );
        let appended = append_status_write(
            i,
            &e,
            &alpha,
            op(json!({ "verb": "group", "title": "Alpha" })),
        )
        .unwrap();
        assert_eq!(appended.record.writer, alpha);
        let got = lines(&i.orch_status_journal(e.as_str(), "alpha").unwrap());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["writer"], json!("orch:alpha"));
        assert_eq!(lines(&i.status_journal(e.as_str()).unwrap()).len(), 1);
    }

    /// A room writes its own Record as `room:<NN>`; a refused patch leaves
    /// it unchanged.
    #[test]
    fn a_room_writes_its_own_record() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        let r = room("04");
        let appended = append_room_write(i, &e, &r, room_create("t-r4")).unwrap();
        assert_eq!(appended.write.writer, writer("room:04"));
        assert!(appended.record.record.is_some());
        let journal = i.room_journal(e.as_str(), "04").unwrap();
        assert_eq!(lines(&journal).len(), 1);
        let before = bytes(&journal);
        let patch: RoomOp = serde_json::from_value(json!({ "verb": "patch",
            "address": { "harness": "claude-t3", "threadId": "t-other" },
            "patch": { "handled": 1 } }))
        .unwrap();
        let err = append_room_write(i, &e, &r, patch).unwrap_err();
        assert_eq!(err.kind(), RefusalKind::Conflict, "{err}");
        assert_eq!(bytes(&journal), before);
    }

    /// A torn tail that is a whole write but for its newline: the check
    /// folds it as the next read will, so the Record the append returns is
    /// the Record the next read computes.
    #[test]
    fn a_torn_tail_that_is_a_whole_write_is_folded_before_the_new_line() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        let journal = i.status_journal(e.as_str()).unwrap();
        let mut torn = bytes(&journal).unwrap();
        torn.extend_from_slice(
            br#"{"v":2,"at":1765500000000,"effort":"acme-2026-12-12","writer":"main","op":{"verb":"ask-open","kind":"fyi","card":{"title":"T","body":"B","options":[]}}}"#,
        );
        std::fs::write(&journal, &torn).unwrap();
        let ask: StatusOp = op(json!({ "verb": "ask-open", "kind": "fyi",
            "card": { "title": "Second", "body": "B", "options": [] } }));
        let appended = append_status_write(i, &e, &Writer::main(), ask).unwrap();
        assert_eq!(appended.record.asks.len(), 2);
        assert_eq!(appended.record.writes, 3);
        let (main, orchs) = read_status_records(i, &e).unwrap();
        let next_read = fold_records(&records_only(&e, main, orchs, Vec::new()), None);
        assert_eq!(
            next_read.set.record(&Writer::main()),
            Some(&appended.record)
        );
        assert_eq!(lines(&journal).len(), 3);
    }

    /// A failed append puts the journal back exactly: what it added is cut,
    /// a torn-only fragment it cut is written back, and a journal it
    /// created is removed.
    #[test]
    fn a_failed_append_restores_the_journal_exactly() {
        let home = TestHome::new();
        let path = home.instance.status_journal("e-1").unwrap();
        let table: [(&[u8], u64); 3] = [
            (b"{\"v\":2,\"at\":1", 0),
            (b"whole\n", 6),
            (b"whole\ntorn", 10),
        ];
        for (existing, keep) in table {
            home.put(&path, std::str::from_utf8(existing).unwrap());
            let mut file = OpenOptions::new().append(true).open(&path).unwrap();
            file.set_len(keep).unwrap();
            file.write_all(b"\nhalf a new li").unwrap();
            restore(&mut file, &path, Some(existing), keep).unwrap();
            assert_eq!(bytes(&path).as_deref(), Some(existing));
        }
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        restore(&mut file, &path, None, 0).unwrap();
        assert!(!path.exists());
    }

    /// The check reads a torn tail as the next read will: a whole line
    /// after whole ones, nothing when it is all the journal holds.
    #[test]
    fn the_check_reads_a_journal_as_the_next_read_will() {
        let table: [(Option<&[u8]>, &[u8]); 5] = [
            (None, b""),
            (Some(b""), b""),
            (Some(b"a\n"), b"a\n"),
            (Some(b"a\nb"), b"a\nb\n"),
            (Some(b"b"), b""),
        ];
        for (existing, want) in table {
            assert_eq!(as_appended(existing), want, "{existing:?}");
        }
    }
}
