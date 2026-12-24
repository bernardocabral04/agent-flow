//! A room's Send log (ADR 0003, 0009, 0030): the daemon's own numbered,
//! append-only file per room, at the `Instance`'s `send_log(effort, room)`.
//! A `send` is logged before it is dispatched, and `delivered` when T3
//! accepts the `dispatchCommand`. The log is the only queue. Lines are read
//! through the upgraders (OP-8).
//!
//! - [`read_send_log`] reads it whole (`crate::sources` hands it to the
//!   compiler with the room's Record). Its signature is frozen.
//! - [`log_send`] logs one Send, under the efforts' lock and with the same
//!   atomic append as `crate::journal_write`, the daemon being the log's
//!   only writer: the number must be the next free one in the log as read
//!   under the lock, and the staged revision the Send carries the one
//!   stored. It marks the room's staged set as sent first, then appends the
//!   numbered `send` line (stamped by the `Instance`'s clock, never before
//!   the log's last line), then clears the staged items at the next
//!   revision (`crate::staged`): a Send whose clear fails is never sent
//!   twice. A refusal leaves the log byte-for-byte unchanged.
//! - [`logged_send`] reads a logged Send back: what delivery dispatches is
//!   built from the log's line, never from a request (RCH-4).
//! - [`log_delivered`] appends `delivered N` when T3 accepted Send N's
//!   `dispatchCommand`, once per number.
//! - [`undelivered_rooms`] lists every room whose log holds a Send with no
//!   `delivered` line: the crash-recovery pass's start (spec "The Send
//!   pipeline"). It reads Send logs alone, and skips a settled effort and
//!   any Legacy one (RS-8: read only when opened).
//!
//! Ported from matt-board's `server/src/send/log.ts` and the `delivered`
//! lines of `server/src/mod/hub.ts`.

use std::collections::BTreeSet;
use std::path::Path;

use agent_flow_compiler::compile::Entry;
use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::journal::{RecordAddress, journal_line};
use agent_flow_schema::logs::{SendAction, SendLogLine};
use agent_flow_schema::model::StagedItems;
use agent_flow_schema::version::{CURRENT_VERSION, read_send_log_line};
use agent_flow_schema::vocab::{EffortId, EpochMs, RefusalKind, RoomNumber, SendNumber};

use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::{first_line, parse_journal, read_bytes, read_send_log_file};
use crate::journal_write::{AppendRefused, append_line, as_appended, finish_torn, with_lock};
use crate::legacy::is_legacy_id;
use crate::settled::read_settled;
use crate::staged::{SentMark, StagedFile, read_file, replace_file};

/// The room's Send log, every complete line in file order. A missing log is
/// empty.
pub fn read_send_log(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
) -> Result<Vec<Entry<SendLogLine>>, InstanceConfigError> {
    Ok(read_send_log_file(
        &instance.send_log(effort.as_str(), room.as_str())?,
    ))
}

/// A Send to log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSend {
    /// The number it must take: the next free one.
    pub n: SendNumber,
    /// The staged revision it carries: the one stored.
    pub revision: u32,
    /// The room's thread it is addressed to (the Record's, now).
    pub address: RecordAddress,
    /// What it carries.
    pub actions: Vec<SendAction>,
}

/// A Send logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    /// Its number.
    pub n: SendNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// Why its staged items were not cleared, when they were not: the set
    /// then reads as sent all the same.
    pub not_cleared: Option<AppendRefused>,
}

/// A logged Send, read back from the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedSend {
    /// Its number.
    pub n: SendNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// What it carries.
    pub actions: Vec<SendAction>,
    /// When T3 accepted it, if it did.
    pub delivered: Option<EpochMs>,
}

