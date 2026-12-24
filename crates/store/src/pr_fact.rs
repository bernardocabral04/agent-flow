//! The effort's PR facts (ADR 0004; spec "The PR watch"): the merge, recorded
//! once when the daemon sees the PR merged, and while the last PR check
//! failed, its one line until the next success (`checkFailed`). It lives at
//! the `Instance`'s `pr_fact(effort)`, never in the display state, and is
//! never a Record.
//!
//! The file is one JSON object, its shape frozen here (ticket 58) for the
//! writers ticket 61 adds:
//!
//! ```json
//! { "merged": { "at": <epoch ms>, "url": "https://github.com/…/pull/N" } | null,
//!   "checkFailed": "<one line>" | null }
//! ```
//!
//! Either field may be absent, which reads as `null`. Ticket 58 fills
//! [`read_pr_fact`]. The reader's signature is frozen: `crate::sources`
//! calls it for every effort (ownership decisions C6, C15).
//!
//! The writers (ticket 61, the daemon's PR watch) replace the file whole
//! under the efforts' lock (`crate::journal_write`), and only when it
//! changes, so a check that changes nothing touches no file:
//!
//! - [`record_merged`]: the merged fact, once; a later call leaves the
//!   first standing. It clears `checkFailed`, then purges the effort's
//!   remaining secrets through [`crate::secrets::purge`], which logs a
//!   `deleted` line for each. A merge of a PR main has since replaced with
//!   another `pr open` is refused: nothing is written or purged.
//! - [`record_check_failed`]: the failed check's one line, until
//!   [`clear_check_failed`] on the next success. A merged effort's PR is
//!   no longer checked, so neither changes it.

use agent_flow_compiler::compile::{Entry, MergedFact, PrFact};
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, EpochMs, HttpsUrl, Line, RefusalKind};
use serde::{Deserialize, Serialize};

use crate::display::{read_json, replace_json};
use crate::instance::Instance;
use crate::journal_read::read_status_journal;
use crate::journal_write::{AppendRefused, with_lock};
use crate::secrets::{SecretError, purge};

/// The file's shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrFactFile {
    #[serde(default)]
    merged: Option<MergedFile>,
    #[serde(default)]
    check_failed: Option<Line>,
}

/// The merge, as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct MergedFile {
    at: EpochMs,
    url: HttpsUrl,
}

/// Why a PR fact was not written (RS-5): each one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrFactRefused {
    /// The fact could not be written (the efforts' lock, or the whole-file
    /// replace, which reports as a refused append does); nothing changed.
    #[error("{0}")]
    Write(#[from] AppendRefused),
    /// Merged, but its remaining secrets could not be purged.
    #[error("effort {effort} is merged, but its secrets were not all deleted: {reason}")]
    Purge {
        /// The effort.
        effort: EffortId,
        /// Why, in one line.
        reason: SecretError,
    },
    /// The PR merged is no longer the effort's: main has since recorded
    /// `pr open` for another.
    #[error("the PR {url} is no longer effort {effort}'s: main opened {current}")]
    Superseded {
        /// The effort.
        effort: EffortId,
        /// The PR merged.
        url: HttpsUrl,
        /// Main's PR now.
        current: HttpsUrl,
    },
}

impl PrFactRefused {
    /// The refusal's kind: agent-flow's own fault, or the store's.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::Write(err) => err.kind(),
            Self::Purge { reason, .. } => reason.kind(),
            Self::Superseded { .. } => RefusalKind::Conflict,
        }
    }
}

/// The effort's PR facts, read tolerantly: a missing or unreadable file is
/// no fact.
pub fn read_pr_fact(instance: &Instance, effort: &EffortId) -> PrFact {
    instance
        .pr_fact(effort.as_str())
        .ok()
        .and_then(|path| read_json::<PrFactFile>(&path))
        .map(|file| PrFact {
            merged: file.merged.map(|m| MergedFact {
                at: m.at,
                url: m.url,
            }),
            check_failed: file.check_failed,
        })
        .unwrap_or_default()
}

/// Records that the PR at `url` merged at `at`, once: whether this call
/// recorded it (`false` when a merged fact already stood). Then purges the
/// effort's remaining secrets, on every call, so a purge that failed is
/// tried again by the next. Refused, with nothing written or purged, when
/// main's last `pr open` (read under the lock) names another PR.
pub fn record_merged(
    instance: &Instance,
    effort: &EffortId,
    url: &HttpsUrl,
    at: EpochMs,
) -> Result<bool, PrFactRefused> {
    let journal = instance
        .status_journal(effort.as_str())
        .map_err(AppendRefused::from)?;
    let recorded = change(instance, effort, |file| {
        if file.merged.is_some() {
            return Ok(false);
        }
        if let Some(current) = last_pr_open(&journal)
            && current != *url
        {
            return Err(current);
        }
        file.merged = Some(MergedFile {
            at,
            url: url.clone(),
        });
        file.check_failed = None;
        Ok(true)
    })?
    .map_err(|current| PrFactRefused::Superseded {
        effort: effort.clone(),
        url: url.clone(),
        current,
    })?;
    purge(instance, effort).map_err(|reason| PrFactRefused::Purge {
        effort: effort.clone(),
        reason,
    })?;
    Ok(recorded)
}

/// The last PR check failed with `line`: kept until the next success.
pub fn record_check_failed(
    instance: &Instance,
    effort: &EffortId,
    line: &Line,
) -> Result<(), PrFactRefused> {
    change(instance, effort, |file| {
        if file.merged.is_none() {
            file.check_failed = Some(line.clone());
        }
    })?;
    Ok(())
}

/// The last PR check succeeded: any failed line is cleared.
pub fn clear_check_failed(instance: &Instance, effort: &EffortId) -> Result<(), PrFactRefused> {
    change(instance, effort, |file| file.check_failed = None)?;
    Ok(())
}

/// The PR of main's last `pr open` in `journal`, if any.
fn last_pr_open(journal: &std::path::Path) -> Option<HttpsUrl> {
    read_status_journal(journal)
        .into_iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Read { read, .. } => match read.write.op {
                StatusOp::PrOpen(op) => Some(op.url),
                _ => None,
            },
            Entry::Broken { .. } => None,
        })
}

/// Under the efforts' lock: `apply` to the fact as it stands (missing or
/// unreadable is empty), written whole when it changed.
fn change<T>(
    instance: &Instance,
    effort: &EffortId,
    apply: impl FnOnce(&mut PrFactFile) -> T,
) -> Result<T, AppendRefused> {
    let path = instance.pr_fact(effort.as_str())?;
    with_lock(instance, || {
        let mut file: PrFactFile = read_json(&path).unwrap_or_default();
        let before = file.clone();
        let out = apply(&mut file);
        if file != before {
            replace_json(&path, &file)?;
        }
        Ok(out)
    })
}
