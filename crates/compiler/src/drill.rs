//! The drill's rules (ADR 0019 as amended by 0021, 0022, 0023, 0030, 0033;
//! spec "The drill's rows"; DRL-1 to DRL-5): `drill(facts) -> rows`, one
//! pure rule per [`Diagnosis`] over [`DrillFacts`] (the model, the T3 facts
//! and now, with each lane's changed files and [`DrillRecords`], what the
//! Records hold beyond the model, which the caller reads from the Records it
//! folded: the drill folds nothing). The OpenAI lane slot's count of one
//! effort, [`effort_openai_lanes`], is here too, for the daemon's facts.
//!
//! **Who gets a row.** Every build ticket with a lane (state `working`,
//! `blocked`, `ready` or `accepted`), and each `merged`, `cancelled` or
//! `superseded` one whose last lane's thread T3 still shows unarchived
//! (kind `lane`); every decision ticket with a room, claimed, resolved by its
//! Record and not yet by main, or settled with its room's thread unarchived
//! (kind `room`); every Orch attached whose Group is not all merged (kind
//! `orch`); every Reviewer attached (kind `reviewer`, subject
//! `reviewer:<ticket>`); every build ticket without a lane, unless it only
//! waits on a blocker (kind `ticket`); and the effort (subject `main`). A
//! handed-back effort (main's NEXT opens `RELIEVED`) gets its own row only.
//!
//! **The order** ([`DIAGNOSIS_ORDER`]): every subject runs the rules in this
//! one order, and its row is the first diagnosis whose rule holds (DRL-2). A
//! rule holds only for the kinds of subject it names.
//!
//! 1. `UNKNOWN`: a fact the row needs cannot be read (no T3 facts, T3 not
//!    answering, a thread failed for a cause T3 does not give, no thread on
//!    record, a lane's owned files where nothing else is wrong). First, so
//!    nothing is guessed (ADR 0019); a row a ticket's state decides
//!    (`READY-UNREVIEWED`, `ACCEPTED-UNMERGED`, a ticket blocked on Bernardo)
//!    needs no liveness, so its rule never asks for it.
//! 2. `LINGERING`, `STARTING`, `OFFLINE`: whether the agent is there at all.
//!    `STARTING` before `OFFLINE`, so a lane spawned under the spawn grace
//!    ago is never spawned twice. A lane is re-spawned only when it has work,
//!    and a room never while an open ask names its ticket: a lane or a room
//!    that waits on Bernardo reads `REQUIRES-ATTENTION`, gone or not (ADR
//!    0023).
//! 3. `READY-UNREVIEWED`, `BLOCKED`, `REQUIRES-ATTENTION`,
//!    `ACCEPTED-UNMERGED`: the ticket's state before the thread's liveness,
//!    so a lane rightly idle after `READY` is never called stalled.
//! 4. `AWAITING-MAIN`, `UNATTENDED-STEP`, `STALLED`, `QUIET`, `OVERRUN`:
//!    liveness, idle rows before rows in a turn; main is late before the
//!    agent is.
//! 5. `OWNS-MISSING`, `STRAYED`: owned files, only when the lane is
//!    otherwise fine (ADR 0022); on every earlier lane row the stray paths
//!    ride along in the reason, and the row's own action covers them.
//! 6. `DISPATCHABLE`, `QUEUED`: tickets without a lane; then `PARKED`, the
//!    effort's, which holds only when no other row asks for anything.
//! 7. `TICK-MISSING`, `TICK-EXPIRING`: retired; no rule emits them (DRL-4).
//! 8. `OK`.
//!
//! **What each rule reads.**
//!
//! - *Liveness* comes from the T3 facts (spec "Liveness"): a thread missing,
//!   archived, `failed` for another cause, `interrupted` or `cancelled` is
//!   gone (`OFFLINE`); one not seen yet waits out the spawn grace
//!   (`STARTING`); `failed` on an API error is `STALLED`, cause `api-error`,
//!   never counted on the ladder; a pending runtime request is
//!   `REQUIRES-ATTENTION`, "a permission prompt waits in T3", for every kind.
//! - *An owed reply*: an idle thread whose last assistant message opens
//!   `READY`, `BLOCKED` or `QUESTION` (any message from main would have
//!   started a turn). A Reviewer reports by ending its turn: its `READY` is
//!   owed only while its ticket is `ready`; after the verdict an idle
//!   Reviewer with a report waits for its next round, `OK`. An Orch is owed
//!   a reply on its `QUESTION` or `BLOCKED` (spec "Orchs"); its `READY` is
//!   its Group done, main's review, and reads `OK`. An Orch's turn also ends
//!   often as its lanes report to it: idle with no reply word is the Orch at
//!   work, `OK`, never `STALLED` (build's groups reference).
//! - *`STALLED` names its cause* from the closed T3 list: `api-error`; a
//!   step ended with the thread idle (`step-ended`, read through a proxy:
//!   the thread's item count moved after its run state began, which a
//!   background step's end does to an idle thread; T3 gives no step's end),
//!   acting at once; nothing running and nothing said
//!   (`silent`), after the idle grace. A turn's last message that reaches
//!   the reach after its idle state can read `step-ended` too; with a reply
//!   word it reads `AWAITING-MAIN`, so only a turn that ended without one,
//!   trouble on any reading, is woken early.
//! - *`QUIET`*: in a turn, no step and no child thread in a turn, and the
//!   item count unchanged for the quiet time. Rooms have no `QUIET`.
//! - *`OVERRUN`*: in a turn with a step past the step limit, asked again
//!   after every further step limit (the latest drill record listing it).
//! - *`STRAYED`*: a stray path main has not steered about within the steer
//!   grace; main has steered about a path when a drill record's row for the
//!   lane lists it. A steered lane reads `OK`, "steered".
//! - *Tickets without a lane* ([`Plan`]): `REQUIRES-ATTENTION` under an open
//!   ask that names it (a `hard-stop`, `consent` or `secret` ask stops only
//!   its ticket, ADR 0023); `OWNS-MISSING` with no owned files, also while
//!   its blockers are open; else, once ready to start, `QUEUED` with the
//!   first reason that holds — an open ask that names no ticket (or any
//!   `fyi` or `pr` ask) stops every dispatch; a lane on a ticket with no
//!   owned files holds every dispatch; an overlap with a ticket that has a
//!   lane, or with a ticket ready before it; the Sub-session cap; the OpenAI
//!   lane slot for a ticket whose `ticket` op records provider OpenAI, while
//!   [`OPENAI_LANE_SLOTS`] OpenAI lanes run in the Environment (the facts'
//!   count, never less than this effort's own) — or `DISPATCHABLE`. Lower
//!   numbers go first, and each `DISPATCHABLE` takes a slot.
//! - *The effort*: `REQUIRES-ATTENTION` under an open ask that names no
//!   ticket, or when hard stops are open and nothing is left for main to
//!   serve; `PARKED` when no ask is open, nothing waits on Bernardo, nothing
//!   moves and no other row asks main for anything; else `OK`. Main's own
//!   turn never counts as moving: the verb runs inside it, and the ring
//!   never rings a thread in a turn.
//! - *Rooms* read their Record first: waiting with every Send applied
//!   (`REQUIRES-ATTENTION`) and resolved before main recorded it
//!   (`AWAITING-MAIN`) need no thread; any other claimed room whose thread
//!   cannot be read is `UNKNOWN`, and its action is the doorbell, the one
//!   probe a room takes. A Reviewer's `LINGERING` reads the Records: its
//!   archive is its `detach`.
//!
//! **The recovery ladder** (ADR 0019, 0022): the drill keeps no memory of its
//! own; it reads main's (and each Orch's) drill records. A trouble row
//! (`OFFLINE`, `UNATTENDED-STEP`, `STALLED`, `QUIET`, `STRAYED`) starts on
//! rung 1 (`OFFLINE` on 2: a lane that is not there skips the wake). With
//! trouble rows recorded for the subject since its last new thing, the
//! highest recorded rung moves up one once its grace has passed since the
//! first record that carried it (the idle grace after a wake or probe, the
//! steer grace after a steer, the spawn grace after a re-spawn), at most to
//! rung 3, the hard stop. New is a commit or a reply word (a lane), a write
//! of the room's own (a room), a reply word (an Orch or a Reviewer), and
//! Bernardo's answer to a hard stop on the ticket. A stall on an API error
//! never counts, nor a lane lost before main's latest thread.
//!
//! **Each row** carries its stable cause as its reason (no ages: the page
//! draws them from `since`), the action [`action_line`] gives it (or its
//! rung's), the stray paths, and `since`: when its condition began, as the
//! facts tell it; the watchdog keeps its own since across drills.
//!
//! **No native-lane branch.** Every lane is a Sub-session (ADR 0033).
//!
//! Ported from matt-board's `server/src/liveness/drill/diagnose.ts` and
//! `ladder.ts`, with the Mod's agent list and the transcripts replaced by
//! the T3 facts.

use std::collections::BTreeMap;

use agent_flow_schema::journal::AgentModel;
use agent_flow_schema::model::{
    AskStatus, AttachedAgent, DerivedState, DrillRowView, EffortModel, Millis, ModelNode,
    QueuedReason, StalledCause, SubjectKind, TicketNode,
};
use agent_flow_schema::socket::{FailureCause, ReplyWord, T3Facts, ThreadFacts, ThreadRun};
use agent_flow_schema::status_record::DrillRow;
use agent_flow_schema::vocab::{
    AgentName, AgentRole, AskKind, AskNumber, Diagnosis, DrillSubject, EffortId, EpochMs, Line,
    OwnedEntry, Provider, RepoPath, RoomStatus, Rung, SubjectRef, ThreadId, TicketId, TicketKind,
    TicketState, Writer,
};

use crate::compile::{
    Entry, PrFact, RoomSource, SettledFact, StatusSource, is_legacy_record, put_away,
};
use crate::fold_room::{FoldedRoom, pending_sends};
use crate::fold_status::fold_status;
use crate::graph::one_line;
use crate::ownership::{RecordSet, agents_of, overlapping, resolve_states, stray_paths};

// ---------------------------------------------------------------------------
// Thresholds (spec "Named defaults")

/// `STARTING`: a Sub-session not seen yet this long after its attach.
pub const SPAWN_GRACE: Millis = Millis(2 * MINUTE);
/// A stall with no cause on file waits this long; also the ladder's grace
/// after a wake or a probe.
pub const IDLE_GRACE: Millis = Millis(2 * MINUTE);
/// `QUIET`: the item count unchanged this long in a turn.
pub const QUIET_TIME: Millis = Millis(30 * MINUTE);
/// `OVERRUN`: a step running this long.
pub const STEP_LIMIT: Millis = Millis(60 * MINUTE);
/// `STRAYED`: a stray path asks for nothing this long after main's steer.
pub const STEER_GRACE: Millis = Millis(30 * MINUTE);
/// OpenAI lanes run at once in one Environment, across all its efforts,
/// while the Codex quota is shared.
pub const OPENAI_LANE_SLOTS: u32 = 1;

const MINUTE: u64 = 60_000;

/// At most this many paths are named in a reason; the rest are counted.
const PATHS_SHOWN: usize = 10;

// ---------------------------------------------------------------------------
// The facts

/// What one lane's worktree changes, as git names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaneFiles {
    /// Read: its branch against its base, and its uncommitted files.
    Read(LaneGit),
    /// Why they could not be read.
    Unread(Line),
}

/// A lane's worktree, read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaneGit {
    /// The paths its branch and its changed, staged and untracked files
    /// change (ADR 0022 "What counts").
    pub changed: Vec<RepoPath>,
    /// Its uncommitted files, which a wake names.
    pub uncommitted: Vec<RepoPath>,
    /// When its branch last took a commit; `None` with none since its base.
    pub last_commit: Option<EpochMs>,
}

/// Everything the drill's rules read (DRL-1): the model, the T3 facts and
/// now, with each lane's changed files and what the drill reads from the
/// Records beyond the model ([`DrillRecords`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrillFacts<'a> {
    /// The effort's live model.
    pub model: &'a EffortModel,
    /// The T3 reach's facts now; `None` when it gave none.
    pub t3: Option<&'a T3Facts>,
    /// Now.
    pub now: EpochMs,
    /// Each lane's changed files, by its ticket.
    pub files: BTreeMap<TicketId, LaneFiles>,
    /// What the Records hold beyond the model.
    pub records: &'a DrillRecords,
}

/// What the drill reads from the effort's Records beyond the model: built
/// by the caller from the Records it folded ([`DrillRecords::of`]), so the
/// drill folds nothing. Main's NEXT and main's threads are the model's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DrillRecords {
    /// Every row of every drill record, main's and each Orch's, oldest
    /// first: the ladder, the steers and `OVERRUN`'s asks read them.
    pub drills: Vec<RecordedRow>,
    /// Each lane detached, in detach order, with its thread: a merged or
    /// cancelled ticket's lane `LINGERING` (the model's past agents carry
    /// no thread).
    pub past_lanes: Vec<PastLane>,
    /// Each blocked ticket's room it waits on.
    pub waits_on: BTreeMap<TicketId, TicketId>,
    /// Each room's Record and Send log, by its ticket.
    pub rooms: BTreeMap<TicketId, RoomFacts>,
}

/// One row of a drill record, with the record's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRow {
    /// When the drill record was written.
    pub at: EpochMs,
    /// The row.
    pub row: DrillRow,
}

/// A lane detached, with its thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastLane {
    /// Its ticket.
    pub ticket: TicketId,
    /// Its name.
    pub name: AgentName,
    /// Its thread; `None` on a Legacy line.
    pub thread: Option<ThreadId>,
    /// When it was attached.
    pub at: EpochMs,
}

/// A room's Record and Send log, as the drill reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomFacts {
    /// Its name.
    pub name: String,
    /// Waiting, working or resolved.
    pub status: RoomStatus,
    /// When its status last changed.
    pub since: EpochMs,
    /// When its `create` was written.
    pub created: Option<EpochMs>,
    /// When it last wrote: something new, for the ladder.
    pub last_at: Option<EpochMs>,
    /// Its thread, as `create` stamped it.
    pub thread: Option<ThreadId>,
    /// The Sends it has not handled, in number order.
    pub pending: Vec<UnappliedSend>,
}

/// A Send a room has not handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnappliedSend {
    /// Its number in the room.
    pub n: u32,
    /// When it was logged.
    pub at: EpochMs,
}

impl DrillRecords {
    /// What the drill reads from Records the caller has folded: every
    /// Status Record (`set`) and each room's folded Record with its source
    /// (its Send log and its `create` line). It reads them; it folds
    /// nothing.
    pub fn of<'r>(
        set: &RecordSet,
        rooms: impl IntoIterator<Item = (&'r FoldedRoom, &'r RoomSource)>,
    ) -> Self {
        let mut drills: Vec<RecordedRow> = set
            .records()
            .flat_map(|r| r.drills.iter())
            .flat_map(|d| {
                d.rows.iter().map(|row| RecordedRow {
                    at: d.at,
                    row: row.clone(),
                })
            })
            .collect();
        drills.sort_by_key(|d| d.at);
        let past_lanes = agents_of(set)
            .past
            .into_iter()
            .map(|p| p.attachment.attach)
            .filter(|a| a.role == AgentRole::Lane)
            .map(|a| PastLane {
                ticket: a.ticket,
                name: a.name,
                thread: a.thread,
                at: a.at,
            })
            .collect();
        let waits_on = resolve_states(set)
            .recorded
            .into_iter()
            .filter_map(|(ticket, s)| s.waits_on.map(|w| (ticket, w)))
            .collect();
        let rooms = rooms
            .into_iter()
            .filter_map(|(folded, source)| {
                let record = folded.record.as_ref()?;
                Some((
                    folded.ticket(),
                    RoomFacts {
                        name: record.name.as_str().to_owned(),
                        status: record.status,
                        since: record.since,
                        created: source.record.iter().find_map(|e| match e {
                            Entry::Read { read, .. } => Some(read.write.at),
                            Entry::Broken { .. } => None,
                        }),
                        last_at: folded.last_at,
                        thread: record.address.as_ref().map(|a| a.thread_id.clone()),
                        pending: pending_sends(&source.sends, record.handled)
                            .into_iter()
                            .map(|p| UnappliedSend {
                                n: p.n.get(),
                                at: p.at,
                            })
                            .collect(),
                    },
                ))
            })
            .collect();
        Self {
            drills,
            past_lanes,
            waits_on,
            rooms,
        }
    }
}

// ---------------------------------------------------------------------------
// The order and the actions

/// Every diagnosis in the one order the rules run in (DRL-2; the module doc
/// says why).
pub const DIAGNOSIS_ORDER: [Diagnosis; 21] = [
    Diagnosis::Unknown,
    Diagnosis::Lingering,
    Diagnosis::Starting,
    Diagnosis::Offline,
    Diagnosis::ReadyUnreviewed,
    Diagnosis::Blocked,
    Diagnosis::RequiresAttention,
    Diagnosis::AcceptedUnmerged,
    Diagnosis::AwaitingMain,
    Diagnosis::UnattendedStep,
    Diagnosis::Stalled,
    Diagnosis::Quiet,
    Diagnosis::Overrun,
    Diagnosis::OwnsMissing,
    Diagnosis::Strayed,
    Diagnosis::Dispatchable,
    Diagnosis::Queued,
    Diagnosis::Parked,
    Diagnosis::TickMissing,
    Diagnosis::TickExpiring,
    Diagnosis::Ok,
];

/// The action a diagnosis asks of main (or an Orch), printed on its row
/// (DRL-3, ADR 0019); `None` when it asks nothing. A row on rung 2 or 3
/// prints its rung's action instead.
pub const fn action_line(diagnosis: Diagnosis) -> Option<&'static str> {
    match diagnosis {
        Diagnosis::Unknown => {
            Some("ask it directly, in one line: what are you doing, and what is running?")
        }
        Diagnosis::Lingering => Some("stop it: detach it and archive its thread"),
        Diagnosis::Starting
        | Diagnosis::RequiresAttention
        | Diagnosis::Queued
        | Diagnosis::TickMissing
        | Diagnosis::TickExpiring
        | Diagnosis::Ok => None,
        Diagnosis::Offline => {
            Some("re-spawn it from its brief, same name; recovery report first; attach it again")
        }
        Diagnosis::ReadyUnreviewed => Some("review it and give the verdict"),
        Diagnosis::Blocked => Some("answer it, or open a room"),
        Diagnosis::AcceptedUnmerged => Some("run the merge gate and merge"),
        Diagnosis::AwaitingMain => Some("read its last message and reply now"),
        Diagnosis::UnattendedStep => Some("wake: \"wait on your step inside your turn\""),
        Diagnosis::Stalled => {
            Some("wake it with the cause, its uncommitted files and its exact next step")
        }
        Diagnosis::Quiet => Some("probe it in one line"),
        Diagnosis::Overrun => Some("ask: is your step hung, or fine?"),
        Diagnosis::OwnsMissing => Some(
            "add the ticket's **Owns:** lines, from the lane's branch and uncommitted files, and record it again",
        ),
        Diagnosis::Strayed => Some(
            "steer it: name each stray path and the ticket that owns it; undo it, or send QUESTION saying why you need it",
        ),
        Diagnosis::Dispatchable => Some("dispatch it off the current head"),
        Diagnosis::Parked => Some("do the NEXT: line now"),
    }
}

