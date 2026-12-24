//! The compiler (ADR 0002): a pure projection of one effort's [`Sources`],
//! the T3 facts and a moment into the [`EffortModel`] every view draws:
//! `compile(sources, facts, at)`. It keeps nothing: every call rebuilds the
//! model from the sources, so a compiler fix corrects every past moment too.
//!
//! - **Every Record counts.** Main's and each Orch's Status Records and every
//!   room Record are folded at the end and at the moment; the graph
//!   (`crate::graph`) reads them together, and the Scrubber's moments, its
//!   range, the broken lines and the effort's phase span them all.
//! - **Re-validation** (ADR 0002). Store hands every journal line read
//!   through the upgraders ([`Entry`]); a line that failed, or that its
//!   Record refuses, is in the model's broken list and breaks the node or
//!   room it belongs to.
//! - **Live or at a moment.** Live ([`Moment::Live`]) compiles at `now` and
//!   adds what only the live view has: each orchestrator's NEXT, liveness
//!   (`crate::liveness`, from the T3 facts), the drill rows and the alarm
//!   (the watchdog's, through store), main's live line and a failed PR
//!   check. Compiled at a moment ([`Moment::At`]), nothing live is read: a
//!   ticket carries the row of the latest drill record at or before the
//!   moment that lists it, with no age. A Legacy effort is never live.
//! - **Finished** is derived from the merged fact and the moment: from the
//!   fact's time on, every open ask is history, main and the PR are done and
//!   merged, and the effort's phase is `finished`; the merge is a moment of
//!   the Scrubber (writer `null`).
//! - **Flags.** A matt-board effort (its `open` line is Legacy) is Legacy:
//!   Finished stays Finished, and anything else is Abandoned for good (ADR
//!   0032). An Abandon is undone by any `main-thread` write after it (a main
//!   registers again), and a Finished effort is never Abandoned.
//! - **One Requires-attention set** (`crate::attention`) and the Banners
//!   (`crate::banners`) are computed here once, and each node's `attention`
//!   flag comes from that set. Each node's state word is stamped last
//!   (`ModelNode::stamp_state`, CHIP-11).
//! - **The Sub-session count** comes from Records alone: rooms whose ticket
//!   is not resolved or dropped, Orchs whose Group is not all merged, lanes,
//!   and Reviewers attached and not yet archived (a lane is detached by its
//!   ticket's merge or cancel; a Reviewer only by its archive's `detach`).
//!
//! The ETA (`crate::eta`) is computed after, from the live model; the drill
//! (`crate::drill`) reads the model. [`compile_room`] builds the `room`
//! route's view the same way.
//!
//! Ported from matt-board's `server/src/compiler/compile.ts`, `rooms.ts` and
//! `finished.ts`.

use std::collections::{BTreeMap, BTreeSet};

use agent_flow_schema::error::{InvalidValue, Reason};
use agent_flow_schema::logs::{AskLogLine, SendLogLine};
use agent_flow_schema::model::{
    Abandoned, ActWhere, Alarm, AlarmKind, AskCardMd, AskStatus, AskView, AttachedAgent,
    AttentionItem, BannerKind, CardMd, CardView, CollapseKey, DrillRowView, EffortFlags,
    EffortModel, EffortMoment, EffortPhase, Finished, MainLine, MainWaiting, MdOption, MdProsCons,
    MdRecommendation, MdResolution, MissingCapability, ModelNode, NextLine, NodePhase,
    OfflineReason, PrView, PrototypeMd, PrototypeView, ReadOnlyReason, RoomRecordView,
    RoomStatusView, RoomSummary, RoomView, SUB_SESSION_CAP, SecretState, Settled, StagedSet, Strip,
    StripTicket, SubSessionCount, ThreadLiveness, TimeRange, pr_url_for_model,
};
use agent_flow_schema::room_record::{Card, RoomRecord, RoomWrite};
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::status_record::{AskCard, StatusOp, StatusWrite};
use agent_flow_schema::version::ReadLine;
use agent_flow_schema::vocab::{
    AbsPath, AgentName, AgentRole, AskKind, AskNumber, DrillSubject, EffortId, EpochMs, Harness,
    HttpsUrl, Line, ProjectId, RefusalKind, RoomNumber, RoomStatus, SendNumber, SubjectRef,
    ThreadId, TicketId, TicketState, Writer,
};
use serde_json::Value;

use crate::attention::{AttentionInputs, attention_items, attention_nodes};
use crate::banners::{BannerInputs, banners};
use crate::fold_room::{
    FoldedRoom, RoomFold, apply_room_write, card_send_state, fold_room, outstanding_send,
    room_ticket,
};
use crate::fold_status::{BrokenLine, FoldedStatus, MainRecord, apply_status_write, fold_status};
use crate::graph::{
    BrokenHeader, BrokenStatusLine, GraphInput, PhaseFold, broken_state, build_graph, effort_phase,
    one_line,
};
use crate::liveness::{LiveRead, LivenessInputs, read_liveness};
use crate::markdown::{LinkContext, parse};
use crate::ownership::{
    RecordSet, WriteKey, agents_of, compare_writes, owner_at, resolve_states, tickets_of,
};
use crate::project::{ProjectInputs, effort_name, effort_project};
use crate::staged::{SendInputs, changed_items, send_status};

// ---------------------------------------------------------------------------
// The sources

/// One journal or log line as store read it (OP-8): read and upgraded, or
/// broken. A torn last line is never handed over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<W> {
    /// A line read at the current version.
    Read {
        /// Its 1-based line number.
        line: u32,
        /// The line, and the version it was written at (Legacy at or below
        /// matt-board's).
        read: ReadLine<W>,
    },
    /// A line that is not JSON or fails re-validation.
    Broken {
        /// Its 1-based line number.
        line: u32,
        /// Why, in one line.
        error: String,
        /// Its stamp, when one can be read.
        at: Option<EpochMs>,
        /// What the line parsed to, when it is JSON: only to name the node
        /// or Card it meant.
        raw: Option<Value>,
    },
}

impl<W> Entry<W> {
    /// A line read at the current version.
    pub fn read(line: u32, write: W) -> Self {
        Self::Read {
            line,
            read: ReadLine {
                write,
                from: agent_flow_schema::version::CURRENT_VERSION,
            },
        }
    }

    /// Its line number.
    pub fn line(&self) -> u32 {
        match self {
            Self::Read { line, .. } | Self::Broken { line, .. } => *line,
        }
    }
}

/// One orchestrator's Status Record: main's, or an Orch's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSource {
    /// `main` or `orch:<name>`.
    pub writer: Writer,
    /// Every complete line, in file order.
    pub journal: Vec<Entry<StatusWrite>>,
}

/// One room's Record and its Send log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSource {
    /// The room's number, its decision ticket's.
    pub room: RoomNumber,
    /// Its Record's lines.
    pub record: Vec<Entry<RoomWrite>>,
    /// Its Send log's lines.
    pub sends: Vec<Entry<SendLogLine>>,
}

/// The PR's merge, as the daemon saw it once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedFact {
    /// When the daemon saw it merged.
    pub at: EpochMs,
    /// The PR.
    pub url: HttpsUrl,
}

/// The effort's PR facts (store's `pr_fact`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrFact {
    /// The merge, once seen.
    pub merged: Option<MergedFact>,
    /// While the last PR check failed: why, until the next success.
    pub check_failed: Option<Line>,
}

/// The Environment-wide settled fact of the effort (store's `settled`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettledFact {
    /// Settled by Bernardo, and when (the `settled` flag).
    pub settled: Option<Settled>,
    /// Abandoned by Bernardo, and since when its main was down.
    pub abandoned: Option<Abandoned>,
}

/// One device's display choices for the effort (store's `display`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceDisplay {
    /// Bernardo's collapse choices, each overriding its block's default.
    pub collapsed: BTreeMap<CollapseKey, bool>,
    /// The Banners this device folded to one line.
    pub folded_banners: Vec<BannerKind>,
}

/// What the watchdog keeps for the effort (store's `watch_state`): the
/// drill's rows with their ages, and the standing alarm.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchFacts {
    /// The latest drill rows, one per subject.
    pub rows: Vec<DrillRowView>,
    /// The standing alarm.
    pub alarm: Option<Alarm>,
}

/// The Environment's last Harness verification of one Harness (store's
/// `harness_result`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessResult {
    /// The Harness verified.
    pub harness: Harness,
    /// When.
    pub at: EpochMs,
    /// The Harness's version it passed on.
    pub harness_version: Line,
    /// The T3 server's version it was verified against, as the reach
    /// reports it (`T3Facts::t3_version`): a newer T3 now shows Harness
    /// unverified (ticket 65).
    pub t3_version: Line,
    /// Every required capability passed.
    pub passed: bool,
    /// The optional capabilities it found missing.
    pub missing: Vec<MissingCapability>,
}

/// Everything the compiler knows about one effort, as store reads it
/// (ADR 0002): the model is a pure function of these, the T3 facts and a
/// moment. Every kind of source is named up front, so a later ticket fills
/// its store reader without changing this type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    /// The effort.
    pub effort: EffortId,
    /// Main's Status Record; its `open` line is the effort's manifest.
    pub main: StatusSource,
    /// One Status Record per Orch.
    pub orchs: Vec<StatusSource>,
    /// One Record and Send log per room.
    pub rooms: Vec<RoomSource>,
    /// The effort's ask log.
    pub asks: Vec<Entry<AskLogLine>>,
    /// The PR facts.
    pub pr: PrFact,
    /// The settled fact.
    pub settled: SettledFact,
    /// This device's display choices.
    pub display: DeviceDisplay,
    /// The watchdog's rows and alarm; live only.
    pub watch: Option<WatchFacts>,
    /// The Environment's last Harness verification, per Harness.
    pub harness: Vec<HarnessResult>,
    /// Each Secret Card's file, by its ask, as store builds it from the
    /// `Instance` (ADR 0030; RS-10: the compiler joins no path): one for
    /// every ask with a `stored` line in the ask log, deleted since or not,
    /// since a compile at a moment while it was stored names it.
    pub secret_paths: BTreeMap<AskNumber, AbsPath>,
}

impl Sources {
    /// Every Status Record's source, main's first.
    pub fn status_sources(&self) -> impl Iterator<Item = &StatusSource> {
        std::iter::once(&self.main).chain(self.orchs.iter())
    }
}

/// Which moment to compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// The Legacy effort's Settled row at the end of the Records. Home
    /// needs only the last moment for ordering, never the Scrubber's history.
    SettledRow { now: EpochMs },
    /// Live, at the daemon's clock.
    Live {
        /// Now.
        now: EpochMs,
    },
    /// Replayed at a moment (the Scrubber).
    At(EpochMs),
}

/// Why an effort cannot be compiled (RS-5): each one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompileError {
    /// Main's Status Record has no `open` line.
    #[error("effort {effort} has no open line")]
    NoOpen {
        /// The effort.
        effort: EffortId,
    },
    /// Main's first line is broken.
    #[error(
        "effort {effort} has no readable open line: main's Status Record, line {line}: {reason}"
    )]
    UnreadableOpen {
        /// The effort.
        effort: EffortId,
        /// The broken line.
        line: u32,
        /// Why.
        reason: Reason,
    },
    /// The moment asked is before the effort was opened.
    #[error("effort {effort} was opened after the moment asked")]
    OpenedAfter {
        /// The effort.
        effort: EffortId,
    },
    /// The effort has no such room.
    #[error("effort {effort} has no room {room}")]
    NoRoom {
        /// The effort.
        effort: EffortId,
        /// The room asked.
        room: RoomNumber,
    },
    /// The ask log stores a Secret Card's value, and store passed no path
    /// for it.
    #[error("effort {effort} has no path for ask {ask}'s stored secret")]
    NoSecretPath {
        /// The effort.
        effort: EffortId,
        /// The ask.
        ask: AskNumber,
    },
    /// A value the compiler built breaks its own type's rule.
    #[error("a model value breaks its rule: {0}")]
    Model(#[from] InvalidValue),
}

