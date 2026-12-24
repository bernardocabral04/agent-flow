//! The Environment-wide settled fact of each effort (ADR 0004, 0028, 0031,
//! 0044): whether Bernardo settled a Finished effort, and whether he
//! abandoned a Main-down one. Being settled is a fact of the effort, kept
//! in its Environment, so a device that pairs again sees it as it was.
//!
//! It lives at the `Instance`'s `settled_fact(effort)`, one JSON object:
//! `{"settled":{"at":<ms>}|null,"abandoned":{"at":<ms>,"mainDownSince":<ms>|null}|null}`.
//! [`read_settled`] reads it tolerantly; `crate::sources` calls it for every
//! effort (ownership decisions O10, C15).
//!
//! **Before the Settled rename** an instance kept the same fact at
//! `former_settled_fact(effort)` (`archive.json`), its time under the key
//! `archived`. While the settled fact is absent, the former file is read in
//! its place, so an effort settled then stays settled (spec "Decisions this
//! spec takes that no source traces"). Nothing rewrites the former file:
//! the next write lands in the settled fact, which is read from then on.
//!
//! The writers ([`settle`], [`unsettle`], [`abandon`]) check the effort's
//! live model and write under the efforts' lock (`crate::journal_write`),
//! replacing the file whole, so nothing lands between the check and the
//! write. Ported from matt-board's `server/src/routes/display.ts`:
//!
//! - **settle**: only a Finished effort, else `not-finished`; settled
//!   again, the first Settle's time stands.
//! - **unsettle**: brings an effort back, settled or abandoned; on a
//!   broken effort too, so a put-away effort can always come back.
//! - **abandon**: only a Main-down effort that is not Finished (a Finished
//!   one is `read-only`; main not down, or not known down since when, is
//!   `main-live`). It is marked with
//!   since when main was down, at no earlier than the effort's last write,
//!   so only a later `main-thread` write brings it back (the compiler's
//!   rule). Abandoned again, the first Abandon stands. Then the effort's
//!   remaining secrets are purged through [`crate::secrets::purge`], which
//!   logs a `deleted` line for each; its queued Sends stay in their logs.
//!
//! A Legacy effort takes none of them (`legacy`), nor does an effort
//! another Environment owns (`conflict`, ADR 0031).

use agent_flow_compiler::compile::SettledFact;
use agent_flow_schema::model::{Abandoned, EffortModel, Settled};
use agent_flow_schema::routes::ErrorCode;
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::vocab::{EffortId, EnvironmentId, RefusalKind};
use serde::{Deserialize, Serialize};

use crate::display::{read_json, replace_json};
use crate::instance::Instance;
use crate::journal_write::{AppendRefused, with_lock};
use crate::live::{LiveRefused, effort_model, now};
use crate::secrets::{SecretError, purge};

/// The file's shape. The former file's `archived` key reads as `settled`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettledFile {
    #[serde(default, alias = "archived")]
    settled: Option<Settled>,
    #[serde(default)]
    abandoned: Option<Abandoned>,
}

/// Why a settled-fact write was refused (RS-5): each one line. Nothing was
/// written, but for [`SettledRefused::Purge`], which comes after the
/// Abandon is recorded.
#[derive(Debug, thiserror::Error)]
pub enum SettledRefused {
    /// Only a Finished effort is settled.
    #[error("effort {effort} is not Finished: only a Finished effort is settled")]
    NotFinished {
        /// The effort.
        effort: EffortId,
    },
    /// Only a Main-down effort is abandoned.
    #[error("effort {effort} is not Main down: only a Main-down effort is abandoned")]
    MainLive {
        /// The effort.
        effort: EffortId,
    },
    /// A Finished effort is read-only: it is settled, never abandoned.
    #[error("effort {effort} is Finished: settle it instead of abandoning it")]
    Finished {
        /// The effort.
        effort: EffortId,
    },
    /// A Legacy effort takes no write (ADR 0032).
    #[error("effort {effort} is a Legacy effort, read-only for good")]
    Legacy {
        /// The effort.
        effort: EffortId,
    },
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
    /// The effort's live model could not be read.
    #[error("{0}")]
    Live(#[from] LiveRefused),
    /// The fact could not be written.
    #[error("{0}")]
    Write(#[from] AppendRefused),
    /// Abandoned, but its remaining secrets could not be purged.
    #[error("effort {effort} is abandoned, but its secrets were not all deleted: {reason}")]
    Purge {
        /// The effort.
        effort: EffortId,
        /// Why, in one line.
        reason: SecretError,
    },
}

impl SettledRefused {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        self.code().kind()
    }

    /// The refusal's code: a finer one of its kind where the route names one.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::NotFinished { .. } => ErrorCode::NotFinished,
            Self::MainLive { .. } => ErrorCode::MainLive,
            Self::Finished { .. } => ErrorCode::ReadOnly,
            Self::Legacy { .. } => ErrorCode::Legacy,
            Self::OtherEnvironment { .. } => ErrorCode::Conflict,
            Self::Live(err) => ErrorCode::of_kind(err.kind()),
            Self::Write(err) => ErrorCode::of_kind(err.kind()),
            Self::Purge { reason, .. } => ErrorCode::of_kind(reason.kind()),
        }
    }
}