/// A room's action where it differs from [`action_line`]'s.
const ROOM_OFFLINE: &str = "re-spawn it with the same prompt";
const ROOM_AWAITING: &str = "do its record step: record its ticket resolved";
/// A lane with no address on record.
const ATTACH_AGAIN: &str =
    "attach it again with its address: its thread, --worktree, --branch and --base";

/// How each earlier lane row's action covers the stray paths riding on it
/// (ADR 0022's table); `None` where the row only lists them.
const fn covers(diagnosis: Diagnosis) -> Option<&'static str> {
    match diagnosis {
        Diagnosis::Offline => Some("the re-spawn brief names the stray paths"),
        Diagnosis::ReadyUnreviewed => Some(
            "never accept it with a stray path: reject it, or first add the path to its owned files",
        ),
        Diagnosis::Blocked | Diagnosis::AwaitingMain => Some("the reply carries the steer"),
        Diagnosis::UnattendedStep | Diagnosis::Stalled => Some("the wake carries the steer"),
        Diagnosis::Quiet => Some("the probe carries the steer"),
        Diagnosis::Overrun => Some("the question carries the steer"),
        Diagnosis::AcceptedUnmerged => Some("the merge gate refuses a stray path"),
        Diagnosis::Unknown
        | Diagnosis::Lingering
        | Diagnosis::Starting
        | Diagnosis::RequiresAttention
        | Diagnosis::OwnsMissing
        | Diagnosis::Strayed
        | Diagnosis::Dispatchable
        | Diagnosis::Queued
        | Diagnosis::Parked
        | Diagnosis::TickMissing
        | Diagnosis::TickExpiring
        | Diagnosis::Ok => None,
    }
}

// ---------------------------------------------------------------------------
// The drill

/// The drill's rows: each subject's, tickets in number order (a ticket's
/// Reviewer after it), then the Orchs, then the effort. Pure.
pub fn drill(facts: &DrillFacts<'_>) -> Vec<DrillRowView> {
    let cx = Cx::new(facts);
    if cx.relieved {
        return effort_only(&cx);
    }
    let mut rows = Vec::new();
    for subject in cx.subjects() {
        if let Some(row) = diagnose(&cx, &subject) {
            rows.push(row);
        }
    }
    let effort = Subject::Effort(EffortView { others: &rows });
    if let Some(row) = diagnose(&cx, &effort) {
        rows.push(row);
    }
    rows
}

/// The handed-back effort's one row.
fn effort_only(cx: &Cx<'_>) -> Vec<DrillRowView> {
    let finding = Finding::new("handed back", cx.now);
    main_subject()
        .and_then(|main| view(cx, &main, SubjectKind::Effort, Diagnosis::Ok, finding))
        .into_iter()
        .collect()
}

/// A subject's row: the first diagnosis of [`DIAGNOSIS_ORDER`] whose rule
/// holds, its rung and its riding stray paths; `None` when no rule holds.
fn diagnose(cx: &Cx<'_>, subject: &Subject<'_>) -> Option<DrillRowView> {
    DIAGNOSIS_ORDER.iter().find_map(|&d| {
        let finding = rule(d)(cx, subject)?;
        let finding = match subject {
            Subject::Lane(lane) => riding(lane, d, finding),
            _ => finding,
        };
        view(cx, &subject.id()?, subject.kind(), d, finding)
    })
}

/// A diagnosis's rule (DRL-1): one pure function each.
type Rule = fn(&Cx<'_>, &Subject<'_>) -> Option<Finding>;

/// The rule of `diagnosis`.
const fn rule(diagnosis: Diagnosis) -> Rule {
    match diagnosis {
        Diagnosis::Unknown => unknown,
        Diagnosis::Lingering => lingering,
        Diagnosis::Starting => starting,
        Diagnosis::Offline => offline,
        Diagnosis::ReadyUnreviewed => ready_unreviewed,
        Diagnosis::Blocked => blocked,
        Diagnosis::RequiresAttention => requires_attention,
        Diagnosis::AcceptedUnmerged => accepted_unmerged,
        Diagnosis::AwaitingMain => awaiting_main,
        Diagnosis::UnattendedStep => unattended_step,
        Diagnosis::Stalled => stalled,
        Diagnosis::Quiet => quiet,
        Diagnosis::Overrun => overrun,
        Diagnosis::OwnsMissing => owns_missing,
        Diagnosis::Strayed => strayed,
        Diagnosis::Dispatchable => dispatchable,
        Diagnosis::Queued => queued,
        Diagnosis::Parked => parked,
        Diagnosis::TickMissing | Diagnosis::TickExpiring => retired,
        Diagnosis::Ok => ok,
    }
}

/// What a rule found: the row's stable cause and since when, and what it
/// adds to the diagnosis's own action.
#[derive(Debug, Clone)]
struct Finding {
    reason: String,
    since: EpochMs,
    /// In place of [`action_line`]'s.
    action: Option<String>,
    queued: Option<QueuedReason>,
    stalled: Option<StalledCause>,
    /// On a trouble row: whether the ladder counts it, and since when the
    /// subject last showed something new.
    ladder: Option<Option<EpochMs>>,
    /// The stray paths it carries itself (`STRAYED`, `OK`).
    strays: Vec<RepoPath>,
}

impl Finding {
    fn new(reason: impl Into<String>, since: EpochMs) -> Self {
        Self {
            reason: reason.into(),
            since,
            action: None,
            queued: None,
            stalled: None,
            ladder: None,
            strays: Vec::new(),
        }
    }

    fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }

    /// A trouble row the ladder counts, the subject new since `last_new`.
    fn counted(mut self, last_new: Option<EpochMs>) -> Self {
        self.ladder = Some(last_new);
        self
    }
}

/// The row as the model carries it.
fn view(
    cx: &Cx<'_>,
    subject: &DrillSubject,
    kind: SubjectKind,
    diagnosis: Diagnosis,
    finding: Finding,
) -> Option<DrillRowView> {
    let rung = finding
        .ladder
        .filter(|_| diagnosis.on_ladder())
        .and_then(|last_new| rung_of(cx, subject, diagnosis, last_new));
    let action = match rung.map(Rung::get) {
        Some(3) => Some(hard_stop_action(subject)),
        Some(2) if diagnosis != Diagnosis::Offline => Some(
            if kind == SubjectKind::Room {
                ROOM_RESPAWN
            } else {
                RESPAWN
            }
            .to_owned(),
        ),
        _ => finding
            .action
            .or_else(|| action_line(diagnosis).map(str::to_owned)),
    };
    let since = finding.since.min(cx.now);
    Some(DrillRowView {
        subject: subject.clone(),
        diagnosis,
        kind: Some(kind),
        since: Some(since),
        asking_since: diagnosis.asks_main().then_some(since),
        rung,
        reason: one_line(&finding.reason).ok()?,
        queued: finding.queued,
        stalled: finding.stalled,
        action: action.and_then(|a| one_line(&a).ok()),
        strays: finding.strays,
        recorded_at: None,
    })
}

// ---------------------------------------------------------------------------
// The recovery ladder

/// Rung 2's action on a row that is not `OFFLINE`: the agent is still
/// there, so it is stopped first.
const RESPAWN: &str =
    "stop it first, then re-spawn it from its brief, same name; recovery report first";
/// A room's rung 2: it is re-spawned with the prompt it was spawned with.
const ROOM_RESPAWN: &str = "stop it first, then re-spawn it with the same prompt";

/// Rung 3's action: a hard stop to Bernardo naming the ticket; a build
/// ticket is first recorded `blocked` (a decision ticket has no `blocked`).
fn hard_stop_action(subject: &DrillSubject) -> String {
    let ticket = match subject.parts() {
        SubjectRef::Ticket(t) | SubjectRef::Reviewer(t) => Some(t),
        SubjectRef::Main | SubjectRef::Orch(_) => None,
    };
    match ticket {
        // `state` refuses `blocked` for a decision ticket (its states are
        // open, claimed, resolved, dropped): the ask alone stops its room.
        Some(t) if t.kind() == TicketKind::Decision => {
            format!("hard stop: ask-open a hard stop naming {}", t.label())
        }
        Some(t) => {
            let t = t.label();
            format!("hard stop: `state {t} blocked`, then ask-open a hard stop naming {t}")
        }
        None => "hard stop: ask-open a hard stop".to_owned(),
    }
}

/// The rung a trouble row is on now (see the module doc).
fn rung_of(
    cx: &Cx<'_>,
    subject: &DrillSubject,
    diagnosis: Diagnosis,
    last_new: Option<EpochMs>,
) -> Option<Rung> {
    let first: u8 = if diagnosis == Diagnosis::Offline {
        2
    } else {
        1
    };
    let recorded: Vec<(u8, Diagnosis, EpochMs)> = cx
        .records
        .drills
        .iter()
        .filter(|d| last_new.is_none_or(|n| d.at > n))
        .filter(|d| &d.row.subject == subject && d.row.diagnosis.on_ladder())
        .filter_map(|d| d.row.rung.map(|rung| (rung.get(), d.row.diagnosis, d.at)))
        .collect();
    let rung = recorded
        .iter()
        .map(|(rung, _, _)| *rung)
        .max()
        .map_or(first, |highest| {
            let (_, d, at) = recorded
                .iter()
                .find(|(rung, _, _)| *rung == highest)
                .copied()
                .unwrap_or((highest, diagnosis, cx.now));
            let grace = if highest >= 2 {
                SPAWN_GRACE
            } else if d == Diagnosis::Strayed {
                STEER_GRACE
            } else {
                IDLE_GRACE
            };
            let up = if elapsed(cx.now, at) >= grace.0 {
                highest.saturating_add(1)
            } else {
                highest
            };
            up.clamp(first, 3)
        });
    Rung::try_from(rung).ok()
}

// ---------------------------------------------------------------------------
// The context

/// What every rule reads, gathered once from the facts; nothing is folded
/// here.
struct Cx<'a> {
    now: EpochMs,
    t3: Option<&'a T3Facts>,
    files: &'a BTreeMap<TicketId, LaneFiles>,
    records: &'a DrillRecords,
    /// Every ticket node, by id.
    tickets: BTreeMap<TicketId, &'a TicketNode>,
    /// Each ticket's recorded state.
    states: BTreeMap<TicketId, State>,
    /// The agents attached now: each ticket's, then main's Orchs.
    attached: Vec<Agent>,
    /// The lanes detached, in detach order.
    past: Vec<Agent>,
    /// Main's asks.
    asks: Vec<Ask>,
    /// Main's NEXT opens `RELIEVED`.
    relieved: bool,
    /// When main's latest thread was recorded, when it is not its first.
    main_changed: Option<EpochMs>,
    /// The Sub-session count and cap.
    open: u32,
    cap: u32,
    /// The threads T3 shows, by id.
    threads: BTreeMap<&'a ThreadId, &'a ThreadFacts>,
    /// The tickets without a lane, planned.
    plan: BTreeMap<TicketId, Planned>,
}

/// A ticket's recorded state, as the drill reads it.
struct State {
    state: TicketState,
    at: EpochMs,
    sha: Option<String>,
    /// A blocked ticket's room it waits on.
    waits_on: Option<TicketId>,
}

/// An agent, attached now or detached.
struct Agent {
    /// Its ticket; `None` for an Orch (main's node carries it).
    ticket: Option<TicketId>,
    name: AgentName,
    role: AgentRole,
    thread: Option<ThreadId>,
    /// When it was attached.
    at: EpochMs,
    /// Its worktree, branch and base are on record (a lane's address).
    addressed: bool,
    /// A lane on provider OpenAI.
    openai_lane: bool,
}

/// One of main's asks, as the drill reads it.
struct Ask {
    number: AskNumber,
    kind: AskKind,
    ticket: Option<TicketId>,
    since: EpochMs,
    /// When main closed it.
    closed: Option<EpochMs>,
}

impl Ask {
    const fn is_open(&self) -> bool {
        self.closed.is_none()
    }
}

impl<'a> Cx<'a> {
    fn new(facts: &'a DrillFacts<'a>) -> Self {
        let model = facts.model;
        let tickets: BTreeMap<TicketId, &TicketNode> = model
            .nodes
            .iter()
            .filter_map(|n| match n {
                ModelNode::Ticket(t) => Some((t.id.clone(), t.as_ref())),
                _ => None,
            })
            .collect();
        let states = tickets
            .values()
            .filter_map(|t| {
                let r = t.recorded.as_ref()?;
                Some((
                    t.id.clone(),
                    State {
                        state: r.state,
                        at: r.at,
                        sha: r.sha.as_ref().map(|s| s.as_str().to_owned()),
                        waits_on: facts.records.waits_on.get(&t.id).cloned(),
                    },
                ))
            })
            .collect();
        let main = model.main();
        let mut attached: Vec<Agent> = tickets
            .values()
            .flat_map(|t| t.agents.iter().map(|a| agent(Some(&t.id), a)))
            .collect();
        attached.extend(
            main.iter()
                .flat_map(|m| m.agents.iter())
                .filter(|a| a.role == AgentRole::Orch)
                .map(|a| agent(None, a)),
        );
        let past = facts
            .records
            .past_lanes
            .iter()
            .map(|p| Agent {
                ticket: Some(p.ticket.clone()),
                name: p.name.clone(),
                role: AgentRole::Lane,
                thread: p.thread.clone(),
                at: p.at,
                addressed: true,
                openai_lane: false,
            })
            .collect();
        let asks = model
            .asks
            .iter()
            .map(|a| Ask {
                number: a.ask,
                kind: a.kind,
                ticket: a.ticket.clone(),
                since: a.since,
                closed: match &a.status {
                    AskStatus::Closed { at, .. } => Some(*at),
                    AskStatus::Open | AskStatus::Sent { .. } => None,
                },
            })
            .collect();
        let relieved = model
            .next
            .iter()
            .flatten()
            .find(|n| n.writer == Writer::main())
            .is_some_and(|n| n.line.as_str().trim_start().starts_with("RELIEVED"));
        let main_changed = main
            .filter(|m| m.threads.len() > 1)
            .and_then(|m| m.threads.last().map(|t| t.at));
        let threads = facts
            .t3
            .map(|t3| t3.threads.iter().map(|t| (&t.thread, t)).collect())
            .unwrap_or_default();
        let mut cx = Self {
            now: facts.now,
            t3: facts.t3,
            files: &facts.files,
            records: facts.records,
            tickets,
            states,
            attached,
            past,
            asks,
            relieved,
            main_changed,
            open: model.sub_sessions.open,
            cap: model.sub_sessions.cap,
            threads,
            plan: BTreeMap::new(),
        };
        cx.plan = plan(&cx);
        cx
    }

    /// Every drill record's rows, newest first.
    fn drills_newest(&self) -> impl Iterator<Item = &RecordedRow> {
        self.records.drills.iter().rev()
    }

    /// A ticket's recorded state, `open` when none.
    fn state(&self, ticket: &TicketId) -> TicketState {
        self.states
            .get(ticket)
            .map_or(TicketState::Open, |s| s.state)
    }

    /// Whether a build ticket has a lane: it is working, blocked, ready or
    /// accepted, or a lane is attached to it and it is not merged or
    /// cancelled (the window between `attach` and `state working`).
    fn has_lane(&self, ticket: &TicketId) -> bool {
        let state = self.state(ticket);
        has_lane_state(state)
            || (!matches!(state, TicketState::Merged | TicketState::Cancelled)
                && self.attached(ticket, AgentRole::Lane).is_some())
    }

    /// The open asks naming `ticket`.
    fn named_asks(&self, ticket: &TicketId) -> impl Iterator<Item = &Ask> {
        self.asks
            .iter()
            .filter(move |a| a.is_open() && a.ticket.as_ref() == Some(ticket))
    }

    /// The open ask that stops every dispatch: one naming no ticket.
    fn stop_all(&self) -> Option<&Ask> {
        self.asks.iter().find(|a| a.is_open() && a.ticket.is_none())
    }

    /// When Bernardo last answered an ask naming `ticket`.
    fn answered(&self, ticket: &TicketId) -> Option<EpochMs> {
        self.asks
            .iter()
            .filter(|a| a.ticket.as_ref() == Some(ticket))
            .filter_map(|a| a.closed)
            .max()
    }

    /// The agent of `role` on `ticket`: the one attached now, else the
    /// latest detached lane.
    fn agent(&self, ticket: &TicketId, role: AgentRole) -> Option<&Agent> {
        let matches = |a: &&Agent| a.ticket.as_ref() == Some(ticket) && a.role == role;
        self.attached
            .iter()
            .rev()
            .find(matches)
            .or_else(|| self.past.iter().rev().find(matches))
    }

    /// The agent of `role` on `ticket` attached now.
    fn attached(&self, ticket: &TicketId, role: AgentRole) -> Option<&Agent> {
        self.attached
            .iter()
            .rev()
            .find(|a| a.ticket.as_ref() == Some(ticket) && a.role == role)
    }

