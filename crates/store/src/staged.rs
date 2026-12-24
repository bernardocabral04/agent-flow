//! A room's staged items (ADR 0003, 0007; spec "The Send pipeline"): what
//! Bernardo staged for the room's next Send, with the revision every write
//! bumps, at the `Instance`'s `staged_items(effort, room)`, beside the
//! display state: staged items are the Board's own display state, never the
//! effort's. The daemon is its only writer.
//!
//! The file is one JSON object, replaced whole (a temp file renamed over
//! it, `crate::display::replace_json`):
//!
//! ```json
//! { "revision": 4, "items": { "cards": {}, "proto": [], "wrap": null },
//!   "sent": { "n": 2, "revision": 3 } }
//! ```
//!
//! `sent` is the room's last Send and the staged revision it carried. A
//! Send (`crate::send_log::log_send`) writes it before its Send log line,
//! then clears the items at the next revision. So if the clear fails, the
//! set still stored at the sent revision reads as sent: nothing staged, at
//! that revision, and it can never become the next Send. A mark whose Send
//! the log does not hold (its line never landed) is no mark.
//!
//! - [`read_staged`] reads tolerantly: a missing or unreadable file is
//!   nothing staged at revision 0. Its signature is frozen: `crate::live`
//!   calls it for every room view.
//! - [`write_staged`] replaces the set under the efforts' lock (the same
//!   lock as every journal and log, `crate::journal_write`), at the next
//!   revision, which only climbs, past the last Send's too. The last edit
//!   wins, unless its `base` (the revision it replaces) is at or below the
//!   revision the last Send carried: that page built its set on items
//!   already sent, and writing it would stage them again for the next Send
//!   (refused [`StagedRefused::SentBase`], nothing written). A base equal to
//!   the revision served after a failed clear stands.
//!
//! Ported from matt-board's `server/src/display/store.ts` (the staged sets
//! and the sent marks) and `server/src/send/pipeline.ts` (`stageItems`).
//! Not ported: keeping an unreadable display state's bytes beside it
//! (agent-flow keeps one file per room, and the next write replaces it).

use agent_flow_compiler::compile::Entry;
use agent_flow_schema::logs::SendLogLine;
use agent_flow_schema::model::{StagedItems, StagedSet};
use agent_flow_schema::vocab::{EffortId, RefusalKind, RoomNumber, SendNumber};
use serde::{Deserialize, Serialize};

use crate::display::{read_json, replace_json};
use crate::instance::{Instance, InstanceConfigError};
use crate::journal_write::{AppendRefused, with_lock};
use crate::send_log::read_send_log;

/// The file's shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StagedFile {
    /// Bumped on every write.
    pub revision: u32,
    /// The items, as last written.
    pub items: StagedItems,
    /// The room's last Send and the revision it carried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<SentMark>,
}

/// A Send and the staged revision it carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SentMark {
    /// The Send's number.
    pub n: SendNumber,
    /// The staged revision it carried.
    pub revision: u32,
}

impl StagedFile {
    /// The mark, when the Send log holds its Send.
    pub(crate) fn logged_mark(&self, log: &[Entry<SendLogLine>]) -> Option<SentMark> {
        self.sent.filter(|mark| {
            log.iter().any(|entry| {
                matches!(entry, Entry::Read { read, .. }
                    if matches!(read.write, SendLogLine::Send { n, .. } if n == mark.n))
            })
        })
    }

    /// The set as it is served: the items, unless a logged Send carried
    /// this very revision (its clear failed): then nothing, at it.
    pub(crate) fn served(&self, log: &[Entry<SendLogLine>]) -> StagedSet {
        let sent = self
            .logged_mark(log)
            .is_some_and(|mark| self.revision <= mark.revision);
        StagedSet {
            revision: self.revision,
            items: if sent {
                StagedItems::default()
            } else {
                self.items.clone()
            },
        }
    }
}

/// The room's staged file, read tolerantly: missing or unreadable is the
/// empty set at revision 0.
pub(crate) fn read_file(instance: &Instance, effort: &EffortId, room: &RoomNumber) -> StagedFile {
    instance
        .staged_items(effort.as_str(), room.as_str())
        .ok()
        .and_then(|path| read_json(&path))
        .unwrap_or_default()
}

/// Replaces the room's staged file.
pub(crate) fn replace_file(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    file: &StagedFile,
) -> Result<(), AppendRefused> {
    replace_json(
        &instance.staged_items(effort.as_str(), room.as_str())?,
        file,
    )
}

/// The room's staged set, read tolerantly: a missing or unreadable file is
/// nothing staged.
pub fn read_staged(instance: &Instance, effort: &EffortId, room: &RoomNumber) -> StagedSet {
    let file = read_file(instance, effort, room);
    let log = match file.sent {
        Some(_) => read_send_log(instance, effort, room).unwrap_or_default(),
        None => Vec::new(),
    };
    file.served(&log)
}

/// Why a staging write was not stored (RS-5): one line, nothing written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StagedRefused {
    /// The write's base is at or below the revision the last Send carried.
    #[error(
        "the staged items at revision {base} went out as Send #{n}: reload the room and stage again"
    )]
    SentBase {
        /// The base written on.
        base: u32,
        /// The Send that carried it.
        n: SendNumber,
    },
    /// The lock or the write failed.
    #[error("{0}")]
    Write(#[from] AppendRefused),
    /// The `Instance` refused a path.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
}

impl StagedRefused {
    /// The refusal's kind, from which the API picks its status (API-5);
    /// the daemon names [`StagedRefused::SentBase`] `stale-revision`.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::SentBase { .. } => RefusalKind::Conflict,
            Self::Write(err) => err.kind(),
            Self::Instance(_) => RefusalKind::Internal,
        }
    }
}

/// Replaces the room's staged items with `items`, written on revision
/// `base`, at the next revision; returns the set now. Refused, nothing
/// written, when `base` predates the last Send (see the module doc).
pub fn write_staged(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    base: u32,
    items: StagedItems,
) -> Result<StagedSet, StagedRefused> {
    with_lock(instance, || {
        let file = read_file(instance, effort, room);
        let log = read_send_log(instance, effort, room)?;
        let served = file.served(&log);
        if let Some(mark) = file.logged_mark(&log)
            && base <= mark.revision
            && base < served.revision
        {
            return Ok(Err(StagedRefused::SentBase { base, n: mark.n }));
        }
        let floor = file.sent.map_or(0, |mark| mark.revision);
        let revision = file.revision.max(floor).saturating_add(1);
        let next = StagedFile {
            revision,
            items,
            sent: file.sent,
        };
        replace_file(instance, effort, room, &next)?;
        Ok(Ok(StagedSet {
            revision,
            items: next.items,
        }))
    })?
}