/// The effort's settled fact, read tolerantly: a missing or unreadable file
/// is neither settled nor abandoned.
pub fn read_settled(instance: &Instance, effort: &EffortId) -> SettledFact {
    let file = read_file(instance, effort).unwrap_or_default();
    SettledFact {
        settled: file.settled,
        abandoned: file.abandoned,
    }
}

/// Settles a Finished effort, at the `Instance`'s clock.
pub fn settle(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
) -> Result<(), SettledRefused> {
    change(
        instance,
        effort,
        |model, fact| {
            if model.flags.finished.is_none() {
                return Err(SettledRefused::NotFinished {
                    effort: effort.clone(),
                });
            }
            if fact.settled.is_none() {
                fact.settled = Some(Settled {
                    at: now(instance).map_err(LiveRefused::from)?,
                });
            }
            Ok(())
        },
        facts,
    )
}

/// Un-settles an effort: brings it back, settled or abandoned.
pub fn unsettle(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
) -> Result<(), SettledRefused> {
    with_lock(instance, || {
        match effort_model(instance, effort, facts, None, None) {
            Ok(model) => {
                if let Err(refused) = writable(instance, &model) {
                    return Ok(Err(refused));
                }
            }
            // A broken effort comes back too: it records no Environment.
            Err(LiveRefused::Broken { .. }) => {}
            Err(err) => return Ok(Err(err.into())),
        }
        let mut fact = read_file(instance, effort)?;
        if fact.settled.is_some() || fact.abandoned.is_some() {
            fact.settled = None;
            fact.abandoned = None;
            replace_json(&instance.settled_fact(effort.as_str())?, &fact)?;
        }
        Ok(Ok(()))
    })?
}

/// Abandons a Main-down effort that is not Finished, then purges its
/// remaining secrets.
pub fn abandon(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
) -> Result<(), SettledRefused> {
    change(
        instance,
        effort,
        |model, fact| {
            if model.flags.finished.is_some() {
                return Err(SettledRefused::Finished {
                    effort: effort.clone(),
                });
            }
            // Main down, known since when: anything else is not abandoned.
            let Some(since) = model
                .liveness
                .as_ref()
                .filter(|l| !l.main_live)
                .and_then(|l| l.main_down_since)
            else {
                return Err(SettledRefused::MainLive {
                    effort: effort.clone(),
                });
            };
            if model.flags.abandoned.is_none() {
                // Never before the effort's last write, so only a later
                // `main-thread` write brings it back.
                let at = now(instance)
                    .map_err(LiveRefused::from)?
                    .max(model.range.end);
                fact.abandoned = Some(Abandoned {
                    at: Some(at),
                    main_down_since: Some(since),
                });
            }
            Ok(())
        },
        facts,
    )?;
    purge(instance, effort).map_err(|reason| SettledRefused::Purge {
        effort: effort.clone(),
        reason,
    })
}

/// Refuses a write to a Legacy effort, or to one another Environment owns
/// (ADR 0031: `open` records the Environment's id, and every later write
/// checks it).
fn writable(instance: &Instance, model: &EffortModel) -> Result<(), SettledRefused> {
    let effort = model.effort.clone();
    if model.flags.legacy {
        return Err(SettledRefused::Legacy { effort });
    }
    let Some(lives) = &model.environment else {
        return Ok(());
    };
    let here = instance.environment_id().map_err(LiveRefused::from)?;
    if &here == lives {
        return Ok(());
    }
    Err(SettledRefused::OtherEnvironment {
        effort,
        lives: lives.clone(),
        here,
    })
}

/// Under the efforts' lock: the effort's live model, refused when it is
/// not [`writable`], then `apply` to its fact, written when it changed.
fn change(
    instance: &Instance,
    effort: &EffortId,
    apply: impl FnOnce(&EffortModel, &mut SettledFile) -> Result<(), SettledRefused>,
    facts: Option<&T3Facts>,
) -> Result<(), SettledRefused> {
    with_lock(instance, || {
        let model = match effort_model(instance, effort, facts, None, None) {
            Ok(model) => model,
            Err(err) => return Ok(Err(err.into())),
        };
        if let Err(refused) = writable(instance, &model) {
            return Ok(Err(refused));
        }
        let mut fact = read_file(instance, effort)?;
        let before = fact.clone();
        if let Err(refused) = apply(&model, &mut fact) {
            return Ok(Err(refused));
        }
        if fact != before {
            replace_json(&instance.settled_fact(effort.as_str())?, &fact)?;
        }
        Ok(Ok(()))
    })?
}

/// The fact as the writers read it: the settled fact, or while it is
/// absent the former file; missing is empty; unreadable is replaced whole
/// by the next write, in the settled fact.
fn read_file(instance: &Instance, effort: &EffortId) -> Result<SettledFile, AppendRefused> {
    let settled = instance.settled_fact(effort.as_str())?;
    let path = if settled.exists() {
        settled
    } else {
        instance.former_settled_fact(effort.as_str())?
    };
    Ok(read_json(&path).unwrap_or_default())
}