    /// A thread as T3 shows it now.
    fn thread(&self, thread: &ThreadId) -> Option<&'a ThreadFacts> {
        self.threads.get(thread).copied()
    }

    /// Whether T3 shows `thread` unarchived.
    fn shown(&self, thread: Option<&ThreadId>) -> Option<&'a ThreadFacts> {
        thread.and_then(|t| self.thread(t)).filter(|t| !t.archived)
    }

    /// Whether a child thread of `thread` is in a turn (a helper running).
    fn helper_running(&self, thread: &ThreadId) -> bool {
        self.threads
            .values()
            .any(|t| t.parent.as_ref() == Some(thread) && t.run.in_turn())
    }

    /// How a Sub-session's thread reads (spec "Liveness").
    fn live(&self, thread: Option<&ThreadId>) -> Live<'a> {
        let Some(t3) = self.t3 else {
            return Live::Unread("the T3 reach gave the drill no facts".to_owned());
        };
        if !t3.answers {
            return Live::Unread("T3 does not answer the reach".to_owned());
        }
        let Some(thread) = thread else {
            return Live::Unread("no thread is on record for it".to_owned());
        };
        let Some(f) = self.thread(thread) else {
            return t3
                .missing
                .iter()
                .find(|m| &m.thread == thread)
                .map_or(Live::NotSeen, |m| Live::Gone {
                    since: m.since,
                    why: "its thread is gone from T3",
                });
        };
        if f.archived {
            return Live::Gone {
                since: f.archived_since.unwrap_or(f.run_since),
                why: "its thread is archived",
            };
        }
        if f.pending_runtime_request {
            return Live::Prompt(f.pending_since.unwrap_or(f.item_count_since));
        }
        if f.run.in_turn() {
            return Live::InTurn(f);
        }
        match f.run {
            ThreadRun::Failed => match f.failure {
                Some(FailureCause::ApiError) => Live::ApiError(f.run_since),
                Some(FailureCause::Other) => Live::Gone {
                    since: f.run_since,
                    why: "its thread failed",
                },
                Some(FailureCause::Unreadable) | None => Live::Unknown(f.run_since),
            },
            ThreadRun::Interrupted => Live::Gone {
                since: f.run_since,
                why: "its turn was interrupted",
            },
            ThreadRun::Cancelled => Live::Gone {
                since: f.run_since,
                why: "its turn was cancelled",
            },
            // Idle, completed, waiting (idle with work in the background);
            // the states in a turn returned above.
            _ => Live::Idle(f),
        }
    }

    /// When main last steered `subject` about `path`: the latest drill record
    /// whose row for it lists the path.
    fn steered_at(&self, subject: &DrillSubject, path: &RepoPath) -> Option<EpochMs> {
        self.drills_newest()
            .find(|d| {
                &d.row.subject == subject && d.row.strays.as_ref().is_some_and(|s| s.contains(path))
            })
            .map(|d| d.at)
    }

    /// Main's latest steer of `subject`: the paths of the latest drill
    /// record's row for it that lists stray paths.
    fn last_steer(&self, subject: &DrillSubject) -> Vec<RepoPath> {
        self.drills_newest()
            .find_map(|d| {
                (&d.row.subject == subject)
                    .then(|| d.row.strays.clone())
                    .flatten()
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default()
    }

    /// When main last asked about `subject`'s overrunning step.
    fn asked_at(&self, subject: &DrillSubject) -> Option<EpochMs> {
        self.drills_newest()
            .find(|d| &d.row.subject == subject && d.row.diagnosis == Diagnosis::Overrun)
            .map(|d| d.at)
    }

    /// The running OpenAI lanes the slot counts: the facts' Environment-wide
    /// count, never less than this effort's own.
    fn openai_lanes(&self) -> u32 {
        let own = self.attached.iter().filter(|a| a.openai_lane).count();
        let own = u32::try_from(own).unwrap_or(u32::MAX);
        self.t3.map_or(own, |t3| t3.openai_lanes.max(own))
    }

    /// Every subject but the effort, in row order.
    fn subjects(&self) -> Vec<Subject<'a>> {
        let mut out = Vec::new();
        let mut ids: Vec<&TicketId> = self.tickets.keys().collect();
        ids.sort_by_key(|t| (t.kind() == TicketKind::Build, t.number()));
        for id in ids {
            match id.kind() {
                TicketKind::Decision => {
                    if let Some(room) = self.room(id) {
                        out.push(Subject::Room(Box::new(room)));
                    }
                }
                TicketKind::Build => {
                    if let Some(lane) = self.lane(id) {
                        out.push(Subject::Lane(Box::new(lane)));
                    } else if self.plan.contains_key(id) {
                        out.push(Subject::Ticket(id.clone()));
                    }
                }
            }
            if let Some(reviewer) = self.reviewer(id) {
                out.push(Subject::Reviewer(reviewer));
            }
        }
        for orch in self.orchs() {
            out.push(Subject::Orch(orch));
        }
        out
    }

    fn lane(&self, ticket: &TicketId) -> Option<Lane<'a>> {
        let node = *self.tickets.get(ticket)?;
        let state = self.state(ticket);
        if let Some(broken) = &node.node.broken {
            return Some(Lane {
                ticket: ticket.clone(),
                state,
                state_at: broken.since,
                sha: None,
                broken: Some(broken.error.as_str().to_owned()),
                on_bernardo: None,
                sub: None,
                owns: node.owns.clone(),
                files: Files::none(),
                last_commit: None,
            });
        }
        let ended = ended(state);
        if !has_lane_state(state) && !ended {
            return None;
        }
        let record = self.states.get(ticket);
        let attach = self.agent(ticket, AgentRole::Lane);
        if ended && self.shown(attach.and_then(|a| a.thread.as_ref())).is_none() {
            return None;
        }
        let sub = attach.map(|a| self.sub_session(a, SubjectKind::Lane));
        let files = self.files_of(ticket, &node.owns, attach);
        let last_commit = match self.files.get(ticket) {
            Some(LaneFiles::Read(git)) => git.last_commit,
            _ => None,
        };
        Some(Lane {
            ticket: ticket.clone(),
            state,
            state_at: record.map_or(node.since, |r| r.at),
            sha: record.and_then(|r| r.sha.clone()),
            broken: None,
            on_bernardo: self.on_bernardo(ticket, state, record),
            sub,
            owns: node.owns.clone(),
            files,
            last_commit,
        })
    }

    /// Why a blocked ticket waits on Bernardo: an open ask names it, or it
    /// waits on a room not yet settled. Also an ask naming a ticket in any
    /// state stops it.
    fn on_bernardo(
        &self,
        ticket: &TicketId,
        state: TicketState,
        record: Option<&State>,
    ) -> Option<(String, EpochMs)> {
        if let Some(ask) = self.named_asks(ticket).next() {
            return Some((
                format!(
                    "{} ask {} is open on {}",
                    ask.kind,
                    ask.number,
                    ticket.label()
                ),
                ask.since,
            ));
        }
        let record = record?;
        let waits = record.waits_on.as_ref()?;
        let settled = matches!(
            self.state(waits),
            TicketState::Resolved | TicketState::Dropped
        );
        (state == TicketState::Blocked && !settled).then(|| {
            (
                format!("blocked, waiting on room {}", waits.label()),
                record.at,
            )
        })
    }

    fn files_of(&self, ticket: &TicketId, owns: &[OwnedEntry], attach: Option<&Agent>) -> Files {
        let missing_address = attach.is_none_or(|a| !a.addressed);
        if owns.is_empty() {
            return Files {
                words: ", the ticket has no owned files".to_owned(),
                no_owns: true,
                ..Files::none()
            };
        }
        match self.files.get(ticket) {
            Some(LaneFiles::Read(git)) => {
                let strays = stray_paths(owns, &git.changed);
                let words = if strays.is_empty() {
                    String::new()
                } else {
                    format!(", stray: {}", path_list(&strays))
                };
                Files {
                    words,
                    strays,
                    no_owns: false,
                    unread: None,
                    uncommitted: git.uncommitted.clone(),
                    no_address: false,
                }
            }
            Some(LaneFiles::Unread(why)) => Files {
                words: ", owned files not checked".to_owned(),
                unread: Some(why.as_str().to_owned()),
                no_address: missing_address,
                ..Files::none()
            },
            None => Files {
                words: ", owned files not checked".to_owned(),
                unread: Some(if missing_address {
                    "no worktree, branch or base is on record for its lane".to_owned()
                } else {
                    "its worktree was not read".to_owned()
                }),
                no_address: missing_address,
                ..Files::none()
            },
        }
    }

    fn sub_session(&self, a: &Agent, kind: SubjectKind) -> SubSession<'a> {
        let thread = a.thread.clone();
        SubSession {
            name: a.name.clone(),
            kind,
            attached_at: a.at,
            live: self.live(thread.as_ref()),
            helper: thread.as_ref().is_some_and(|t| self.helper_running(t)),
            thread,
        }
    }

    fn room(&self, ticket: &TicketId) -> Option<Room<'a>> {
        let state = self.state(ticket);
        let record = self.records.rooms.get(ticket);
        let attach = self
            .agent(ticket, AgentRole::Room)
            .or_else(|| self.agent(ticket, AgentRole::Helper));
        if record.is_none() && attach.is_none() {
            return None;
        }
        let thread = attach
            .and_then(|a| a.thread.clone())
            .or_else(|| record.and_then(|r| r.thread.clone()));
        thread.as_ref()?;
        Some(Room {
            ticket: ticket.clone(),
            state,
            state_at: self.states.get(ticket).map(|s| s.at),
            attached_at: attach
                .map(|a| a.at)
                .or_else(|| record.and_then(|r| r.created)),
            name: attach
                .map(|a| a.name.as_str().to_owned())
                .or_else(|| record.map(|r| r.name.clone())),
            live: self.live(thread.as_ref()),
            thread,
        })
    }

    fn reviewer(&self, ticket: &TicketId) -> Option<Reviewer<'a>> {
        let attach = self.attached(ticket, AgentRole::Reviewer)?;
        Some(Reviewer {
            ticket: ticket.clone(),
            state: self.state(ticket),
            state_at: self.states.get(ticket).map(|s| s.at),
            sub: self.sub_session(attach, SubjectKind::Reviewer),
        })
    }

    /// Every Orch attached whose Group is not all merged.
    fn orchs(&self) -> Vec<SubSession<'a>> {
        self.attached
            .iter()
            .filter(|a| a.role == AgentRole::Orch)
            .filter(|a| {
                let group: Vec<&&TicketNode> = self
                    .tickets
                    .values()
                    .filter(|t| t.group.as_ref() == Some(&a.name))
                    .collect();
                group.is_empty()
                    || group
                        .iter()
                        .any(|t| self.state(&t.id) != TicketState::Merged)
            })
            .map(|a| self.sub_session(a, SubjectKind::Orch))
            .collect()
    }
}

/// A build ticket that is done: merged, cancelled or superseded.
const fn ended(state: TicketState) -> bool {
    matches!(
        state,
        TicketState::Merged | TicketState::Cancelled | TicketState::Superseded
    )
}

const fn has_lane_state(state: TicketState) -> bool {
    matches!(
        state,
        TicketState::Working | TicketState::Blocked | TicketState::Ready | TicketState::Accepted
    )
}

/// An agent of the model as the drill reads it.
fn agent(ticket: Option<&TicketId>, a: &AttachedAgent) -> Agent {
    Agent {
        ticket: ticket.cloned(),
        name: a.name.clone(),
        role: a.role,
        thread: a.thread.clone(),
        at: a.since,
        addressed: a.worktree.is_some() && a.branch.is_some() && a.base.is_some(),
        openai_lane: is_openai_lane(a.role, a.agent.as_ref()),
    }
}

/// A lane on provider OpenAI: what the OpenAI lane slot counts.
fn is_openai_lane(role: AgentRole, model: Option<&AgentModel>) -> bool {
    role == AgentRole::Lane && model.is_some_and(|m| m.provider == Provider::Openai)
}

/// Whether an effort's lanes may count toward the OpenAI lane slot, read
/// from its facts before any of its Records: it is not settled and its PR
/// has not merged (Finished). A Legacy or abandoned effort is ruled out by
/// [`effort_openai_lanes`] from its Status Records.
pub const fn may_hold_lanes(fact: &SettledFact, pr: &PrFact) -> bool {
    fact.settled.is_none() && pr.merged.is_none()
}

/// A live effort's running OpenAI lanes: its lanes attached now on provider
/// OpenAI, from its Status Records alone (main's and each Orch's, since an
/// Orch attaches its own lanes); 0 for a Legacy effort or one abandoned
/// (the put-away rule). The daemon sums it across its Environment's efforts
/// for the OpenAI lane slot; the drill counts this effort's own from the
/// model by the same rule.
pub fn effort_openai_lanes(
    effort: &EffortId,
    main: &StatusSource,
    orchs: &[StatusSource],
    fact: &SettledFact,
) -> u32 {
    if is_legacy_record(main) {
        return 0;
    }
    let (folded_main, _) = fold_status(main, effort, None);
    let folded_orchs = orchs
        .iter()
        .map(|o| fold_status(o, effort, None).0)
        .collect();
    let set = RecordSet::new(folded_main, folded_orchs);
    if put_away(fact, false, false, &set.main.mains, None)
        .abandoned
        .is_some()
    {
        return 0;
    }
    let lanes = agents_of(&set)
        .attached
        .iter()
        .filter(|a| is_openai_lane(a.attach.role, a.attach.agent.as_ref()))
        .count();
    u32::try_from(lanes).unwrap_or(u32::MAX)
}

fn elapsed(now: EpochMs, since: EpochMs) -> u64 {
    now.0.saturating_sub(since.0)
}

fn plus(at: EpochMs, by: Millis) -> EpochMs {
    EpochMs(at.0.saturating_add(by.0))
}

fn latest(times: &[Option<EpochMs>]) -> Option<EpochMs> {
    times.iter().flatten().copied().max()
}

/// Paths in a reason: the first few, then how many more.
fn path_list(paths: &[RepoPath]) -> String {
    let shown: Vec<&str> = paths
        .iter()
        .take(PATHS_SHOWN)
        .map(RepoPath::as_str)
        .collect();
    let shown = shown.join(", ");
    if paths.len() > PATHS_SHOWN {
        format!("{shown} and {} more", paths.len() - PATHS_SHOWN)
    } else {
        shown
    }
}

// ---------------------------------------------------------------------------
// Subjects

/// Whose row is being decided.
enum Subject<'a> {
    Lane(Box<Lane<'a>>),
    Room(Box<Room<'a>>),
    Orch(SubSession<'a>),
    Reviewer(Reviewer<'a>),
    /// A build ticket without a lane, planned.
    Ticket(TicketId),
    Effort(EffortView<'a>),
}

impl Subject<'_> {
    fn id(&self) -> Option<DrillSubject> {
        match self {
            Self::Lane(l) => DrillSubject::try_from(l.ticket.as_str()).ok(),
            Self::Room(r) => DrillSubject::try_from(r.ticket.as_str()).ok(),
            Self::Ticket(t) => DrillSubject::try_from(t.as_str()).ok(),
            Self::Orch(o) => DrillSubject::try_from(format!("orch:{}", o.name)).ok(),
            Self::Reviewer(r) => {
                DrillSubject::try_from(format!("reviewer:{}", r.ticket.as_str())).ok()
            }
            Self::Effort(_) => main_subject(),
        }
    }

    const fn kind(&self) -> SubjectKind {
        match self {
            Self::Lane(_) => SubjectKind::Lane,
            Self::Room(_) => SubjectKind::Room,
            Self::Orch(_) => SubjectKind::Orch,
            Self::Reviewer(_) => SubjectKind::Reviewer,
            Self::Ticket(_) => SubjectKind::Ticket,
            Self::Effort(_) => SubjectKind::Effort,
        }
    }
}

/// The effort's subject, `main`.
fn main_subject() -> Option<DrillSubject> {
    DrillSubject::try_from("main").ok()
}

/// A build ticket's lane.
struct Lane<'a> {
    ticket: TicketId,
    state: TicketState,
    state_at: EpochMs,
    sha: Option<String>,
    /// Its node is broken: why.
    broken: Option<String>,
    /// Why it waits on Bernardo, and since when.
    on_bernardo: Option<(String, EpochMs)>,
    /// Its lane, attached now or last; `None` when none was attached.
    sub: Option<SubSession<'a>>,
    owns: Vec<OwnedEntry>,
    files: Files,
    last_commit: Option<EpochMs>,
}

impl Lane<'_> {
    /// It has work: working, or blocked on main (ADR 0019 `OFFLINE`).
    fn has_work(&self) -> bool {
        self.state == TicketState::Working
            || (self.state == TicketState::Blocked && self.on_bernardo.is_none())
    }

    /// Since when it last showed something new: a commit or a reply word.
    fn last_new(&self, cx: &Cx<'_>) -> Option<EpochMs> {
        let said = self.sub.as_ref().and_then(SubSession::said_at);
        latest(&[self.last_commit, said, cx.answered(&self.ticket)])
    }

    fn named(&self) -> String {
        self.sub
            .as_ref()
            .map_or_else(|| "no lane".to_owned(), |s| format!("lane {}", s.name))
    }
}

/// What a lane's owned files say, for every row that rides them along.
#[derive(Debug, Clone)]
struct Files {
    /// The words its reason carries.
    words: String,
    strays: Vec<RepoPath>,
    no_owns: bool,
    /// Why they cannot be read.
    unread: Option<String>,
    uncommitted: Vec<RepoPath>,
    /// No worktree, branch or base is on record.
    no_address: bool,
}

impl Files {
    const fn none() -> Self {
        Self {
            words: String::new(),
            strays: Vec::new(),
            no_owns: false,
            unread: None,
            uncommitted: Vec::new(),
            no_address: false,
        }
    }
}

/// A Sub-session's thread, as the rules read it.
struct SubSession<'a> {
    name: AgentName,
    kind: SubjectKind,
    attached_at: EpochMs,
    thread: Option<ThreadId>,
    live: Live<'a>,
    /// A child thread of its own is in a turn.
    helper: bool,
}

impl SubSession<'_> {
    /// When its last reply word was written.
    fn said_at(&self) -> Option<EpochMs> {
        match self.live {
            Live::Idle(f) | Live::InTurn(f) => f.last_reply.and(f.last_assistant_at),
            _ => None,
        }
    }
}

/// A thread's liveness (spec "Liveness").
#[derive(Debug, Clone)]
enum Live<'a> {
    /// A fact cannot be read: why.
    Unread(String),
    /// T3 has not shown it yet.
    NotSeen,
    /// Missing, archived, failed for another cause, interrupted, cancelled.
    Gone { since: EpochMs, why: &'static str },
    /// Failed for a cause T3 does not give.
    Unknown(EpochMs),
    /// A permission prompt waits in T3, since.
    Prompt(EpochMs),
    /// Failed on an API error, since.
    ApiError(EpochMs),
    /// Idle (idle, completed or waiting).
    Idle(&'a ThreadFacts),
    /// In a turn.
    InTurn(&'a ThreadFacts),
}

/// A decision ticket's room.
struct Room<'a> {
    ticket: TicketId,
    state: TicketState,
    state_at: Option<EpochMs>,
    attached_at: Option<EpochMs>,
    name: Option<String>,
    thread: Option<ThreadId>,
    live: Live<'a>,
}

impl Room<'_> {
    fn what(&self) -> String {
        self.name
            .as_ref()
            .map_or_else(|| "room".to_owned(), |n| format!("room {n}"))
    }

    fn settled(&self) -> bool {
        matches!(self.state, TicketState::Resolved | TicketState::Dropped)
    }

    /// Since when it last showed something new: a write of its own, or
    /// Bernardo's answer to a hard stop on its ticket.
    fn last_new(&self, cx: &Cx<'_>) -> Option<EpochMs> {
        let wrote = cx.records.rooms.get(&self.ticket).and_then(|r| r.last_at);
        latest(&[wrote, cx.answered(&self.ticket)])
    }
}

/// A ticket's Reviewer.
struct Reviewer<'a> {
    ticket: TicketId,
    state: TicketState,
    state_at: Option<EpochMs>,
    sub: SubSession<'a>,
}

/// The effort, read after every other row.
struct EffortView<'a> {
    others: &'a [DrillRowView],
}

// ---------------------------------------------------------------------------
// Tickets without a lane

/// What a build ticket without a lane reads.
#[derive(Debug, Clone)]
struct Planned {
    diagnosis: Diagnosis,
    reason: String,
    since: EpochMs,
    queued: Option<QueuedReason>,
}

