//! What the watchdog keeps (ADR 0020, 0023, 0030; spec "The watchdog"): per
//! effort, the drill's latest rows with their ages and the standing alarm,
//! and what it rang, raised and pushed, beside the display state at the
//! `Instance`'s `watchdog_state()`. It is never a Record: it cannot be
//! rebuilt from the Records, and it is never shown under the Scrubber.
//!
//! The file is one JSON object, [`WatchState`]:
//!
//! ```json
//! { "started": true,
//!   "pushed": [<Pushed>, …],
//!   "efforts": { "<effort>": {
//!     "rows": [<DrillRowView>, …],
//!     "alarm": <KeptAlarm> | null,
//!     "cleared": { "mainDown": <ClearedAlarm> | null, "drillLate": <ClearedAlarm> | null },
//!     "linkedSince": <epoch ms> | null,
//!     "silent": true,
//!     "silentSince": <epoch ms>,
//!     "late": [<LateRow>, …],
//!     "opened": <epoch ms> | null,
//!     "rings": { "main": <KeptRing>, "orch:<name>": <KeptRing>, … } } } }
//! ```
//!
//! - `started`: the watchdog has decided here at least once past its start
//!   grace. The day it ships the file has none (ADR 0023's ship day).
//! - `pushed`: what the push plan pushed, item by item, across every
//!   effort (a shared push names several), so a restart neither repeats nor
//!   forgets a push (ADR 0020); an entry that does not read is dropped.
//! - `rows`: each row as the watchdog last read it, with its own two
//!   "since" times (since when its diagnosis has held, and since when it
//!   has asked for an action without a break), kept so a restart of any
//!   length resets neither an age nor a limit.
//! - `alarm`: the standing alarm, with when the watchdog raised it, whether
//!   it stands from before the watchdog's first start (never pushed for that
//!   spell), and while no push for it was sent, why (`push not sent`, PSH-6).
//! - `cleared`: per kind, the alarm that last cleared and when: one of its
//!   kind raised again within the same-alarm time is that alarm.
//! - `linkedSince`: since when main has been linked as the watchdog saw it
//!   (a daemon restart is not main going down), or since the last silence
//!   ended.
//! - `silent`: the watchdog is silent on the effort; absent while it is not.
//!   `silentSince`: since when it can have opened, absent when no run saw it.
//! - `late`: main's rows once past their limit that ask on, each with since
//!   when its limit counts; absent while there is none.
//! - `opened`: when an Allowed device last opened the effort on the Board,
//!   which acknowledges its pushes (ADR 0035).
//! - `rings`: per recipient (main, or an Orch by its writer), its last ring
//!   and the rows it was rung for.
//!
//! It is read tolerantly: a missing file, or one that is not JSON, is empty,
//! and an effort's entry that does not read is dropped while the rest
//! stands. The daemon's watchdog is its only writer: [`write_watch_state`]
//! replaces the file whole (temp file, sync, rename), and the watchdog calls
//! it only when what it keeps changed. [`WatchState::facts_of`] is what the
//! compiler takes for one effort, the alarm's `push not sent` included.

use std::collections::BTreeMap;

use agent_flow_compiler::compile::WatchFacts;
use agent_flow_compiler::pushes::{Pushed, StandingAlarm};
use agent_flow_schema::model::{Alarm, AlarmKind, AlarmRule, DrillRowView};
use agent_flow_schema::vocab::{
    Diagnosis, DrillSubject, EffortId, EpochMs, Line, Rung, ThreadId, Writer,
};
use serde::{Deserialize, Serialize};

use crate::display::{read_json, replace_json};
use crate::instance::Instance;
use crate::journal_write::AppendRefused;

/// Everything the watchdog keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchState {
    /// The watchdog has decided here past its start grace at least once.
    #[serde(default)]
    pub started: bool,
    /// What the push plan pushed, across every effort.
    #[serde(default)]
    pub pushed: Vec<Pushed>,
    /// Each watched effort's part.
    #[serde(default)]
    pub efforts: BTreeMap<EffortId, EffortWatch>,
}