impl CompileError {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NoOpen { .. } | Self::NoRoom { .. } => RefusalKind::NotFound,
            Self::OpenedAfter { .. } => RefusalKind::Invalid,
            Self::UnreadableOpen { .. } | Self::NoSecretPath { .. } | Self::Model(_) => {
                RefusalKind::Internal
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Folding every Record

/// Every Status Record folded at one moment, with each one's broken lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folds {
    /// The Records.
    pub set: RecordSet,
    /// Each source's writer and its broken lines, main's first.
    pub broken: Vec<(Writer, Vec<BrokenLine>)>,
}

/// Every Status Record of `sources` folded at `t` (the end when `None`):
/// what store checks a new write against (`crate::ownership::check_write`,
/// then `apply_status_write` on the writer's own Record).
pub fn fold_records(sources: &Sources, t: Option<EpochMs>) -> Folds {
    let (main, main_broken) = fold_status(&sources.main, &sources.effort, t);
    let mut broken = vec![(sources.main.writer.clone(), main_broken)];
    let mut orchs = Vec::new();
    for source in &sources.orchs {
        let (folded, lines) = fold_status(source, &sources.effort, t);
        broken.push((source.writer.clone(), lines));
        orchs.push(folded);
    }
    Folds {
        set: RecordSet::new(main, orchs),
        broken,
    }
}

/// The ticket a read op names, and for a ticket header the header.
fn subject_of_op(op: &StatusOp) -> (Option<TicketId>, Option<BrokenHeader>) {
    match op {
        StatusOp::Ticket(t) => (
            Some(t.id.clone()),
            Some(BrokenHeader {
                title: Some(t.title.clone()),
                ticket_type: t.ticket_type.clone(),
                group: t.group.clone(),
            }),
        ),
        StatusOp::Delegate(o) => (Some(o.ticket.clone()), None),
        StatusOp::State(o) => (Some(o.ticket.clone()), None),
        StatusOp::Attach(o) => (Some(o.ticket.clone()), None),
        StatusOp::AskOpen(o) => (o.ticket.clone(), None),
        StatusOp::AskClosed(o) => (o.ticket.clone(), None),
        StatusOp::Open(_)
        | StatusOp::MainThread(_)
        | StatusOp::Group(_)
        | StatusOp::Detach(_)
        | StatusOp::Next(_)
        | StatusOp::PrOpen(_)
        | StatusOp::Documents(_)
        | StatusOp::Drill(_) => (None, None),
    }
}

/// The ticket a broken line names, and for a ticket header what of it
/// reads, from what the line parsed to (read loosely: it failed its type).
fn subject_of_raw(op: Option<&Value>) -> (Option<TicketId>, Option<BrokenHeader>) {
    let Some(op) = op else {
        return (None, None);
    };
    let is_ticket = op.get("verb").and_then(Value::as_str) == Some("ticket");
    let named = if is_ticket {
        op.get("id")
    } else {
        op.get("ticket")
    };
    let Some(id) = named
        .and_then(Value::as_str)
        .and_then(|s| TicketId::try_from(s).ok())
    else {
        return (None, None);
    };
    if !is_ticket {
        return (Some(id), None);
    }
    let text = |key: &str| {
        op.get(key)
            .and_then(Value::as_str)
            .and_then(|s| Line::try_from(s).ok())
    };
    let header = BrokenHeader {
        title: text("title"),
        ticket_type: text("type"),
        group: op
            .get("group")
            .and_then(Value::as_str)
            .and_then(|s| AgentName::try_from(s).ok()),
    };
    (Some(id), Some(header))
}

/// The ticket a Status Record line names, read or broken.
fn subject_of(entry: &Entry<StatusWrite>) -> (Option<TicketId>, Option<BrokenHeader>) {
    match entry {
        Entry::Read { read, .. } => subject_of_op(&read.write.op),
        Entry::Broken { raw, .. } => subject_of_raw(raw.as_ref().and_then(|r| r.get("op"))),
    }
}

/// A broken Status Record line as the model and the graph carry it.
fn broken_status_line(
    source: &StatusSource,
    line: &BrokenLine,
    fallback_since: EpochMs,
) -> BrokenStatusLine {
    let entry = source.journal.iter().find(|e| e.line() == line.line);
    let (ticket, header) = entry.map_or((None, None), subject_of);
    BrokenStatusLine {
        writer: source.writer.clone(),
        error: format!(
            "{}'s Status Record, line {}: {}",
            source.writer, line.line, line.error
        ),
        since: line.at.unwrap_or(fallback_since),
        ticket,
        header,
    }
}

/// Every Status Record's broken lines, each with the ticket it names.
fn broken_status_lines(
    sources: &Sources,
    folds: &Folds,
    fallback: EpochMs,
) -> Vec<BrokenStatusLine> {
    sources
        .status_sources()
        .zip(&folds.broken)
        .flat_map(|(source, (_, lines))| {
            lines
                .iter()
                .map(|l| broken_status_line(source, l, fallback))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The broken lines that still stand at `t` (ADR 0004: each Record's latest
/// write stands): per Record, the latest line at or before `t` naming each
/// ticket, and the latest naming none, when that line is broken. A later
/// write that folds heals the node.
fn standing_broken(
    sources: &Sources,
    folds: &Folds,
    t: Option<EpochMs>,
    fallback: EpochMs,
) -> Vec<BrokenStatusLine> {
    let mut out = Vec::new();
    for (source, (_, broken)) in sources.status_sources().zip(&folds.broken) {
        let by_line: BTreeMap<u32, &BrokenLine> = broken.iter().map(|b| (b.line, b)).collect();
        let mut latest: BTreeMap<Option<TicketId>, u32> = BTreeMap::new();
        for entry in &source.journal {
            let at = match entry {
                Entry::Read { read, .. } => Some(read.write.at),
                Entry::Broken { at, .. } => *at,
            };
            if let (Some(at), Some(t)) = (at, t)
                && at > t
            {
                continue;
            }
            let (ticket, _) = subject_of(entry);
            latest.insert(ticket, entry.line());
        }
        let mut lines: Vec<u32> = latest.into_values().collect();
        lines.sort_unstable();
        for line in lines {
            if let Some(b) = by_line.get(&line) {
                out.push(broken_status_line(source, b, fallback));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Rooms

/// A room at the moment compiled: its summary, and its folded Record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomAt {
    /// The room as the model names it.
    pub summary: RoomSummary,
    /// Its Record folded at the moment, with its broken lines.
    pub fold: RoomFold,
}

/// Why a room's Cards are read-only: a Legacy effort, a resolved room, a
/// dropped ticket, a Finished effort.
fn read_only(
    legacy: bool,
    record: Option<&RoomRecord>,
    ticket_state: Option<TicketState>,
    finished: bool,
) -> Option<ReadOnlyReason> {
    if legacy {
        Some(ReadOnlyReason::Legacy)
    } else if record.is_some_and(|r| r.status == RoomStatus::Resolved) {
        Some(ReadOnlyReason::Resolved)
    } else if ticket_state == Some(TicketState::Dropped) {
        Some(ReadOnlyReason::Dropped)
    } else if finished {
        Some(ReadOnlyReason::Finished)
    } else {
        None
    }
}

/// A room line's error as the model carries it.
fn room_line_error(room: &RoomNumber, line: &BrokenLine) -> String {
    format!("room {room}'s Record, line {}: {}", line.line, line.error)
}

/// The parts every room is read with.
struct RoomContext<'a> {
    effort: &'a EffortId,
    t: Option<EpochMs>,
    states: &'a BTreeMap<TicketId, crate::fold_status::StateRecord>,
    finished: bool,
    legacy: bool,
    live: &'a LiveRead,
    /// Main's thread, for whether a room's thread is its effort's.
    main: Option<&'a ThreadId>,
    fallback: EpochMs,
}

/// Every room at the moment, in room order.
fn rooms_at(sources: &Sources, cx: &RoomContext<'_>) -> Result<Vec<RoomAt>, InvalidValue> {
    let mut rooms = Vec::new();
    let mut ordered: Vec<&RoomSource> = sources.rooms.iter().collect();
    ordered.sort_by_key(|r| room_ticket(&r.room).number());
    for source in ordered {
        let fold = fold_room(source, cx.effort, cx.t);
        let ticket = room_ticket(&source.room);
        let record = fold.folded.record.as_ref();
        let thread = record
            .and_then(|r| r.address.as_ref())
            .map(|a| a.thread_id.clone());
        let read = thread.as_ref().and_then(|t| cx.live.threads.get(t));
        // A room belongs to its effort when its thread's parent is main's
        // thread (spec "The address"): under another parent it reads
        // offline, so its Sends stay queued. An unknown parent changes
        // nothing.
        let foreign = read
            .and_then(|r| r.parent.as_ref())
            .zip(cx.main)
            .is_some_and(|(parent, main)| parent != main);
        let broken = match &fold.broken_room {
            Some(line) => Some(broken_state(
                &room_line_error(&source.room, line),
                line.at.unwrap_or(cx.fallback),
                Vec::new(),
            )?),
            None if record.is_none() => match fold.broken.last() {
                Some(line) => Some(broken_state(
                    &room_line_error(&source.room, line),
                    line.at.unwrap_or(cx.fallback),
                    Vec::new(),
                )?),
                None => None,
            },
            None => None,
        };
        let read_only = read_only(
            cx.legacy,
            record,
            cx.states.get(&ticket).map(|s| s.state),
            cx.finished,
        );
        // Bernardo's Send it has not handled (ADR 0046): none while its
        // Cards are read-only.
        let outstanding = record
            .filter(|_| read_only.is_none())
            .and_then(|r| outstanding_send(&source.sends, r.handled, cx.t));
        let summary = RoomSummary {
            room: source.room.clone(),
            label: ticket.label(),
            name: record.map(|r| r.name.clone()),
            kind: record.map(|r| r.kind),
            room_type: record.and_then(|r| r.room_type),
            status: record.map(|r| r.status),
            agent: record.and_then(|r| r.agent.clone()),
            harness: record.and_then(|r| r.address.as_ref()).map(|a| a.harness),
            thread,
            t3: read.and_then(|r| r.t3.clone()),
            liveness: read.map(|r| {
                if foreign {
                    ThreadLiveness::Offline
                } else {
                    r.liveness
                }
            }),
            read_only,
            broken,
            outstanding,
            ticket,
        };
        rooms.push(RoomAt { summary, fold });
    }
    Ok(rooms)
}

// ---------------------------------------------------------------------------
// The Scrubber's moments

/// Every write across every Record, in the one write order, with the
/// effort's phase after each, and the merge among them. A line that fails
/// re-validation or that its Record refuses is a moment too when it carries
/// a stamp: it changes nothing but its broken lines.
fn moments_of(
    sources: &Sources,
    merged: Option<&MergedFact>,
    last_only: Option<EffortPhase>,
) -> Vec<EffortMoment> {
    enum Apply<'a> {
        Status(usize, &'a StatusWrite),
        Room(usize, &'a RoomWrite),
        Broken(usize, BrokenLine),
        Nothing,
    }
    let mut writes: Vec<(EpochMs, Writer, u32, Apply<'_>)> = Vec::new();
    let status: Vec<&StatusSource> = sources.status_sources().collect();
    for (i, s) in status.iter().enumerate() {
        for e in &s.journal {
            match e {
                Entry::Read { line, read } => {
                    writes.push((
                        read.write.at,
                        s.writer.clone(),
                        *line,
                        Apply::Status(i, &read.write),
                    ));
                }
                Entry::Broken {
                    line,
                    error,
                    at: Some(at),
                    ..
                } => writes.push((
                    *at,
                    s.writer.clone(),
                    *line,
                    Apply::Broken(
                        i,
                        BrokenLine {
                            line: *line,
                            error: error.clone(),
                            at: Some(*at),
                        },
                    ),
                )),
                Entry::Broken { at: None, .. } => {}
            }
        }
    }
    for (i, r) in sources.rooms.iter().enumerate() {
        let writer = Writer::room(&r.room);
        for e in &r.record {
            match e {
                Entry::Read { line, read } => {
                    writes.push((
                        read.write.at,
                        writer.clone(),
                        *line,
                        Apply::Room(i, &read.write),
                    ));
                }
                Entry::Broken {
                    line, at: Some(at), ..
                } => {
                    writes.push((*at, writer.clone(), *line, Apply::Nothing));
                }
                Entry::Broken { at: None, .. } => {}
            }
        }
    }
    writes.sort_by(|a, b| {
        compare_writes(
            WriteKey {
                at: a.0,
                writer: &a.1,
                seq: a.2,
            },
            WriteKey {
                at: b.0,
                writer: &b.1,
                seq: b.2,
            },
        )
    });
    // The Settled row already knows the final phase: it needs no replay.
    if let Some(phase) = last_only {
        let last = writes.pop().map(|(at, writer, _, _)| EffortMoment {
            at,
            writer: Some(writer),
            phase,
        });
        if let Some(merge) = merged
            && last.as_ref().is_none_or(|m| m.at <= merge.at)
        {
            return vec![EffortMoment {
                at: merge.at,
                writer: None,
                phase,
            }];
        }
        return last.into_iter().collect();
    }
    // One Record set, folded in place write by write: cloning it at every
    // write cost time quadratic in the writes (ticket 50).
    let empty = |s: &StatusSource| FoldedStatus::empty(sources.effort.clone(), s.writer.clone());
    let mut set = RecordSet::new(
        empty(&sources.main),
        sources.orchs.iter().map(empty).collect(),
    );
    let mut rooms: Vec<FoldedRoom> = sources
        .rooms
        .iter()
        .map(|r| FoldedRoom::empty(sources.effort.clone(), r.room.clone()))
        .collect();
    let mut room_tickets: BTreeSet<TicketId> = BTreeSet::new();
    let mut broken: Vec<BrokenStatusLine> = Vec::new();
    let mut phases = PhaseFold::default();
    let mut moments = Vec::with_capacity(writes.len());
    for (at, writer, number, apply) in writes {
        match apply {
            Apply::Status(i, write) => {
                // The set holds the Orchs in its own order: by writer.
                let record = std::iter::once(&mut set.main)
                    .chain(set.orchs.iter_mut())
                    .find(|r| r.writer == writer);
                if let Some(record) = record
                    && let Some(source) = status.get(i)
                    && let Err(refused) = apply_status_write(record, write)
                {
                    let line = BrokenLine {
                        line: number,
                        error: refused.to_string(),
                        at: Some(at),
                    };
                    broken.push(broken_status_line(source, &line, at));
                }
            }
            Apply::Room(i, write) => {
                if let Some(room) = rooms.get_mut(i) {
                    let _ = apply_room_write(room, write);
                }
                room_tickets = rooms
                    .iter()
                    .filter(|r| r.record.is_some())
                    .map(FoldedRoom::ticket)
                    .collect();
            }
            Apply::Broken(i, line) => {
                if let Some(source) = status.get(i) {
                    broken.push(broken_status_line(source, &line, at));
                }
            }
            Apply::Nothing => {}
        }
        moments.push(EffortMoment {
            at,
            writer: Some(writer),
            phase: phases.after(&set, &room_tickets, &broken),
        });
    }
    let Some(merged) = merged else {
        return moments;
    };
    let mut out: Vec<EffortMoment> = moments
        .iter()
        .filter(|m| m.at <= merged.at)
        .cloned()
        .collect();
    out.push(EffortMoment {
        at: merged.at,
        writer: None,
        phase: EffortPhase::Finished,
    });
    out.extend(
        moments
            .into_iter()
            .filter(|m| m.at > merged.at)
            .map(|m| EffortMoment {
                phase: EffortPhase::Finished,
                ..m
            }),
    );
    out
}

// ---------------------------------------------------------------------------
// Main's asks

/// A stored Secret Card with no path in [`Sources::secret_paths`].
struct NoSecretPath(AskNumber);

/// Main's asks at the moment as "Main asks you" draws them: open ones first,
/// oldest first, then the answered ones. A Legacy ask closed with no `via`
/// has no status the model can state, and is left out.
fn asks_at(
    main: &FoldedStatus,
    log: &[&AskLogLine],
    finished: Option<&Finished>,
    secret_paths: &BTreeMap<AskNumber, AbsPath>,
    links: &LinkContext,
) -> Result<Vec<AskView>, NoSecretPath> {
    let card_md = |card: &AskCard| AskCardMd {
        body: parse(card.body.as_str(), links),
        options: card
            .options
            .iter()
            .map(|o| MdOption {
                letter: o.letter.clone(),
                text: parse(o.text.as_str(), links),
            })
            .collect(),
        recommendation: card.recommendation.as_ref().map(|r| MdRecommendation {
            text: parse(r.text.as_str(), links),
            why: parse(r.why.as_str(), links),
        }),
    };
    let mut open = Vec::new();
    let mut answered = Vec::new();
    for ask in &main.asks {
        let secret_kind = ask.kind == AskKind::Secret;
        let status = match &ask.closed {
            Some(closed) => match &closed.via {
                Some(via) => AskStatus::Closed {
                    at: closed.at,
                    answer: if secret_kind {
                        None
                    } else {
                        closed.answer.clone()
                    },
                    via: via.clone(),
                },
                None => continue,
            },
            None => log
                .iter()
                .rev()
                .find_map(|line| match line {
                    AskLogLine::Answer {
                        n,
                        at,
                        ask: a,
                        answer,
                        ..
                    } if *a == ask.number => Some(AskStatus::Sent {
                        n: *n,
                        at: *at,
                        answer: if secret_kind {
                            None
                        } else {
                            Some(answer.clone())
                        },
                    }),
                    _ => None,
                })
                .unwrap_or(AskStatus::Open),
        };
        let secret = if secret_kind {
            let last = log.iter().rev().find_map(|line| match line {
                AskLogLine::Stored { at, ask: a, .. } if *a == ask.number => Some((*at, true)),
                AskLogLine::Deleted { at, ask: a, .. } if *a == ask.number => Some((*at, false)),
                _ => None,
            });
            Some(match last {
                Some((at, true)) => SecretState::Stored {
                    at,
                    path: secret_paths
                        .get(&ask.number)
                        .cloned()
                        .ok_or(NoSecretPath(ask.number))?,
                },
                Some((at, false)) => SecretState::Deleted { at },
                None => SecretState::Empty,
            })
        } else {
            None
        };
        let view = AskView {
            ask: ask.number,
            kind: ask.kind,
            ticket: ask.ticket.clone(),
            since: ask.since,
            md: ask.card.as_ref().map(card_md),
            card: ask.card.clone(),
            status,
            secret,
            left_open: ask.is_open() && finished.is_some(),
        };
        if ask.is_open() {
            open.push(view);
        } else {
            answered.push(view);
        }
    }
    open.extend(answered);
    Ok(open)
}

// ---------------------------------------------------------------------------
// The compile

/// Whether the `open` line of main's Record is Legacy (written by matt-board).
fn is_legacy(sources: &Sources) -> bool {
    is_legacy_record(&sources.main)
}

/// Whether main's Status Record is a Legacy effort's: its `open` line is
/// matt-board's (ADR 0032). Pure; [`compile`] and the daemon's PR watch
/// both decide Legacy through it.
pub fn is_legacy_record(main: &StatusSource) -> bool {
    main.journal.iter().any(|e| match e {
        Entry::Read { read, .. } => matches!(read.write.op, StatusOp::Open(_)) && read.is_legacy(),
        Entry::Broken { .. } => false,
    })
}

/// The Sub-session count from Records alone (see the module doc).
fn sub_session_count(set: &RecordSet) -> SubSessionCount {
    let states = resolve_states(set).recorded;
    let tickets = tickets_of(set);
    let state = |id: &TicketId| states.get(id).map(|s| s.state);
    let open = agents_of(set)
        .attached
        .iter()
        .filter(|a| match a.attach.role {
            AgentRole::Helper => false,
            AgentRole::Room => !matches!(
                state(&a.attach.ticket),
                Some(TicketState::Resolved | TicketState::Dropped)
            ),
            AgentRole::Orch => {
                let group: Vec<&TicketId> = tickets
                    .values()
                    .filter(|t| t.group.as_ref() == Some(&a.attach.name))
                    .map(|t| &t.id)
                    .collect();
                group.is_empty() || group.iter().any(|t| state(t) != Some(TicketState::Merged))
            }
            AgentRole::Lane | AgentRole::Reviewer => true,
        })
        .count();
    SubSessionCount {
        open: u32::try_from(open).unwrap_or(u32::MAX),
        cap: SUB_SESSION_CAP,
    }
}

/// A recorded drill row as the model carries it scrubbed: what was
/// recorded and when, with no age, kind or action.
fn recorded_row(row: &agent_flow_schema::status_record::DrillRow, at: EpochMs) -> DrillRowView {
    DrillRowView {
        subject: row.subject.clone(),
        diagnosis: row.diagnosis,
        kind: None,
        since: None,
        asking_since: None,
        rung: row.rung,
        reason: row.reason.clone(),
        queued: None,
        stalled: None,
        action: None,
        strays: row.strays.clone().unwrap_or_default(),
        recorded_at: Some(at),
    }
}

/// The drill's rows by subject: live from the watchdog, scrubbed from the
/// latest drill record at or before the moment that lists each subject.
fn drill_rows(
    live: bool,
    set: &RecordSet,
    watch: Option<&WatchFacts>,
) -> BTreeMap<DrillSubject, DrillRowView> {
    if live {
        return watch
            .map(|w| {
                w.rows
                    .iter()
                    .map(|r| (r.subject.clone(), r.clone()))
                    .collect()
            })
            .unwrap_or_default();
    }
    let mut records: Vec<(EpochMs, &Writer, u32, &crate::fold_status::DrillRecord)> = set
        .records()
        .flat_map(|r| r.drills.iter().map(move |d| (d.at, &r.writer, d.seq, d)))
        .collect();
    records.sort_by(|a, b| {
        compare_writes(
            WriteKey {
                at: a.0,
                writer: a.1,
                seq: a.2,
            },
            WriteKey {
                at: b.0,
                writer: b.1,
                seq: b.2,
            },
        )
    });
    let mut rows = BTreeMap::new();
    for (at, _, _, record) in records {
        for row in &record.rows {
            rows.insert(row.subject.clone(), recorded_row(row, at));
        }
    }
    rows
}

/// An agent with what liveness reads on its thread.
fn with_live(agent: &mut AttachedAgent, live: &LiveRead) {
    if let Some(read) = agent.thread.as_ref().and_then(|t| live.threads.get(t)) {
        agent.liveness = Some(read.liveness);
        agent.t3 = read.t3.clone();
    }
}

/// Every thread the Records name: each attached Sub-session's and each
/// room's.
fn threads_of(set: &RecordSet, rooms: &[RoomAt]) -> Vec<ThreadId> {
    let mut threads: BTreeSet<ThreadId> = agents_of(set)
        .attached
        .iter()
        .filter_map(|a| a.attach.thread.clone())
        .collect();
    threads.extend(rooms.iter().filter_map(|r| r.summary.thread.clone()));
    threads.into_iter().collect()
}

/// Whether an effort is put away, as the compiler reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PutAway {
    /// Abandoned, and still so.
    pub abandoned: Option<Abandoned>,
    /// Settled.
    pub settled: Option<Settled>,
}

/// The put-away rule at moment `t` (`None`: live), over the settled fact,
/// whether the effort is Finished by then, whether it is Legacy, and
/// main's threads folded by then (`FoldedStatus::mains`). Finished wins
/// over abandoned; a Legacy effort is abandoned for good; otherwise an
/// abandon set by then stands unless a `main-thread` write lands after it.
/// A settle stands once set by then. Pure; [`compile`] and the daemon's
/// PR watch both read put-away through it.
pub fn put_away(
    fact: &SettledFact,
    finished: bool,
    legacy: bool,
    mains: &[MainRecord],
    t: Option<EpochMs>,
) -> PutAway {
    let abandoned = if finished {
        None
    } else if legacy {
        Some(Abandoned {
            at: None,
            main_down_since: None,
        })
    } else {
        // Set by then, and not undone by a `main-thread` write after it and
        // by then.
        fact.abandoned.clone().filter(|a| {
            a.at.is_none_or(|at| t.is_none_or(|t| at <= t))
                && !mains.iter().any(|m| a.at.is_some_and(|at| m.at > at))
        })
    };
    let settled = fact.settled.clone().filter(|a| t.is_none_or(|t| a.at <= t));
    PutAway { abandoned, settled }
}

/// Compile the effort at a moment (see the module doc). Pure.
pub fn compile(
    sources: &Sources,
    facts: Option<&T3Facts>,
    at: Moment,
) -> Result<EffortModel, CompileError> {
    compile_with_scratch(sources, facts, &[], at)
}

/// [`compile`], `scratch` naming the projects known to be T3's scratch
/// "No project" one besides the facts' marks (ticket 39;
/// `crate::project::ProjectInputs::scratch`): the project cache's marks, which a
/// verb passes with the daemon down, when it has no facts.
pub fn compile_with_scratch(
    sources: &Sources,
    facts: Option<&T3Facts>,
    scratch: &[ProjectId],
    at: Moment,
) -> Result<EffortModel, CompileError> {
    let (live, t, now) = match at {
        Moment::Live { now } | Moment::SettledRow { now } => (true, None, now),
        Moment::At(t) => (false, Some(t), t),
    };
    let end = fold_records(sources, None);
    let Some(open) = end.set.main.open.clone() else {
        let first = end.broken.first().and_then(|(_, lines)| lines.first());
        return Err(match first {
            Some(line) => CompileError::UnreadableOpen {
                effort: sources.effort.clone(),
                line: line.line,
                reason: Reason::from(line.error.as_str()),
            },
            None => CompileError::NoOpen {
                effort: sources.effort.clone(),
            },
        });
    };
    // The end's fold is the moment's when the moment is the end: read in
    // place, never copied (an effort's fold weighs as much as its Records).
    let replayed;
    let at_folds = if live {
        &end
    } else {
        replayed = fold_records(sources, t);
        &replayed
    };
    if at_folds.set.main.open.is_none() {
        return Err(CompileError::OpenedAfter {
            effort: sources.effort.clone(),
        });
    }
    let legacy = is_legacy(sources);
    let live = live && !legacy;
    let merged = sources.pr.merged.as_ref();
    let finished = merged
        .filter(|m| t.is_none_or(|t| m.at <= t))
        .map(|m| Finished {
            at: m.at,
            url: m.url.clone(),
        });
    let fallback = open.at;
    let states_at = resolve_states(&at_folds.set).recorded;
    let states_end = resolve_states(&end.set).recorded;

    // Rooms first (liveness reads their threads), then liveness, then rooms
    // again with it.
    let empty = LiveRead::default();
    let room_cx = |t, states, finished, live| RoomContext {
        effort: &sources.effort,
        t,
        states,
        finished,
        legacy,
        live,
        main: end.set.main.main_address().map(|a| &a.thread_id),
        fallback,
    };
    let rooms_plain = rooms_at(sources, &room_cx(t, &states_at, finished.is_some(), &empty))?;
    let live_read = match (live, facts) {
        (true, Some(facts)) => read_liveness(&LivenessInputs {
            facts,
            main: end.set.main.main_address(),
            threads: &threads_of(&end.set, &rooms_plain),
            harness: &sources.harness,
            now,
        }),
        _ => LiveRead::default(),
    };
    let rooms = if live_read == LiveRead::default() {
        rooms_plain
    } else {
        rooms_at(
            sources,
            &room_cx(t, &states_at, finished.is_some(), &live_read),
        )?
    };
    // A Settled row is not live, but its rooms are already at the end.
    let rooms_end = if t.is_none() {
        &rooms
    } else {
        &rooms_at(
            sources,
            &room_cx(None, &states_end, merged.is_some(), &empty),
        )?
    };

    let pr_at = match &at_folds.set.main.pr {
        Some(pr) => pr_url_for_model(&pr.value).map(|url| PrView {
            url,
            since: pr.at,
            merged: finished.as_ref().map(|f| f.at),
            check_failed: if live {
                sources.pr.check_failed.clone()
            } else {
                None
            },
        }),
        None => None,
    };
    let broken_end = broken_status_lines(sources, &end, fallback);
    let broken_at = if live {
        broken_end.clone()
    } else {
        broken_status_lines(sources, at_folds, fallback)
    };
    let standing = standing_broken(sources, at_folds, t, fallback);
    let graph = build_graph(&GraphInput {
        effort: &sources.effort,
        repo_root: &open.op.repo_root,
        end: &end.set,
        at: &at_folds.set,
        broken_end: &broken_end,
        broken_at: &broken_at,
        standing: &standing,
        rooms: &rooms,
        rooms_end,
        finished_at: finished.is_some(),
        finished_end: merged.is_some(),
        pr_at: pr_at.as_ref(),
        pr_end: end.set.main.pr.is_some(),
    })?;
    let links = &graph.link_context;

    // What only the live view has.
    let main_down = live_read.main_down.as_ref();
    let watch = if live && finished.is_none() {
        sources.watch.as_ref()
    } else {
        None
    };
    let alarm = watch
        .and_then(|w| w.alarm.clone())
        .filter(|a| match a.kind {
            AlarmKind::MainDown => main_down.is_some(),
            AlarmKind::DrillLate => main_down.is_none(),
        });
    let rows = if finished.is_some() || main_down.is_some() {
        BTreeMap::new()
    } else {
        drill_rows(live, &at_folds.set, watch)
    };
    let sub_sessions = sub_session_count(&at_folds.set);
    let main_line = (live && finished.is_none() && main_down.is_none()).then(|| {
        let asking: Vec<EpochMs> = rows
            .values()
            .filter(|r| match r.subject.parts() {
                SubjectRef::Ticket(id) | SubjectRef::Reviewer(id) => {
                    owner_at(&at_folds.set.main, &id, None) == Writer::main()
                }
                SubjectRef::Main | SubjectRef::Orch(_) => false,
            })
            .filter_map(|r| r.asking_since)
            .collect();
        MainLine {
            turn: live_read
                .main_turn
                .clone()
                .unwrap_or(agent_flow_schema::model::MainTurn::Unknown),
            waiting: asking.iter().min().map(|oldest| MainWaiting {
                count: u32::try_from(asking.len()).unwrap_or(u32::MAX),
                oldest_since: *oldest,
            }),
            sub_sessions: sub_sessions.clone(),
        }
    });

    // The nodes, with what is live, the drill and Finished.
    let main_t3 = live_read.main.as_ref().and_then(|m| m.t3.clone());
    let mut nodes = graph.nodes;
    for node in &mut nodes {
        match node {
            ModelNode::Main(m) => {
                if live_read.liveness.is_some() {
                    m.live = Some(main_down.is_none());
                    m.down_since = main_down.map(|d| d.since);
                }
                if let Some(read) = &live_read.main {
                    m.liveness = Some(read.liveness);
                    m.t3 = read.t3.clone();
                    m.agent = read.agent.clone();
                }
                for agent in &mut m.agents {
                    with_live(agent, &live_read);
                }
                m.drill = rows.get(&DrillSubject::try_from("main")?).cloned();
                if finished.is_some() {
                    m.node.phase = NodePhase::Done;
                }
            }
            ModelNode::Ticket(tn) => {
                for agent in &mut tn.agents {
                    with_live(agent, &live_read);
                }
                tn.drill = rows.get(&DrillSubject::try_from(tn.id.as_str())?).cloned();
                tn.reviewer_drill = rows
                    .get(&DrillSubject::try_from(format!("reviewer:{}", tn.id))?)
                    .cloned();
            }
            ModelNode::Pr(p) => {
                if finished.is_some() && !p.node.ghost {
                    p.node.phase = NodePhase::Done;
                }
            }
            ModelNode::Spec(_) | ModelNode::Placeholder(_) => {}
        }
    }
    let mut groups = graph.groups;
    for g in &mut groups {
        if let Some(agent) = &mut g.orch_agent {
            with_live(agent, &live_read);
        }
    }
    let mut lanes = graph.lanes;
    for lane in &mut lanes {
        if let Some(agent) = &mut lane.orch {
            with_live(agent, &live_read);
        }
    }

    let log: Vec<&AskLogLine> = sources
        .asks
        .iter()
        .filter_map(|e| match e {
            Entry::Read { read, .. } => Some(&read.write),
            Entry::Broken { .. } => None,
        })
        .filter(|line| {
            let at = match line {
                AskLogLine::Answer { at, .. }
                | AskLogLine::Stored { at, .. }
                | AskLogLine::Deleted { at, .. } => *at,
            };
            t.is_none_or(|t| at <= t)
        })
        .collect();
    let asks = asks_at(
        &at_folds.set.main,
        &log,
        finished.as_ref(),
        &sources.secret_paths,
        links,
    )
    .map_err(|NoSecretPath(ask)| CompileError::NoSecretPath {
        effort: sources.effort.clone(),
        ask,
    })?;

    let project = effort_project(&ProjectInputs {
        stamp: open.op.project.as_ref(),
        main: end.set.main.main_address().map(|a| &a.thread_id),
        facts,
        scratch,
        repo_root: open.op.repo_root.as_str(),
    });
    let name = effort_name(&project.name, open.op.title.as_ref());
    let attention = attention_items(&AttentionInputs {
        effort: &sources.effort,
        effort_title: &name,
        live,
        at: now,
        finished: finished.is_some(),
        legacy,
        rooms: &rooms,
        asks: &asks,
        nodes: &nodes,
        live_read: &live_read,
        alarm: alarm.as_ref(),
        main_t3: main_t3.as_ref(),
        links,
    });
    let flagged = attention_nodes(&attention);
    for node in &mut nodes {
        let id = node.id();
        node.base_mut().attention = flagged.contains(&id);
        node.stamp_state();
    }
    let banners = banners(&BannerInputs {
        live,
        at: now,
        finished: finished.as_ref(),
        legacy,
        main_down,
        alarm: alarm.as_ref(),
        main_t3: main_t3.as_ref(),
        liveness: live_read.liveness.as_ref(),
        harness: &sources.harness,
        attention_empty: attention.is_empty(),
    });

    let next = live.then(|| {
        end.set
            .records()
            .filter_map(|r| {
                r.next.as_ref().map(|n| NextLine {
                    writer: r.writer.clone(),
                    md: parse(n.value.as_str(), links),
                    line: n.value.clone(),
                    at: n.at,
                })
            })
            .collect()
    });

    let mut broken = Vec::new();
    for b in &broken_at {
        broken.push(broken_state(&b.error, b.since, Vec::new())?);
    }
    for r in &rooms {
        for line in &r.fold.broken {
            broken.push(broken_state(
                &room_line_error(&r.summary.room, line),
                line.at.unwrap_or(fallback),
                Vec::new(),
            )?);
        }
    }
    for (error, since, claims) in &graph.stray {
        broken.push(broken_state(error, *since, claims.clone())?);
    }

    let PutAway { abandoned, settled } = put_away(
        &sources.settled,
        finished.is_some(),
        legacy,
        &at_folds.set.main.mains,
        t,
    );
    let phase = if finished.is_some() {
        EffortPhase::Finished
    } else {
        let room_tickets: BTreeSet<TicketId> = rooms
            .iter()
            .filter(|r| r.fold.folded.record.is_some())
            .map(|r| r.summary.ticket.clone())
            .collect();
        effort_phase(&at_folds.set, &room_tickets, &broken_at)
    };
    let last_only = matches!(at, Moment::SettledRow { .. }).then_some(phase);
    let moments = moments_of(sources, merged, last_only);
    let last_write = moments.last().map_or(open.at, |m| m.at);

    let mut model = EffortModel {
        effort: sources.effort.clone(),
        environment: open.op.environment.clone(),
        name: Some(name),
        project: Some(project),
        subtitle: open.op.title.clone(),
        repo_root: open.op.repo_root.clone(),
        scratch_dir: open.op.scratch_dir.clone(),
        live,
        at: now,
        range: TimeRange {
            start: open.at,
            end: if live {
                now.max(last_write)
            } else {
                last_write
            },
        },
        moments,
        flags: EffortFlags {
            finished: finished.clone(),
            abandoned,
            settled,
            legacy,
        },
        phase,
        nodes,
        edges: graph.edges,
        lanes,
        decisions: graph.decisions,
        groups,
        stages: graph.stages,
        rooms: rooms.iter().map(|r| r.summary.clone()).collect(),
        asks,
        attention,
        banners,
        folded_banners: Vec::new(),
        broken,
        sub_sessions,
        liveness: live_read.liveness.clone(),
        eta: None,
        next,
        alarm,
        main_line,
    };
    show_on(&mut model, &sources.display);
    Ok(model)
}

/// Shows `model`, compiled with no device's choices, as the device that
/// made `display`'s does: each block it folded or opened, and its folded
/// Banners. All a device's choices change of a model.
pub fn show_on(model: &mut EffortModel, display: &DeviceDisplay) {
    let choose = |block: &mut agent_flow_schema::model::BlockBase| {
        if let Some(choice) = display.collapsed.get(&block.key) {
            block.collapsed = *choice;
        }
    };
    choose(&mut model.decisions);
    for group in &mut model.groups {
        choose(&mut group.block);
    }
    for stage in &mut model.stages {
        choose(&mut stage.block);
    }
    model.folded_banners.clone_from(&display.folded_banners);
}

/// Moves `model`, compiled live earlier, to `now`: what a compile now of the
/// same sources and T3 facts gives, its ETA aside (`crate::eta::eta_from`).
/// Nothing else of a live model reads the clock.
pub fn move_to(model: &mut EffortModel, now: EpochMs) {
    model.at = now;
    if model.live {
        let last_write = model.moments.last().map_or(model.range.start, |m| m.at);
        model.range.end = now.max(last_write);
    }
}

// ---------------------------------------------------------------------------
// The room view

/// The link context of a compiled model: every node's Documents.
pub fn links_of(model: &EffortModel) -> LinkContext {
    LinkContext {
        effort: model.effort.clone(),
        base: model.repo_root.clone(),
        documents: model
            .nodes
            .iter()
            .flat_map(|n| n.base().documents.iter().cloned())
            .collect(),
    }
}

/// A Card's prose as trees.
fn card_md(card: &Card, links: &LinkContext) -> CardMd {
    CardMd {
        title: parse(card.title.as_str(), links),
        body: parse(card.body.as_str(), links),
        options: card
            .options
            .iter()
            .map(|o| MdOption {
                letter: o.letter.clone(),
                text: parse(o.text.as_str(), links),
            })
            .collect(),
        recommendation: card.recommendation.as_ref().map(|r| MdRecommendation {
            text: parse(r.text.as_str(), links),
            why: parse(r.why.as_str(), links),
        }),
        thread: card
            .thread
            .iter()
            .map(|e| parse(e.text.as_str(), links))
            .collect(),
        answer_text: match card.answer.as_ref().map(|a| &a.choice) {
            Some(agent_flow_schema::room_record::AnswerChoice::Text { text }) => {
                Some(parse(text.as_str(), links))
            }
            _ => None,
        },
        explore: card.explore.as_ref().map(|e| {
            e.rows
                .iter()
                .map(|r| MdProsCons {
                    pros: parse(r.pros.as_str(), links),
                    cons: parse(r.cons.as_str(), links),
                })
                .collect()
        }),
        resolution: card.resolution.as_ref().map(|r| MdResolution {
            decision: parse(r.decision.as_str(), links),
            assumptions: r
                .assumptions
                .iter()
                .map(|a| parse(a.as_str(), links))
                .collect(),
        }),
    }
}

/// A node as the strip names it.
fn strip_ticket(model: &EffortModel, id: &TicketId) -> Option<StripTicket> {
    model.nodes.iter().find_map(|n| match n {
        ModelNode::Ticket(t) if &t.id == id => Some(StripTicket {
            id: t.id.clone(),
            label: t.label.clone(),
            title: t.title.clone(),
            phase: t.node.phase,
        }),
        _ => None,
    })
}

/// The `room` route's view of one room, live at `now` (rooms are never
/// replayed): its folded Record with its trees, its status line, its Sends,
/// its staged set with the items whose Card changed, and the "you are here"
/// strip, whose count and jump read `environment_attention`, the
/// Environment's items: the count is every other item, the jump the
/// longest-waiting one Bernardo answers on the Board, this effort's first
/// (ADR 0007). Pure.
pub fn compile_room(
    sources: &Sources,
    room: &RoomNumber,
    staged: &StagedSet,
    facts: Option<&T3Facts>,
    now: EpochMs,
    environment_attention: &[AttentionItem],
) -> Result<RoomView, CompileError> {
    let no_room = || CompileError::NoRoom {
        effort: sources.effort.clone(),
        room: room.clone(),
    };
    let source = sources
        .rooms
        .iter()
        .find(|r| &r.room == room)
        .ok_or_else(no_room)?;
    let model = compile(sources, facts, Moment::Live { now })?;
    room_of(&model, source, staged, now, environment_attention)
}

/// [`compile_room`] over the effort's live `model`, compiled already, and
/// the room's own `source`: no other Record is read.
pub fn room_of(
    model: &EffortModel,
    source: &RoomSource,
    staged: &StagedSet,
    now: EpochMs,
    environment_attention: &[AttentionItem],
) -> Result<RoomView, CompileError> {
    let room = &source.room;
    let no_room = || CompileError::NoRoom {
        effort: model.effort.clone(),
        room: room.clone(),
    };
    let summary = model
        .rooms
        .iter()
        .find(|r| &r.room == room)
        .cloned()
        .ok_or_else(no_room)?;
    let links = links_of(model);
    let fold = fold_room(source, &model.effort, None);
    let record = fold.folded.record.as_ref();
    let main_down = model.liveness.as_ref().is_some_and(|l| !l.main_live);
    let offline = !model.flags.legacy
        && record.is_some_and(|r| r.status != RoomStatus::Resolved)
        && (main_down || summary.liveness == Some(ThreadLiveness::Offline));
    let idle = record.is_some_and(|r| r.status == RoomStatus::Working)
        && summary.liveness == Some(ThreadLiveness::Idle);
    let log: Vec<SendLogLine> = source
        .sends
        .iter()
        .filter_map(|e| match e {
            Entry::Read { read, .. } => Some(read.write.clone()),
            Entry::Broken { .. } => None,
        })
        .collect();
    let sends = send_status(&SendInputs {
        log: &log,
        record,
        read_only: summary.read_only,
        offline,
        idle,
        now,
    })?;

    let record_view = match record {
        None => None,
        Some(r) => {
            let mut cards: Vec<CardView> = Vec::new();
            for card in &r.cards {
                match fold.broken_cards.get(card.id.as_str()) {
                    Some(line) => cards.push(CardView::Broken {
                        id: card.id.to_string(),
                        broken: broken_state(
                            &room_line_error(room, line),
                            line.at.unwrap_or(r.since),
                            Vec::new(),
                        )?,
                    }),
                    None => cards.push(CardView::Card {
                        card: Box::new(card.clone()),
                        md: Box::new(card_md(card, &links)),
                        send: card_send_state(
                            r,
                            &fold.answered_at,
                            &source.sends,
                            card,
                            summary.read_only.is_some(),
                        ),
                    }),
                }
            }
            for (id, line) in &fold.broken_cards {
                if !r.cards.iter().any(|c| c.id.as_str() == id) {
                    cards.push(CardView::Broken {
                        id: id.clone(),
                        broken: broken_state(
                            &room_line_error(room, line),
                            line.at.unwrap_or(r.since),
                            Vec::new(),
                        )?,
                    });
                }
            }
            Some(RoomRecordView {
                name: r.name.clone(),
                kind: r.kind,
                room_type: r.room_type,
                status: r.status,
                since: r.since,
                handled: r.handled,
                address: r.address.clone(),
                agent: r.agent.clone(),
                resolution: r.resolution.clone(),
                cards,
                prototype: r.prototype.as_ref().map(|p| PrototypeView {
                    prototype: p.clone(),
                    md: PrototypeMd {
                        question: parse(p.question.as_str(), &links),
                        note: parse(p.note.as_str(), &links),
                        feedback: p
                            .feedback
                            .iter()
                            .map(|e| parse(e.text.as_str(), &links))
                            .collect(),
                    },
                }),
            })
        }
    };
    let working_on = |handled: u32| -> Option<SendNumber> {
        log.iter()
            .filter_map(|l| match l {
                SendLogLine::Send { n, .. } if n.get() > handled => Some(*n),
                _ => None,
            })
            .min()
    };
    let status = record.map(|r| {
        if r.status == RoomStatus::Resolved {
            RoomStatusView::Resolved {
                since: r.since,
                resolution: r.resolution.clone(),
            }
        } else if offline {
            RoomStatusView::Offline {
                since: model
                    .liveness
                    .as_ref()
                    .and_then(|l| l.main_down_since)
                    .unwrap_or(r.since),
                reason: if main_down {
                    OfflineReason::MainDown
                } else {
                    OfflineReason::ThreadOffline
                },
                record: r.status,
                queued: sends.queued,
            }
        } else if r.status == RoomStatus::Working {
            RoomStatusView::Working {
                since: r.since,
                send: working_on(r.handled),
                idle,
            }
        } else {
            RoomStatusView::Waiting {
                since: r.since,
                handled: r.handled,
            }
        }
    });
    let changed = match record {
        Some(r) => changed_items(&staged.items, &r.cards, &links),
        None => Vec::new(),
    };
    let own_item = |item: &AttentionItem| {
        item.effort == model.effort
            && matches!(&item.subject, agent_flow_schema::model::AttentionSubject::Room { room: r } if &r.room == room)
    };
    let others: Vec<&AttentionItem> = environment_attention
        .iter()
        .filter(|i| !own_item(i))
        .collect();
    // The jump goes only to an item Bernardo answers on the Board, this
    // effort's first; the count still counts every item (ADR 0007).
    let on_board: Vec<&AttentionItem> = others
        .iter()
        .copied()
        .filter(|i| i.act_where == ActWhere::Board)
        .collect();
    let jump = on_board
        .iter()
        .find(|i| i.effort == model.effort)
        .or_else(|| on_board.first())
        .map(|i| (*i).clone());
    let ticket = summary.ticket.clone();
    let node = model.nodes.iter().find_map(|n| match n {
        ModelNode::Ticket(t) if t.id == ticket => Some(t.as_ref()),
        _ => None,
    });
    let strip_of = |ids: &[TicketId]| -> Vec<StripTicket> {
        ids.iter()
            .filter_map(|id| strip_ticket(model, id))
            .collect()
    };
    let title = node.map_or_else(|| one_line(&ticket.label()), |t| Ok(t.title.clone()))?;
    let strip = Strip {
        ticket: strip_ticket(model, &ticket).unwrap_or(StripTicket {
            id: ticket.clone(),
            label: ticket.label(),
            title: title.clone(),
            phase: NodePhase::Next,
        }),
        blockers: node.map(|t| strip_of(&t.blockers)).unwrap_or_default(),
        unblocks: node.map(|t| strip_of(&t.unblocks)).unwrap_or_default(),
        attention_count: u32::try_from(others.len()).unwrap_or(u32::MAX),
        jump,
    };
    Ok(RoomView {
        effort: model.effort.clone(),
        room: room.clone(),
        label: ticket.label(),
        ticket,
        title,
        harness: summary.harness,
        t3: summary.t3.clone(),
        liveness: summary.liveness,
        read_only: summary.read_only,
        record: record_view,
        broken: summary.broken.clone(),
        status,
        sends,
        staged: staged.clone(),
        changed,
        strip,
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::model::{AskStatus, MainNode, MainTurn, NodePhase, TicketNode};
    use agent_flow_schema::version::MATT_BOARD_VERSION;
    use serde_json::json;

    use super::*;

    // -- Fixtures ----------------------------------------------------------

    fn effort() -> EffortId {
        EffortId::try_from("e-2026-12-12").unwrap()
    }

    fn write_value(line: &Value) -> Value {
        json!({ "v": 2, "at": line[1], "effort": "e-2026-12-12", "writer": line[0], "op": line[2] })
    }

    /// A Status Record write from `[writer, at, op]`.
    fn status_write(line: &Value) -> StatusWrite {
        serde_json::from_value(write_value(line)).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    /// A room Record write from `[writer, at, op]`.
    fn room_write(line: &Value) -> RoomWrite {
        serde_json::from_value(write_value(line)).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    /// Sources from `[writer, at, op]` lines: each Status Record writer's
    /// lines in its own journal, each room's in its Record.
    fn sources(lines: &[Value]) -> Sources {
        let mut status: BTreeMap<String, Vec<Entry<StatusWrite>>> = BTreeMap::new();
        let mut rooms: BTreeMap<String, Vec<Entry<RoomWrite>>> = BTreeMap::new();
        for line in lines {
            let writer = line[0].as_str().unwrap().to_owned();
            if let Some(room) = writer.strip_prefix("room:") {
                let journal = rooms.entry(room.to_owned()).or_default();
                let n = u32::try_from(journal.len()).unwrap() + 1;
                journal.push(Entry::read(n, room_write(line)));
            } else {
                let journal = status.entry(writer).or_default();
                let n = u32::try_from(journal.len()).unwrap() + 1;
                journal.push(Entry::read(n, status_write(line)));
            }
        }
        let main = StatusSource {
            writer: Writer::main(),
            journal: status.remove("main").unwrap_or_default(),
        };
        Sources {
            effort: effort(),
            main,
            orchs: status
                .into_iter()
                .map(|(w, journal)| StatusSource {
                    writer: Writer::try_from(w.as_str()).unwrap(),
                    journal,
                })
                .collect(),
            rooms: rooms
                .into_iter()
                .map(|(r, record)| RoomSource {
                    room: RoomNumber::try_from(r.as_str()).unwrap(),
                    record,
                    sends: Vec::new(),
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

    fn open(at: u64) -> Value {
        json!(["main", at, {
            "verb": "open", "repoRoot": "/home/b/agent-flow", "scratchDir": "/home/b/agent-flow/.scratch/e",
            "title": "the flow", "environment": "box",
            "main": { "harness": "claude-t3", "threadId": "t-main" }
        }])
    }

    fn ticket(writer: &str, at: u64, id: &str, blockers: &[&str]) -> Value {
        json!([writer, at, {
            "verb": "ticket", "path": format!("/home/b/agent-flow/.scratch/e/issues/{id}.md"),
            "id": id, "title": format!("Ticket {id}"), "type": null, "blockers": blockers
        }])
    }

    /// A ticket header in an Orch's Group.
    fn grouped(at: u64, id: &str, group: &str) -> Value {
        json!(["main", at, {
            "verb": "ticket", "path": format!("/home/b/i/{id}.md"), "id": id, "title": "t",
            "type": null, "blockers": [], "group": group
        }])
    }

    /// A `state` write, with the SHA or resolution its state needs.
    fn state(writer: &str, at: u64, ticket: &str, state: &str) -> Value {
        let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
        if ["ready", "accepted", "merged"].contains(&state) {
            op["sha"] = json!("abc1234");
        }
        if state == "resolved" {
            op["resolution"] = json!({ "kind": "terms-only" });
        }
        json!([writer, at, op])
    }

    /// An `attach` write of a Sub-session (or a helper).
    fn attach(writer: &str, at: u64, name: &str, role: &str, ticket: &str) -> Value {
        let mut op = json!({
            "verb": "attach", "name": name, "role": role, "ticket": ticket,
            "agent": { "provider": "openai", "model": "gpt-6.2-sol" }, "harness": "codex-t3"
        });
        if role == "helper" {
            op["agentId"] = json!("a1");
        } else {
            op["thread"] = json!(format!("t-{name}"));
            op["brief"] = json!(format!("/home/b/briefs/{name}.md"));
        }
        if role == "lane" {
            op["worktree"] = json!(format!("/home/b/wt/{name}"));
            op["branch"] = json!(format!("feat/{name}"));
            op["base"] = json!("main");
        }
        json!([writer, at, op])
    }

    fn detach(at: u64, name: &str) -> Value {
        json!(["main", at, { "verb": "detach", "name": name }])
    }

    /// The ticket node `id` of a model.
    fn node<'a>(model: &'a EffortModel, id: &str) -> &'a TicketNode {
        model
            .nodes
            .iter()
            .find_map(|n| match n {
                ModelNode::Ticket(t) if t.id.as_str() == id => Some(t.as_ref()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no node {id}"))
    }

    fn main_node(model: &EffortModel) -> &MainNode {
        model.main().unwrap()
    }

    fn merged(at: u64) -> Option<MergedFact> {
        Some(MergedFact {
            at: EpochMs(at),
            url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
        })
    }

    fn live(sources: &Sources, now: u64) -> EffortModel {
        compile(sources, None, Moment::Live { now: EpochMs(now) }).unwrap()
    }

    fn at(sources: &Sources, t: u64) -> EffortModel {
        compile(sources, None, Moment::At(EpochMs(t))).unwrap()
    }

    fn model_at(sources: &Sources, moment: Moment) -> EffortModel {
        compile(sources, None, moment).unwrap()
    }

    const fn live_at(now: u64) -> Moment {
        Moment::Live { now: EpochMs(now) }
    }

    const fn scrubbed(t: u64) -> Moment {
        Moment::At(EpochMs(t))
    }

    fn effort_lines() -> Vec<Value> {
        vec![
            open(1),
            ticket("main", 2, "decision:01", &[]),
            ticket("main", 3, "decision:02", &["decision:01"]),
            attach("main", 4, "room-1", "room", "decision:01"),
            state("main", 10, "decision:01", "resolved"),
            state("main", 11, "decision:02", "dropped"),
            ticket("main", 20, "build:01", &[]),
            ticket("main", 21, "build:02", &["build:01"]),
            attach("main", 22, "lane-1", "lane", "build:01"),
            state("main", 30, "build:01", "merged"),
            json!(["main", 40, { "verb": "pr-open", "url": "https://github.com/o/r/pull/7" }]),
        ]
    }

    // -- Tests -------------------------------------------------------------

    /// The compile is pure (RS-16): no source file of the crate names the
    /// standard library's file, network or process modules, or the async
    /// runtime. New in agent-flow (RS-16).
    #[test]
    fn the_crate_does_no_io() {
        let files = [
            include_str!("lib.rs"),
            include_str!("compile.rs"),
            include_str!("fold_status.rs"),
            include_str!("fold_room.rs"),
            include_str!("graph.rs"),
            include_str!("ownership.rs"),
            include_str!("attention.rs"),
            include_str!("home.rs"),
            include_str!("banners.rs"),
            include_str!("snapshot.rs"),
            include_str!("eta.rs"),
            include_str!("liveness.rs"),
            include_str!("drill.rs"),
            include_str!("pushes.rs"),
            include_str!("markdown.rs"),
            include_str!("staged.rs"),
            include_str!("project.rs"),
        ];
        // Spelled in pieces, so this test does not name them itself.
        let banned = [
            concat!("std", "::fs"),
            concat!("std", "::net"),
            concat!("std", "::process"),
            concat!("tok", "io"),
        ];
        // Every module lib.rs declares is in the list above.
        let declared: Vec<&str> = include_str!("lib.rs")
            .lines()
            .filter_map(|l| l.strip_prefix("pub mod "))
            .map(|l| l.trim_end_matches(';'))
            .collect();
        assert_eq!(declared.len() + 1, files.len(), "{declared:?}");
        for (i, text) in files.iter().enumerate() {
            for word in &banned {
                assert!(!text.contains(word), "file {i} names {word}");
            }
        }
    }

    /// Compiling at an earlier moment reproduces the model of that moment:
    /// every ticket that exists then has the state, phase, agents and
    /// broken mark it had when the Records ended there; later tickets are
    /// ghosts in their final place, and nothing moves. Ported from
    /// matt-board's test/seam1/19-replay-collapse.test.ts.
    #[test]
    fn compiling_at_a_moment_reproduces_that_moment() {
        let lines = effort_lines();
        let full = sources(&lines);
        let end = live(&full, 50);
        let place = |m: &EffortModel| {
            m.nodes
                .iter()
                .filter(|n| !matches!(n, ModelNode::Placeholder(_)))
                .map(|n| (n.id(), n.base().lane.clone(), n.base().depth))
                .collect::<Vec<_>>()
        };
        for t in [1_u64, 4, 10, 11, 21, 22, 30, 40] {
            let replayed = at(&full, t);
            let truncated: Vec<Value> = lines
                .iter()
                .filter(|l| l[1].as_u64().unwrap() <= t)
                .cloned()
                .collect();
            let then = live(&sources(&truncated), t);
            assert!(!replayed.live);
            assert_eq!(replayed.at, EpochMs(t));
            assert_eq!(replayed.phase, then.phase, "phase at {t}");
            assert_eq!(replayed.sub_sessions, then.sub_sessions, "count at {t}");
            for n in &replayed.nodes {
                let ModelNode::Ticket(r) = n else { continue };
                if r.node.ghost {
                    assert!(
                        !then.nodes.iter().any(|m| m.id() == n.id()),
                        "{} at {t}",
                        r.id
                    );
                    assert_eq!(r.node.phase, NodePhase::Next);
                    continue;
                }
                let l = node(&then, r.id.as_str());
                assert_eq!(r.recorded, l.recorded, "{} at {t}", r.id);
                assert_eq!(r.derived, l.derived, "{} at {t}", r.id);
                assert_eq!(r.node.phase, l.node.phase, "{} at {t}", r.id);
                assert_eq!(r.node.state_word, l.node.state_word, "{} at {t}", r.id);
                assert_eq!(r.agents, l.agents, "{} at {t}", r.id);
                assert_eq!(r.past_agents, l.past_agents, "{} at {t}", r.id);
                assert_eq!(r.node.broken, l.node.broken, "{} at {t}", r.id);
            }
            assert_eq!(place(&replayed), place(&end), "places at {t}");
            assert_eq!(replayed.moments, end.moments);
        }
    }

    /// The flags at a moment: an Abandon or a settle set after the moment
    /// is absent at it, and an Abandon is undone by a `main-thread` write
    /// after it, from that write on. New in agent-flow (ADR 0032).
    #[test]
    fn the_flags_follow_the_moment() {
        let rethread = json!(["main", 47, { "verb": "main-thread", "main": { "harness": "claude-t3", "threadId": "t-main-2" } }]);
        // (main registers again, moment) → (abandoned, settled)
        let table = [
            (false, scrubbed(44), (false, false)),
            (false, scrubbed(45), (true, false)),
            (false, scrubbed(46), (true, true)),
            (false, live_at(50), (true, true)),
            (true, scrubbed(46), (true, true)),
            (true, scrubbed(47), (false, true)),
            (true, live_at(50), (false, true)),
        ];
        for (rethreaded, moment, expected) in table {
            let mut lines = effort_lines();
            if rethreaded {
                lines.push(rethread.clone());
            }
            let mut s = sources(&lines);
            s.settled.abandoned = Some(Abandoned {
                at: Some(EpochMs(45)),
                main_down_since: Some(EpochMs(41)),
            });
            s.settled.settled = Some(Settled { at: EpochMs(46) });
            let flags = model_at(&s, moment).flags;
            assert_eq!(
                (flags.abandoned.is_some(), flags.settled.is_some()),
                expected,
                "{rethreaded} {moment:?}"
            );
        }
    }

    /// Legacy is decided by the `open` line alone, as the PR watch reads
    /// it. New in agent-flow.
    #[test]
    fn a_record_is_legacy_by_its_open_line() {
        // (open's version, a later line's version) → Legacy
        let table = [
            (MATT_BOARD_VERSION, MATT_BOARD_VERSION + 1, true),
            (MATT_BOARD_VERSION + 1, MATT_BOARD_VERSION, false),
            (MATT_BOARD_VERSION + 1, MATT_BOARD_VERSION + 1, false),
        ];
        for (open, later, expected) in table {
            let mut s = sources(&[
                json!(["main", 1, { "verb": "open", "repoRoot": "/home/b/r", "scratchDir": "/home/b/r/s" }]),
                ticket("main", 2, "decision:01", &[]),
            ]);
            for (entry, from) in s.main.journal.iter_mut().zip([open, later]) {
                if let Entry::Read { read, .. } = entry {
                    read.from = from;
                }
            }
            assert_eq!(is_legacy_record(&s.main), expected, "{open} {later}");
        }
    }

    /// The put-away rule alone, as the PR watch reads it: finished wins,
    /// Legacy is abandoned for good, an abandon stands until a later
    /// `main-thread` write, a settle once set. New in agent-flow.
    #[test]
    fn the_put_away_rule() {
        let abandon = |at: u64| Abandoned {
            at: Some(EpochMs(at)),
            main_down_since: Some(EpochMs(at - 1)),
        };
        let legacy_abandon = Abandoned {
            at: None,
            main_down_since: None,
        };
        let main_at = |at: u64| MainRecord {
            address: None,
            at: EpochMs(at),
        };
        let fact = |abandoned: Option<Abandoned>, settled: Option<u64>| SettledFact {
            settled: settled.map(|at| Settled { at: EpochMs(at) }),
            abandoned,
        };
        // (settled fact, finished, legacy, mains, moment) → (abandoned, settled)
        let table = [
            (
                "nothing",
                fact(None, None),
                false,
                false,
                vec![main_at(1)],
                None,
                (None, None),
            ),
            (
                "abandoned",
                fact(Some(abandon(5)), None),
                false,
                false,
                vec![main_at(1)],
                None,
                (Some(abandon(5)), None),
            ),
            (
                "a main-thread write after it undoes it",
                fact(Some(abandon(5)), None),
                false,
                false,
                vec![main_at(1), main_at(7)],
                None,
                (None, None),
            ),
            (
                "a main write at the abandon does not",
                fact(Some(abandon(5)), None),
                false,
                false,
                vec![main_at(5)],
                None,
                (Some(abandon(5)), None),
            ),
            (
                "finished wins",
                fact(Some(abandon(5)), None),
                true,
                false,
                vec![main_at(1)],
                None,
                (None, None),
            ),
            (
                "legacy is abandoned for good",
                fact(None, None),
                false,
                true,
                vec![main_at(1), main_at(9)],
                None,
                (Some(legacy_abandon.clone()), None),
            ),
            (
                "legacy and finished is not abandoned",
                fact(None, None),
                true,
                true,
                vec![main_at(1)],
                None,
                (None, None),
            ),
            (
                "an abandon after the moment is not yet",
                fact(Some(abandon(5)), None),
                false,
                false,
                vec![main_at(1)],
                Some(EpochMs(4)),
                (None, None),
            ),
            (
                "settled",
                fact(None, Some(6)),
                false,
                false,
                vec![main_at(1), main_at(8)],
                None,
                (None, Some(6)),
            ),
            (
                "a settle after the moment is not yet",
                fact(None, Some(6)),
                false,
                false,
                vec![main_at(1)],
                Some(EpochMs(5)),
                (None, None),
            ),
        ];
        for (case, settled_fact, finished, legacy, mains, t, (abandoned, settled)) in table {
            let got = put_away(&settled_fact, finished, legacy, &mains, t);
            let expected = PutAway {
                abandoned,
                settled: settled.map(|at| Settled { at: EpochMs(at) }),
            };
            assert_eq!(got, expected, "{case}");
        }
    }

    /// A matt-board effort is Legacy: never live, Abandoned for good
    /// unless Finished, no environment or main address. New in agent-flow
    /// (ADR 0032).
    #[test]
    fn a_legacy_effort_is_abandoned_for_good_unless_finished() {
        let none = Abandoned {
            at: None,
            main_down_since: None,
        };
        // (merge, moment) → (abandoned, finished at)
        let table = [
            (None, live_at(5), (Some(none.clone()), None)),
            (merged(2), live_at(5), (None, Some(EpochMs(2)))),
            (merged(3), live_at(5), (None, Some(EpochMs(3)))),
            (merged(3), scrubbed(2), (Some(none), None)),
        ];
        for (merge, moment, expected) in table {
            let mut s = sources(&[
                json!(["main", 1, { "verb": "open", "repoRoot": "/home/b/r", "scratchDir": "/home/b/r/s" }]),
                ticket("main", 2, "decision:01", &[]),
            ]);
            if let Entry::Read { read, .. } = &mut s.main.journal[0] {
                read.from = MATT_BOARD_VERSION;
            }
            s.pr.merged = merge;
            let model = model_at(&s, moment);
            let row = model_at(&s, Moment::SettledRow { now: EpochMs(5) });
            assert_eq!(row.moments.len(), 1);
            assert_eq!(row.moments.last(), model.moments.last());
            assert!(model.flags.legacy && !model.live);
            assert_eq!(model.environment, None);
            assert_eq!(main_node(&model).address, None);
            assert!(model.main_line.is_none() && model.next.is_none());
            let got = (model.flags.abandoned, model.flags.finished.map(|f| f.at));
            assert_eq!(got, expected, "{moment:?}");
        }
    }

    /// This device's collapse choice overrides a block's default. Ported
    /// from matt-board's test/seam1/19-replay-collapse.test.ts.
    #[test]
    fn a_collapse_choice_overrides_the_default() {
        // (choice) → (collapsed by default, collapsed)
        let table = [(None, (true, true)), (Some(false), (true, false))];
        for (choice, expected) in table {
            let mut s = sources(&effort_lines());
            if let Some(c) = choice {
                s.display
                    .collapsed
                    .insert(CollapseKey::try_from("decisions").unwrap(), c);
            }
            let d = live(&s, 50).decisions;
            assert_eq!(
                (d.collapsed_by_default, d.collapsed),
                expected,
                "{choice:?}"
            );
        }
    }

    /// The Scrubber's moments span every Record in the one write order, each
    /// with the effort's phase after it, and the merge among them (writer
    /// none, every later moment Finished); the range runs from the open to
    /// now live, to the last write scrubbed. Ported from matt-board's
    /// test/seam1/19-replay-collapse.test.ts and, for the merge moment,
    /// test/seam1/10-finished.test.ts.
    #[test]
    fn moments_span_every_record_with_the_phase_after_each() {
        use EffortPhase::{Build, Decisions, Finished, Research, Ship, Spec};
        let main = Some("main");
        let before: Vec<(u64, Option<&str>, EffortPhase)> = vec![
            (1, main, Research),
            (2, main, Decisions),
            (3, main, Decisions),
            (4, main, Decisions),
            (10, main, Decisions),
            (11, main, Spec),
            (20, main, Build),
            (21, main, Build),
            (22, main, Build),
            (30, main, Build),
        ];
        let unmerged = [before.clone(), vec![(40, main, Ship)]].concat();
        let merged_35 = [before, vec![(35, None, Finished), (40, main, Finished)]].concat();
        // (merge, moment) → (moments, phase, range end)
        let table = [
            (None, live_at(50), (unmerged.clone(), Ship, 50)),
            (None, scrubbed(20), (unmerged, Build, 40)),
            (merged(35), live_at(50), (merged_35.clone(), Finished, 50)),
            (merged(35), scrubbed(34), (merged_35, Build, 40)),
        ];
        for (merge, moment, (moments, phase, end)) in table {
            let mut s = sources(&effort_lines());
            s.pr.merged = merge;
            let model = model_at(&s, moment);
            let got: Vec<(u64, Option<&str>, EffortPhase)> = model
                .moments
                .iter()
                .map(|m| (m.at.0, m.writer.as_ref().map(Writer::as_str), m.phase))
                .collect();
            assert_eq!(got, moments, "{moment:?}");
            assert_eq!(model.phase, phase, "{moment:?}");
            assert_eq!(
                model.range,
                TimeRange {
                    start: EpochMs(1),
                    end: EpochMs(end)
                },
                "{moment:?}"
            );
        }
    }

    /// Main's asks: open ones first, oldest first, then the answered; a
    /// ticket an open ask names waits, and main waits on one that names
    /// none; an answer sent from the Board reads "sent" until main closes
    /// it; on a Finished effort an open ask is left open and stops nothing.
    /// New in agent-flow (ADR 0023, 0028); an ask left open on a Finished
    /// effort is ported from matt-board's test/seam1/10-finished.test.ts.
    #[test]
    fn asks_show_their_status_and_stop_what_they_name() {
        let card =
            json!({ "title": "Which?", "body": "", "options": [{ "letter": "A", "text": "x" }] });
        let lines = [
            open(1),
            ticket("main", 2, "build:04", &[]),
            json!(["main", 3, { "verb": "ask-open", "kind": "fyi", "card": card }]),
            json!(["main", 4, { "verb": "ask-open", "kind": "hard-stop", "ticket": "build:04", "card": card }]),
            json!(["main", 5, { "verb": "ask-open", "kind": "pr", "card": card }]),
            json!(["main", 7, { "verb": "ask-closed", "ask": 3, "via": { "kind": "log", "n": 2 } }]),
        ];
        let answer: AskLogLine = serde_json::from_value(json!({
            "type": "answer", "v": 2, "n": 1, "at": 6, "ask": 1,
            "answer": { "kind": "option", "option": "A" }, "device": "phone"
        }))
        .unwrap();
        type Asks = Vec<(u32, &'static str, bool)>;
        // (merge, moment) → (asks: number, status, left open; B4's phase,
        // B4 needs you, main's ask flag)
        type Expected = (Asks, NodePhase, bool, bool);
        let table: Vec<(Option<MergedFact>, Moment, Expected)> = vec![
            (
                None,
                live_at(10),
                (
                    vec![(1, "sent", false), (2, "open", false), (3, "closed", false)],
                    NodePhase::Waiting,
                    true,
                    true,
                ),
            ),
            (
                None,
                scrubbed(5),
                (
                    vec![(1, "open", false), (2, "open", false), (3, "open", false)],
                    NodePhase::Waiting,
                    true,
                    true,
                ),
            ),
            (
                merged(8),
                live_at(10),
                (
                    vec![(1, "sent", true), (2, "open", true), (3, "closed", false)],
                    NodePhase::ReadyToStart,
                    false,
                    false,
                ),
            ),
        ];
        for (merge, moment, expected) in table {
            let mut s = sources(&lines);
            s.asks = vec![Entry::read(1, answer.clone())];
            s.pr.merged = merge;
            let model = model_at(&s, moment);
            let asks: Asks = model
                .asks
                .iter()
                .map(|a| {
                    let status = match a.status {
                        AskStatus::Open => "open",
                        AskStatus::Sent { .. } => "sent",
                        AskStatus::Closed { .. } => "closed",
                    };
                    (a.ask.get(), status, a.left_open)
                })
                .collect();
            let b4 = node(&model, "build:04");
            let got = (
                asks,
                b4.node.phase,
                b4.node.needs_you,
                main_node(&model).ask_flag,
            );
            assert_eq!(got, expected, "{moment:?}");
        }
    }

    /// A Secret Card's state reads the ask log, and a stored value names the
    /// path store passed; a stored value with no path is refused. New in
    /// agent-flow (ADR 0028, 0030).
    #[test]
    fn a_secret_card_names_the_path_store_passed() {
        let path = AbsPath::try_from("/home/b/.local/state/agent-flow/secrets/e/1").unwrap();
        let stored = json!({ "type": "stored", "v": 2, "n": 1, "at": 3, "ask": 1 });
        let deleted = json!({ "type": "deleted", "v": 2, "n": 2, "at": 4, "ask": 1 });
        // (log lines, path passed, moment) → the secret's state, or the refusal
        type Secret = Result<SecretState, &'static str>;
        let table: Vec<(Vec<Value>, bool, Moment, Secret)> = vec![
            (vec![], false, live_at(9), Ok(SecretState::Empty)),
            (
                vec![stored.clone()],
                true,
                live_at(9),
                Ok(SecretState::Stored {
                    at: EpochMs(3),
                    path: path.clone(),
                }),
            ),
            (
                vec![stored.clone(), deleted.clone()],
                true,
                live_at(9),
                Ok(SecretState::Deleted { at: EpochMs(4) }),
            ),
            (
                vec![stored.clone(), deleted.clone()],
                true,
                scrubbed(3),
                Ok(SecretState::Stored {
                    at: EpochMs(3),
                    path: path.clone(),
                }),
            ),
            (
                vec![stored.clone()],
                false,
                live_at(9),
                Err("effort e-2026-12-12 has no path for ask 1's stored secret"),
            ),
            // Deleted since: its path is still required at the moment it
            // was stored.
            (
                vec![stored, deleted.clone()],
                false,
                scrubbed(3),
                Err("effort e-2026-12-12 has no path for ask 1's stored secret"),
            ),
        ];
        for (log, passed, moment, expected) in table {
            let mut s = sources(&[
                open(1),
                ticket("main", 2, "build:04", &[]),
                json!(["main", 2, { "verb": "ask-open", "kind": "secret", "ticket": "build:04",
                    "card": { "title": "Token?", "body": "", "options": [] } }]),
            ]);
            s.asks = log
                .into_iter()
                .enumerate()
                .map(|(i, l)| {
                    Entry::read(
                        u32::try_from(i).unwrap() + 1,
                        serde_json::from_value(l).unwrap(),
                    )
                })
                .collect();
            if passed {
                s.secret_paths
                    .insert(AskNumber::try_from(1_u32).unwrap(), path.clone());
            }
            let got = compile(&s, None, moment)
                .map(|m| m.asks[0].secret.clone().unwrap())
                .map_err(|e| e.to_string());
            assert_eq!(got, expected.map_err(str::to_owned), "{moment:?}");
        }
    }

    /// The Sub-session count from Records alone: rooms not resolved or
    /// dropped, Orchs whose Group is not all merged, lanes not merged or
    /// cancelled, Reviewers until their archive `detach`; never a helper.
    /// New in agent-flow (ADR 0004, 0030, 0036).
    #[test]
    fn the_sub_session_count_comes_from_records() {
        let crowd = vec![
            open(1),
            ticket("main", 2, "decision:01", &[]),
            ticket("main", 2, "decision:02", &[]),
            grouped(2, "build:05", "orch-a"),
            ticket("main", 2, "build:06", &[]),
            ticket("main", 2, "build:07", &[]),
            attach("main", 3, "room-1", "room", "decision:01"),
            attach("main", 3, "room-2", "room", "decision:02"),
            attach("main", 3, "orch-a", "orch", "build:05"),
            attach("main", 3, "lane-6", "lane", "build:06"),
            attach("main", 3, "lane-7", "lane", "build:07"),
            attach("main", 3, "rev-6", "reviewer", "build:06"),
            attach("main", 3, "helper-6", "helper", "build:06"),
            state("main", 4, "decision:02", "dropped"),
            state("main", 5, "build:07", "cancelled"),
        ];
        let group_merged = vec![
            open(1),
            ticket("main", 2, "decision:01", &[]),
            grouped(2, "build:05", "orch-a"),
            ticket("main", 2, "build:06", &[]),
            attach("main", 3, "room-1", "room", "decision:01"),
            attach("main", 3, "orch-a", "orch", "build:05"),
            attach("main", 3, "lane-6", "lane", "build:06"),
            attach("main", 3, "rev-6", "reviewer", "build:06"),
            detach(6, "rev-6"),
            json!(["main", 7, { "verb": "delegate", "ticket": "build:05", "orch": "orch-a" }]),
            json!(["orch:orch-a", 8, { "verb": "group", "title": "A" }]),
            state("orch:orch-a", 9, "build:05", "merged"),
        ];
        let group_open = [group_merged.clone(), vec![grouped(2, "build:08", "orch-a")]].concat();
        let reviewed = vec![
            open(1),
            ticket("main", 2, "build:06", &[]),
            attach("main", 3, "lane-6", "lane", "build:06"),
            attach("main", 3, "rev-6", "reviewer", "build:06"),
            state("main", 4, "build:06", "merged"),
        ];
        let archived = [reviewed.clone(), vec![detach(5, "rev-6")]].concat();
        let table: Vec<(&str, &[Value], Moment, u32)> = vec![
            (
                "rooms, the Orch, lane 6 and its Reviewer",
                &crowd,
                live_at(9),
                4,
            ),
            ("before the drop and the cancel", &crowd, scrubbed(3), 6),
            (
                "the Group all merged, the Reviewer archived",
                &group_merged,
                live_at(20),
                2,
            ),
            ("a Group member still open", &group_open, live_at(20), 3),
            (
                "a Reviewer after its ticket's merge",
                &reviewed,
                live_at(9),
                1,
            ),
            ("a Reviewer after its archive", &archived, live_at(9), 0),
        ];
        for (row, lines, moment, open) in table {
            let count = model_at(&sources(lines), moment).sub_sessions;
            assert_eq!(count, SubSessionCount { open, cap: 10 }, "{row}");
        }
    }

    /// Live, the drill rows come from the watchdog and main's line counts
    /// the tickets whose rows ask main for an action; scrubbed, each subject
    /// carries the latest recorded row at or before the moment that lists
    /// it, with no age. Ported from matt-board's
    /// test/seam1/47-drill-replays.test.ts and test/seam1/49-live-watch.test.ts.
    #[test]
    fn drill_rows_live_and_scrubbed() {
        let mut lines = effort_lines();
        lines.push(json!(["main", 41, { "verb": "drill", "code": 1, "rows": [
            { "subject": "build:02", "diagnosis": "OWNS-MISSING", "reason": "no owned files" }
        ] }]));
        lines.push(json!(["main", 43, { "verb": "drill", "code": 1, "rows": [
            { "subject": "build:01", "diagnosis": "ACCEPTED-UNMERGED", "reason": "merge it" }
        ] }]));
        let watched: DrillRowView = serde_json::from_value(json!({
            "subject": "build:02", "diagnosis": "DISPATCHABLE", "kind": "ticket", "since": 44,
            "askingSince": 44, "rung": null, "reason": "ready", "queued": null, "stalled": null,
            "action": "launch its lane", "strays": [], "recordedAt": null
        }))
        .unwrap();
        // A row as (recorded at, since).
        type Row = Option<(Option<u64>, Option<u64>)>;
        // moment → (B1's row, B2's row, main waiting (count, oldest))
        type Expected = (Row, Row, Option<(u32, u64)>);
        let table: [(Moment, Expected); 3] = [
            (scrubbed(42), (None, Some((Some(41), None)), None)),
            (
                scrubbed(44),
                (Some((Some(43), None)), Some((Some(41), None)), None),
            ),
            (live_at(50), (None, Some((None, Some(44))), Some((1, 44)))),
        ];
        let project = |row: &Option<DrillRowView>| -> Row {
            row.as_ref()
                .map(|r| (r.recorded_at.map(|a| a.0), r.since.map(|a| a.0)))
        };
        for (moment, expected) in table {
            let mut s = sources(&lines);
            s.watch = Some(WatchFacts {
                rows: vec![watched.clone()],
                alarm: None,
            });
            let model = model_at(&s, moment);
            let waiting = model
                .main_line
                .as_ref()
                .and_then(|l| l.waiting.as_ref())
                .map(|w| (w.count, w.oldest_since.0));
            let got = (
                project(&node(&model, "build:01").drill),
                project(&node(&model, "build:02").drill),
                waiting,
            );
            assert_eq!(got, expected, "{moment:?}");
            if let Some(line) = &model.main_line {
                assert_eq!(line.turn, MainTurn::Unknown);
            }
        }
    }

    /// An effort with no readable open line, or one opened after the moment,
    /// cannot compile, with a one-line reason and its kind; a broken line is
    /// in the model's broken list and breaks main's node. Ported from
    /// matt-board's test/seam1/06-revalidate.test.ts and
    /// test/seam1/03-effort-graph.test.ts ("torn and malformed journal
    /// lines…", "a moment before the effort was opened…").
    #[test]
    fn broken_lines_and_the_open_line() {
        let torn = |line: u32, at: Option<u64>, error: &str| Entry::Broken {
            line,
            error: error.to_owned(),
            at: at.map(EpochMs),
            raw: None,
        };
        // (journal after the good lines, moment) → the refusal and its kind
        type Case = (
            Vec<Value>,
            Vec<Entry<StatusWrite>>,
            Moment,
            (&'static str, RefusalKind),
        );
        let table: Vec<Case> = vec![
            (
                vec![],
                vec![],
                live_at(1),
                (
                    "effort e-2026-12-12 has no open line",
                    RefusalKind::NotFound,
                ),
            ),
            (
                vec![],
                vec![torn(1, None, "not JSON")],
                live_at(1),
                (
                    "effort e-2026-12-12 has no readable open line: main's Status Record, line 1: not JSON",
                    RefusalKind::Internal,
                ),
            ),
            (
                vec![open(1)],
                vec![],
                scrubbed(0),
                (
                    "effort e-2026-12-12 was opened after the moment asked",
                    RefusalKind::Invalid,
                ),
            ),
        ];
        for (good, bad, moment, (error, kind)) in table {
            let mut s = sources(&good);
            s.main.journal.extend(bad);
            let refused = compile(&s, None, moment).unwrap_err();
            assert_eq!(
                (refused.to_string().as_str(), refused.kind()),
                (error, kind)
            );
        }

        let mut s = sources(&[open(1), ticket("main", 2, "decision:01", &[])]);
        s.main
            .journal
            .push(torn(3, Some(3), "not JSON: expected value"));
        let model = live(&s, 5);
        assert_eq!(
            model
                .broken
                .iter()
                .map(|b| b.error.as_str())
                .collect::<Vec<_>>(),
            ["main's Status Record, line 3: not JSON: expected value"]
        );
        assert!(main_node(&model).node.broken.is_some());
    }

    /// Room 04's Send log lines, as the daemon writes them.
    fn send_lines(lines: &[Value]) -> Vec<Entry<SendLogLine>> {
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                Entry::read(
                    u32::try_from(i).unwrap() + 1,
                    serde_json::from_value(l.clone()).unwrap_or_else(|e| panic!("{e}: {l}")),
                )
            })
            .collect()
    }

    /// While room 04 has an outstanding Send of Bernardo's (queued, then
    /// with the room), its node is working with the Send's word, never
    /// "needs you"; the decisions block rolls up working and nothing
    /// Requires attention. Once the room handles it and waits again, it
    /// needs him (ADR 0046; CHIP-17).
    #[test]
    fn an_outstanding_send_is_working_never_needs_you() {
        let room = |extra: Option<Value>| {
            let mut lines = vec![
                open(1),
                ticket("main", 2, "decision:04", &[]),
                json!(["room:04", 3, {
                    "verb": "create", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                    "ticket": "decision:04", "name": "room-4", "kind": "grilling",
                    "resolvedPath": "/home/b/agent-flow/.scratch/e/RESOLVED-04.md"
                }]),
                json!(["room:04", 4, {
                    "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                    "patch": { "status": "waiting", "cards": [{ "id": "1", "round": 1, "title": "Q?" }] }
                }]),
            ];
            lines.extend(extra);
            sources(&lines)
        };
        let send = json!({ "type": "send", "v": 2, "n": 1, "at": 10,
            "address": { "harness": "claude-t3", "threadId": "t-r4" },
            "actions": [{ "kind": "defer", "card": "1" }] });
        let delivered = json!({ "type": "delivered", "v": 2, "n": 1, "at": 11 });
        let handled = json!(["room:04", 20, {
            "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-r4" },
            "patch": { "handled": 1 }
        }]);
        // (case, room's extra line, Send log, the node's phase, its state
        // text, the decisions block, how many items Require attention)
        type Row = (
            &'static str,
            Option<Value>,
            Vec<Value>,
            NodePhase,
            &'static str,
            usize,
        );
        let table: [Row; 4] = [
            ("no Send", None, vec![], NodePhase::Waiting, "needs you", 1),
            (
                "queued",
                None,
                vec![send.clone()],
                NodePhase::Working,
                "Send queued",
                0,
            ),
            (
                "with the room",
                None,
                vec![send.clone(), delivered.clone()],
                NodePhase::Working,
                "with the room",
                0,
            ),
            (
                "handled",
                Some(handled),
                vec![send, delivered],
                NodePhase::Waiting,
                "needs you",
                1,
            ),
        ];
        for (case, extra, log, phase, text, attention) in table {
            let mut s = room(extra);
            s.rooms[0].sends = send_lines(&log);
            let model = live(&s, 30);
            let n = node(&model, "decision:04");
            assert_eq!(
                (
                    n.node.phase,
                    n.node.state_text.as_str(),
                    n.node.needs_you,
                    model.decisions.state,
                    model.attention.len(),
                ),
                (
                    phase,
                    text,
                    phase == NodePhase::Waiting,
                    Some(phase),
                    attention
                ),
                "{case}"
            );
        }
    }

    /// The room view: the folded Record, its status line, the strip; an
    /// unknown room is refused. Ported from matt-board's
    /// test/seam1/05-rooms.test.ts and test/seam1/07-send.test.ts.
    #[test]
    fn the_room_view() {
        let s = sources(&[
            open(1),
            ticket("main", 2, "decision:04", &[]),
            ticket("main", 2, "decision:05", &["decision:04"]),
            json!(["room:04", 3, {
                "verb": "create", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": "decision:04", "name": "room-4", "kind": "grilling", "type": "domain",
                "resolvedPath": "/home/b/agent-flow/.scratch/e/RESOLVED-04.md"
            }]),
            json!(["room:04", 4, {
                "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "patch": { "status": "waiting", "cards": [{ "id": "1", "round": 1, "title": "Q?" }] }
            }]),
        ]);
        // (label, waiting with handled, Cards, unblocks, the strip's phase)
        type View = (String, Option<u32>, Option<usize>, Vec<String>, NodePhase);
        let table: [(&str, Result<View, &str>); 2] = [
            (
                "04",
                Ok((
                    "04".to_owned(),
                    Some(0),
                    Some(1),
                    vec!["05".to_owned()],
                    NodePhase::Waiting,
                )),
            ),
            ("09", Err("effort e-2026-12-12 has no room 09")),
        ];
        for (room, expected) in table {
            let got = compile_room(
                &s,
                &RoomNumber::try_from(room).unwrap(),
                &StagedSet::default(),
                None,
                EpochMs(9),
                &[],
            )
            .map(|v| {
                (
                    v.label.clone(),
                    match v.status {
                        Some(RoomStatusView::Waiting { handled, .. }) => Some(handled),
                        _ => None,
                    },
                    v.record.as_ref().map(|r| r.cards.len()),
                    v.strip.unblocks.iter().map(|t| t.label.clone()).collect(),
                    v.strip.ticket.phase,
                )
            })
            .map_err(|e| e.to_string());
            assert_eq!(got, expected.map_err(str::to_owned), "room {room}");
        }
        let model = live(&s, 9);
        let room = &model.rooms[0];
        assert_eq!(
            (room.status, room.read_only),
            (Some(RoomStatus::Waiting), None)
        );
        assert_eq!(node(&model, "decision:04").node.phase, NodePhase::Waiting);
    }

    /// The strip's count is every other item; its jump goes only to an item
    /// answered on the Board, this effort's first (ADR 0007). Ported from
    /// matt-board's test/seam2/24-room-context.spec.ts ("the jump skips
    /// terminal-only items and prefers the same effort").
    #[test]
    fn the_strip_jump_skips_items_answered_in_t3_and_prefers_this_effort() {
        let s = sources(&[
            open(1),
            ticket("main", 2, "decision:04", &[]),
            json!(["room:04", 3, {
                "verb": "create", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "ticket": "decision:04", "name": "room-4", "kind": "grilling",
                "resolvedPath": "/home/b/agent-flow/.scratch/e/RESOLVED-04.md"
            }]),
            json!(["room:04", 4, {
                "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "patch": { "status": "waiting", "cards": [{ "id": "1", "round": 1, "title": "Q?" }] }
            }]),
        ]);
        // An item `id` of `effort`, waiting since `since`, answered on the Board or in T3.
        let item = |id: &str, effort: &str, since: u64, board: bool| -> AttentionItem {
            let subject = if board {
                json!({ "kind": "ask", "ask": 1, "askKind": "hard-stop", "ticket": null, "title": null })
            } else {
                json!({ "kind": "prompt", "thread": { "role": null, "name": null, "ticket": null,
                    "thread": "t-main", "t3": null } })
            };
            serde_json::from_value(json!({
                "id": id, "effort": effort, "effortTitle": effort, "since": since,
                "where": if board { "board" } else { "t3" }, "subject": subject
            }))
            .unwrap()
        };
        let here = "e-2026-12-12";
        let other = "o-2026-12-12";
        // (the Environment's items, oldest first) → (the count, the jump's id)
        type Row<'a> = (Vec<AttentionItem>, (u32, Option<&'a str>));
        let table: [Row<'_>; 5] = [
            (
                vec![
                    item("other-board", other, 1, true),
                    item("here-t3", here, 2, false),
                    item("here-board", here, 3, true),
                ],
                (3, Some("here-board")),
            ),
            (
                vec![
                    item("here-t3", here, 1, false),
                    item("other-board", other, 2, true),
                ],
                (2, Some("other-board")),
            ),
            (
                vec![
                    item("other-t3", other, 1, false),
                    item("here-t3", here, 2, false),
                ],
                (2, None),
            ),
            (
                vec![item("other-board", other, 1, true)],
                (1, Some("other-board")),
            ),
            (vec![], (0, None)),
        ];
        for (items, expected) in table {
            let v = compile_room(
                &s,
                &RoomNumber::try_from("04").unwrap(),
                &StagedSet::default(),
                None,
                EpochMs(9),
                &items,
            )
            .unwrap();
            let got = (
                v.strip.attention_count,
                v.strip.jump.as_ref().map(|j| j.id.as_str()),
            );
            assert_eq!(got, expected, "{items:?}");
        }
    }

    // -- The Ticket type, the room's kind and the last worker (ADR 0049) ------

    /// A decision ticket header with its free-text Type line.
    fn typed(at: u64, id: &str, line: Option<&str>) -> Value {
        json!(["main", at, {
            "verb": "ticket", "path": format!("/home/b/agent-flow/.scratch/e/issues/{id}.md"),
            "id": id, "title": format!("Ticket {id}"), "type": line, "blockers": []
        }])
    }

    /// Room `nn`'s `create`, of `kind`, with `room_type` when it names one.
    fn room_create(at: u64, nn: &str, kind: &str, room_type: Option<&str>) -> Value {
        let mut op = json!({
            "verb": "create", "address": { "harness": "claude-t3", "threadId": format!("t-r{nn}") },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": format!("decision:{nn}"), "name": format!("room-{nn}"), "kind": kind,
            "resolvedPath": format!("/home/b/agent-flow/.scratch/e/RESOLVED-{nn}.md")
        });
        if let Some(t) = room_type {
            op["type"] = json!(t);
        }
        json!([format!("room:{nn}"), at, op])
    }

    /// The node's Ticket type and room kind: the room's Record once the
    /// room exists (an old room with no type gives none, whatever the
    /// header says), else the header's Type line in the forms
    /// `<kind> (<type>)` and `research`, build for every build ticket, none
    /// for a line that reads as neither (ADR 0049).
    #[test]
    fn the_ticket_type_comes_from_the_room_then_the_header_and_build_for_a_build_ticket() {
        use agent_flow_schema::vocab::{RoomKind, TicketType};
        let s = sources(&[
            open(1),
            typed(2, "decision:01", Some("grilling (technical)")),
            typed(2, "decision:02", Some("prototype (experience)")),
            typed(2, "decision:03", Some("research")),
            typed(2, "decision:04", Some("grilling (domain)")),
            typed(2, "decision:05", Some("prototype (experience)")),
            typed(2, "decision:06", Some("grilling")),
            typed(2, "decision:07", Some("a chat about colours")),
            typed(2, "decision:08", None),
            typed(2, "build:01", None),
            typed(2, "build:02", Some("research")),
            // Room 04 decides something else than its header said: its Record wins.
            room_create(3, "04", "prototype", Some("experience")),
            // Room 05 is an old room whose Record names no type.
            room_create(3, "05", "grilling", None),
        ]);
        let m = live(&s, 9);
        let got: Vec<(&str, Option<TicketType>, Option<RoomKind>)> = [
            "decision:01",
            "decision:02",
            "decision:03",
            "decision:04",
            "decision:05",
            "decision:06",
            "decision:07",
            "decision:08",
            "build:01",
            "build:02",
        ]
        .into_iter()
        .map(|id| {
            let n = node(&m, id);
            (id, n.type_badge, n.room_kind)
        })
        .collect();
        assert_eq!(
            got,
            [
                (
                    "decision:01",
                    Some(TicketType::Technical),
                    Some(RoomKind::Grilling)
                ),
                (
                    "decision:02",
                    Some(TicketType::Experience),
                    Some(RoomKind::Prototype)
                ),
                ("decision:03", Some(TicketType::Research), None),
                (
                    "decision:04",
                    Some(TicketType::Experience),
                    Some(RoomKind::Prototype)
                ),
                ("decision:05", None, Some(RoomKind::Grilling)),
                ("decision:06", None, Some(RoomKind::Grilling)),
                ("decision:07", None, None),
                ("decision:08", None, None),
                ("build:01", Some(TicketType::Build), None),
                ("build:02", Some(TicketType::Build), None),
            ]
        );
        // The free-text line stays served as written (API-7: additive only).
        assert_eq!(
            node(&m, "decision:01")
                .ticket_type
                .as_ref()
                .map(Line::as_str),
            Some("grilling (technical)")
        );
    }

    /// The agent that did the work is the last room or lane among the
    /// ticket's past agents, or a research ticket's last helper; never a
    /// past Reviewer, nor a helper on any other ticket (ADR 0049).
    #[test]
    fn the_last_worker_is_the_last_room_lane_or_research_agent_among_the_past_agents() {
        let base = [
            open(1),
            typed(2, "decision:01", Some("grilling (technical)")),
            typed(2, "decision:02", Some("research")),
            typed(2, "build:01", None),
        ];
        let table: Vec<(Vec<Value>, [Option<&str>; 3])> = vec![
            // Nobody detached yet: none, even with agents attached.
            (
                vec![
                    attach("main", 3, "Room-01", "room", "decision:01"),
                    attach("main", 3, "Lane-B1", "lane", "build:01"),
                ],
                [None, None, None],
            ),
            // A resolved room, a merged lane: each its own.
            (
                vec![
                    attach("main", 3, "Room-01", "room", "decision:01"),
                    attach("main", 3, "Helper-01", "helper", "decision:01"),
                    attach("main", 3, "Lane-B1", "lane", "build:01"),
                    attach("main", 4, "Reviewer-B1", "reviewer", "build:01"),
                    state("main", 5, "decision:01", "resolved"),
                    detach(6, "Reviewer-B1"),
                    state("main", 7, "build:01", "merged"),
                ],
                [Some("Room-01"), None, Some("Lane-B1")],
            ),
            // A re-launched lane: the later one; the Reviewer detached after
            // it never counts, nor a helper on a build ticket.
            (
                vec![
                    attach("main", 3, "Lane-B1", "lane", "build:01"),
                    detach(4, "Lane-B1"),
                    attach("main", 5, "Lane-B1b", "lane", "build:01"),
                    attach("main", 6, "Helper-B1", "helper", "build:01"),
                    attach("main", 6, "Reviewer-B1", "reviewer", "build:01"),
                    state("main", 7, "build:01", "merged"),
                    detach(8, "Helper-B1"),
                    detach(8, "Reviewer-B1"),
                ],
                [None, None, Some("Lane-B1b")],
            ),
            // A research ticket's helper is its research agent.
            (
                vec![
                    attach("main", 3, "Research-02", "helper", "decision:02"),
                    state("main", 4, "decision:02", "claimed"),
                    state("main", 5, "decision:02", "resolved"),
                ],
                [None, Some("Research-02"), None],
            ),
            // Only a helper on a decision ticket that is not research: none.
            (
                vec![
                    attach("main", 3, "Helper-01", "helper", "decision:01"),
                    detach(4, "Helper-01"),
                ],
                [None, None, None],
            ),
        ];
        for (lines, expected) in table {
            let all: Vec<Value> = base.iter().cloned().chain(lines.clone()).collect();
            let m = live(&sources(&all), 99);
            let got = ["decision:01", "decision:02", "build:01"].map(|id| {
                node(&m, id)
                    .last_worker
                    .as_ref()
                    .map(|a| a.name.as_str().to_owned())
            });
            let got: Vec<Option<&str>> = got.iter().map(Option::as_deref).collect();
            assert_eq!(got, expected, "{lines:?}");
        }
        // The last worker carries what the node draws: its model and the
        // Sub-session's bubble.
        let all: Vec<Value> = base
            .iter()
            .cloned()
            .chain([
                attach("main", 3, "Lane-B1", "lane", "build:01"),
                state("main", 4, "build:01", "merged"),
            ])
            .collect();
        let m = live(&sources(&all), 99);
        let worker = node(&m, "build:01").last_worker.clone().unwrap();
        assert_eq!(
            (
                worker.role,
                worker.sub_session,
                worker.agent.map(|a| a.model.as_str().to_owned())
            ),
            (AgentRole::Lane, true, Some("gpt-6.2-sol".to_owned()))
        );
    }

    /// The agent a ticket's node leads with (ADR 0049): its room or lane, or
    /// a research ticket's helper, while one is attached; else its last
    /// worker, marked past; else none. A Reviewer or another helper never
    /// leads.
    #[test]
    fn the_lead_agent_is_the_live_worker_else_the_last_worker_marked_past() {
        let base = [
            open(1),
            typed(2, "decision:01", Some("grilling (technical)")),
            typed(2, "decision:02", Some("research")),
            typed(2, "build:01", None),
        ];
        type Lead = Option<(&'static str, bool)>;
        let table: Vec<(Vec<Value>, [Lead; 3])> = vec![
            (vec![], [None, None, None]),
            // Live: the room (beside its helper), the lane (beside its
            // Reviewer), a research ticket's helper.
            (
                vec![
                    attach("main", 3, "Helper-01", "helper", "decision:01"),
                    attach("main", 4, "Room-01", "room", "decision:01"),
                    attach("main", 3, "Research-02", "helper", "decision:02"),
                    attach("main", 3, "Reviewer-B1", "reviewer", "build:01"),
                    attach("main", 4, "Lane-B1", "lane", "build:01"),
                ],
                [
                    Some(("Room-01", false)),
                    Some(("Research-02", false)),
                    Some(("Lane-B1", false)),
                ],
            ),
            // A helper or a Reviewer alone never leads.
            (
                vec![
                    attach("main", 3, "Helper-01", "helper", "decision:01"),
                    attach("main", 3, "Reviewer-B1", "reviewer", "build:01"),
                ],
                [None, None, None],
            ),
            // A re-launched research helper leads over the one it replaced.
            (
                vec![
                    attach("main", 3, "Research-02", "helper", "decision:02"),
                    detach(4, "Research-02"),
                    attach("main", 5, "Research-02b", "helper", "decision:02"),
                ],
                [None, Some(("Research-02b", false)), None],
            ),
            // Closed: the last worker, past, even with its Reviewer still on.
            (
                vec![
                    attach("main", 3, "Room-01", "room", "decision:01"),
                    attach("main", 3, "Lane-B1", "lane", "build:01"),
                    attach("main", 4, "Reviewer-B1", "reviewer", "build:01"),
                    state("main", 5, "decision:01", "resolved"),
                    state("main", 5, "build:01", "merged"),
                ],
                [Some(("Room-01", true)), None, Some(("Lane-B1", true))],
            ),
        ];
        for (lines, expected) in table {
            let all: Vec<Value> = base.iter().cloned().chain(lines.clone()).collect();
            let m = live(&sources(&all), 99);
            let got = ["decision:01", "decision:02", "build:01"].map(|id| {
                node(&m, id)
                    .lead
                    .as_ref()
                    .map(|l| (l.agent.name.as_str().to_owned(), l.past))
            });
            let got: Vec<Option<(&str, bool)>> = got
                .iter()
                .map(|l| l.as_ref().map(|(n, p)| (n.as_str(), *p)))
                .collect();
            assert_eq!(got, expected, "{lines:?}");
        }
    }

    // -- The Scrubber's moments in linear time (ticket 50) -------------------

    /// The Scrubber's moments as the compile replayed them before ticket 50:
    /// every write applied to the Records, the whole set cloned, and
    /// [`effort_phase`] read again. The reference the linear fold must equal,
    /// write for write.
    fn moments_by_replay(sources: &Sources, merged: Option<&MergedFact>) -> Vec<EffortMoment> {
        enum Apply<'a> {
            Status(usize, &'a StatusWrite),
            Room(usize, &'a RoomWrite),
            Broken(usize, BrokenLine),
            Nothing,
        }
        let mut writes: Vec<(EpochMs, Writer, u32, Apply<'_>)> = Vec::new();
        let status: Vec<&StatusSource> = sources.status_sources().collect();
        for (i, s) in status.iter().enumerate() {
            for e in &s.journal {
                match e {
                    Entry::Read { line, read } => {
                        writes.push((
                            read.write.at,
                            s.writer.clone(),
                            *line,
                            Apply::Status(i, &read.write),
                        ));
                    }
                    Entry::Broken {
                        line,
                        error,
                        at: Some(at),
                        ..
                    } => writes.push((
                        *at,
                        s.writer.clone(),
                        *line,
                        Apply::Broken(
                            i,
                            BrokenLine {
                                line: *line,
                                error: error.clone(),
                                at: Some(*at),
                            },
                        ),
                    )),
                    Entry::Broken { at: None, .. } => {}
                }
            }
        }
        for (i, r) in sources.rooms.iter().enumerate() {
            let writer = Writer::room(&r.room);
            for e in &r.record {
                match e {
                    Entry::Read { line, read } => {
                        writes.push((
                            read.write.at,
                            writer.clone(),
                            *line,
                            Apply::Room(i, &read.write),
                        ));
                    }
                    Entry::Broken {
                        line, at: Some(at), ..
                    } => {
                        writes.push((*at, writer.clone(), *line, Apply::Nothing));
                    }
                    Entry::Broken { at: None, .. } => {}
                }
            }
        }
        writes.sort_by(|a, b| {
            compare_writes(
                WriteKey {
                    at: a.0,
                    writer: &a.1,
                    seq: a.2,
                },
                WriteKey {
                    at: b.0,
                    writer: &b.1,
                    seq: b.2,
                },
            )
        });
        let mut records: Vec<FoldedStatus> = status
            .iter()
            .map(|s| FoldedStatus::empty(sources.effort.clone(), s.writer.clone()))
            .collect();
        let mut rooms: Vec<FoldedRoom> = sources
            .rooms
            .iter()
            .map(|r| FoldedRoom::empty(sources.effort.clone(), r.room.clone()))
            .collect();
        let mut broken: Vec<BrokenStatusLine> = Vec::new();
        let mut moments = Vec::new();
        for (at, writer, number, apply) in writes {
            match apply {
                Apply::Status(i, write) => {
                    if let Some(record) = records.get_mut(i)
                        && let Err(refused) = apply_status_write(record, write)
                        && let Some(source) = status.get(i)
                    {
                        let line = BrokenLine {
                            line: number,
                            error: refused.to_string(),
                            at: Some(at),
                        };
                        broken.push(broken_status_line(source, &line, at));
                    }
                }
                Apply::Room(i, write) => {
                    if let Some(room) = rooms.get_mut(i) {
                        let _ = apply_room_write(room, write);
                    }
                }
                Apply::Broken(i, line) => {
                    if let Some(source) = status.get(i) {
                        broken.push(broken_status_line(source, &line, at));
                    }
                }
                Apply::Nothing => {}
            }
            let set = match records.split_first() {
                Some((main, orchs)) => RecordSet::new(main.clone(), orchs.to_vec()),
                None => continue,
            };
            let room_tickets: BTreeSet<TicketId> = rooms
                .iter()
                .filter(|r| r.record.is_some())
                .map(FoldedRoom::ticket)
                .collect();
            moments.push(EffortMoment {
                at,
                writer: Some(writer),
                phase: effort_phase(&set, &room_tickets, &broken),
            });
        }
        let Some(merged) = merged else {
            return moments;
        };
        let mut out: Vec<EffortMoment> = moments
            .iter()
            .filter(|m| m.at <= merged.at)
            .cloned()
            .collect();
        out.push(EffortMoment {
            at: merged.at,
            writer: None,
            phase: EffortPhase::Finished,
        });
        out.extend(
            moments
                .into_iter()
                .filter(|m| m.at > merged.at)
                .map(|m| EffortMoment {
                    phase: EffortPhase::Finished,
                    ..m
                }),
        );
        out
    }

    /// A seeded xorshift, so a generated table is the same on every run.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % u64::try_from(n).unwrap()).unwrap()
        }
    }

    /// A line that is no write: torn, its stamp read or not, a ticket
    /// header when `header` names one.
    fn torn(line: usize, at: Option<u64>, header: Option<&str>) -> Entry<StatusWrite> {
        Entry::Broken {
            line: u32::try_from(line).unwrap(),
            error: "not a write".to_owned(),
            at: at.map(EpochMs),
            raw: header.map(|id| json!({ "op": { "verb": "ticket", "id": id, "title": "torn" } })),
        }
    }

    /// An effort of `writes` random writes from `dice`: main's and two
    /// Orchs' headers, delegations, sound and unsound state claims, research
    /// and typed decision tickets, rooms, the PR, writes at the same stamp,
    /// writes the Record refuses, and torn lines, read or stamped.
    fn random_effort(dice: &mut Dice, writes: usize) -> Sources {
        let mut lines = vec![open(1)];
        let mut at = 1;
        let mut torn_lines: Vec<(usize, Option<u64>, Option<String>)> = Vec::new();
        let orchs = ["orch:orch-a", "orch:orch-b"];
        // An Orch whose Record opens with no `group` has its writes refused.
        for orch in orchs {
            if dice.roll(4) > 0 {
                lines.push(json!([orch, 1, { "verb": "group", "title": "A" }]));
            }
        }
        for _ in 0..writes {
            at += [0, 0, 1, 1, 2, 5][dice.roll(6)];
            let n = 1 + dice.roll(4);
            let decision = format!("decision:{n:02}");
            let build = format!("build:{n:02}");
            let orch = orchs[dice.roll(2)];
            let line = match dice.roll(15) {
                0 => typed(
                    at,
                    &decision,
                    [None, Some("research"), Some("grilling (domain)")][dice.roll(3)],
                ),
                1 if dice.roll(3) == 0 => ticket("main", at, &build, &[]),
                2 if dice.roll(3) == 0 => grouped(at, &build, orch.trim_start_matches("orch:")),
                3 => ticket(orch, at, &build, &[]),
                4 => {
                    json!(["main", at, { "verb": "delegate", "ticket": build, "orch": orch.trim_start_matches("orch:") }])
                }
                5 => state(
                    "main",
                    at,
                    &decision,
                    ["claimed", "resolved", "dropped", "open"][dice.roll(4)],
                ),
                6 => state(
                    ["main", orch][dice.roll(2)],
                    at,
                    &build,
                    ["working", "merged", "cancelled"][dice.roll(3)],
                ),
                7 if dice.roll(6) == 0 => {
                    json!(["main", at, { "verb": "pr-open", "url": "https://github.com/o/r/pull/7" }])
                }
                8 => room_create(at, &format!("{n:02}"), "grilling", None),
                9 => {
                    let header = (dice.roll(2) == 0)
                        .then(|| [decision.clone(), build.clone()][dice.roll(2)].clone());
                    torn_lines.push((dice.roll(3), (dice.roll(4) > 0).then_some(at), header));
                    continue;
                }
                10 => state(orch, at, &decision, "resolved"),
                _ => json!(["main", at, { "verb": "next", "line": "on" }]),
            };
            lines.push(line);
        }
        let mut s = sources(&lines);
        for (journal, at, header) in torn_lines {
            let journal = match journal {
                0 => &mut s.main.journal,
                k => match s.orchs.get_mut(k - 1) {
                    Some(o) => &mut o.journal,
                    None => &mut s.main.journal,
                },
            };
            let line = journal.len() + 1;
            journal.push(torn(line, at, header.as_deref()));
        }
        // The Records are read by the Orchs' names, whatever their order here.
        if dice.roll(2) == 0 {
            s.orchs.reverse();
        }
        if let Some(room) = s.rooms.first_mut() {
            let line = u32::try_from(room.record.len()).unwrap() + 1;
            room.record.push(Entry::Broken {
                line,
                error: "torn".to_owned(),
                at: Some(EpochMs(at)),
                raw: None,
            });
        }
        s
    }

    /// The moments the compile keeps equal the replay of every write, write
    /// for write: over the effort the Scrubber's table reads, and over a
    /// generated table of efforts that move through research, decisions,
    /// spec, build and ship with Orchs, unsound claims, rooms and torn lines,
    /// merged or not. New in agent-flow (ticket 50).
    #[test]
    fn the_moments_equal_a_replay_of_every_write() {
        let mut dice = Dice(0x5eed_0050);
        let mut efforts = vec![sources(&effort_lines())];
        for n in 0..300 {
            efforts.push(random_effort(&mut dice, 5 + n % 60));
        }
        let mut phases = BTreeSet::new();
        for (n, s) in efforts.iter().enumerate() {
            for merge in [None, merged(30)] {
                let got = moments_of(s, merge.as_ref(), None);
                assert_eq!(
                    got,
                    moments_by_replay(s, merge.as_ref()),
                    "effort {n}, merged {merge:?}"
                );
                phases.extend(got.iter().map(|m| format!("{:?}", m.phase)));
            }
        }
        // The table reaches every phase.
        assert_eq!(phases.len(), 6, "{phases:?}");
    }

    /// A live model moved to a later moment is the one compiled then: its
    /// clock moves nothing but its moment and its range's end, whatever T3
    /// says of its main, Finished, abandoned or neither. New in agent-flow
    /// (ticket 53).
    #[test]
    fn a_live_model_moved_to_a_later_moment_is_the_one_compiled_then() {
        let facts = |answers: bool, threads: Value| -> T3Facts {
            serde_json::from_value(json!({
                "at": 40, "answers": answers, "silentSince": (!answers).then_some(35),
                "began": 2, "t3Version": "0.1.16", "threads": threads, "openaiLanes": 0
            }))
            .unwrap()
        };
        let read = [
            None,
            Some(facts(true, json!([]))),
            Some(facts(false, json!([]))),
        ];
        let mut dice = Dice(0x5eed_0053);
        let mut efforts = vec![sources(&effort_lines())];
        for n in 0..60 {
            let mut s = random_effort(&mut dice, 5 + n);
            match n % 4 {
                0 => s.pr.merged = merged(30),
                1 => {
                    s.settled.abandoned = Some(Abandoned {
                        at: Some(EpochMs(30)),
                        main_down_since: None,
                    });
                }
                _ => {}
            }
            efforts.push(s);
        }
        for (n, s) in efforts.iter().enumerate() {
            for facts in &read {
                // From before the last write to far past it.
                for (then, now) in [(2, 1_000), (1_000, 1_001), (1_000, 90_000_000)] {
                    let compiled = |now| {
                        let at = Moment::Live { now: EpochMs(now) };
                        compile(s, facts.as_ref(), at).unwrap()
                    };
                    let mut moved = compiled(then);
                    move_to(&mut moved, EpochMs(now));
                    assert_eq!(moved, compiled(now), "effort {n}, {then} to {now}");
                }
            }
        }
    }

    /// A thread's work moves no model: a tool call or a reply changes its
    /// item count, its steps and its last message, which no compile reads
    /// (the daemon keeps a model across them). The one thing read of them is
    /// since when a prompt with no time of its own has waited. New in
    /// agent-flow (ticket 53).
    #[test]
    fn a_threads_work_moves_no_model() {
        let facts = |state: &Value, work: &Value| -> T3Facts {
            let mut thread = json!({
                "thread": "t-main", "parent": null, "agent": null, "run": "running",
                "runSince": 20, "firstSeen": 3, "archived": false, "archivedSince": null,
                "failure": null, "pendingRuntimeRequest": false, "pendingSince": null,
                "steps": [], "itemCount": 3, "itemCountSince": 21, "lastReply": null,
                "lastAssistantAt": null, "t3": null
            });
            for fields in [state, work] {
                for (key, value) in fields.as_object().unwrap() {
                    thread[key] = value.clone();
                }
            }
            serde_json::from_value(json!({
                "at": 40, "answers": true, "silentSince": null, "began": 2,
                "t3Version": null, "threads": [thread], "openaiLanes": 0
            }))
            .unwrap()
        };
        let s = sources(&effort_lines());
        let model = |state: &Value, work: &Value| {
            let at = Moment::Live { now: EpochMs(50) };
            compile(&s, Some(&facts(state, work)), at).unwrap()
        };
        let work = json!({ "itemCount": 9, "itemCountSince": 39, "lastAssistantAt": 38,
            "lastReply": "ready", "steps": [{ "kind": "command", "since": 30 }] });
        // (a thread's state, whether its work moves the model)
        let table = [
            (json!({}), false),
            (json!({ "run": "idle" }), false),
            (json!({ "run": "failed", "failure": "api-error" }), false),
            (json!({ "archived": true, "archivedSince": 30 }), false),
            (
                json!({ "pendingRuntimeRequest": true, "pendingSince": 25 }),
                false,
            ),
            (json!({ "pendingRuntimeRequest": true }), true),
        ];
        let rest = model(&json!({}), &json!({}));
        assert!(rest.liveness.as_ref().is_some_and(|l| l.linked));
        for (state, moves) in table {
            let still = model(&state, &json!({}));
            assert_eq!(model(&state, &work) != still, moves, "{state}");
        }
    }

    /// An effort of the White-label's weight (investigation 50: 1 307
    /// writes, 387 ticket headers, a 2 MB Status Record): four decision
    /// tickets with a room each and four research ones, then build tickets
    /// whose headers main records three times with 40 owned paths each, a
    /// third of them delegated to an Orch, each with its lane's attach, its
    /// states, its detach and main's next line, and the PR.
    fn white_label() -> Sources {
        const TICKETS: usize = 129;
        let mut lines = vec![open(1)];
        let mut at = 1;
        let mut next = || {
            at += 1;
            at
        };
        let mut room_lines = Vec::new();
        for n in 1..=8 {
            let id = format!("decision:{n:02}");
            let line = if n <= 4 { None } else { Some("research") };
            lines.push(typed(next(), &id, line));
            lines.push(state("main", next(), &id, "claimed"));
        }
        for n in 1..=4 {
            let nn = format!("{n:02}");
            lines.push(attach(
                "main",
                next(),
                &format!("room-{nn}"),
                "room",
                &format!("decision:{nn}"),
            ));
            room_lines.push(room_create(next(), &nn, "grilling", Some("domain")));
            for round in 1..=10 {
                room_lines.push(json!([format!("room:{nn}"), next(), {
                    "verb": "patch", "address": { "harness": "claude-t3", "threadId": format!("t-r{nn}") },
                    "patch": { "status": "waiting", "cards": [{ "id": format!("{round}.1"), "round": round,
                        "title": format!("Question {round} of room {nn}"), "body": "Why it matters. ".repeat(20) }] }
                }]));
            }
        }
        for n in 1..=8 {
            lines.push(state(
                "main",
                next(),
                &format!("decision:{n:02}"),
                "resolved",
            ));
        }
        let header = |at: u64, n: usize, rewrite: usize| {
            let owns: Vec<String> = (0..40)
                .map(|k| format!("packages/backend/src/modules/area-{rewrite}/bounded-contexts/context-{n:03}-{k:02}/domain/"))
                .collect();
            let mut op = json!({
                "verb": "ticket", "path": format!("/home/b/agent-flow/.scratch/e/build-issues/{n:03}.md"),
                "id": format!("build:{n:02}"), "title": format!("Ticket {n}, with a title of a real one's length"),
                "type": null, "blockers": if n > 1 { vec![format!("build:{:02}", n - 1)] } else { vec![] },
                "owns": owns
            });
            if n.is_multiple_of(3) {
                op["group"] = json!("orch-a");
            }
            json!(["main", at, op])
        };
        for n in 1..=TICKETS {
            lines.push(header(next(), n, 0));
        }
        lines.push(json!(["orch:orch-a", next(), { "verb": "group", "title": "A" }]));
        for n in 1..=TICKETS {
            let id = format!("build:{n:02}");
            let owner = if n.is_multiple_of(3) {
                lines.push(
                    json!(["main", next(), { "verb": "delegate", "ticket": id, "orch": "orch-a" }]),
                );
                "orch:orch-a"
            } else {
                "main"
            };
            let lane = format!("lane-{n:03}");
            lines.push(attach(owner, next(), &lane, "lane", &id));
            lines.push(header(next(), n, 1));
            for st in ["working", "ready", "accepted"] {
                lines.push(state(owner, next(), &id, st));
            }
            lines.push(header(next(), n, 2));
            lines.push(state(owner, next(), &id, "merged"));
            lines.push(json!([owner, next(), { "verb": "detach", "name": lane }]));
            lines.push(json!(["main", next(), { "verb": "next", "line": format!("after {id}") }]));
        }
        lines.push(
            json!(["main", next(), { "verb": "pr-open", "url": "https://github.com/o/r/pull/7" }]),
        );
        lines.extend(room_lines);
        sources(&lines)
    }

    /// The moments of an effort of the White-label's weight equal the
    /// replay's, and its compile takes at most 50 ms in a release build:
    /// the replay cost 0.7 to 1 s of a 0.8 s compile (investigation 50).
    /// New in agent-flow (ticket 50).
    #[test]
    fn an_effort_of_real_weight_compiles_its_moments_in_linear_time() {
        let s = white_label();
        let writes = s.status_sources().map(|r| r.journal.len()).sum::<usize>()
            + s.rooms.iter().map(|r| r.record.len()).sum::<usize>();
        let headers = s
            .status_sources()
            .flat_map(|r| &r.journal)
            .filter(|e| match e {
                Entry::Read { read, .. } => match &read.write.op {
                    StatusOp::Ticket(t) => t.owns.as_ref().is_some_and(|owns| owns.len() == 40),
                    _ => false,
                },
                Entry::Broken { .. } => false,
            })
            .count();
        assert!(
            writes >= 1_300 && headers >= 380,
            "{writes} writes, {headers} headers of 40 owned paths"
        );
        assert_eq!(s.rooms.len(), 4);
        let replayed = moments_by_replay(&s, None);
        assert_eq!(moments_of(&s, None, None), replayed);
        let phases: BTreeSet<String> = replayed.iter().map(|m| format!("{:?}", m.phase)).collect();
        assert_eq!(phases.len(), 5, "{phases:?}");
        let mut times: Vec<std::time::Duration> = (0..5)
            .map(|_| {
                let started = std::time::Instant::now();
                let model = live(&s, 1_000_000);
                let took = started.elapsed();
                assert_eq!(model.moments.len(), replayed.len());
                assert_eq!(model.broken, []);
                took
            })
            .collect();
        times.sort();
        let median = times[2];
        // The 50 ms is a release figure, as RS-9's budget is.
        if !cfg!(debug_assertions) {
            assert!(median <= std::time::Duration::from_millis(50), "{times:?}");
        }
    }
}