/// Why a Send log line was not appended or read back (RS-5): one line each,
/// the log unchanged.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendLogRefused {
    /// The number is not the next free one: another Send took it.
    #[error("Send #{n} is not the next free number (#{next}): reload the room")]
    Taken {
        /// The number asked.
        n: SendNumber,
        /// The next free one.
        next: SendNumber,
    },
    /// The staged revision changed under the Send.
    #[error("the staged items changed (revision {stored}, not {seen}): reload the room")]
    StaleRevision {
        /// The revision stored.
        stored: u32,
        /// The revision the Send carries.
        seen: u32,
    },
    /// A Legacy effort is read-only for good (ADR 0032).
    #[error("effort {effort} is a Legacy effort, read-only for good; nothing was logged")]
    Legacy {
        /// The effort.
        effort: EffortId,
    },
    /// No effort of this agent-flow has the id.
    #[error("no effort {effort}")]
    NoEffort {
        /// The effort.
        effort: EffortId,
    },
    /// The log holds no Send by that number.
    #[error("room {room}'s Send log holds no Send #{n}")]
    NotLogged {
        /// The room.
        room: RoomNumber,
        /// The number asked.
        n: SendNumber,
    },
    /// The log is full.
    #[error("room {room}'s Send log is full")]
    Full {
        /// The room.
        room: RoomNumber,
    },
    /// The line breaks a rule of its own.
    #[error("{0}")]
    Line(#[from] WriteRefused),
    /// The lock, the read or the append failed; the log is unchanged.
    #[error("{0}")]
    Append(#[from] AppendRefused),
    /// The `Instance` refused a path or its clock.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
}

impl SendLogRefused {
    /// The refusal's kind, from which the API picks its status (API-5);
    /// the daemon names a finer code on some (`send-gate`, `stale-revision`,
    /// `legacy`), each of this kind.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::Taken { .. } | Self::StaleRevision { .. } | Self::Legacy { .. } => {
                RefusalKind::Conflict
            }
            Self::NoEffort { .. } | Self::NotLogged { .. } => RefusalKind::NotFound,
            Self::Line(err) => err.kind(),
            Self::Full { .. } | Self::Instance(_) => RefusalKind::Internal,
            Self::Append(err) => err.kind(),
        }
    }
}

/// The log as read under the lock: its bytes, and its lines.
struct Read {
    bytes: Option<Vec<u8>>,
    lines: Vec<Entry<SendLogLine>>,
}

fn read_locked(log: &Path) -> Result<Read, AppendRefused> {
    let bytes = read_bytes(log).map_err(|err| AppendRefused::Io {
        path: log.display().to_string(),
        reason: first_line(&err),
    })?;
    // A torn tail becomes a whole line and keeps its number, on disk too,
    // so every read sees the line this call counts.
    let bytes = finish_torn(log, bytes)?;
    let lines = parse_journal(&as_appended(bytes.as_deref()), read_send_log_line);
    Ok(Read { bytes, lines })
}

/// The log's readable lines.
fn lines_of(entries: &[Entry<SendLogLine>]) -> impl Iterator<Item = &SendLogLine> {
    entries.iter().filter_map(|entry| match entry {
        Entry::Read { read, .. } => Some(&read.write),
        Entry::Broken { .. } => None,
    })
}

/// The next free Send number: one above the highest logged.
fn next_number(
    entries: &[Entry<SendLogLine>],
    room: &RoomNumber,
) -> Result<SendNumber, SendLogRefused> {
    let last = lines_of(entries)
        .filter_map(|line| match line {
            SendLogLine::Send { n, .. } => Some(n.get()),
            SendLogLine::Delivered { .. } => None,
        })
        .max()
        .unwrap_or(0);
    last.checked_add(1)
        .and_then(|n| SendNumber::try_from(n).ok())
        .ok_or_else(|| SendLogRefused::Full { room: room.clone() })
}

/// A new line's stamp: the `Instance`'s clock, never before the log's last.
fn stamp(instance: &Instance, entries: &[Entry<SendLogLine>]) -> Result<EpochMs, AppendRefused> {
    let now = crate::live::now(instance)?;
    let last = lines_of(entries)
        .map(|line| match line {
            SendLogLine::Send { at, .. } | SendLogLine::Delivered { at, .. } => *at,
        })
        .max();
    Ok(last.map_or(now, |last| last.max(now)))
}

/// One line as the log holds it.
fn line_text(log: &Path, line: &SendLogLine) -> Result<String, AppendRefused> {
    journal_line(line).map_err(|err| AppendRefused::Io {
        path: log.display().to_string(),
        reason: format!("the line cannot be serialised: {err}"),
    })
}

/// Logs `send` as room `room`'s next Send in `effort` (see the module doc).
pub fn log_send(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    send: NewSend,
) -> Result<Logged, SendLogRefused> {
    let log = instance.send_log(effort.as_str(), room.as_str())?;
    if !instance.status_journal(effort.as_str())?.is_file() {
        return Err(if is_legacy_id(instance, effort) {
            SendLogRefused::Legacy {
                effort: effort.clone(),
            }
        } else {
            SendLogRefused::NoEffort {
                effort: effort.clone(),
            }
        });
    }
    with_lock(instance, || {
        Ok(log_locked(instance, effort, room, &log, send))
    })?
}