/// What the watchdog keeps of one effort.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffortWatch {
    /// The drill's rows as last read, with the watchdog's own "since" times.
    #[serde(default)]
    pub rows: Vec<DrillRowView>,
    /// The standing alarm.
    #[serde(default)]
    pub alarm: Option<KeptAlarm>,
    /// Per kind, the alarm that last cleared.
    #[serde(default)]
    pub cleared: ClearedAlarms,
    /// Since when main has been linked, as the watchdog saw it, or since the
    /// last silence ended, the later; `None` while it is not linked.
    #[serde(default)]
    pub linked_since: Option<EpochMs>,
    /// The watchdog is silent on it (main waits on Bernardo), noted by any
    /// pass, one in the start grace too: the first pass to decide that finds
    /// it over restarts main's limits (tickets 68, 71). Absent while `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// Since when that silence can have opened, by a run of the daemon that had
    /// read the effort before it: as it was found, or as the reads before it
    /// began to fail. Absent when no run saw it open (it
    /// opened with the daemon stopped, or the file is from before ticket 71):
    /// it may be of any length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_since: Option<EpochMs>,
    /// Main's rows once past their limit, while they ask without a break:
    /// their limits count from there through a silence shorter than the
    /// same-alarm time, whatever their diagnosis since (ticket 71). Gone when
    /// main goes down, after a longer silence, and outside the build. Absent
    /// while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub late: Vec<LateRow>,
    /// When an Allowed device last opened it on the Board.
    #[serde(default)]
    pub opened: Option<EpochMs>,
    /// Each recipient's last ring, by its writer (`main`, `orch:<name>`).
    #[serde(default)]
    pub rings: BTreeMap<Writer, KeptRing>,
}

/// An alarm as the watchdog keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptAlarm {
    /// Main down or Drill late.
    pub kind: AlarmKind,
    /// A Drill late alarm's rule; `None` for Main down.
    pub rule: Option<AlarmRule>,
    /// Since when its rule has held past its limit, as it is shown; for the
    /// same alarm raised again, the first time.
    pub since: EpochMs,
    /// When the watchdog last raised it: for the same alarm raised again,
    /// then (an open acknowledges it only while it stood; ticket 100). A
    /// file kept before ticket 100 holds its first raise.
    pub raised_at: EpochMs,
    /// An Allowed device's open acknowledged it while it stood, before it
    /// last cleared: noted as it clears, it holds when the same alarm is
    /// raised again (ADR 0020's anti-spam rules). Absent from a file kept
    /// before ticket 100: not acknowledged.
    #[serde(default)]
    pub acknowledged: bool,
    /// Why, in one line.
    pub reason: Line,
    /// A Main down that stands from before the watchdog's first start (ADR
    /// 0023's ship day): never pushed for that spell, never the same alarm
    /// as a later one.
    pub from_before: bool,
    /// While no push for it was sent: why not, in one line (PSH-6).
    #[serde(default)]
    pub push_not_sent: Option<Line>,
}

impl KeptAlarm {
    /// The alarm as the model carries it.
    pub fn view(&self) -> Alarm {
        Alarm {
            kind: self.kind,
            rule: self.rule,
            since: self.since,
            reason: self.reason.clone(),
            push_not_sent: self.push_not_sent.clone(),
        }
    }

    /// The alarm as an open is read against it: an open acknowledges it
    /// only while it stood (tickets 99, 100).
    pub fn standing(&self) -> StandingAlarm {
        StandingAlarm {
            raised_at: self.raised_at,
            acknowledged: self.acknowledged,
        }
    }
}

/// Per kind, the alarm that last cleared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedAlarms {
    /// The last Main down that cleared.
    #[serde(default)]
    pub main_down: Option<ClearedAlarm>,
    /// The last Drill late that cleared.
    #[serde(default)]
    pub drill_late: Option<ClearedAlarm>,
}

impl ClearedAlarms {
    /// The last alarm of `kind` that cleared.
    pub fn of(&self, kind: AlarmKind) -> Option<&ClearedAlarm> {
        match kind {
            AlarmKind::MainDown => self.main_down.as_ref(),
            AlarmKind::DrillLate => self.drill_late.as_ref(),
        }
    }

    /// Notes that `alarm` cleared at `at`.
    pub fn set(&mut self, alarm: KeptAlarm, at: EpochMs) {
        let slot = match alarm.kind {
            AlarmKind::MainDown => &mut self.main_down,
            AlarmKind::DrillLate => &mut self.drill_late,
        };
        *slot = Some(ClearedAlarm { at, alarm });
    }
}

/// An alarm that cleared, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedAlarm {
    /// When it cleared.
    pub at: EpochMs,
    /// The alarm as it stood.
    pub alarm: KeptAlarm,
}