/// Every build ticket without a lane, in number order: what it reads, and
/// which take a slot (see the module doc).
fn plan(cx: &Cx<'_>) -> BTreeMap<TicketId, Planned> {
    let mut builds: Vec<&TicketNode> = cx
        .tickets
        .values()
        .copied()
        .filter(|t| t.id.kind() == TicketKind::Build)
        .collect();
    builds.sort_by_key(|t| t.id.number());
    let lanes: Vec<&TicketNode> = builds
        .iter()
        .copied()
        .filter(|t| cx.has_lane(&t.id))
        .collect();
    let bare = lanes.iter().find(|t| t.owns.is_empty());
    let stop_all = cx.stop_all();
    let mut slots = cx.cap.saturating_sub(cx.open);
    let mut openai = cx.openai_lanes();
    let mut earlier: Vec<&TicketNode> = Vec::new();
    let mut out = BTreeMap::new();
    for t in builds {
        if t.node.broken.is_some() || cx.state(&t.id) != TicketState::Open {
            continue;
        }
        let planned = |diagnosis, reason: String, since, queued| Planned {
            diagnosis,
            reason,
            since,
            queued,
        };
        if let Some(ask) = cx.named_asks(&t.id).next() {
            out.insert(
                t.id.clone(),
                planned(
                    Diagnosis::RequiresAttention,
                    format!(
                        "{} ask {} is open on {}",
                        ask.kind,
                        ask.number,
                        t.id.label()
                    ),
                    ask.since,
                    None,
                ),
            );
            continue;
        }
        if t.owns.is_empty() {
            out.insert(
                t.id.clone(),
                planned(
                    Diagnosis::OwnsMissing,
                    "it has no owned files: no **Owns:** line in its header".to_owned(),
                    t.since,
                    None,
                ),
            );
            continue;
        }
        if t.derived != Some(DerivedState::ReadyToStart) {
            continue;
        }
        let ready_since = ready_since(cx, t);
        let held = |others: &[&TicketNode]| {
            others.iter().find_map(|o| {
                let paths = overlapping(&t.owns, &o.owns);
                (!paths.is_empty() && o.id != t.id).then(|| {
                    let paths: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
                    (o.id.label(), paths.join(", "))
                })
            })
        };
        let pinned_openai = t
            .pin
            .as_ref()
            .is_some_and(|p| p.provider == Provider::Openai);
        let why: Option<(QueuedReason, String)> = if let Some(ask) = stop_all {
            Some((
                QueuedReason::Ask,
                format!(
                    "the open {} ask {} stops every dispatch",
                    ask.kind, ask.number
                ),
            ))
        } else if let Some(b) = bare {
            Some((
                QueuedReason::Overlap,
                format!("the lane of {} has no owned files", b.id.label()),
            ))
        } else if let Some((o, paths)) = held(&lanes) {
            Some((
                QueuedReason::Overlap,
                format!("overlaps {o}, which has a lane: {paths}"),
            ))
        } else if let Some((o, paths)) = held(&earlier) {
            Some((
                QueuedReason::Overlap,
                format!("overlaps {o}, ready before it: {paths}"),
            ))
        } else if slots == 0 {
            Some((
                QueuedReason::Cap,
                format!(
                    "waiting for a free Sub-session: {} of {} open",
                    cx.open, cx.cap
                ),
            ))
        } else if pinned_openai && openai >= OPENAI_LANE_SLOTS {
            Some((
                QueuedReason::OpenaiSlot,
                "waiting for the OpenAI lane slot: another OpenAI lane runs in this Environment"
                    .to_owned(),
            ))
        } else {
            None
        };
        earlier.push(t);
        match why {
            Some((reason, words)) => {
                out.insert(
                    t.id.clone(),
                    planned(
                        Diagnosis::Queued,
                        format!("ready to start, queued: {words}"),
                        ready_since,
                        Some(reason),
                    ),
                );
            }
            None => {
                slots = slots.saturating_sub(1);
                if pinned_openai {
                    openai = openai.saturating_add(1);
                }
                out.insert(
                    t.id.clone(),
                    planned(
                        Diagnosis::Dispatchable,
                        "ready to start, and nothing stops its dispatch".to_owned(),
                        ready_since,
                        None,
                    ),
                );
            }
        }
    }
    out
}

/// Since when a ticket is ready to start: its last blocker's merge, or its
/// first record.
fn ready_since(cx: &Cx<'_>, t: &TicketNode) -> EpochMs {
    t.blockers
        .iter()
        .filter_map(|b| cx.states.get(b).map(|s| s.at))
        .chain(std::iter::once(t.since))
        .max()
        .unwrap_or(t.since)
}

/// The planned row of a ticket without a lane, when it reads `diagnosis`.
fn planned(cx: &Cx<'_>, s: &Subject<'_>, diagnosis: Diagnosis) -> Option<Finding> {
    let Subject::Ticket(id) = s else { return None };
    let p = cx.plan.get(id).filter(|p| p.diagnosis == diagnosis)?;
    let mut f = Finding::new(p.reason.clone(), p.since);
    f.queued = p.queued;
    Some(f)
}

// ---------------------------------------------------------------------------
// The rules (DRL-1): one per diagnosis, in DIAGNOSIS_ORDER

/// `UNKNOWN`: a fact the row needs cannot be read.
fn unknown(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    match s {
        Subject::Lane(l) => {
            if let Some(why) = &l.broken {
                return Some(Finding::new(
                    format!("its state cannot be read: {why}"),
                    l.state_at,
                ));
            }
            if !l.has_work() {
                return None;
            }
            let Some(sub) = &l.sub else {
                return Some(
                    Finding::new(
                        format!("{}, and no lane is attached to it", state_word(l.state)),
                        l.state_at,
                    )
                    .action(ATTACH_AGAIN),
                );
            };
            if let Some(f) = unread(cx, sub) {
                return Some(if sub.thread.is_none() {
                    f.action(ATTACH_AGAIN)
                } else {
                    f
                });
            }
            let why = l.files.unread.as_ref()?;
            let calm = l.state == TicketState::Working && calm(cx, s, sub);
            calm.then(|| {
                let f = Finding::new(
                    format!("{}, and its owned files cannot be read: {why}", l.named()),
                    cx.now,
                );
                if l.files.no_address {
                    f.action(ATTACH_AGAIN)
                } else {
                    f
                }
            })
        }
        Subject::Orch(sub) => unread(cx, sub),
        Subject::Reviewer(r) if !reviewer_done(r) => unread(cx, &r.sub),
        Subject::Reviewer(_) => None,
        Subject::Room(r) => {
            if r.state != TicketState::Claimed {
                return None;
            }
            let found = match &r.live {
                Live::Unknown(since) => Finding::new(
                    format!("{}'s thread failed for a cause T3 does not give", r.what()),
                    *since,
                ),
                // Only a row that needs the thread asks for it: one its
                // Record or an ask decides does not.
                Live::Unread(why) if !room_decided(cx, r) => Finding::new(
                    format!("{}'s liveness cannot be read: {why}", r.what()),
                    cx.t3.and_then(|t| t.silent_since).unwrap_or(cx.now),
                ),
                _ => return None,
            };
            Some(found.action(doorbell(&r.ticket)))
        }
        Subject::Ticket(_) | Subject::Effort(_) => None,
    }
}

/// A claimed room whose row its Record or an ask decides: an ask names its
/// ticket, its Record says waiting with every Send applied, or resolved.
fn room_decided(cx: &Cx<'_>, r: &Room<'_>) -> bool {
    cx.named_asks(&r.ticket).next().is_some()
        || cx.records.rooms.get(&r.ticket).is_some_and(|rec| {
            rec.status == RoomStatus::Resolved
                || (rec.status == RoomStatus::Waiting && rec.pending.is_empty())
        })
}

/// The doorbell a room takes (ADR 0019): `PENDING NN`, and nothing else.
fn doorbell(ticket: &TicketId) -> String {
    format!("the doorbell: send it exactly `PENDING {}`", ticket.label())
}

/// A Sub-session's liveness that cannot be read.
fn unread(cx: &Cx<'_>, sub: &SubSession<'_>) -> Option<Finding> {
    match &sub.live {
        Live::Unread(why) => Some(Finding::new(
            format!("{}'s liveness cannot be read: {why}", who(sub)),
            cx.t3.and_then(|t| t.silent_since).unwrap_or(cx.now),
        )),
        Live::Unknown(since) => Some(Finding::new(
            format!("{}'s thread failed for a cause T3 does not give", who(sub)),
            *since,
        )),
        _ => None,
    }
}

fn who(sub: &SubSession<'_>) -> String {
    let role = match sub.kind {
        SubjectKind::Orch => "Orch",
        SubjectKind::Reviewer => "Reviewer",
        SubjectKind::Room => "room",
        SubjectKind::Lane | SubjectKind::Ticket | SubjectKind::Effort => "lane",
    };
    format!("{role} {}", sub.name)
}

fn state_word(state: TicketState) -> &'static str {
    state.into()
}

/// `LINGERING`: its ticket is done, and T3 still shows its thread
/// unarchived; a Reviewer, still attached in the Records (its archive is
/// its `detach`).
fn lingering(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let still = |thread: Option<&ThreadId>| cx.shown(thread).is_some();
    match s {
        Subject::Lane(l) => {
            let ended = ended(l.state);
            let sub = l.sub.as_ref()?;
            (ended && still(sub.thread.as_ref())).then(|| {
                Finding::new(
                    format!(
                        "ticket {}, lane {}'s thread is not archived",
                        state_word(l.state),
                        sub.name
                    ),
                    l.state_at,
                )
            })
        }
        Subject::Reviewer(r) => ended(r.state).then(|| {
            Finding::new(
                format!(
                    "ticket {}, its Reviewer {} is still attached: not detached and archived",
                    state_word(r.state),
                    r.sub.name
                ),
                r.state_at.unwrap_or(cx.now),
            )
        }),
        Subject::Room(r) => (r.settled() && still(r.thread.as_ref())).then(|| {
            Finding::new(
                format!(
                    "ticket {} and recorded, {}'s thread is not archived",
                    state_word(r.state),
                    r.what()
                ),
                r.state_at.unwrap_or(cx.now),
            )
        }),
        Subject::Orch(_) | Subject::Ticket(_) | Subject::Effort(_) => None,
    }
}

/// `STARTING`: attached under the spawn grace ago, not seen by T3 yet.
fn starting(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let sub = match s {
        Subject::Lane(l) if l.has_work() => l.sub.as_ref()?,
        Subject::Orch(sub) => sub,
        Subject::Reviewer(r) if !reviewer_done(r) => &r.sub,
        _ => return None,
    };
    (matches!(sub.live, Live::NotSeen) && elapsed(cx.now, sub.attached_at) < SPAWN_GRACE.0).then(
        || {
            Finding::new(
                format!("{} attached, its thread not seen yet", who(sub)),
                sub.attached_at,
            )
        },
    )
}

fn reviewer_done(r: &Reviewer<'_>) -> bool {
    ended(r.state)
}

/// Whether a thread is gone: gone from T3, or not seen past the spawn grace.
fn gone(cx: &Cx<'_>, live: &Live<'_>, attached_at: Option<EpochMs>) -> Option<(String, EpochMs)> {
    match live {
        Live::Gone { since, why } => Some(((*why).to_owned(), *since)),
        Live::NotSeen => {
            let at = attached_at.unwrap_or(cx.now);
            (elapsed(cx.now, at) >= SPAWN_GRACE.0).then(|| {
                (
                    "its thread was never seen in T3".to_owned(),
                    plus(at, SPAWN_GRACE),
                )
            })
        }
        _ => None,
    }
}

/// `OFFLINE`: it has work, and its thread is gone.
fn offline(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    match s {
        Subject::Lane(l) if l.has_work() => {
            let sub = l.sub.as_ref()?;
            let (why, since) = gone(cx, &sub.live, Some(sub.attached_at))?;
            let f = Finding::new(format!("lane {} is offline: {why}", sub.name), since);
            // A lane lost because main itself restarted never counts.
            Some(match cx.main_changed {
                Some(at) if sub.attached_at < at => Finding {
                    reason: format!("{}, attached before main's latest thread", f.reason),
                    ..f
                },
                _ => f.counted(l.last_new(cx)),
            })
        }
        Subject::Orch(sub) => {
            let (why, since) = gone(cx, &sub.live, Some(sub.attached_at))?;
            Some(
                Finding::new(format!("Orch {} is offline: {why}", sub.name), since)
                    .counted(sub.said_at()),
            )
        }
        Subject::Reviewer(r) if !reviewer_done(r) => {
            let (why, since) = gone(cx, &r.sub.live, Some(r.sub.attached_at))?;
            Some(
                Finding::new(format!("Reviewer {} is offline: {why}", r.sub.name), since)
                    .counted(latest(&[r.sub.said_at(), cx.answered(&r.ticket)])),
            )
        }
        // A room whose ticket an open ask names (any kind) waits on Bernardo,
        // gone or not: it follows `requires_attention`, which reads every
        // open ask naming the ticket, so it is never re-spawned.
        Subject::Room(r)
            if r.state == TicketState::Claimed && cx.named_asks(&r.ticket).next().is_none() =>
        {
            let (why, since) = gone(cx, &r.live, r.attached_at)?;
            Some(
                Finding::new(format!("{} is offline: {why}", r.what()), since)
                    .action(ROOM_OFFLINE)
                    .counted(r.last_new(cx)),
            )
        }
        _ => None,
    }
}

/// The words a state row adds when its lane is gone.
fn lane_gone_words(cx: &Cx<'_>, l: &Lane<'_>) -> String {
    match &l.sub {
        Some(sub) if gone(cx, &sub.live, Some(sub.attached_at)).is_some() => {
            format!(", lane {} offline", sub.name)
        }
        _ => String::new(),
    }
}

/// `READY-UNREVIEWED`: its ticket is `ready`.
fn ready_unreviewed(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let Subject::Lane(l) = s else { return None };
    (l.state == TicketState::Ready).then(|| {
        Finding::new(
            format!(
                "READY at {}{}",
                l.sha.as_deref().unwrap_or("?"),
                lane_gone_words(cx, l)
            ),
            l.state_at,
        )
    })
}

/// `BLOCKED`: its ticket is `blocked`, and the question is main's.
fn blocked(_cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let Subject::Lane(l) = s else { return None };
    (l.state == TicketState::Blocked && l.on_bernardo.is_none())
        .then(|| Finding::new("blocked on main", l.state_at))
}

/// The permission-prompt row's reason.
const PROMPT: &str = "a permission prompt waits in T3";

/// `REQUIRES-ATTENTION`: it waits on Bernardo.
fn requires_attention(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    match s {
        Subject::Lane(l) => {
            if let Some((why, since)) = &l.on_bernardo {
                return Some(Finding::new(
                    format!("{why}{}", lane_gone_words(cx, l)),
                    *since,
                ));
            }
            prompt(&l.sub.as_ref()?.live)
        }
        Subject::Orch(sub) => prompt(&sub.live),
        Subject::Reviewer(r) => prompt(&r.sub.live),
        Subject::Room(r) => {
            if r.state != TicketState::Claimed {
                return None;
            }
            if let Some(ask) = cx.named_asks(&r.ticket).next() {
                let gone = gone(cx, &r.live, r.attached_at)
                    .map_or_else(String::new, |_| format!(", {} offline", r.what()));
                return Some(Finding::new(
                    format!(
                        "{} ask {} is open on {}{gone}",
                        ask.kind,
                        ask.number,
                        r.ticket.label()
                    ),
                    ask.since,
                ));
            }
            if let Some(f) = prompt(&r.live) {
                return Some(f);
            }
            let record = cx.records.rooms.get(&r.ticket)?;
            (record.status == RoomStatus::Waiting && record.pending.is_empty()).then(|| {
                Finding::new(
                    "its Record says waiting, and every Send is applied",
                    record.since,
                )
            })
        }
        Subject::Ticket(_) => planned(cx, s, Diagnosis::RequiresAttention),
        Subject::Effort(_) => {
            if let Some(ask) = cx.stop_all() {
                return Some(Finding::new(
                    format!(
                        "{} ask {} is open and names no ticket",
                        ask.kind, ask.number
                    ),
                    ask.since,
                ));
            }
            let stopped: Vec<&TicketId> = cx
                .tickets
                .keys()
                .filter(|t| cx.named_asks(t).next().is_some())
                .collect();
            if stopped.is_empty() {
                return None;
            }
            let served = cx.tickets.keys().any(|t| {
                !stopped.contains(&t)
                    && match t.kind() {
                        TicketKind::Build => cx.has_lane(t),
                        TicketKind::Decision => cx.state(t) == TicketState::Claimed,
                    }
            }) || cx
                .plan
                .values()
                .any(|p| p.diagnosis == Diagnosis::Dispatchable);
            let since = stopped
                .iter()
                .filter_map(|t| cx.named_asks(t).map(|a| a.since).max())
                .max()
                .unwrap_or(cx.now);
            let labels: Vec<String> = stopped.iter().map(|t| t.label()).collect();
            (!served).then(|| {
                Finding::new(
                    format!(
                        "asks are open on {}, and nothing is left for main to serve",
                        labels.join(", ")
                    ),
                    since,
                )
            })
        }
    }
}

fn prompt(live: &Live<'_>) -> Option<Finding> {
    match live {
        Live::Prompt(since) => Some(Finding::new(PROMPT, *since)),
        _ => None,
    }
}

/// `ACCEPTED-UNMERGED`: its ticket is `accepted`.
fn accepted_unmerged(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let Subject::Lane(l) = s else { return None };
    (l.state == TicketState::Accepted).then(|| {
        Finding::new(
            format!(
                "accepted at {}{}",
                l.sha.as_deref().unwrap_or("?"),
                lane_gone_words(cx, l)
            ),
            l.state_at,
        )
    })
}

/// A Sub-session whose liveness rows apply, with its idle or in-turn
/// thread: a lane that is `working`, an Orch, a Reviewer whose ticket is not
/// done.
fn working<'s, 'a>(s: &'s Subject<'a>) -> Option<&'s SubSession<'a>> {
    match s {
        Subject::Lane(l) if l.state == TicketState::Working => l.sub.as_ref(),
        Subject::Orch(sub) => Some(sub),
        Subject::Reviewer(r) if !reviewer_done(r) => Some(&r.sub),
        _ => None,
    }
}

/// The reply word main owes an answer to, on an idle thread (see the
/// module doc).
fn owed(s: &Subject<'_>, f: &ThreadFacts) -> Option<ReplyWord> {
    let word = f.last_reply?;
    match s {
        Subject::Reviewer(r) => {
            (word != ReplyWord::Ready || r.state == TicketState::Ready).then_some(word)
        }
        // An Orch's READY is its Group done: main's review of its ticket,
        // not a reply it owes (spec "Orchs": QUESTION or BLOCKED).
        Subject::Orch(_) => (word != ReplyWord::Ready).then_some(word),
        _ => Some(word),
    }
}

fn reply_text(word: ReplyWord) -> &'static str {
    match word {
        ReplyWord::Ready => "READY",
        ReplyWord::Blocked => "BLOCKED",
        ReplyWord::Question => "QUESTION",
    }
}