/// [`log_send`]'s work, inside the lock.
fn log_locked(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    log: &Path,
    send: NewSend,
) -> Result<Logged, SendLogRefused> {
    let read = read_locked(log)?;
    let next = next_number(&read.lines, room)?;
    if send.n != next {
        return Err(SendLogRefused::Taken { n: send.n, next });
    }
    let staged = read_file(instance, effort, room);
    let stored = staged.served(&read.lines).revision;
    if send.revision != stored {
        return Err(SendLogRefused::StaleRevision {
            stored,
            seen: send.revision,
        });
    }
    let (n, at) = (send.n, stamp(instance, &read.lines)?);
    let line = SendLogLine::Send {
        v: CURRENT_VERSION,
        n,
        at,
        address: Some(send.address),
        actions: send.actions,
    };
    line.check()?;
    let text = line_text(log, &line)?;
    let mark = SentMark {
        n,
        revision: stored,
    };
    // Before the line: the revision this Send carries, so a set whose clear
    // fails reads as sent and is never sent twice.
    let marked = StagedFile {
        sent: Some(mark),
        ..staged.clone()
    };
    replace_file(instance, effort, room, &marked)?;
    if let Err(err) = append_line(log, read.bytes.as_deref(), &text) {
        // Nothing was logged: the set stands as it was, unmarked.
        let _ = replace_file(instance, effort, room, &staged);
        return Err(err.into());
    }
    let cleared = StagedFile {
        revision: stored.saturating_add(1),
        items: StagedItems::default(),
        sent: Some(mark),
    };
    let not_cleared = replace_file(instance, effort, room, &cleared).err();
    Ok(Logged { n, at, not_cleared })
}

/// Send `n` of room `room` in `effort`, as its first `send` line holds it.
pub fn logged_send(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    n: SendNumber,
) -> Result<LoggedSend, SendLogRefused> {
    let entries = read_send_log(instance, effort, room)?;
    let delivered = lines_of(&entries).find_map(|line| match line {
        SendLogLine::Delivered { n: d, at, .. } if *d == n => Some(*at),
        _ => None,
    });
    lines_of(&entries)
        .find_map(|line| match line {
            SendLogLine::Send {
                n: s, at, actions, ..
            } if *s == n => Some(LoggedSend {
                n,
                at: *at,
                actions: actions.clone(),
                delivered,
            }),
            _ => None,
        })
        .ok_or_else(|| SendLogRefused::NotLogged {
            room: room.clone(),
            n,
        })
}

/// Appends `delivered n` to room `room`'s Send log in `effort`: T3 accepted
/// Send `n`'s `dispatchCommand`. Returns its stamp; `None` when the log has
/// it delivered already (nothing is appended). Refused when the log holds
/// no Send `n`.
pub fn log_delivered(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    n: SendNumber,
) -> Result<Option<EpochMs>, SendLogRefused> {
    let log = instance.send_log(effort.as_str(), room.as_str())?;
    with_lock(instance, || {
        let read = read_locked(&log)?;
        let mut sent = false;
        for line in lines_of(&read.lines) {
            match line {
                SendLogLine::Send { n: s, .. } if *s == n => sent = true,
                SendLogLine::Delivered { n: d, .. } if *d == n => return Ok(Ok(None)),
                _ => {}
            }
        }
        if !sent {
            return Ok(Err(SendLogRefused::NotLogged {
                room: room.clone(),
                n,
            }));
        }
        let at = stamp(instance, &read.lines)?;
        let line = SendLogLine::Delivered {
            v: CURRENT_VERSION,
            n,
            at,
        };
        append_line(&log, read.bytes.as_deref(), &line_text(&log, &line)?)?;
        Ok(Ok(Some(at)))
    })?
}

/// Every room whose Send log holds a Send with no `delivered` line, by
/// effort and room; a settled effort's rooms are not read (RS-8), nor a
/// Legacy effort's (its Send logs are matt-board's).
pub fn undelivered_rooms(instance: &Instance) -> Vec<(EffortId, RoomNumber)> {
    let mut out = Vec::new();
    for effort in names(&instance.efforts_dir()) {
        let Ok(effort) = EffortId::try_from(effort.as_str()) else {
            continue;
        };
        // Settled, not merely holding a settled fact: Un-settle and an
        // undone abandon leave the file.
        if read_settled(instance, &effort).settled.is_some() {
            continue;
        }
        let Ok(rooms) = instance.rooms_dir(effort.as_str()) else {
            continue;
        };
        for room in names(&rooms) {
            let Ok(room) = RoomNumber::try_from(room.as_str()) else {
                continue;
            };
            let Ok(entries) = read_send_log(instance, &effort, &room) else {
                continue;
            };
            let mut sent = BTreeSet::new();
            let mut delivered = BTreeSet::new();
            for line in lines_of(&entries) {
                match line {
                    SendLogLine::Send { n, .. } => sent.insert(*n),
                    SendLogLine::Delivered { n, .. } => delivered.insert(*n),
                };
            }
            if sent.difference(&delivered).next().is_some() {
                out.push((effort.clone(), room));
            }
        }
    }
    out
}

/// The names of the folders in `dir`, sorted; none when it cannot be read.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