/// One recipient's last ring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptRing {
    /// The thread rung.
    pub thread: ThreadId,
    /// When T3 took the ring.
    pub at: EpochMs,
    /// The first ring its recipient took no turn after, while that one still
    /// counts, else this ring (the watchdog's module doc says when a ring
    /// again counts alone; ticket 68). The ring answer time starts there, or
    /// when main could last act, the later.
    #[serde(default)]
    pub first_at: Option<EpochMs>,
    /// Since when the thread had held its run state when it was rung: a
    /// run state begun since is a turn taken.
    #[serde(default)]
    pub run_since: Option<EpochMs>,
    /// Main took a turn after it, as a pass saw (never noted for an Orch,
    /// whose ring raises nothing): a restart forgets the run state, never
    /// this. Absent while `false`: main took none, or the file is from
    /// before ticket 71.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
    /// Once the ring rule held for it: since when its answer time counts,
    /// kept as [`EffortWatch::late`] is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late_from: Option<EpochMs>,
    /// Every row that had started asking it for an action and was rung
    /// for, this ring or an earlier one, while the row still asks for the
    /// same: turned to another diagnosis, it is rung for again.
    pub rows: Vec<RungRow>,
    /// The asking each row was in that this ring, or an earlier one it counts
    /// from, was for, while it lasts, whatever the row's diagnosis since:
    /// unanswered, the ring still has something to answer (ticket 71). Absent
    /// while empty; a file from before that ticket has `rows` alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<Asking>,
}

/// One row's asking, from its start to its first break: the same row asking
/// again later is a new one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    /// The row's subject.
    pub subject: DrillSubject,
    /// Since when it has asked.
    pub since: EpochMs,
}

/// A row once past its limit: its subject and since when it asked (the same row
/// asking again later is a new start), and since when its limit counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LateRow {
    /// Its subject.
    pub subject: DrillSubject,
    /// Since when it asked.
    pub asking_since: EpochMs,
    /// Since when its limit counts.
    pub from: EpochMs,
}

/// A row a ring was for: its subject, diagnosis and rung, and since when it
/// asked. The same row asking again later is a new start.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RungRow {
    /// Its subject.
    pub subject: DrillSubject,
    /// Its diagnosis.
    pub diagnosis: Diagnosis,
    /// Its rung.
    pub rung: Option<Rung>,
    /// Since when it asked.
    pub asking_since: EpochMs,
}

/// What the watchdog keeps, read tolerantly, field by field: a missing
/// file, or one that is not a JSON object, is empty; `started` that is not
/// `true` is not started; an effort's entry, or a push, that does not read
/// is dropped while every other one stands.
pub fn read_watch_state(instance: &Instance) -> WatchState {
    let Some(serde_json::Value::Object(file)) =
        read_json::<serde_json::Value>(&instance.watchdog_state())
    else {
        return WatchState::default();
    };
    let started = file.get("started").and_then(serde_json::Value::as_bool) == Some(true);
    let efforts = file
        .get("efforts")
        .and_then(serde_json::Value::as_object)
        .map(|efforts| {
            efforts
                .iter()
                .filter_map(|(effort, entry)| {
                    let effort = EffortId::try_from(effort.as_str()).ok()?;
                    let entry = serde_json::from_value::<EffortWatch>(entry.clone()).ok()?;
                    Some((effort, entry))
                })
                .collect()
        })
        .unwrap_or_default();
    let pushed = file
        .get("pushed")
        .and_then(serde_json::Value::as_array)
        .map(|pushed| {
            pushed
                .iter()
                .filter_map(|entry| serde_json::from_value::<Pushed>(entry.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    WatchState {
        started,
        pushed,
        efforts,
    }
}

/// Replaces what the watchdog keeps with `state`, whole. The watchdog is
/// the file's only writer and calls it only when `state` changed.
pub fn write_watch_state(instance: &Instance, state: &WatchState) -> Result<(), AppendRefused> {
    replace_json(&instance.watchdog_state(), state)
}

impl WatchState {
    /// The effort's drill rows and standing alarm; none when the watchdog
    /// keeps nothing of it.
    pub fn facts_of(&self, effort: &EffortId) -> WatchFacts {
        self.efforts
            .get(effort)
            .map(|watch| WatchFacts {
                rows: watch.rows.clone(),
                alarm: watch.alarm.as_ref().map(KeptAlarm::view),
            })
            .unwrap_or_default()
    }
}