/// `AWAITING-MAIN`: main owes it a reply.
fn awaiting_main(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    if let Subject::Room(r) = s {
        let record = cx.records.rooms.get(&r.ticket)?;
        return (record.status == RoomStatus::Resolved && !r.settled()).then(|| {
            Finding::new(
                format!(
                    "its Record says resolved, and main has not recorded {}",
                    r.ticket.label()
                ),
                record.since,
            )
            .action(ROOM_AWAITING)
        });
    }
    let sub = working(s)?;
    let Live::Idle(f) = sub.live else { return None };
    let word = owed(s, f)?;
    Some(Finding::new(
        format!(
            "idle; its last message opens {}, and main has sent it nothing since",
            reply_text(word)
        ),
        f.last_assistant_at.unwrap_or(f.run_since),
    ))
}

/// `UNATTENDED-STEP`: idle, with a step of its own running.
fn unattended_step(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let sub = working(s)?;
    let Live::Idle(f) = sub.live else { return None };
    if owed(s, f).is_some() {
        return None;
    }
    let step = f.steps.iter().min_by_key(|st| st.since)?;
    let last_new = match s {
        Subject::Lane(l) => l.last_new(cx),
        _ => sub.said_at(),
    };
    Some(
        Finding::new(
            format!(
                "idle, and a {} step of its own is running",
                step_word(step.kind)
            ),
            f.run_since.max(step.since),
        )
        .counted(last_new),
    )
}

fn step_word(kind: agent_flow_schema::socket::StepKind) -> &'static str {
    use agent_flow_schema::socket::StepKind;
    match kind {
        StepKind::Command => "command",
        StepKind::Monitor => "monitor",
        StepKind::BackgroundTask => "background-task",
    }
}

/// `STALLED`: idle, owed nothing, nothing running; or failed on an API
/// error. Names its cause.
fn stalled(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    if let Subject::Room(r) = s {
        return stalled_room(cx, r);
    }
    let sub = working(s)?;
    let last_new = match s {
        Subject::Lane(l) => l.last_new(cx),
        Subject::Reviewer(r) => latest(&[sub.said_at(), cx.answered(&r.ticket)]),
        _ => sub.said_at(),
    };
    let uncommitted = match s {
        Subject::Lane(l) if !l.files.uncommitted.is_empty() => format!(
            "; {} uncommitted: {}",
            l.files.uncommitted.len(),
            path_list(&l.files.uncommitted)
        ),
        _ => String::new(),
    };
    let found = |cause: StalledCause, words: &str, since: EpochMs| {
        let mut f = Finding::new(format!("{words}{uncommitted}"), since);
        f.stalled = Some(cause);
        f
    };
    match sub.live {
        // Never counted: it is woken on every drill until the API is back.
        Live::ApiError(since) => Some(found(
            StalledCause::ApiError,
            "its turn died on an API error",
            since,
        )),
        // An Orch's turn ends often, as its lanes report to it: a turn end
        // with no reply word is the Orch at work (build's groups reference).
        Live::Idle(_) if matches!(s, Subject::Orch(_)) => None,
        Live::Idle(f) => {
            if f.last_reply.is_some() || !f.steps.is_empty() {
                return None;
            }
            if f.item_count_since > f.run_since {
                return Some(
                    found(
                        StalledCause::StepEnded,
                        "a step ended with it idle",
                        f.item_count_since,
                    )
                    .counted(last_new),
                );
            }
            (elapsed(cx.now, f.run_since) >= IDLE_GRACE.0).then(|| {
                found(
                    StalledCause::Silent,
                    "idle, nothing running and nothing said",
                    plus(f.run_since, IDLE_GRACE),
                )
                .counted(last_new)
            })
        }
        _ => None,
    }
}

fn stalled_room(cx: &Cx<'_>, r: &Room<'_>) -> Option<Finding> {
    if r.state != TicketState::Claimed {
        return None;
    }
    let doorbell = doorbell(&r.ticket);
    let record = cx.records.rooms.get(&r.ticket);
    let mut f = match r.live {
        Live::ApiError(since) => {
            let mut f = Finding::new("its turn died on an API error", since);
            f.stalled = Some(StalledCause::ApiError);
            return Some(f.action(doorbell));
        }
        Live::Idle(thread) => {
            let record = record?;
            let late = record
                .pending
                .iter()
                .find(|send| elapsed(cx.now, send.at) >= IDLE_GRACE.0);
            if let Some(send) = late {
                Finding::new(
                    format!("idle, and Send {} is logged and not applied", send.n),
                    plus(send.at, IDLE_GRACE),
                )
            } else if record.status == RoomStatus::Working
                && elapsed(cx.now, record.since.max(thread.run_since)) >= IDLE_GRACE.0
            {
                Finding::new(
                    "idle, and its Record says working",
                    plus(record.since.max(thread.run_since), IDLE_GRACE),
                )
            } else {
                return None;
            }
        }
        _ => return None,
    };
    f.stalled = Some(StalledCause::Silent);
    Some(f.action(doorbell).counted(r.last_new(cx)))
}

/// `QUIET`: in a turn, nothing of its own running, its item count
/// unchanged for the quiet time.
fn quiet(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let sub = working(s)?;
    let Live::InTurn(f) = sub.live else {
        return None;
    };
    if !f.steps.is_empty() || sub.helper {
        return None;
    }
    let last_new = match s {
        Subject::Lane(l) => l.last_new(cx),
        _ => sub.said_at(),
    };
    (elapsed(cx.now, f.item_count_since) >= QUIET_TIME.0).then(|| {
        Finding::new(
            "in a turn, nothing running, nothing written for the quiet time",
            plus(f.item_count_since, QUIET_TIME),
        )
        .counted(last_new)
    })
}

/// `OVERRUN`: in a turn, a step past the step limit, not asked about within
/// the last step limit.
fn overrun(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let sub = working(s)?;
    let Live::InTurn(f) = sub.live else {
        return None;
    };
    let step = f
        .steps
        .iter()
        .filter(|st| elapsed(cx.now, st.since) >= STEP_LIMIT.0)
        .min_by_key(|st| st.since)?;
    let asked = s
        .id()
        .and_then(|id| cx.asked_at(&id))
        .is_some_and(|at| elapsed(cx.now, at) < STEP_LIMIT.0);
    (!asked).then(|| {
        Finding::new(
            format!(
                "in a turn, a {} step has run past the step limit",
                step_word(step.kind)
            ),
            plus(step.since, STEP_LIMIT),
        )
    })
}

/// Nothing is wrong with a working Sub-session's liveness: in a turn and
/// neither quiet nor overrunning, or idle, owed nothing, nothing running,
/// not stalled.
fn calm(cx: &Cx<'_>, s: &Subject<'_>, sub: &SubSession<'_>) -> bool {
    match sub.live {
        Live::InTurn(_) => quiet(cx, s).is_none() && overrun(cx, s).is_none(),
        Live::Idle(_) => {
            awaiting_main(cx, s).is_none()
                && unattended_step(cx, s).is_none()
                && stalled(cx, s).is_none()
        }
        _ => false,
    }
}

/// The words of a calm Sub-session.
fn calm_words(cx: &Cx<'_>, sub: &SubSession<'_>) -> (String, EpochMs) {
    if let (Live::Idle(f), SubjectKind::Orch) = (&sub.live, sub.kind) {
        let words = if f.last_reply.is_some() {
            "idle after its READY: its Group done, for main to review"
        } else {
            "idle between its lanes' reports, nothing running"
        };
        return (words.to_owned(), f.run_since);
    }
    match sub.live {
        Live::InTurn(f) => {
            let words = if !f.steps.is_empty() {
                "in a turn, a step running"
            } else if sub.helper {
                "in a turn, a helper running"
            } else {
                "in a turn"
            };
            (words.to_owned(), f.run_since)
        }
        Live::Idle(f) if f.last_reply.is_some() => (
            "idle, its report read; waiting for its next round".to_owned(),
            f.run_since,
        ),
        Live::Idle(f) => (
            "idle, nothing running, within the idle grace".to_owned(),
            f.run_since,
        ),
        _ => ("not read".to_owned(), cx.now),
    }
}

/// `OWNS-MISSING`: a lane in a turn, otherwise fine, whose ticket has no
/// owned files; a ticket without a lane with none.
fn owns_missing(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    match s {
        Subject::Lane(l) if l.state == TicketState::Working => {
            let sub = l.sub.as_ref()?;
            let in_turn = matches!(sub.live, Live::InTurn(_));
            (in_turn && l.owns.is_empty() && calm(cx, s, sub)).then(|| {
                let (words, since) = calm_words(cx, sub);
                Finding::new(format!("{words}, and its ticket has no owned files"), since)
            })
        }
        Subject::Ticket(_) => planned(cx, s, Diagnosis::OwnsMissing),
        _ => None,
    }
}

/// `STRAYED`: a lane in a turn, otherwise fine, with a stray path main has
/// not steered about within the steer grace.
fn strayed(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let Subject::Lane(l) = s else { return None };
    let sub = l.sub.as_ref()?;
    if l.state != TicketState::Working
        || !matches!(sub.live, Live::InTurn(_))
        || l.files.strays.is_empty()
        || !calm(cx, s, sub)
    {
        return None;
    }
    let id = s.id()?;
    let unsteered = l.files.strays.iter().any(|p| {
        cx.steered_at(&id, p)
            .is_none_or(|at| elapsed(cx.now, at) >= STEER_GRACE.0)
    });
    if !unsteered {
        return None;
    }
    // Nothing new for STRAYED: every steered path is still stray, and no
    // QUESTION came.
    let undone = cx
        .last_steer(&id)
        .iter()
        .any(|p| !l.files.strays.contains(p));
    let question = match sub.live {
        Live::InTurn(f) | Live::Idle(f) if f.last_reply == Some(ReplyWord::Question) => {
            f.last_assistant_at
        }
        _ => None,
    };
    let last_new = latest(&[question, undone.then_some(cx.now), cx.answered(&l.ticket)]);
    let (words, _) = calm_words(cx, sub);
    let mut f = Finding::new(
        format!("{words}, with stray paths: {}", path_list(&l.files.strays)),
        cx.now,
    )
    .counted(last_new);
    f.strays = l.files.strays.clone();
    Some(f)
}

/// `DISPATCHABLE`: a ticket without a lane that may start now.
fn dispatchable(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    planned(cx, s, Diagnosis::Dispatchable)
}

/// `QUEUED`: a ticket ready to start and not dispatchable, with its reason.
fn queued(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    planned(cx, s, Diagnosis::Queued)
}

/// `PARKED`: nothing moves, nothing waits on Bernardo, and no other row
/// asks main for anything.
fn parked(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    let Subject::Effort(e) = s else { return None };
    let stopped = cx.asks.iter().any(Ask::is_open);
    let waiting = e
        .others
        .iter()
        .any(|r| r.diagnosis == Diagnosis::RequiresAttention);
    let moving = cx.tickets.keys().any(|t| match t.kind() {
        TicketKind::Build => matches!(cx.state(t), TicketState::Working | TicketState::Blocked),
        TicketKind::Decision => cx.state(t) == TicketState::Claimed,
    });
    let asking = e.others.iter().any(|r| r.diagnosis.asks_main());
    (!stopped && !waiting && !moving && !asking)
        .then(|| Finding::new("nothing is moving and nothing waits on Bernardo", cx.now))
}

/// `TICK-MISSING`, `TICK-EXPIRING`: retired; no rule emits them (DRL-4).
const fn retired(_cx: &Cx<'_>, _s: &Subject<'_>) -> Option<Finding> {
    None
}

/// `OK`: nothing else holds.
fn ok(cx: &Cx<'_>, s: &Subject<'_>) -> Option<Finding> {
    match s {
        Subject::Lane(l) => {
            let sub = l.sub.as_ref()?;
            if l.state != TicketState::Working || l.files.unread.is_some() {
                return None;
            }
            if !calm(cx, s, sub) {
                return None;
            }
            let (words, since) = calm_words(cx, sub);
            let mut f = if l.files.strays.is_empty() {
                Finding::new(format!("{words}{}", l.files.words), since)
            } else {
                let id = s.id()?;
                let steered = l.files.strays.iter().all(|p| {
                    cx.steered_at(&id, p)
                        .is_some_and(|at| elapsed(cx.now, at) < STEER_GRACE.0)
                });
                let tail = if steered { ", steered" } else { "" };
                Finding::new(
                    format!("{words}, stray: {}{tail}", path_list(&l.files.strays)),
                    since,
                )
            };
            f.strays = l.files.strays.clone();
            Some(f)
        }
        Subject::Orch(sub) => calm(cx, s, sub).then(|| {
            let (words, since) = calm_words(cx, sub);
            Finding::new(words, since)
        }),
        Subject::Reviewer(r) if !reviewer_done(r) => calm(cx, s, &r.sub).then(|| {
            let (words, since) = calm_words(cx, &r.sub);
            Finding::new(words, since)
        }),
        Subject::Room(r) if r.state == TicketState::Claimed => match r.live {
            Live::InTurn(f) => Some(Finding::new("in a turn", f.run_since)),
            Live::Idle(f) => Some(Finding::new("idle, nothing it owes", f.run_since)),
            Live::NotSeen => Some(Finding::new(
                format!("{} attached, its thread not seen yet", r.what()),
                r.attached_at.unwrap_or(cx.now),
            )),
            _ => None,
        },
        Subject::Effort(_) => Some(Finding::new("the build is moving", cx.now)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Stray paths riding along

/// A lane row other than `UNKNOWN`, `LINGERING`, `STARTING`,
/// `OWNS-MISSING`, `STRAYED` and `OK` lists the lane's stray paths (or that
/// its ticket has no owned files, or that they were not checked) in its
/// reason, and its action covers them (ADR 0022).
fn riding(l: &Lane<'_>, d: Diagnosis, f: Finding) -> Finding {
    let rides = matches!(
        d,
        Diagnosis::Offline
            | Diagnosis::ReadyUnreviewed
            | Diagnosis::Blocked
            | Diagnosis::RequiresAttention
            | Diagnosis::AcceptedUnmerged
            | Diagnosis::AwaitingMain
            | Diagnosis::UnattendedStep
            | Diagnosis::Stalled
            | Diagnosis::Quiet
            | Diagnosis::Overrun
    );
    if !rides {
        return f;
    }
    let cover = if !l.files.strays.is_empty() {
        covers(d)
    } else if l.files.no_owns {
        action_line(d).map(|_| "first add the ticket's **Owns:** lines")
    } else {
        None
    };
    let action = match (f.action.clone(), cover) {
        (Some(a), Some(c)) => Some(format!("{a}; {c}")),
        (None, Some(c)) => action_line(d).map(|a| format!("{a}; {c}")),
        (a, None) => a,
    };
    Finding {
        reason: format!("{}{}", f.reason, l.files.words),
        strays: l.files.strays.clone(),
        action,
        ..f
    }
}

#[cfg(test)]
mod tests {
    //! Table tests per rule (DRL-5's first half, RS-13): Records, T3 facts
    //! and now in, through `compile` and `drill`, the rows out. Ported from
    //! matt-board's `test/seam1/44-drill-rows.test.ts`,
    //! `45-drill-ladder.test.ts` and `46-drill-lanes.test.ts` (without the
    //! native-lane cases), re-expressed over T3 thread state; the `QUEUED`
    //! reasons, the OpenAI lane slot, Orch, Reviewer and permission-prompt
    //! rows are new in agent-flow.
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::logs::SendLogLine;
    use agent_flow_schema::room_record::RoomWrite;
    use agent_flow_schema::socket::{MissingThread, StepFacts, StepKind};
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{RoomNumber, Writer};
    use serde_json::{Value, json};
    use strum::VariantArray;

    use super::*;
    use crate::compile::{
        DeviceDisplay, Entry, Moment, PrFact, RoomSource, SettledFact, Sources, StatusSource,
        compile, fold_records,
    };
    use crate::fold_room::fold_room;

    const M: u64 = MINUTE;
    /// Now, in every case: 10 hours in.
    const NOW: u64 = 600 * M;

    // -- Fixtures ----------------------------------------------------------

    fn write_value(line: &Value) -> Value {
        json!({ "v": 2, "at": line[1], "effort": "e-2026-12-13", "writer": line[0], "op": line[2] })
    }

    /// A row's `(diagnosis, rung, reason)`, or no row.
    type Expected = Option<(Diagnosis, Option<u8>, &'static str)>;

    /// A room's Record lines and Send log lines.
    type RoomJournals = (Vec<Entry<RoomWrite>>, Vec<Entry<SendLogLine>>);

    /// Sources from `[writer, at, op]` lines, and Send log lines
    /// `["send:NN", at, n]`.
    fn sources(lines: &[Value]) -> Sources {
        let mut status: BTreeMap<String, Vec<Entry<StatusWrite>>> = BTreeMap::new();
        let mut rooms: BTreeMap<String, RoomJournals> = BTreeMap::new();
        for line in lines {
            let writer = line[0].as_str().unwrap().to_owned();
            if let Some(room) = writer.strip_prefix("send:") {
                let log = &mut rooms.entry(room.to_owned()).or_default().1;
                let n = u32::try_from(log.len()).unwrap() + 1;
                let send: SendLogLine = serde_json::from_value(json!({
                    "type": "send", "v": 2, "n": line[2], "at": line[1],
                    "address": { "harness": "claude-t3", "threadId": format!("t-room-{room}") },
                    "actions": [{ "kind": "answer", "card": "1", "answer": { "kind": "accept" } }]
                }))
                .unwrap();
                log.push(Entry::read(n, send));
            } else if let Some(room) = writer.strip_prefix("room:") {
                let journal = &mut rooms.entry(room.to_owned()).or_default().0;
                let n = u32::try_from(journal.len()).unwrap() + 1;
                let write: RoomWrite = serde_json::from_value(write_value(line))
                    .unwrap_or_else(|e| panic!("{e}: {line}"));
                journal.push(Entry::read(n, write));
            } else {
                let journal = status.entry(writer).or_default();
                let n = u32::try_from(journal.len()).unwrap() + 1;
                let write: StatusWrite = serde_json::from_value(write_value(line))
                    .unwrap_or_else(|e| panic!("{e}: {line}"));
                journal.push(Entry::read(n, write));
            }
        }
        Sources {
            effort: agent_flow_schema::vocab::EffortId::try_from("e-2026-12-13").unwrap(),
            main: StatusSource {
                writer: Writer::main(),
                journal: status.remove("main").unwrap_or_default(),
            },
            orchs: status
                .into_iter()
                .map(|(w, journal)| StatusSource {
                    writer: Writer::try_from(w.as_str()).unwrap(),
                    journal,
                })
                .collect(),
            rooms: rooms
                .into_iter()
                .map(|(r, (record, sends))| RoomSource {
                    room: RoomNumber::try_from(r.as_str()).unwrap(),
                    record,
                    sends,
                })
                .collect(),
            asks: Vec::new(),
            pr: PrFact::default(),
            settled: SettledFact::default(),
            display: DeviceDisplay::default(),
            watch: None,
            harness: Vec::new(),
            secret_paths: BTreeMap::new(),
        }
    }

    fn open() -> Value {
        json!(["main", 1, {
            "verb": "open", "repoRoot": "/home/b/r", "scratchDir": "/home/b/r/.scratch/e",
            "title": "the flow", "environment": "box",
            "main": { "harness": "claude-t3", "threadId": "t-main" }
        }])
    }

    /// A build ticket owning `owns`, blocked by `blockers`.
    fn build(n: u32, owns: &[&str], blockers: &[&str]) -> Value {
        let id = format!("build:{n:02}");
        json!(["main", 2, {
            "verb": "ticket", "path": format!("/home/b/r/issues/{id}.md"), "id": id,
            "title": "t", "type": null, "blockers": blockers, "owns": owns
        }])
    }

    /// A build ticket pinned to OpenAI.
    fn pinned(n: u32, owns: &[&str]) -> Value {
        let mut line = build(n, owns, &[]);
        line[2]["pin"] = json!({ "provider": "openai", "model": "gpt-6.2-sol" });
        line
    }

    fn decision(n: u32) -> Value {
        let id = format!("decision:{n:02}");
        json!(["main", 2, {
            "verb": "ticket", "path": format!("/home/b/r/issues/{id}.md"), "id": id,
            "title": "t", "type": null, "blockers": []
        }])
    }

    fn state(at: u64, ticket: &str, state: &str) -> Value {
        let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
        if ["ready", "accepted", "merged"].contains(&state) {
            op["sha"] = json!("abc1234");
        }
        if state == "resolved" {
            op["resolution"] = json!({ "kind": "terms-only" });
        }
        json!(["main", at, op])
    }

    /// An `attach` of a Sub-session on `provider`, thread `t-<name>`.
    fn attach_on(at: u64, name: &str, role: &str, ticket: &str, provider: &str) -> Value {
        let model = if provider == "openai" {
            "gpt-6.2-sol"
        } else {
            "claude-opus-5-5"
        };
        let harness = if provider == "openai" {
            "codex-t3"
        } else {
            "claude-t3"
        };
        let mut op = json!({
            "verb": "attach", "name": name, "role": role, "ticket": ticket,
            "agent": { "provider": provider, "model": model }, "harness": harness,
            "thread": format!("t-{name}"), "brief": format!("/home/b/briefs/{name}.md")
        });
        if role == "lane" {
            op["worktree"] = json!(format!("/home/b/wt/{name}"));
            op["branch"] = json!(format!("feat/{name}"));
            op["base"] = json!("main");
        }
        json!(["main", at, op])
    }

    fn attach(at: u64, name: &str, role: &str, ticket: &str) -> Value {
        attach_on(at, name, role, ticket, "anthropic")
    }

    fn ask(at: u64, kind: &str, ticket: Option<&str>) -> Value {
        let mut op = json!({ "verb": "ask-open", "kind": kind,
            "card": { "title": "Which?", "body": "", "options": [{ "letter": "A", "text": "x" }] } });
        if let Some(t) = ticket {
            op["ticket"] = json!(t);
        }
        json!(["main", at, op])
    }

    fn drill_record(at: u64, rows: &Value) -> Value {
        json!(["main", at, { "verb": "drill", "code": 1, "rows": rows }])
    }

    fn room_create(n: u32, at: u64) -> Value {
        json!([format!("room:{n:02}"), at, {
            "verb": "create", "address": { "harness": "claude-t3", "threadId": format!("t-room-{n:02}") },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": format!("decision:{n:02}"), "name": format!("room-{n:02}"),
            "kind": "grilling", "type": "domain", "resolvedPath": "/home/b/r/RESOLVED.md"
        }])
    }

    fn room_patch(n: u32, at: u64, patch: &Value) -> Value {
        json!([format!("room:{n:02}"), at, {
            "verb": "patch", "address": { "harness": "claude-t3", "threadId": format!("t-room-{n:02}") },
            "patch": patch
        }])
    }

    /// A thread T3 shows: in `run` since 9h, its item count moved then.
    fn thread(name: &str, run: ThreadRun) -> ThreadFacts {
        ThreadFacts {
            thread: ThreadId::try_from(name).unwrap(),
            parent: None,
            project: None,
            agent: None,
            run,
            run_since: EpochMs(NOW - 60 * M),
            first_seen: EpochMs(M),
            archived: false,
            archived_since: None,
            failure: None,
            pending_runtime_request: false,
            pending_since: None,
            steps: Vec::new(),
            item_count: 10,
            item_count_since: EpochMs(NOW - 60 * M),
            last_reply: None,
            last_assistant_at: None,
            t3: None,
        }
    }

    /// An idle thread, idle since `ago` minutes, its item count moved then.
    fn idle(name: &str, ago: u64) -> ThreadFacts {
        ThreadFacts {
            run_since: EpochMs(NOW - ago * M),
            item_count_since: EpochMs(NOW - ago * M),
            ..thread(name, ThreadRun::Completed)
        }
    }

    /// A thread in a turn, its item count moved `ago` minutes back.
    fn busy(name: &str, ago: u64) -> ThreadFacts {
        ThreadFacts {
            item_count_since: EpochMs(NOW - ago * M),
            ..thread(name, ThreadRun::Running)
        }
    }

    fn facts(threads: Vec<ThreadFacts>) -> T3Facts {
        T3Facts {
            at: EpochMs(NOW),
            answers: true,
            silent_since: None,
            began: None,
            t3_version: None,
            threads,
            missing: Vec::new(),
            openai_lanes: 0,
            projects: Vec::new(),
        }
    }

    fn files(changed: &[&str]) -> BTreeMap<TicketId, LaneFiles> {
        read_files("build:01", changed)
    }

    fn read_files(ticket: &str, changed: &[&str]) -> BTreeMap<TicketId, LaneFiles> {
        BTreeMap::from([(
            TicketId::try_from(ticket).unwrap(),
            LaneFiles::Read(LaneGit {
                changed: changed
                    .iter()
                    .map(|p| RepoPath::try_from(*p).unwrap())
                    .collect(),
                uncommitted: Vec::new(),
                last_commit: None,
            }),
        )])
    }

    /// The drill over `lines`, the T3 facts and the lanes' files, at NOW.
    fn run(
        lines: &[Value],
        t3: Option<&T3Facts>,
        files: BTreeMap<TicketId, LaneFiles>,
    ) -> Vec<DrillRowView> {
        let sources = sources(lines);
        let model = compile(&sources, t3, Moment::Live { now: EpochMs(NOW) }).unwrap();
        // The caller's part: the Records folded once, then read.
        let set = fold_records(&sources, None).set;
        let rooms: Vec<(FoldedRoom, &RoomSource)> = sources
            .rooms
            .iter()
            .map(|r| (fold_room(r, &sources.effort, None).folded, r))
            .collect();
        let records = DrillRecords::of(&set, rooms.iter().map(|(f, r)| (f, *r)));
        drill(&DrillFacts {
            model: &model,
            t3,
            now: EpochMs(NOW),
            files,
            records: &records,
        })
    }

    fn row<'a>(rows: &'a [DrillRowView], subject: &str) -> Option<&'a DrillRowView> {
        rows.iter().find(|r| r.subject.as_str() == subject)
    }

    /// `(diagnosis, rung, reason)` of a subject's row, or `None`.
    fn summary(rows: &[DrillRowView], subject: &str) -> Option<(Diagnosis, Option<u8>, String)> {
        row(rows, subject).map(|r| {
            (
                r.diagnosis,
                r.rung.map(Rung::get),
                r.reason.as_str().to_owned(),
            )
        })
    }

    /// A working lane `lane-1` on build:01 owning `src/a.rs`, attached at 1h.
    fn working_lane() -> Vec<Value> {
        vec![
            open(),
            build(1, &["src/a.rs"], &[]),
            state(60 * M, "build:01", "working"),
            attach(60 * M, "lane-1", "lane", "build:01"),
        ]
    }

    // -- The order and the actions ----------------------------------------

    /// DIAGNOSIS_ORDER holds every diagnosis once, in ADR 0022's lane order
    /// with the tickets' and the effort's after; action_line names an action
    /// for every live diagnosis that asks main for one, and none for the
    /// rest.
    #[test]
    fn the_order_and_the_action_lines_cover_every_diagnosis() {
        for d in Diagnosis::VARIANTS {
            assert_eq!(
                DIAGNOSIS_ORDER.iter().filter(|x| *x == d).count(),
                1,
                "{d} once in DIAGNOSIS_ORDER"
            );
            let asks = d.asks_main() && !d.is_retired();
            assert_eq!(action_line(*d).is_some(), asks, "{d}'s action line");
        }
        let lanes = [
            "UNKNOWN",
            "LINGERING",
            "STARTING",
            "OFFLINE",
            "READY-UNREVIEWED",
            "BLOCKED",
            "REQUIRES-ATTENTION",
            "ACCEPTED-UNMERGED",
            "AWAITING-MAIN",
            "UNATTENDED-STEP",
            "STALLED",
            "QUIET",
            "OVERRUN",
            "OWNS-MISSING",
            "STRAYED",
        ];
        let order: Vec<String> = DIAGNOSIS_ORDER.iter().map(ToString::to_string).collect();
        assert_eq!(order[..lanes.len()], lanes);
        assert_eq!(order.last().map(String::as_str), Some("OK"));
    }

    /// The module has no native-lane code: no lane is read through a
    /// transcript or an agent id (ADR 0033).
    #[test]
    fn no_native_lane_branch() {
        let source = include_str!("drill.rs");
        let code: Vec<&str> = source
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        for word in ["transcript", "agent_id", "native"] {
            assert!(
                !code.iter().any(|l| l.contains(word)),
                "the drill names {word}"
            );
        }
    }

    // -- Lanes --------------------------------------------------------------

    /// Each lane row, first match wins, ticket state before liveness. From
    /// matt-board's 44-drill-rows and 46-drill-lanes, over T3 thread state.
    #[test]
    fn lane_rows() {
        let lane = |f: ThreadFacts| facts(vec![f]);
        let gone = |since: u64| T3Facts {
            missing: vec![MissingThread {
                thread: ThreadId::try_from("t-lane-1").unwrap(),
                since: EpochMs(since),
            }],
            ..facts(vec![])
        };
        let step = |kind, ago: u64| StepFacts {
            kind,
            since: EpochMs(NOW - ago * M),
        };
        let with = |mut lines: Vec<Value>, extra: Vec<Value>| {
            lines.extend(extra);
            lines
        };
        let fresh = with(
            vec![
                open(),
                build(1, &["src/a.rs"], &[]),
                state(NOW - M, "build:01", "working"),
            ],
            vec![attach(NOW - M, "lane-1", "lane", "build:01")],
        );
        let recorded = |extra: Vec<Value>| with(working_lane(), extra);
        type Case = (&'static str, Vec<Value>, Option<T3Facts>, Expected);
        let table: Vec<Case> = vec![
            (
                "in a turn, nothing wrong",
                working_lane(),
                Some(lane(busy("t-lane-1", 1))),
                Some((Diagnosis::Ok, None, "in a turn")),
            ),
            (
                "no T3 facts",
                working_lane(),
                None,
                Some((
                    Diagnosis::Unknown,
                    None,
                    "lane lane-1's liveness cannot be read: the T3 reach gave the drill no facts",
                )),
            ),
            (
                "T3 not answering",
                working_lane(),
                Some(T3Facts {
                    answers: false,
                    silent_since: Some(EpochMs(NOW - M)),
                    ..facts(vec![])
                }),
                Some((
                    Diagnosis::Unknown,
                    None,
                    "lane lane-1's liveness cannot be read: T3 does not answer the reach",
                )),
            ),
            (
                "failed for a cause T3 does not give",
                working_lane(),
                Some(lane(ThreadFacts {
                    failure: Some(FailureCause::Unreadable),
                    ..thread("t-lane-1", ThreadRun::Failed)
                })),
                Some((
                    Diagnosis::Unknown,
                    None,
                    "lane lane-1's thread failed for a cause T3 does not give",
                )),
            ),
            (
                "attached a minute ago, not seen yet",
                fresh.clone(),
                Some(facts(vec![])),
                Some((
                    Diagnosis::Starting,
                    None,
                    "lane lane-1 attached, its thread not seen yet",
                )),
            ),
            (
                "never seen past the spawn grace",
                working_lane(),
                Some(facts(vec![])),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its thread was never seen in T3",
                )),
            ),
            (
                "gone from T3",
                working_lane(),
                Some(gone(NOW - 5 * M)),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its thread is gone from T3",
                )),
            ),
            (
                "archived",
                working_lane(),
                Some(lane(ThreadFacts {
                    archived: true,
                    archived_since: Some(EpochMs(NOW - M)),
                    ..idle("t-lane-1", 5)
                })),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its thread is archived",
                )),
            ),
            (
                "interrupted",
                working_lane(),
                Some(lane(thread("t-lane-1", ThreadRun::Interrupted))),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its turn was interrupted",
                )),
            ),
            (
                "failed for another cause",
                working_lane(),
                Some(lane(ThreadFacts {
                    failure: Some(FailureCause::Other),
                    ..thread("t-lane-1", ThreadRun::Failed)
                })),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its thread failed",
                )),
            ),
            (
                "ready, with no T3 facts",
                recorded(vec![state(NOW - 3 * M, "build:01", "ready")]),
                None,
                Some((Diagnosis::ReadyUnreviewed, None, "READY at abc1234")),
            ),
            (
                "ready, its lane gone",
                recorded(vec![state(NOW - 3 * M, "build:01", "ready")]),
                Some(gone(NOW - M)),
                Some((
                    Diagnosis::ReadyUnreviewed,
                    None,
                    "READY at abc1234, lane lane-1 offline",
                )),
            ),
            (
                "blocked on main",
                recorded(vec![state(NOW - 3 * M, "build:01", "blocked")]),
                Some(lane(idle("t-lane-1", 3))),
                Some((Diagnosis::Blocked, None, "blocked on main")),
            ),
            (
                "blocked on main, its lane gone",
                recorded(vec![state(NOW - 3 * M, "build:01", "blocked")]),
                Some(gone(NOW - M)),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "lane lane-1 is offline: its thread is gone from T3",
                )),
            ),
            (
                "a hard stop names it",
                recorded(vec![
                    state(NOW - 3 * M, "build:01", "blocked"),
                    ask(NOW - 3 * M, "hard-stop", Some("build:01")),
                ]),
                Some(gone(NOW - M)),
                Some((
                    Diagnosis::RequiresAttention,
                    None,
                    "hard-stop ask 1 is open on B1, lane lane-1 offline",
                )),
            ),
            (
                "a permission prompt",
                working_lane(),
                Some(lane(ThreadFacts {
                    pending_runtime_request: true,
                    pending_since: Some(EpochMs(NOW - 2 * M)),
                    ..busy("t-lane-1", 2)
                })),
                Some((Diagnosis::RequiresAttention, None, PROMPT)),
            ),
            (
                "accepted",
                recorded(vec![state(NOW - 3 * M, "build:01", "accepted")]),
                Some(lane(idle("t-lane-1", 3))),
                Some((Diagnosis::AcceptedUnmerged, None, "accepted at abc1234")),
            ),
            (
                "idle after QUESTION",
                working_lane(),
                Some(lane(ThreadFacts {
                    last_reply: Some(ReplyWord::Question),
                    last_assistant_at: Some(EpochMs(NOW - 4 * M)),
                    ..idle("t-lane-1", 4)
                })),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "idle; its last message opens QUESTION, and main has sent it nothing since",
                )),
            ),
            (
                "idle with its step running",
                working_lane(),
                Some(lane(ThreadFacts {
                    steps: vec![step(StepKind::Command, 10)],
                    ..ThreadFacts {
                        run: ThreadRun::Waiting,
                        ..idle("t-lane-1", 5)
                    }
                })),
                Some((
                    Diagnosis::UnattendedStep,
                    Some(1),
                    "idle, and a command step of its own is running",
                )),
            ),
            (
                "failed on an API error",
                working_lane(),
                Some(lane(ThreadFacts {
                    failure: Some(FailureCause::ApiError),
                    ..thread("t-lane-1", ThreadRun::Failed)
                })),
                Some((Diagnosis::Stalled, None, "its turn died on an API error")),
            ),
            (
                "a step ended with it idle",
                working_lane(),
                Some(lane(ThreadFacts {
                    item_count_since: EpochMs(NOW - M),
                    ..idle("t-lane-1", 5)
                })),
                Some((Diagnosis::Stalled, Some(1), "a step ended with it idle")),
            ),
            (
                "idle past the idle grace",
                working_lane(),
                Some(lane(idle("t-lane-1", 3))),
                Some((
                    Diagnosis::Stalled,
                    Some(1),
                    "idle, nothing running and nothing said",
                )),
            ),
            (
                "idle within the idle grace",
                working_lane(),
                Some(lane(idle("t-lane-1", 1))),
                Some((
                    Diagnosis::Ok,
                    None,
                    "idle, nothing running, within the idle grace",
                )),
            ),
            (
                "in a turn, quiet for the quiet time",
                working_lane(),
                Some(lane(busy("t-lane-1", 31))),
                Some((
                    Diagnosis::Quiet,
                    Some(1),
                    "in a turn, nothing running, nothing written for the quiet time",
                )),
            ),
            (
                "in a turn, quiet, a helper running",
                working_lane(),
                Some(facts(vec![
                    busy("t-lane-1", 31),
                    ThreadFacts {
                        parent: Some(ThreadId::try_from("t-lane-1").unwrap()),
                        ..busy("t-helper", 1)
                    },
                ])),
                Some((Diagnosis::Ok, None, "in a turn, a helper running")),
            ),
            (
                "in a turn, a step past the step limit",
                working_lane(),
                Some(lane(ThreadFacts {
                    steps: vec![step(StepKind::Monitor, 61)],
                    ..busy("t-lane-1", 40)
                })),
                Some((
                    Diagnosis::Overrun,
                    None,
                    "in a turn, a monitor step has run past the step limit",
                )),
            ),
            (
                "in a turn, its step asked about 10 minutes ago",
                recorded(vec![drill_record(
                    NOW - 10 * M,
                    &json!([{ "subject": "build:01", "diagnosis": "OVERRUN", "reason": "r" }]),
                )]),
                Some(lane(ThreadFacts {
                    steps: vec![step(StepKind::Monitor, 61)],
                    ..busy("t-lane-1", 40)
                })),
                Some((Diagnosis::Ok, None, "in a turn, a step running")),
            ),
            (
                "in a turn, no owned files",
                vec![
                    open(),
                    build(1, &[], &[]),
                    state(60 * M, "build:01", "working"),
                    attach(60 * M, "lane-1", "lane", "build:01"),
                ],
                Some(lane(busy("t-lane-1", 1))),
                Some((
                    Diagnosis::OwnsMissing,
                    None,
                    "in a turn, and its ticket has no owned files",
                )),
            ),
            (
                "merged, its lane's thread not archived",
                recorded(vec![state(NOW - 3 * M, "build:01", "merged")]),
                Some(lane(idle("t-lane-1", 3))),
                Some((
                    Diagnosis::Lingering,
                    None,
                    "ticket merged, lane lane-1's thread is not archived",
                )),
            ),
            (
                "merged, its lane's thread archived",
                recorded(vec![state(NOW - 3 * M, "build:01", "merged")]),
                Some(lane(ThreadFacts {
                    archived: true,
                    ..idle("t-lane-1", 3)
                })),
                None,
            ),
            (
                "cancelled, no T3 facts",
                recorded(vec![state(NOW - 3 * M, "build:01", "cancelled")]),
                None,
                None,
            ),
            (
                "working, no lane attached",
                vec![
                    open(),
                    build(1, &["src/a.rs"], &[]),
                    state(60 * M, "build:01", "working"),
                ],
                Some(facts(vec![])),
                Some((
                    Diagnosis::Unknown,
                    None,
                    "working, and no lane is attached to it",
                )),
            ),
        ];
        for (name, lines, t3, expected) in table {
            let rows = run(&lines, t3.as_ref(), files(&["src/a.rs"]));
            let got = summary(&rows, "build:01");
            let expected = expected.map(|(d, rung, reason)| (d, rung, reason.to_owned()));
            assert_eq!(got, expected, "{name}");
            if let Some(r) = row(&rows, "build:01") {
                assert_eq!(r.kind, Some(SubjectKind::Lane), "{name}: kind");
                assert_eq!(
                    r.action.is_some(),
                    r.diagnosis.asks_main(),
                    "{name}: an action exactly when it asks main"
                );
            }
        }
    }

    /// `STALLED` names its cause; an API error never carries a rung.
    #[test]
    fn stalled_names_its_cause() {
        let lane =
            |f: ThreadFacts| run(&working_lane(), Some(&facts(vec![f])), files(&["src/a.rs"]));
        let table = [
            (
                ThreadFacts {
                    failure: Some(FailureCause::ApiError),
                    ..thread("t-lane-1", ThreadRun::Failed)
                },
                StalledCause::ApiError,
            ),
            (
                ThreadFacts {
                    item_count_since: EpochMs(NOW - M),
                    ..idle("t-lane-1", 5)
                },
                StalledCause::StepEnded,
            ),
            (idle("t-lane-1", 3), StalledCause::Silent),
        ];
        for (f, cause) in table {
            let rows = lane(f);
            let r = row(&rows, "build:01").unwrap();
            assert_eq!((r.diagnosis, r.stalled), (Diagnosis::Stalled, Some(cause)));
            assert_eq!(r.rung.is_none(), cause == StalledCause::ApiError, "{cause}");
        }
    }

    /// Owned files: a stray path rides along on an earlier row and its
    /// action covers it; on a fine lane it is `STRAYED` until steered, then
    /// `OK` with "steered" for the steer grace; unread files make a fine
    /// lane `UNKNOWN` and ride along elsewhere. From matt-board's
    /// 46-drill-lanes.
    #[test]
    fn owned_files_and_stray_paths() {
        let steer = |ago: u64| {
            drill_record(
                NOW - ago * M,
                &json!([{ "subject": "build:01", "diagnosis": "STRAYED", "rung": 1, "strays": ["src/b.rs"], "reason": "r" }]),
            )
        };
        let mut ready = working_lane();
        ready.push(state(NOW - 3 * M, "build:01", "ready"));
        let mut steered = working_lane();
        steered.push(steer(10));
        let mut stale = working_lane();
        stale.push(steer(31));
        let unread = BTreeMap::from([(
            TicketId::try_from("build:01").unwrap(),
            LaneFiles::Unread(Line::try_from("git failed").unwrap()),
        )]);
        let in_turn = facts(vec![busy("t-lane-1", 1)]);
        type Case = (
            &'static str,
            Vec<Value>,
            BTreeMap<TicketId, LaneFiles>,
            Diagnosis,
            Option<u8>,
            &'static str,
            Vec<&'static str>,
            Option<&'static str>,
        );
        let table: Vec<Case> = vec![
            (
                "a stray path on a fine lane",
                working_lane(),
                files(&["src/a.rs", "src/b.rs"]),
                Diagnosis::Strayed,
                Some(1),
                "in a turn, with stray paths: src/b.rs",
                vec!["src/b.rs"],
                None,
            ),
            (
                "steered 10 minutes ago",
                steered,
                files(&["src/a.rs", "src/b.rs"]),
                Diagnosis::Ok,
                None,
                "in a turn, stray: src/b.rs, steered",
                vec!["src/b.rs"],
                None,
            ),
            (
                "steered past the steer grace",
                stale,
                files(&["src/b.rs"]),
                Diagnosis::Strayed,
                Some(2),
                "in a turn, with stray paths: src/b.rs",
                vec!["src/b.rs"],
                None,
            ),
            (
                "riding on READY",
                ready,
                files(&["src/b.rs"]),
                Diagnosis::ReadyUnreviewed,
                None,
                "READY at abc1234, stray: src/b.rs",
                vec!["src/b.rs"],
                Some(
                    "review it and give the verdict; never accept it with a stray path: reject it, or first add the path to its owned files",
                ),
            ),
            (
                "unread on a fine lane",
                working_lane(),
                unread,
                Diagnosis::Unknown,
                None,
                "lane lane-1, and its owned files cannot be read: git failed",
                vec![],
                None,
            ),
        ];
        for (name, lines, files, d, rung, reason, strays, action) in table {
            let rows = run(&lines, Some(&in_turn), files);
            let r = row(&rows, "build:01").unwrap();
            assert_eq!(
                (r.diagnosis, r.rung.map(Rung::get), r.reason.as_str()),
                (d, rung, reason),
                "{name}"
            );
            let got: Vec<&str> = r.strays.iter().map(RepoPath::as_str).collect();
            assert_eq!(got, strays, "{name}: strays");
            if let Some(action) = action {
                assert_eq!(
                    r.action.as_ref().map(Line::as_str),
                    Some(action),
                    "{name}: action"
                );
            }
        }
    }

    /// The recovery ladder: a wake, then a re-spawn, then a hard stop, each
    /// after its grace; something new starts it again. From matt-board's
    /// 45-drill-ladder.
    #[test]
    fn the_recovery_ladder() {
        let stalled = |at: u64, rung: u8| {
            drill_record(
                at,
                &json!([{ "subject": "build:01", "diagnosis": "STALLED", "rung": rung, "reason": "r" }]),
            )
        };
        let idle5 = facts(vec![idle("t-lane-1", 5)]);
        let commit = |at: u64| {
            BTreeMap::from([(
                TicketId::try_from("build:01").unwrap(),
                LaneFiles::Read(LaneGit {
                    changed: vec![RepoPath::try_from("src/a.rs").unwrap()],
                    uncommitted: vec![RepoPath::try_from("src/a.rs").unwrap()],
                    last_commit: Some(EpochMs(at)),
                }),
            )])
        };
        type Case = (
            &'static str,
            Vec<Value>,
            BTreeMap<TicketId, LaneFiles>,
            u8,
            &'static str,
        );
        let wake = "wake it with the cause, its uncommitted files and its exact next step";
        let table: Vec<Case> = vec![
            ("first trouble", vec![], files(&["src/a.rs"]), 1, wake),
            (
                "woken a minute ago",
                vec![stalled(NOW - M, 1)],
                files(&["src/a.rs"]),
                1,
                wake,
            ),
            (
                "woken past the idle grace",
                vec![stalled(NOW - 3 * M, 1)],
                files(&["src/a.rs"]),
                2,
                RESPAWN,
            ),
            (
                "re-spawned a minute ago",
                vec![stalled(NOW - 10 * M, 1), stalled(NOW - M, 2)],
                files(&["src/a.rs"]),
                2,
                RESPAWN,
            ),
            (
                "re-spawned past the spawn grace",
                vec![stalled(NOW - 10 * M, 1), stalled(NOW - 3 * M, 2)],
                files(&["src/a.rs"]),
                3,
                "hard stop: `state B1 blocked`, then ask-open a hard stop naming B1",
            ),
            (
                "a commit since the wake",
                vec![stalled(NOW - 10 * M, 1)],
                commit(NOW - 8 * M),
                1,
                wake,
            ),
        ];
        for (name, extra, files, rung, action) in table {
            let mut lines = working_lane();
            lines.extend(extra);
            let rows = run(&lines, Some(&idle5), files);
            let r = row(&rows, "build:01").unwrap();
            assert_eq!(r.diagnosis, Diagnosis::Stalled, "{name}");
            assert_eq!(r.rung.map(Rung::get), Some(rung), "{name}: rung");
            assert!(
                r.action.as_ref().unwrap().as_str().starts_with(action),
                "{name}: {:?}",
                r.action
            );
        }
    }

    /// A room's ladder: rung 2 re-spawns it with the same prompt, rung 3 is
    /// a hard stop naming its ticket, never `state NN blocked` (a decision
    /// ticket has no `blocked`). From matt-board's 45-drill-ladder.
    #[test]
    fn a_rooms_ladder_actions() {
        let stalled = |at: u64, rung: u8| {
            drill_record(
                at,
                &json!([{ "subject": "decision:05", "diagnosis": "STALLED", "rung": rung, "reason": "r" }]),
            )
        };
        let idle5 = facts(vec![idle("t-room-05", 5)]);
        let table: Vec<(Vec<Value>, u8, &str)> = vec![
            (vec![], 1, "the doorbell: send it exactly `PENDING 05`"),
            (
                vec![stalled(NOW - 3 * M, 1)],
                2,
                "stop it first, then re-spawn it with the same prompt",
            ),
            (
                vec![stalled(NOW - 10 * M, 1), stalled(NOW - 3 * M, 2)],
                3,
                "hard stop: ask-open a hard stop naming 05",
            ),
        ];
        for (extra, rung, action) in table {
            let mut lines = vec![
                open(),
                decision(5),
                state(10 * M, "decision:05", "claimed"),
                room_create(5, 10 * M),
            ];
            lines.extend(extra);
            let rows = run(&lines, Some(&idle5), BTreeMap::new());
            let r = row(&rows, "decision:05").unwrap();
            assert_eq!(r.diagnosis, Diagnosis::Stalled);
            assert_eq!(r.rung.map(Rung::get), Some(rung));
            assert_eq!(
                r.action.as_ref().map(Line::as_str),
                Some(action),
                "rung {rung}"
            );
        }
    }

    // -- Tickets without a lane ---------------------------------------------

    /// Each ticket without a lane: `OWNS-MISSING` at once, `DISPATCHABLE`
    /// when nothing stops it, else `QUEUED` naming its reason; each ask
    /// kind's stop. From matt-board's 44-drill-rows, with the OpenAI lane
    /// slot new.
    #[test]
    fn tickets_without_a_lane() {
        let card_ask = |kind: &str, ticket: Option<&str>| ask(3, kind, ticket);
        let lanes = |n: u32| -> Vec<Value> {
            (0..n)
                .flat_map(|i| {
                    let id = format!("build:{:02}", 50 + i);
                    vec![
                        build(50 + i, &[&format!("src/l{i}.rs")], &[]),
                        state(3, &id, "working"),
                        attach(3, &format!("l{i}"), "lane", &id),
                    ]
                })
                .collect()
        };
        type Case = (
            &'static str,
            Vec<Value>,
            u32,
            Vec<(&'static str, Option<(Diagnosis, Option<QueuedReason>)>)>,
        );
        let table: Vec<Case> = vec![
            (
                "ready, nothing stops it",
                vec![build(1, &["src/a.rs"], &[])],
                0,
                vec![("build:01", Some((Diagnosis::Dispatchable, None)))],
            ),
            (
                "no owned files, its blocker open",
                vec![build(1, &["src/a.rs"], &[]), build(2, &[], &["build:01"])],
                0,
                vec![("build:02", Some((Diagnosis::OwnsMissing, None)))],
            ),
            (
                "waits on a blocker",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    build(2, &["src/b.rs"], &["build:01"]),
                ],
                0,
                vec![("build:02", None)],
            ),
            (
                "overlaps a ticket with a lane",
                vec![
                    build(1, &["src/"], &[]),
                    state(3, "build:01", "working"),
                    attach(3, "lane-1", "lane", "build:01"),
                    build(2, &["src/b.rs"], &[]),
                ],
                0,
                vec![(
                    "build:02",
                    Some((Diagnosis::Queued, Some(QueuedReason::Overlap))),
                )],
            ),
            (
                "overlaps a ticket whose lane is attached before `state working`",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    attach(3, "lane-1", "lane", "build:01"),
                    build(2, &["src/a.rs"], &[]),
                ],
                0,
                vec![(
                    "build:02",
                    Some((Diagnosis::Queued, Some(QueuedReason::Overlap))),
                )],
            ),
            (
                "overlaps a ticket ready before it",
                vec![build(1, &["src/a.rs"], &[]), build(2, &["src/a.rs"], &[])],
                0,
                vec![
                    ("build:01", Some((Diagnosis::Dispatchable, None))),
                    (
                        "build:02",
                        Some((Diagnosis::Queued, Some(QueuedReason::Overlap))),
                    ),
                ],
            ),
            (
                "a lane with no owned files holds every dispatch",
                vec![
                    build(1, &[], &[]),
                    state(3, "build:01", "working"),
                    attach(3, "lane-1", "lane", "build:01"),
                    build(2, &["src/b.rs"], &[]),
                ],
                0,
                vec![(
                    "build:02",
                    Some((Diagnosis::Queued, Some(QueuedReason::Overlap))),
                )],
            ),
            (
                "the Sub-session cap",
                [
                    lanes(9),
                    vec![build(1, &["src/a.rs"], &[]), build(2, &["src/b.rs"], &[])],
                ]
                .concat(),
                0,
                vec![
                    ("build:01", Some((Diagnosis::Dispatchable, None))),
                    (
                        "build:02",
                        Some((Diagnosis::Queued, Some(QueuedReason::Cap))),
                    ),
                ],
            ),
            (
                "pinned to OpenAI, another effort's OpenAI lane runs",
                vec![pinned(1, &["src/a.rs"])],
                1,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::OpenaiSlot))),
                )],
            ),
            (
                "pinned to OpenAI, the slot free",
                vec![pinned(1, &["src/a.rs"]), build(2, &["src/b.rs"], &[])],
                0,
                vec![
                    ("build:01", Some((Diagnosis::Dispatchable, None))),
                    ("build:02", Some((Diagnosis::Dispatchable, None))),
                ],
            ),
            (
                "two pinned to OpenAI: one slot",
                vec![pinned(1, &["src/a.rs"]), pinned(2, &["src/b.rs"])],
                0,
                vec![
                    ("build:01", Some((Diagnosis::Dispatchable, None))),
                    (
                        "build:02",
                        Some((Diagnosis::Queued, Some(QueuedReason::OpenaiSlot))),
                    ),
                ],
            ),
            (
                "pinned to OpenAI, this effort's OpenAI lane runs",
                vec![
                    build(9, &["src/z.rs"], &[]),
                    state(3, "build:09", "working"),
                    attach_on(3, "lane-9", "lane", "build:09", "openai"),
                    pinned(1, &["src/a.rs"]),
                ],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::OpenaiSlot))),
                )],
            ),
            (
                "an fyi ask stops every dispatch",
                vec![build(1, &["src/a.rs"], &[]), card_ask("fyi", None)],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::Ask))),
                )],
            ),
            (
                "a pr ask stops every dispatch",
                vec![build(1, &["src/a.rs"], &[]), card_ask("pr", None)],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::Ask))),
                )],
            ),
            (
                "a hard stop naming no ticket stops every dispatch",
                vec![build(1, &["src/a.rs"], &[]), card_ask("hard-stop", None)],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::Ask))),
                )],
            ),
            (
                "a consent ask naming no ticket stops every dispatch",
                vec![build(1, &["src/a.rs"], &[]), card_ask("consent", None)],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::Ask))),
                )],
            ),
            (
                "a secret ask naming no ticket stops every dispatch",
                vec![build(1, &["src/a.rs"], &[]), card_ask("secret", None)],
                0,
                vec![(
                    "build:01",
                    Some((Diagnosis::Queued, Some(QueuedReason::Ask))),
                )],
            ),
            (
                "a hard stop naming a ticket stops only it",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    build(2, &["src/b.rs"], &[]),
                    card_ask("hard-stop", Some("build:01")),
                ],
                0,
                vec![
                    ("build:01", Some((Diagnosis::RequiresAttention, None))),
                    ("build:02", Some((Diagnosis::Dispatchable, None))),
                ],
            ),
            (
                "a consent ask naming a ticket stops only it",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    build(2, &["src/b.rs"], &[]),
                    card_ask("consent", Some("build:01")),
                ],
                0,
                vec![
                    ("build:01", Some((Diagnosis::RequiresAttention, None))),
                    ("build:02", Some((Diagnosis::Dispatchable, None))),
                ],
            ),
            (
                "a secret ask naming a ticket stops only it",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    build(2, &["src/b.rs"], &[]),
                    card_ask("secret", Some("build:01")),
                ],
                0,
                vec![
                    ("build:01", Some((Diagnosis::RequiresAttention, None))),
                    ("build:02", Some((Diagnosis::Dispatchable, None))),
                ],
            ),
        ];
        for (name, extra, openai, expected) in table {
            let mut lines = vec![open()];
            lines.extend(extra);
            let t3 = T3Facts {
                openai_lanes: openai,
                ..facts(vec![])
            };
            let rows = run(&lines, Some(&t3), BTreeMap::new());
            for (subject, want) in expected {
                let got = row(&rows, subject).map(|r| (r.diagnosis, r.queued));
                assert_eq!(got, want, "{name}: {subject}");
                if let Some(r) = row(&rows, subject) {
                    assert_eq!(r.kind, Some(SubjectKind::Ticket), "{name}: {subject} kind");
                }
            }
        }
    }

    /// Each `QUEUED` reason's words.
    #[test]
    fn queued_reasons_say_why() {
        let table = [
            (
                vec![build(1, &["src/a.rs"], &[]), build(2, &["src/a.rs"], &[])],
                0,
                "build:02",
                "ready to start, queued: overlaps B1, ready before it: src/a.rs",
            ),
            (
                vec![pinned(1, &["src/a.rs"])],
                1,
                "build:01",
                "ready to start, queued: waiting for the OpenAI lane slot: another OpenAI lane runs in this Environment",
            ),
            (
                vec![build(1, &["src/a.rs"], &[]), ask(3, "fyi", None)],
                0,
                "build:01",
                "ready to start, queued: the open fyi ask 1 stops every dispatch",
            ),
        ];
        for (extra, openai, subject, reason) in table {
            let mut lines = vec![open()];
            lines.extend(extra);
            let t3 = T3Facts {
                openai_lanes: openai,
                ..facts(vec![])
            };
            let rows = run(&lines, Some(&t3), BTreeMap::new());
            assert_eq!(row(&rows, subject).unwrap().reason.as_str(), reason);
        }
    }

    // -- Rooms --------------------------------------------------------------

    /// Each room row. From matt-board's 44-drill-rows, over T3 thread state.
    #[test]
    fn room_rows() {
        let room = |extra: Vec<Value>| {
            let mut lines = vec![
                open(),
                decision(5),
                state(10 * M, "decision:05", "claimed"),
                room_create(5, 10 * M),
            ];
            lines.extend(extra);
            lines
        };
        let t = |f: ThreadFacts| Some(facts(vec![f]));
        type Case = (&'static str, Vec<Value>, Option<T3Facts>, Expected);
        let table: Vec<Case> = vec![
            (
                "in a turn",
                room(vec![]),
                t(busy("t-room-05", 40)),
                Some((Diagnosis::Ok, None, "in a turn")),
            ),
            (
                "waiting on Bernardo",
                room(vec![room_patch(
                    5,
                    NOW - 5 * M,
                    &json!({ "status": "waiting" }),
                )]),
                t(idle("t-room-05", 5)),
                Some((
                    Diagnosis::RequiresAttention,
                    None,
                    "its Record says waiting, and every Send is applied",
                )),
            ),
            (
                "waiting, its thread gone",
                room(vec![room_patch(
                    5,
                    NOW - 5 * M,
                    &json!({ "status": "waiting" }),
                )]),
                Some(facts(vec![])),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "room room-05 is offline: its thread was never seen in T3",
                )),
            ),
            (
                "a hard stop on its ticket, its thread gone",
                room(vec![ask(NOW - 5 * M, "hard-stop", Some("decision:05"))]),
                Some(facts(vec![])),
                Some((
                    Diagnosis::RequiresAttention,
                    None,
                    "hard-stop ask 1 is open on 05, room room-05 offline",
                )),
            ),
            (
                "a hard stop on its ticket, in a turn",
                room(vec![ask(NOW - 5 * M, "hard-stop", Some("decision:05"))]),
                t(busy("t-room-05", 1)),
                Some((
                    Diagnosis::RequiresAttention,
                    None,
                    "hard-stop ask 1 is open on 05",
                )),
            ),
            (
                "a Send not applied",
                room(vec![
                    room_patch(5, NOW - 9 * M, &json!({ "status": "waiting" })),
                    json!(["send:05", NOW - 5 * M, 1]),
                ]),
                t(idle("t-room-05", 9)),
                Some((
                    Diagnosis::Stalled,
                    Some(1),
                    "idle, and Send 1 is logged and not applied",
                )),
            ),
            (
                "idle while its Record says working",
                room(vec![]),
                t(idle("t-room-05", 5)),
                Some((
                    Diagnosis::Stalled,
                    Some(1),
                    "idle, and its Record says working",
                )),
            ),
            (
                "a permission prompt",
                room(vec![]),
                t(ThreadFacts {
                    pending_runtime_request: true,
                    ..busy("t-room-05", 1)
                }),
                Some((Diagnosis::RequiresAttention, None, PROMPT)),
            ),
            (
                "its Record resolved, main has not recorded it",
                room(vec![room_patch(
                    5,
                    NOW - 5 * M,
                    &json!({ "status": "resolved", "resolution": { "kind": "terms-only" } }),
                )]),
                t(idle("t-room-05", 5)),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "its Record says resolved, and main has not recorded 05",
                )),
            ),
            (
                "resolved, its thread not archived",
                room(vec![state(NOW - 5 * M, "decision:05", "resolved")]),
                t(idle("t-room-05", 5)),
                Some((
                    Diagnosis::Lingering,
                    None,
                    "ticket resolved and recorded, room room-05's thread is not archived",
                )),
            ),
            (
                "resolved, archived",
                room(vec![state(NOW - 5 * M, "decision:05", "resolved")]),
                t(ThreadFacts {
                    archived: true,
                    ..idle("t-room-05", 5)
                }),
                None,
            ),
            (
                "no T3 facts",
                room(vec![]),
                None,
                Some((
                    Diagnosis::Unknown,
                    None,
                    "room room-05's liveness cannot be read: the T3 reach gave the drill no facts",
                )),
            ),
            (
                "no T3 facts, waiting on Bernardo",
                room(vec![room_patch(
                    5,
                    NOW - 5 * M,
                    &json!({ "status": "waiting" }),
                )]),
                None,
                Some((
                    Diagnosis::RequiresAttention,
                    None,
                    "its Record says waiting, and every Send is applied",
                )),
            ),
            (
                "failed for a cause T3 does not give",
                room(vec![]),
                t(ThreadFacts {
                    failure: Some(FailureCause::Unreadable),
                    ..thread("t-room-05", ThreadRun::Failed)
                }),
                Some((
                    Diagnosis::Unknown,
                    None,
                    "room room-05's thread failed for a cause T3 does not give",
                )),
            ),
        ];
        for (name, lines, t3, expected) in table {
            let rows = run(&lines, t3.as_ref(), BTreeMap::new());
            let expected = expected.map(|(d, rung, reason)| (d, rung, reason.to_owned()));
            assert_eq!(summary(&rows, "decision:05"), expected, "{name}");
        }
        let rows = run(
            &room(vec![]),
            t(idle("t-room-05", 5)).as_ref(),
            BTreeMap::new(),
        );
        let stalled = row(&rows, "decision:05").unwrap();
        assert_eq!(stalled.kind, Some(SubjectKind::Room));
        assert_eq!(
            stalled.action.as_ref().map(Line::as_str),
            Some("the doorbell: send it exactly `PENDING 05`")
        );
    }

    // -- Orchs, Reviewers and the effort ------------------------------------

    /// An Orch's row: a Sub-session's diagnoses, plus `AWAITING-MAIN` on
    /// its report; none once its Group is all merged. New in agent-flow
    /// (ADR 0030).
    #[test]
    fn orch_rows() {
        let group = |merged: bool| {
            let mut lines = vec![
                open(),
                json!(["main", 2, { "verb": "ticket", "path": "/home/b/r/issues/b1.md", "id": "build:01",
                    "title": "t", "type": null, "blockers": [], "owns": ["src/a.rs"], "group": "orch-a" }]),
                attach(3, "orch-a", "orch", "build:01"),
            ];
            if merged {
                lines.push(state(4, "build:01", "merged"));
            }
            lines
        };
        let t = |f: ThreadFacts| facts(vec![f]);
        let table: Vec<(&str, bool, T3Facts, Expected)> = vec![
            (
                "in a turn",
                false,
                t(busy("t-orch-a", 1)),
                Some((Diagnosis::Ok, None, "in a turn")),
            ),
            (
                "idle after QUESTION",
                false,
                t(ThreadFacts {
                    last_reply: Some(ReplyWord::Question),
                    ..idle("t-orch-a", 3)
                }),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "idle; its last message opens QUESTION, and main has sent it nothing since",
                )),
            ),
            (
                "idle after BLOCKED",
                false,
                t(ThreadFacts {
                    last_reply: Some(ReplyWord::Blocked),
                    ..idle("t-orch-a", 3)
                }),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "idle; its last message opens BLOCKED, and main has sent it nothing since",
                )),
            ),
            (
                "idle after READY: main's review, not a reply owed",
                false,
                t(ThreadFacts {
                    last_reply: Some(ReplyWord::Ready),
                    ..idle("t-orch-a", 3)
                }),
                Some((
                    Diagnosis::Ok,
                    None,
                    "idle after its READY: its Group done, for main to review",
                )),
            ),
            (
                "idle between its lanes' reports",
                false,
                t(idle("t-orch-a", 30)),
                Some((
                    Diagnosis::Ok,
                    None,
                    "idle between its lanes' reports, nothing running",
                )),
            ),
            (
                "failed on an API error",
                false,
                t(ThreadFacts {
                    failure: Some(FailureCause::ApiError),
                    ..thread("t-orch-a", ThreadRun::Failed)
                }),
                Some((Diagnosis::Stalled, None, "its turn died on an API error")),
            ),
            (
                "a permission prompt",
                false,
                t(ThreadFacts {
                    pending_runtime_request: true,
                    ..busy("t-orch-a", 1)
                }),
                Some((Diagnosis::RequiresAttention, None, PROMPT)),
            ),
            (
                "gone",
                false,
                facts(vec![]),
                Some((
                    Diagnosis::Offline,
                    Some(2),
                    "Orch orch-a is offline: its thread was never seen in T3",
                )),
            ),
            ("its Group all merged", true, t(busy("t-orch-a", 1)), None),
        ];
        for (name, merged, t3, expected) in table {
            let rows = run(&group(merged), Some(&t3), BTreeMap::new());
            let expected = expected.map(|(d, rung, reason)| (d, rung, reason.to_owned()));
            assert_eq!(summary(&rows, "orch:orch-a"), expected, "{name}");
            if let Some(r) = row(&rows, "orch:orch-a") {
                assert_eq!(r.kind, Some(SubjectKind::Orch), "{name}");
            }
        }
    }

    /// A Reviewer's row: read on its report; `LINGERING` once its ticket is
    /// merged or cancelled while it stays attached and unarchived; none
    /// after its `detach`. New in agent-flow (ADR 0036).
    #[test]
    fn reviewer_rows() {
        let lines = |extra: Vec<Value>| {
            let mut lines = working_lane();
            lines.push(attach(NOW - 30 * M, "rev-1", "reviewer", "build:01"));
            lines.extend(extra);
            lines
        };
        let report = |word| ThreadFacts {
            last_reply: Some(word),
            ..idle("t-rev-1", 10)
        };
        let detach = json!(["main", NOW - M, { "verb": "detach", "name": "rev-1" }]);
        let table: Vec<(&str, Vec<Value>, ThreadFacts, Expected)> = vec![
            (
                "reviewing",
                lines(vec![state(NOW - 30 * M, "build:01", "ready")]),
                busy("t-rev-1", 2),
                Some((Diagnosis::Ok, None, "in a turn")),
            ),
            (
                "its READY, the verdict not given",
                lines(vec![state(NOW - 30 * M, "build:01", "ready")]),
                report(ReplyWord::Ready),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "idle; its last message opens READY, and main has sent it nothing since",
                )),
            ),
            (
                "its READY read, the verdict given",
                lines(vec![
                    state(NOW - 30 * M, "build:01", "ready"),
                    state(NOW - 5 * M, "build:01", "working"),
                ]),
                report(ReplyWord::Ready),
                Some((
                    Diagnosis::Ok,
                    None,
                    "idle, its report read; waiting for its next round",
                )),
            ),
            (
                "its QUESTION",
                lines(vec![]),
                report(ReplyWord::Question),
                Some((
                    Diagnosis::AwaitingMain,
                    None,
                    "idle; its last message opens QUESTION, and main has sent it nothing since",
                )),
            ),
            (
                "idle with no report",
                lines(vec![]),
                idle("t-rev-1", 10),
                Some((
                    Diagnosis::Stalled,
                    Some(1),
                    "idle, nothing running and nothing said",
                )),
            ),
            (
                "a permission prompt",
                lines(vec![]),
                ThreadFacts {
                    pending_runtime_request: true,
                    ..busy("t-rev-1", 2)
                },
                Some((Diagnosis::RequiresAttention, None, PROMPT)),
            ),
            (
                "its ticket merged, still attached",
                lines(vec![state(NOW - 5 * M, "build:01", "merged")]),
                report(ReplyWord::Ready),
                Some((
                    Diagnosis::Lingering,
                    None,
                    "ticket merged, its Reviewer rev-1 is still attached: not detached and archived",
                )),
            ),
            (
                "its ticket cancelled, still attached",
                lines(vec![state(NOW - 5 * M, "build:01", "cancelled")]),
                report(ReplyWord::Ready),
                Some((
                    Diagnosis::Lingering,
                    None,
                    "ticket cancelled, its Reviewer rev-1 is still attached: not detached and archived",
                )),
            ),
            (
                "its ticket merged, archived in T3 but not detached",
                lines(vec![state(NOW - 5 * M, "build:01", "merged")]),
                ThreadFacts {
                    archived: true,
                    ..report(ReplyWord::Ready)
                },
                Some((
                    Diagnosis::Lingering,
                    None,
                    "ticket merged, its Reviewer rev-1 is still attached: not detached and archived",
                )),
            ),
            (
                "detached",
                lines(vec![state(NOW - 5 * M, "build:01", "merged"), detach]),
                report(ReplyWord::Ready),
                None,
            ),
        ];
        for (name, lines, rev, expected) in table {
            let t3 = facts(vec![busy("t-lane-1", 1), rev]);
            let rows = run(&lines, Some(&t3), files(&["src/a.rs"]));
            let expected = expected.map(|(d, rung, reason)| (d, rung, reason.to_owned()));
            assert_eq!(summary(&rows, "reviewer:build:01"), expected, "{name}");
            if let Some(r) = row(&rows, "reviewer:build:01") {
                assert_eq!(r.kind, Some(SubjectKind::Reviewer), "{name}");
            }
        }
    }

    /// The effort's row: `REQUIRES-ATTENTION` under an ask naming no ticket
    /// or with nothing left to serve, `PARKED` when nothing moves and
    /// nothing asks, a handed-back effort's one row. From matt-board's
    /// 44-drill-rows, without the tick rows (ADR 0030).
    #[test]
    fn effort_rows() {
        let next = |line: &str| json!(["main", 5, { "verb": "next", "line": line }]);
        let stopped = vec![
            open(),
            build(1, &["src/a.rs"], &[]),
            state(3, "build:01", "blocked"),
            attach(3, "lane-1", "lane", "build:01"),
            ask(4, "hard-stop", Some("build:01")),
        ];
        let table: Vec<(&str, Vec<Value>, Diagnosis, &str)> = vec![
            (
                "nothing at all",
                vec![open()],
                Diagnosis::Parked,
                "nothing is moving and nothing waits on Bernardo",
            ),
            (
                "an fyi ask",
                vec![open(), ask(3, "fyi", None)],
                Diagnosis::RequiresAttention,
                "fyi ask 1 is open and names no ticket",
            ),
            (
                "a hard stop, nothing else to serve",
                stopped.clone(),
                Diagnosis::RequiresAttention,
                "asks are open on B1, and nothing is left for main to serve",
            ),
            (
                "a hard stop, another ticket dispatchable",
                [stopped, vec![build(2, &["src/b.rs"], &[])]].concat(),
                Diagnosis::Ok,
                "the build is moving",
            ),
            (
                "a ticket dispatchable",
                vec![open(), build(1, &["src/a.rs"], &[])],
                Diagnosis::Ok,
                "the build is moving",
            ),
            (
                "handed back",
                vec![
                    open(),
                    build(1, &["src/a.rs"], &[]),
                    next("RELIEVED: handed back"),
                ],
                Diagnosis::Ok,
                "handed back",
            ),
        ];
        for (name, lines, d, reason) in table {
            let rows = run(&lines, Some(&facts(vec![])), BTreeMap::new());
            let r = row(&rows, "main").unwrap();
            assert_eq!((r.diagnosis, r.reason.as_str()), (d, reason), "{name}");
            assert_eq!(r.kind, Some(SubjectKind::Effort), "{name}");
            if name == "handed back" {
                assert_eq!(rows.len(), 1, "{name}: one row");
            }
        }
    }

    /// The OpenAI lane count of one effort: decided from its settled and PR
    /// facts before any Record, then from its Status Records (main's and an
    /// Orch's lanes alike); an abandoned effort counts none until a new main
    /// registers. New in agent-flow (spec "Named defaults").
    #[test]
    fn an_efforts_openai_lanes() {
        use agent_flow_schema::model::{Abandoned, Settled};
        let settled = SettledFact {
            settled: Some(Settled { at: EpochMs(5) }),
            abandoned: None,
        };
        let merged = PrFact {
            merged: Some(crate::compile::MergedFact {
                at: EpochMs(5),
                url: agent_flow_schema::vocab::HttpsUrl::try_from("https://github.com/o/r/pull/1")
                    .unwrap(),
            }),
            check_failed: None,
        };
        assert!(may_hold_lanes(&SettledFact::default(), &PrFact::default()));
        assert!(!may_hold_lanes(&settled, &PrFact::default()));
        assert!(!may_hold_lanes(&SettledFact::default(), &merged));

        let abandoned = SettledFact {
            settled: None,
            abandoned: Some(Abandoned {
                at: Some(EpochMs(10)),
                main_down_since: None,
            }),
        };
        let openai = |n: u32, name: &str| {
            let id = format!("build:{n:02}");
            vec![
                build(n, &[&format!("src/{n}.rs")], &[]),
                state(3, &id, "working"),
                attach_on(3, name, "lane", &id, "openai"),
            ]
        };
        let by_orch = json!(["orch:orch-a", 4, {
            "verb": "attach", "name": "lane-o", "role": "lane", "ticket": "build:03",
            "agent": { "provider": "openai", "model": "gpt-6.2-sol" }, "harness": "codex-t3",
            "thread": "t-lane-o", "brief": "/home/b/briefs/lane-o.md",
            "worktree": "/home/b/wt/o", "branch": "feat/o", "base": "main"
        }]);
        let delegated = vec![
            build(3, &["src/3.rs"], &[]),
            attach(3, "orch-a", "orch", "build:03"),
            json!(["main", 3, { "verb": "delegate", "ticket": "build:03", "orch": "orch-a" }]),
            json!(["orch:orch-a", 4, { "verb": "group", "title": "Group A" }]),
            json!(["orch:orch-a", 4, { "verb": "state", "ticket": "build:03", "state": "working" }]),
            by_orch,
        ];
        let rethread = json!(["main", 20, { "verb": "main-thread",
            "main": { "harness": "claude-t3", "threadId": "t-main-2" } }]);
        let table: Vec<(&str, Vec<Value>, SettledFact, u32)> = vec![
            (
                "one OpenAI lane",
                openai(1, "lane-1"),
                SettledFact::default(),
                1,
            ),
            (
                "an Anthropic lane",
                vec![
                    build(1, &["src/a.rs"], &[]),
                    state(3, "build:01", "working"),
                    attach(3, "lane-1", "lane", "build:01"),
                ],
                SettledFact::default(),
                0,
            ),
            (
                "merged: detached",
                [openai(1, "lane-1"), vec![state(4, "build:01", "merged")]].concat(),
                SettledFact::default(),
                0,
            ),
            ("an Orch's lane", delegated, SettledFact::default(), 1),
            ("abandoned", openai(1, "lane-1"), abandoned.clone(), 0),
            (
                "abandoned, then a new main",
                [openai(1, "lane-1"), vec![rethread]].concat(),
                abandoned,
                1,
            ),
        ];
        for (name, extra, fact, expected) in table {
            let mut lines = vec![open()];
            lines.extend(extra);
            let sources = sources(&lines);
            let got = effort_openai_lanes(&sources.effort, &sources.main, &sources.orchs, &fact);
            assert_eq!(got, expected, "{name}");
        }
    }

    /// `since` is when the condition began, as the facts tell it; asking
    /// since too while it asks main.
    #[test]
    fn rows_carry_since() {
        let rows = run(
            &working_lane(),
            Some(&facts(vec![idle("t-lane-1", 5)])),
            files(&["src/a.rs"]),
        );
        let r = row(&rows, "build:01").unwrap();
        assert_eq!(r.since, Some(EpochMs(NOW - 3 * M)));
        assert_eq!(r.asking_since, r.since);
        assert_eq!(r.recorded_at, None);
    }
}
