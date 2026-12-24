//! The Status Record fold (ADR 0004; OP-6): the Record at moment `t` is the
//! sum of its writes with `at <= t`. The same fold checks a write before
//! `store` appends it (the whole folded Record must hold) and replays a
//! journal on read, so a write the command would refuse is refused on read
//! too, and shows as a broken line.
//!
//! [`apply_status_write`] checks one write against the folded Record and
//! changes the Record only when the write holds; otherwise it returns the
//! one-line reason. It has one arm per op and no `_` arm (OP-6), and every
//! field an arm changes starts in [`FoldedStatus::empty`]. It checks only
//! what one Record can know:
//!
//! - the write belongs to this effort and this Record's writer;
//! - main's Record opens once, and every other write of main's comes after
//!   its `open`; an Orch's first write is its `group`;
//! - an Orch records only build tickets, in its own Group; no ticket closes
//!   a blocking cycle;
//! - main delegates only a ticket it recorded, never out of its Group, and
//!   writes the state only of a ticket it recorded;
//! - an ask is closed by its number, once (ADR 0023: several asks may be open
//!   at once), and an answer via conversation carries the answer itself
//!   (ADR 0028).
//!
//! Who owns a ticket, which agents are attached and whether a ticket is
//! recorded anywhere span Records, so `crate::ownership` checks those (the
//! command before it writes; on read, two owners make a broken node, never a
//! refused line).
//!
//! Besides the latest value of each field, the fold keeps the logs the
//! cross-Record passes replay in one write order (`crate::ownership`): the
//! delegations, every ticket header, every state write and every attach and
//! detach, each with its sequence number in its Record.
//!
//! **Legacy lines** (ADR 0032; OP-8). A matt-board line leaves the fields
//! agent-flow added `None`. The fold treats `None` as unknown in one place
//! per op and never fills a placeholder: an `ask-closed` with no ask number
//! closes, as matt-board did, the open ask its ticket names, or the open ask
//! that names no ticket.
//!
//! Ported from matt-board's `server/src/compiler/fold-status.ts`.

use std::collections::{BTreeMap, BTreeSet};

use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::journal::{AgentModel, RecordAddress};
use agent_flow_schema::logs::AskAnswer;
use agent_flow_schema::status_record::{
    AskCard, AskVia, DrillRow, OpenOp, Resolution, StatusOp, StatusWrite, writer_may_write,
};
use agent_flow_schema::vocab::{
    AbsPath, AgentId, AgentName, AgentRole, AskKind, AskNumber, BranchName, DrillCode, EffortId,
    EpochMs, Harness, HttpsUrl, Line, OwnedEntry, RuleId, Sha, Size, ThreadId, TicketId,
    TicketKind, TicketState, Writer, WriterRole,
};

use crate::compile::{Entry, StatusSource};

/// The `open` write: the effort's manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRecord {
    /// When it was written.
    pub at: EpochMs,
    /// What it recorded.
    pub op: OpenOp,
}

/// One of main's threads: the `open` write's, then each `main-thread`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainRecord {
    /// Its address; `None` on a Legacy `open`, whose main was never a T3 thread.
    pub address: Option<RecordAddress>,
    /// When it was recorded.
    pub at: EpochMs,
}

/// A recorded ticket, as one `ticket` write describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRecord {
    /// Its canonical id.
    pub id: TicketId,
    /// Its file; `None` only on a header the graph builds for a broken line.
    pub path: Option<AbsPath>,
    /// Its title.
    pub title: Line,
    /// The header's Type line.
    pub ticket_type: Option<Line>,
    /// The tickets it waits on.
    pub blockers: Vec<TicketId>,
    /// A build ticket's owned files, in order; empty when it has none.
    pub owns: Vec<OwnedEntry>,
    /// A build ticket's pattern rules.
    pub follows: Vec<RuleId>,
    /// The provider and model a pin holds it to.
    pub pin: Option<AgentModel>,
    /// S, M or L.
    pub size: Option<Size>,
    /// A build ticket's Stage.
    pub stage: Option<Line>,
    /// The Orch whose Group it belongs to; an Orch's own tickets are in its Group.
    pub group: Option<AgentName>,
    /// When the ticket was first recorded in this Record.
    pub since: EpochMs,
    /// When this header was recorded.
    pub at: EpochMs,
    /// That write's sequence number in its Record.
    pub seq: u32,
}

/// A ticket's state, as one `state` write recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRecord {
    /// The state.
    pub state: TicketState,
    /// The commit SHA.
    pub sha: Option<Sha>,
    /// What a resolved decision ticket resolved into.
    pub resolution: Option<Resolution>,
    /// The free-text note.
    pub note: Option<Line>,
    /// A blocked ticket's decision ticket it waits on.
    pub waits_on: Option<TicketId>,
    /// On a verdict: why the Reviewer's other provider was not used.
    pub other_provider_unavailable: Option<Line>,
    /// When it was written.
    pub at: EpochMs,
    /// Who wrote it.
    pub writer: Writer,
}

/// One accepted `state` write, in its Record's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateWrite {
    /// The ticket.
    pub ticket: TicketId,
    /// The state it records.
    pub record: StateRecord,
    /// The write's sequence number in its Record.
    pub seq: u32,
}

/// One `delegate` write of main's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegation {
    /// The build ticket.
    pub ticket: TicketId,
    /// The Orch it went to.
    pub orch: AgentName,
    /// When.
    pub at: EpochMs,
}

/// One `attach` write, as recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachWrite {
    /// The agent's name.
    pub name: AgentName,
    /// Its role.
    pub role: AgentRole,
    /// The ticket it works on.
    pub ticket: TicketId,
    /// A Sub-session's thread; `None` for a helper and on a Legacy line.
    pub thread: Option<ThreadId>,
    /// A helper's agent id.
    pub agent_id: Option<AgentId>,
    /// Its provider and model; `None` on a Legacy line.
    pub agent: Option<AgentModel>,
    /// Its Harness; `None` on a Legacy line.
    pub harness: Option<Harness>,
    /// Its brief.
    pub brief: Option<AbsPath>,
    /// A lane's worktree.
    pub worktree: Option<AbsPath>,
    /// A lane's branch.
    pub branch: Option<BranchName>,
    /// The branch a lane forked from.
    pub base: Option<BranchName>,
    /// When.
    pub at: EpochMs,
    /// The write's sequence number in its Record.
    pub seq: u32,
}

/// One `attach` or `detach` write, in its Record's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentWrite {
    /// An agent launched on a ticket.
    Attach(Box<AttachWrite>),
    /// An agent finished, retired or replaced.
    Detach {
        /// The agent's name.
        name: AgentName,
        /// When.
        at: EpochMs,
        /// The write's sequence number in its Record.
        seq: u32,
    },
}

/// How an ask was closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskClosure {
    /// When main recorded it.
    pub at: EpochMs,
    /// The answer, when main recorded one.
    pub answer: Option<AskAnswer>,
    /// How the answer came; `None` on a Legacy line.
    pub via: Option<AskVia>,
}

/// One of main's asks, numbered by its place among main's `ask-open` writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRecord {
    /// Its number in the effort, from 1.
    pub number: AskNumber,
    /// What kind of ask.
    pub kind: AskKind,
    /// The one ticket it stops; `None` stops every dispatch.
    pub ticket: Option<TicketId>,
    /// The ask as a Card; `None` on a Legacy line.
    pub card: Option<AskCard>,
    /// When it opened.
    pub since: EpochMs,
    /// Its close, once recorded.
    pub closed: Option<AskClosure>,
}

impl AskRecord {
    /// Whether it is still open.
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }
}

/// One drill record, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrillRecord {
    /// Its result code.
    pub code: DrillCode,
    /// Its rows.
    pub rows: Vec<DrillRow>,
    /// When.
    pub at: EpochMs,
    /// The write's sequence number in its Record.
    pub seq: u32,
}

/// A one-line value and when it was written (`next`, `group`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamped<T> {
    /// The value.
    pub value: T,
    /// When it was written.
    pub at: EpochMs,
}

/// One Status Record, folded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedStatus {
    /// The effort.
    pub effort: EffortId,
    /// Whose Record: `main` or `orch:<name>`.
    pub writer: Writer,
    /// Main's `open`; `None` until it is folded (and always on an Orch's).
    pub open: Option<OpenRecord>,
    /// Main's threads in order: the `open` write's, then each `main-thread`.
    pub mains: Vec<MainRecord>,
    /// Recorded tickets, each as its latest header in this Record.
    pub tickets: BTreeMap<TicketId, TicketRecord>,
    /// This Record's latest state write per ticket.
    pub states: BTreeMap<TicketId, StateRecord>,
    /// This orchestrator's NEXT.
    pub next: Option<Stamped<Line>>,
    /// An Orch's Group title, from its `group` write.
    pub group: Option<Stamped<Line>>,
    /// Main's delegations, in order; the latest for a ticket names its owner.
    pub delegations: Vec<Delegation>,
    /// Every accepted `ticket` write, in order.
    pub header_log: Vec<TicketRecord>,
    /// Every accepted `state` write, in order.
    pub state_log: Vec<StateWrite>,
    /// Every accepted `attach` and `detach`, in order.
    pub agent_log: Vec<AgentWrite>,
    /// Main's asks, in the order they opened (number 1 first).
    pub asks: Vec<AskRecord>,
    /// Every drill record, in order.
    pub drills: Vec<DrillRecord>,
    /// The effort's PR, from main's `pr-open`.
    pub pr: Option<Stamped<HttpsUrl>>,
    /// The Documents this Record points at, from its latest `documents`.
    pub documents: Option<Stamped<Vec<AbsPath>>>,
    /// How many writes were folded: the next write's sequence number.
    pub writes: u32,
    /// The time of the last write folded.
    pub last_at: Option<EpochMs>,
}

impl FoldedStatus {
    /// A Record with nothing folded yet: every field the fold changes starts here (OP-6).
    pub fn empty(effort: EffortId, writer: Writer) -> Self {
        Self {
            effort,
            writer,
            open: None,
            mains: Vec::new(),
            tickets: BTreeMap::new(),
            states: BTreeMap::new(),
            next: None,
            group: None,
            delegations: Vec::new(),
            header_log: Vec::new(),
            state_log: Vec::new(),
            agent_log: Vec::new(),
            asks: Vec::new(),
            drills: Vec::new(),
            pr: None,
            documents: None,
            writes: 0,
            last_at: None,
        }
    }

    /// The Orch this Record belongs to, or `None` for main's.
    pub fn orch(&self) -> Option<&str> {
        match self.writer.role() {
            WriterRole::Orch(name) => Some(name),
            WriterRole::Main | WriterRole::Room(_) => None,
        }
    }

    /// Main's address now: the last thread recorded.
    pub fn main_address(&self) -> Option<&RecordAddress> {
        self.mains.last().and_then(|m| m.address.as_ref())
    }
}

/// A journal line the fold could not take: unreadable, or refused against
/// the Record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLine {
    /// Its 1-based line number.
    pub line: u32,
    /// Why, in one line.
    pub error: String,
    /// Its stamp, when one can be read.
    pub at: Option<EpochMs>,
}

/// Would recording `id` with `blockers` close a blocking cycle among the
/// recorded tickets? The cycle's path from the first blocker, when it would.
fn cycle_through(
    folded: &FoldedStatus,
    id: &TicketId,
    blockers: &[TicketId],
) -> Option<Vec<TicketId>> {
    fn walk(
        folded: &FoldedStatus,
        id: &TicketId,
        at: &TicketId,
        path: &mut Vec<TicketId>,
        seen: &mut BTreeSet<TicketId>,
    ) -> bool {
        if at == id {
            return true;
        }
        if !seen.insert(at.clone()) {
            return false;
        }
        let next = folded
            .tickets
            .get(at)
            .map(|t| t.blockers.clone())
            .unwrap_or_default();
        for b in next {
            path.push(b.clone());
            if walk(folded, id, &b, path, seen) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut seen = BTreeSet::new();
    for b in blockers {
        let mut path = vec![b.clone()];
        if walk(folded, id, b, &mut path, &mut seen) {
            return Some(path);
        }
    }
    None
}

fn conflict(reason: String) -> Result<(), WriteRefused> {
    Err(WriteRefused::conflict(reason))
}

fn not_found(reason: String) -> Result<(), WriteRefused> {
    Err(WriteRefused::not_found(reason))
}

/// Check `write` against the folded Record and apply it: `Ok` when applied,
/// else the one-line reason, the Record unchanged (OP-6). The same function
/// checks a new write before `store` appends it and replays a journal.
pub fn apply_status_write(
    folded: &mut FoldedStatus,
    write: &StatusWrite,
) -> Result<(), WriteRefused> {
    if write.effort != folded.effort {
        return conflict(format!(
            "the write names effort {}, not {}",
            write.effort, folded.effort
        ));
    }
    if write.writer != folded.writer {
        return conflict(format!(
            "a write by {} in {}'s Status Record",
            write.writer, folded.writer
        ));
    }
    // Who may write the verb (OP-4), on replay as on append. A Legacy line
    // passes too: matt-board's writer table is a subset of this one.
    writer_may_write(&write.writer, write.op.verb())?;
    let orch = folded.orch().map(str::to_owned);
    let opens = matches!(write.op, StatusOp::Open(_));
    if opens && folded.open.is_some() {
        return conflict(format!("effort {} is already open", folded.effort));
    }
    if !opens && orch.is_none() && folded.open.is_none() {
        return conflict("main's Status Record has no open line".to_owned());
    }
    if let Some(name) = &orch
        && folded.group.is_none()
        && !matches!(write.op, StatusOp::Group(_))
    {
        return conflict(format!(
            "an Orch's first write is group <title>, naming its Group (orch:{name} has none yet)"
        ));
    }
    let at = write.at;
    let seq = folded.writes;

    match &write.op {
        StatusOp::Open(op) => {
            folded.open = Some(OpenRecord { at, op: op.clone() });
            folded.mains.push(MainRecord {
                address: op.main.clone(),
                at,
            });
        }
        StatusOp::MainThread(op) => {
            folded.mains.push(MainRecord {
                address: Some(op.main.clone()),
                at,
            });
        }
        StatusOp::Group(op) => {
            folded.group = Some(Stamped {
                value: op.title.clone(),
                at,
            });
        }
        StatusOp::Ticket(op) => {
            if let Some(name) = &orch {
                if op.id.kind() != TicketKind::Build {
                    return conflict(format!(
                        "an Orch records only build tickets, not {}",
                        op.id.label()
                    ));
                }
                if let Some(group) = &op.group
                    && group.as_str() != name
                {
                    return conflict(format!(
                        "orch:{name} records tickets only in its own Group, not {group}'s"
                    ));
                }
            }
            if let Some(cycle) = cycle_through(folded, &op.id, &op.blockers) {
                let path: Vec<String> = std::iter::once(&op.id)
                    .chain(cycle.iter())
                    .map(TicketId::label)
                    .collect();
                return conflict(format!(
                    "recording {} would make a blocking cycle: {}",
                    op.id.label(),
                    path.join(" → ")
                ));
            }
            let group = match (&op.group, &orch) {
                (Some(group), _) => Some(group.clone()),
                (None, Some(name)) => AgentName::try_from(name.as_str()).ok(),
                (None, None) => None,
            };
            let since = folded.tickets.get(&op.id).map_or(at, |t| t.since);
            let header = TicketRecord {
                id: op.id.clone(),
                path: Some(op.path.clone()),
                title: op.title.clone(),
                ticket_type: op.ticket_type.clone(),
                blockers: op.blockers.clone(),
                owns: op.owns.clone().unwrap_or_default(),
                follows: op.follows.clone(),
                pin: op.pin.clone(),
                size: op.size,
                stage: op.stage.clone(),
                group,
                since,
                at,
                seq,
            };
            folded.tickets.insert(op.id.clone(), header.clone());
            folded.header_log.push(header);
        }
        StatusOp::Delegate(op) => {
            let Some(ticket) = folded.tickets.get(&op.ticket) else {
                return not_found(format!(
                    "ticket {} is not recorded in main's Status Record",
                    op.ticket.label()
                ));
            };
            if let Some(group) = &ticket.group
                && group != &op.orch
            {
                return conflict(format!(
                    "{} is in {group}'s Group, not {}'s",
                    op.ticket.label(),
                    op.orch
                ));
            }
            folded.delegations.push(Delegation {
                ticket: op.ticket.clone(),
                orch: op.orch.clone(),
                at,
            });
        }
        StatusOp::State(op) => {
            // A state outside its ticket kind's vocabulary: the command never
            // writes one (`StateOp::check`), so on read it is a broken line.
            let kind = op.ticket.kind();
            if !op.state.fits(kind) {
                return Err(WriteRefused::invalid(
                    "state",
                    format!("{} is not a {kind} ticket's state", op.state),
                ));
            }
            // Main records every ticket it owns; an Orch writes the state of
            // the tickets delegated to it, which main recorded
            // (`crate::ownership` checks that across Records).
            if orch.is_none() && !folded.tickets.contains_key(&op.ticket) {
                return not_found(format!(
                    "ticket {} is not recorded in {}'s Status Record",
                    op.ticket.label(),
                    folded.writer
                ));
            }
            let record = StateRecord {
                state: op.state,
                sha: op.sha.clone(),
                resolution: op.resolution.clone(),
                note: op.note.clone(),
                waits_on: op.waits_on.clone(),
                other_provider_unavailable: op.other_provider_unavailable.clone(),
                at,
                writer: write.writer.clone(),
            };
            folded.states.insert(op.ticket.clone(), record.clone());
            folded.state_log.push(StateWrite {
                ticket: op.ticket.clone(),
                record,
                seq,
            });
        }
        StatusOp::Attach(op) => {
            folded
                .agent_log
                .push(AgentWrite::Attach(Box::new(AttachWrite {
                    name: op.name.clone(),
                    role: op.role,
                    ticket: op.ticket.clone(),
                    thread: op.thread.clone(),
                    agent_id: op.agent_id.clone(),
                    agent: op.agent.clone(),
                    harness: op.harness,
                    brief: op.brief.clone(),
                    worktree: op.worktree.clone(),
                    branch: op.branch.clone(),
                    base: op.base.clone(),
                    at,
                    seq,
                })));
        }
        StatusOp::Detach(op) => {
            folded.agent_log.push(AgentWrite::Detach {
                name: op.name.clone(),
                at,
                seq,
            });
        }
        StatusOp::Next(op) => {
            folded.next = Some(Stamped {
                value: op.line.clone(),
                at,
            });
        }
        StatusOp::AskOpen(op) => {
            let n = u32::try_from(folded.asks.len() + 1).unwrap_or(u32::MAX);
            let number =
                AskNumber::try_from(n).map_err(|err| WriteRefused::conflict(err.to_string()))?;
            folded.asks.push(AskRecord {
                number,
                kind: op.kind,
                ticket: op.ticket.clone(),
                card: op.card.clone(),
                since: at,
                closed: None,
            });
        }
        StatusOp::AskClosed(op) => {
            // A line of agent-flow's (it names its ask) keeps the op's own
            // rules on read too: the command never writes one that breaks
            // them (`AskClosedOp::check`), so an answer via conversation
            // without the answer is a broken line, never an ask the Board
            // shows closed with no answer (ADR 0028). A Legacy line names
            // no ask and is read below.
            if op.ask.is_some() {
                op.check()?;
            }
            let index = match &op.ask {
                Some(number) => {
                    let Some(index) = folded.asks.iter().position(|a| a.number == *number) else {
                        return not_found(format!(
                            "no ask {number}: main has opened {} asks",
                            folded.asks.len()
                        ));
                    };
                    if folded.asks.get(index).is_some_and(|a| !a.is_open()) {
                        return conflict(format!("ask {number} is already closed"));
                    }
                    index
                }
                // A Legacy line (the one place it is read): matt-board closed
                // a hard stop by its ticket, and the ask that names no ticket
                // without one.
                None => {
                    let open = folded
                        .asks
                        .iter()
                        .rposition(|a| a.is_open() && a.ticket == op.ticket);
                    match (open, &op.ticket) {
                        (Some(index), _) => index,
                        (None, Some(ticket)) => {
                            return conflict(format!(
                                "no hard stop is open for {}",
                                ticket.label()
                            ));
                        }
                        (None, None) => return conflict("no ask is open".to_owned()),
                    }
                }
            };
            if let Some(ask) = folded.asks.get_mut(index) {
                ask.closed = Some(AskClosure {
                    at,
                    answer: op.answer.clone(),
                    via: op.via.clone(),
                });
            }
        }
        StatusOp::PrOpen(op) => {
            folded.pr = Some(Stamped {
                value: op.url.clone(),
                at,
            });
        }
        StatusOp::Documents(op) => {
            folded.documents = Some(Stamped {
                value: op.paths.clone(),
                at,
            });
        }
        StatusOp::Drill(op) => {
            folded.drills.push(DrillRecord {
                code: op.code,
                rows: op.rows.clone(),
                at,
                seq,
            });
        }
    }
    folded.writes = seq + 1;
    folded.last_at = Some(at);
    Ok(())
}

/// Fold a Status Record up to moment `t` (inclusive; the whole journal when
/// `None`), with the lines it could not take.
pub fn fold_status(
    source: &StatusSource,
    effort: &EffortId,
    t: Option<EpochMs>,
) -> (FoldedStatus, Vec<BrokenLine>) {
    let mut folded = FoldedStatus::empty(effort.clone(), source.writer.clone());
    let mut broken = Vec::new();
    let within = |at: EpochMs| t.is_none_or(|t| at <= t);
    for entry in &source.journal {
        match entry {
            Entry::Read { line, read } => {
                if !within(read.write.at) {
                    continue;
                }
                if let Err(refused) = apply_status_write(&mut folded, &read.write) {
                    broken.push(BrokenLine {
                        line: *line,
                        error: refused.to_string(),
                        at: Some(read.write.at),
                    });
                }
            }
            Entry::Broken {
                line, error, at, ..
            } => {
                if at.is_none_or(within) {
                    broken.push(BrokenLine {
                        line: *line,
                        error: error.clone(),
                        at: *at,
                    });
                }
            }
        }
    }
    (folded, broken)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::status_record::StatusOpVerb;
    use serde_json::{Value, json};
    use strum::VariantArray;

    use super::*;

    fn effort() -> EffortId {
        EffortId::try_from("e-2026-12-12").unwrap()
    }

    /// A Status Record write from `[writer, at, op]`.
    fn status_write(line: &Value) -> StatusWrite {
        let write = json!({ "v": 2, "at": line[1], "effort": "e-2026-12-12", "writer": line[0], "op": line[2] });
        serde_json::from_value(write).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    /// Folds `lines` (each `[writer, at, op]`) into a fresh Record of
    /// `writer`, and returns it with the refusal of the last line.
    fn fold(writer: &str, lines: &[Value]) -> (FoldedStatus, Option<String>) {
        let mut folded = FoldedStatus::empty(effort(), Writer::try_from(writer).unwrap());
        let mut last = None;
        for line in lines {
            let write = status_write(line);
            last = apply_status_write(&mut folded, &write)
                .err()
                .map(|e| e.to_string());
        }
        (folded, last)
    }

    fn open() -> Value {
        json!(["main", 1, {
            "verb": "open", "repoRoot": "/r", "scratchDir": "/r/.scratch",
            "environment": "box", "main": { "harness": "claude-t3", "threadId": "t-main" }
        }])
    }

    fn ticket(writer: &str, at: u64, id: &str, blockers: &[&str]) -> Value {
        json!([writer, at, {
            "verb": "ticket", "path": format!("/r/issues/{id}.md"), "id": id,
            "title": format!("ticket {id}"), "type": null, "blockers": blockers
        }])
    }

    /// Every op's arm, applied: one row per op, with the field it changes
    /// and that field's folded value. Ported from matt-board's
    /// test/seam1/04-status-record.test.ts (the fold's half, now a unit
    /// table).
    #[test]
    fn every_op_folds_into_its_field() {
        type Field = fn(&FoldedStatus) -> String;
        let attach = json!(["main", 5, {
            "verb": "attach", "name": "lane-3", "role": "lane", "ticket": "build:03",
            "thread": "t-3", "agent": { "provider": "openai", "model": "gpt-6.2-sol" },
            "harness": "codex-t3", "brief": "/r/briefs/3.md",
            "worktree": "/r/.worktrees/3", "branch": "feat/3", "base": "main"
        }]);
        let ask = json!(["main", 9, { "verb": "ask-open", "kind": "fyi", "card": { "title": "Heads up", "body": "", "options": [] } }]);
        let b3 = ticket("main", 3, "build:03", &[]);
        let agents: Field = |f| {
            f.agent_log
                .iter()
                .map(|w| match w {
                    AgentWrite::Attach(a) => format!("attach {}", a.name),
                    AgentWrite::Detach { name, .. } => format!("detach {name}"),
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let asks: Field = |f| {
            f.asks
                .iter()
                .map(|a| {
                    format!(
                        "{} {}",
                        a.number.get(),
                        if a.is_open() { "open" } else { "closed" }
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        // (writer, writes before it, the op's line, its field, the value)
        let table: Vec<(&str, Vec<Value>, Value, Field, &str)> = vec![
            (
                "main",
                vec![],
                open(),
                |f| format!("{:?}", f.open.as_ref().map(|o| o.at.0)),
                "Some(1)",
            ),
            (
                "main",
                vec![open()],
                json!(["main", 2, { "verb": "main-thread", "main": { "harness": "codex-t3", "threadId": "t-main-2" } }]),
                |f| {
                    f.mains
                        .iter()
                        .map(|m| m.address.as_ref().unwrap().thread_id.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                },
                "t-main,t-main-2",
            ),
            (
                "orch:orch-a",
                vec![],
                json!(["orch:orch-a", 1, { "verb": "group", "title": "The store" }]),
                |f| {
                    f.group
                        .as_ref()
                        .map(|g| g.value.to_string())
                        .unwrap_or_default()
                },
                "The store",
            ),
            (
                "main",
                vec![open()],
                b3.clone(),
                |f| {
                    let t = f
                        .tickets
                        .values()
                        .map(|t| t.title.to_string())
                        .collect::<Vec<_>>();
                    format!("{} {}", t.join(","), f.header_log.len())
                },
                "ticket build:03 1",
            ),
            (
                "main",
                vec![open(), b3.clone()],
                json!(["main", 4, { "verb": "delegate", "ticket": "build:03", "orch": "orch-a" }]),
                |f| {
                    f.delegations
                        .iter()
                        .map(|d| format!("{}>{}", d.ticket, d.orch))
                        .collect::<Vec<_>>()
                        .join(",")
                },
                "build:03>orch-a",
            ),
            (
                "main",
                vec![open(), b3.clone()],
                json!(["main", 7, { "verb": "state", "ticket": "build:03", "state": "working" }]),
                |f| {
                    let states: Vec<String> = f
                        .states
                        .iter()
                        .map(|(t, s)| format!("{t}={:?}", s.state))
                        .collect();
                    format!("{} {}", states.join(","), f.state_log.len())
                },
                "build:03=Working 1",
            ),
            (
                "main",
                vec![open(), b3.clone()],
                attach.clone(),
                agents,
                "attach lane-3",
            ),
            (
                "main",
                vec![open(), b3, attach],
                json!(["main", 6, { "verb": "detach", "name": "lane-3" }]),
                agents,
                "attach lane-3,detach lane-3",
            ),
            (
                "main",
                vec![open()],
                json!(["main", 8, { "verb": "next", "line": "drill, then merge B3" }]),
                |f| {
                    f.next
                        .as_ref()
                        .map(|n| n.value.to_string())
                        .unwrap_or_default()
                },
                "drill, then merge B3",
            ),
            ("main", vec![open()], ask.clone(), asks, "1 open"),
            (
                "main",
                vec![open(), ask],
                json!(["main", 10, { "verb": "ask-closed", "ask": 1, "via": { "kind": "log", "n": 1 } }]),
                asks,
                "1 closed",
            ),
            (
                "main",
                vec![open()],
                json!(["main", 11, { "verb": "pr-open", "url": "https://github.com/o/r/pull/1" }]),
                |f| {
                    f.pr.as_ref()
                        .map(|p| format!("{} {}", p.value, p.at.0))
                        .unwrap_or_default()
                },
                "https://github.com/o/r/pull/1 11",
            ),
            (
                "main",
                vec![open()],
                json!(["main", 12, { "verb": "documents", "paths": ["/r/spec.md"] }]),
                |f| {
                    f.documents
                        .as_ref()
                        .map(|d| d.value.len().to_string())
                        .unwrap_or_default()
                },
                "1",
            ),
            (
                "main",
                vec![open()],
                json!(["main", 13, { "verb": "drill", "code": 0, "rows": [] }]),
                |f| f.drills.len().to_string(),
                "1",
            ),
        ];
        assert_eq!(table.len(), StatusOpVerb::VARIANTS.len(), "one row per op");
        for (writer, before, line, field, expected) in table {
            let verb = line[2]["verb"].clone();
            let (folded, refused) = fold(writer, &[before.clone(), vec![line.clone()]].concat());
            assert_eq!(refused, None, "{verb}");
            assert_eq!(field(&folded), expected, "{verb}");
            assert_eq!(folded.writes as usize, before.len() + 1, "{verb}");
            assert_eq!(folded.last_at.map(|t| t.0), line[1].as_u64(), "{verb}");
        }
    }

    /// Each refusal the fold makes, in one line, and the Record unchanged.
    /// Ported from matt-board's test/seam1/04-status-record.test.ts.
    #[test]
    fn each_refusal_is_one_line_and_changes_nothing() {
        let o = open();
        let table: Vec<(&str, Vec<Value>, &str)> = vec![
            (
                "main",
                vec![json!(["main", 1, { "verb": "next", "line": "x" }])],
                "main's Status Record has no open line",
            ),
            (
                "main",
                vec![o.clone(), o.clone()],
                "effort e-2026-12-12 is already open",
            ),
            (
                "main",
                vec![json!(["orch:a", 1, { "verb": "group", "title": "x" }])],
                "a write by orch:a in main's Status Record",
            ),
            (
                "orch:a",
                vec![json!(["orch:a", 1, { "verb": "next", "line": "x" }])],
                "an Orch's first write is group <title>, naming its Group (orch:a has none yet)",
            ),
            (
                "orch:a",
                vec![
                    json!(["orch:a", 1, { "verb": "group", "title": "x" }]),
                    ticket("orch:a", 2, "decision:04", &[]),
                ],
                "an Orch records only build tickets, not 04",
            ),
            (
                "orch:a",
                vec![
                    json!(["orch:a", 1, { "verb": "group", "title": "x" }]),
                    json!(["orch:a", 2, {
                        "verb": "ticket", "path": "/r/i/5.md", "id": "build:05", "title": "t",
                        "type": null, "blockers": [], "group": "b"
                    }]),
                ],
                "orch:a records tickets only in its own Group, not b's",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    ticket("main", 2, "build:01", &["build:02"]),
                    ticket("main", 3, "build:02", &["build:03"]),
                    ticket("main", 4, "build:03", &["build:01"]),
                ],
                "recording B3 would make a blocking cycle: B3 → B1 → B2 → B3",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "delegate", "ticket": "build:07", "orch": "a" }]),
                ],
                "ticket B7 is not recorded in main's Status Record",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, {
                        "verb": "ticket", "path": "/r/i/7.md", "id": "build:07", "title": "t",
                        "type": null, "blockers": [], "group": "a"
                    }]),
                    json!(["main", 3, { "verb": "delegate", "ticket": "build:07", "orch": "b" }]),
                ],
                "B7 is in a's Group, not b's",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "state", "ticket": "build:07", "state": "working" }]),
                ],
                "ticket B7 is not recorded in main's Status Record",
            ),
            (
                // from test/seam1/03-effort-graph.test.ts ("torn and malformed
                // journal lines are skipped or shown broken")
                "main",
                vec![
                    o.clone(),
                    ticket("main", 2, "decision:02", &[]),
                    json!(["main", 3, { "verb": "state", "ticket": "decision:02", "state": "merged" }]),
                ],
                "state: merged is not a decision ticket's state",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "ask-closed", "ask": 3, "via": { "kind": "conversation" }, "answer": { "kind": "text", "text": "yes" } }]),
                ],
                "no ask 3: main has opened 0 asks",
            ),
            (
                // New in agent-flow (ADR 0028): an answer via conversation is
                // recorded with the answer; the command never writes one
                // without it (`AskClosedOp::check`), so on read it is a
                // broken line, never an ask closed with no answer.
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "ask-open", "kind": "fyi", "card": { "title": "Heads up", "body": "", "options": [] } }]),
                    json!(["main", 3, { "verb": "ask-closed", "ask": 1, "via": { "kind": "conversation" } }]),
                ],
                "answer: an answer via conversation is recorded with the answer",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "ask-open", "kind": "pr", "card": { "title": "PR", "body": "", "options": [] } }]),
                    json!(["main", 3, { "verb": "ask-closed", "ask": 1, "via": { "kind": "log", "n": 1 } }]),
                    json!(["main", 4, { "verb": "ask-closed", "ask": 1, "via": { "kind": "log", "n": 2 } }]),
                ],
                "ask 1 is already closed",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "ask-closed", "ticket": "build:02" }]),
                ],
                "no hard stop is open for B2",
            ),
            (
                "main",
                vec![o.clone(), json!(["main", 2, { "verb": "ask-closed" }])],
                "no ask is open",
            ),
            (
                "main",
                vec![
                    o.clone(),
                    json!(["main", 2, { "verb": "group", "title": "x" }]),
                ],
                "group is written only by an Orch",
            ),
            (
                "orch:a",
                vec![
                    json!(["orch:a", 1, { "verb": "group", "title": "x" }]),
                    json!(["orch:a", 2, { "verb": "pr-open", "url": "https://github.com/o/r/pull/1" }]),
                ],
                "pr-open is written only by main",
            ),
        ];
        for (writer, lines, expected) in table {
            let (before, _) = fold(writer, &lines[..lines.len() - 1]);
            let (after, refused) = fold(writer, &lines);
            assert_eq!(refused.as_deref(), Some(expected), "{lines:?}");
            assert!(!expected.contains('\n'));
            assert_eq!(before, after, "a refused write changes nothing: {expected}");
        }
        // The other effort's write.
        let mut folded = FoldedStatus::empty(effort(), Writer::main());
        let mut write = status_write(&open());
        write.effort = EffortId::try_from("other-2026-12-12").unwrap();
        assert_eq!(
            apply_status_write(&mut folded, &write)
                .unwrap_err()
                .to_string(),
            "the write names effort other-2026-12-12, not e-2026-12-12"
        );
    }

    /// Several asks are open at once (ADR 0023), each numbered by its place
    /// and closed alone; a Legacy close finds its ask by ticket, or the one
    /// that names no ticket.
    /// New in agent-flow (ADR 0023, 0028); the Legacy close by ticket follows
    /// matt-board's hard-stop close in server/src/compiler/fold-status.ts.
    #[test]
    fn asks_number_and_close_alone() {
        let card = json!({ "title": "Which?", "body": "", "options": [] });
        // Each ask: its number, when it closed, and whether a `via` came.
        type Asks = Vec<(u32, Option<u64>, bool)>;
        let table: Vec<(&str, Vec<Value>, Asks)> = vec![
            (
                "several open, one closed by number",
                vec![
                    json!(["main", 2, { "verb": "ask-open", "kind": "fyi", "card": card }]),
                    json!(["main", 3, { "verb": "ask-open", "kind": "hard-stop", "ticket": "build:04", "card": card }]),
                    json!(["main", 4, { "verb": "ask-open", "kind": "pr", "card": card }]),
                    json!(["main", 5, { "verb": "ask-closed", "ask": 2, "via": { "kind": "conversation" }, "answer": { "kind": "option", "option": "A" } }]),
                ],
                vec![(1, None, false), (2, Some(5), true), (3, None, false)],
            ),
            (
                "Legacy: by ticket, then the latest naming none",
                vec![
                    json!(["main", 2, { "verb": "ask-open", "kind": "hard-stop", "ticket": "build:04" }]),
                    json!(["main", 3, { "verb": "ask-open", "kind": "fyi" }]),
                    json!(["main", 4, { "verb": "ask-closed", "ticket": "build:04" }]),
                    json!(["main", 5, { "verb": "ask-closed" }]),
                ],
                vec![(1, Some(4), false), (2, Some(5), false)],
            ),
        ];
        for (row, extra, expected) in table {
            let mut lines = vec![open()];
            lines.extend(extra);
            let (folded, refused) = fold("main", &lines);
            assert_eq!(refused, None, "{row}");
            let asks: Asks = folded
                .asks
                .iter()
                .map(|a| {
                    (
                        a.number.get(),
                        a.closed.as_ref().map(|c| c.at.0),
                        a.closed.as_ref().is_some_and(|c| c.via.is_some()),
                    )
                })
                .collect();
            assert_eq!(asks, expected, "{row}");
        }
    }

    /// A re-recorded header keeps the ticket's first `since`; an Orch's
    /// ticket is in its own Group.
    /// Ported from matt-board's test/seam1/03-effort-graph.test.ts
    /// ("re-recording an edited header…"); the Group is new in agent-flow.
    #[test]
    fn a_header_keeps_its_first_since_and_its_group() {
        // (since, at, seq, group, headers logged)
        type Header = (u64, u64, u32, Option<&'static str>, usize);
        let table: Vec<(&str, Vec<Value>, Header)> = vec![
            (
                "main",
                vec![
                    open(),
                    ticket("main", 2, "build:01", &[]),
                    ticket("main", 9, "build:01", &[]),
                ],
                (2, 9, 2, None, 2),
            ),
            (
                "orch:a",
                vec![
                    json!(["orch:a", 1, { "verb": "group", "title": "x" }]),
                    ticket("orch:a", 2, "build:01", &[]),
                ],
                (2, 2, 1, Some("a"), 1),
            ),
        ];
        for (writer, lines, expected) in table {
            let (folded, refused) = fold(writer, &lines);
            assert_eq!(refused, None, "{writer}");
            let t = &folded.tickets[&TicketId::try_from("build:01").unwrap()];
            let got = (
                t.since.0,
                t.at.0,
                t.seq,
                t.group.as_ref().map(AgentName::as_str),
                folded.header_log.len(),
            );
            assert_eq!(got, expected, "{writer}");
        }
    }

    /// The fold at a moment takes only the writes at or before it; a broken
    /// line is kept with its stamp, and a refused one with the refusal.
    /// Ported from matt-board's test/seam1/06-revalidate.test.ts and
    /// test/seam1/19-replay-collapse.test.ts.
    #[test]
    fn fold_status_stops_at_the_moment_and_keeps_broken_lines() {
        use crate::compile::{Entry, StatusSource};
        let mut reopen = status_write(&open());
        reopen.at = EpochMs(5);
        let source = StatusSource {
            writer: Writer::main(),
            journal: vec![
                Entry::read(1, status_write(&open())),
                Entry::read(
                    2,
                    status_write(&json!(["main", 2, { "verb": "next", "line": "a" }])),
                ),
                Entry::Broken {
                    line: 3,
                    error: "not JSON: expected value".to_owned(),
                    at: None,
                    raw: None,
                },
                Entry::read(4, reopen),
                Entry::read(
                    5,
                    status_write(&json!(["main", 9, { "verb": "next", "line": "b" }])),
                ),
            ],
        };
        let broken = vec![
            BrokenLine {
                line: 3,
                error: "not JSON: expected value".to_owned(),
                at: None,
            },
            BrokenLine {
                line: 4,
                error: "effort e-2026-12-12 is already open".to_owned(),
                at: Some(EpochMs(5)),
            },
        ];
        let table = [(Some(5), "a", 2), (Some(8), "a", 2), (None, "b", 3)];
        for (moment, next, writes) in table {
            let (folded, lines) = fold_status(&source, &effort(), moment.map(EpochMs));
            let got = (
                folded.next.map(|n| n.value.to_string()),
                folded.writes,
                lines,
            );
            assert_eq!(
                got,
                (Some(next.to_owned()), writes, broken.clone()),
                "at {moment:?}"
            );
        }
    }

    /// Replay checks who may write each verb, and no Legacy line fails it:
    /// every (verb, writer) matt-board allowed is allowed here. The pairs are
    /// matt-board's `STATUS_WRITERS` (schema/src/status-record.ts), with
    /// `main-session` read as `main-thread` and `lane-cap` gone.
    #[test]
    fn legacy_writers_pass_the_writer_check() {
        let table: [(StatusOpVerb, &[&str]); 14] = [
            (StatusOpVerb::Open, &["main"]),
            (StatusOpVerb::MainThread, &["main"]),
            (StatusOpVerb::Group, &["orch:a"]),
            (StatusOpVerb::Ticket, &["main", "orch:a"]),
            (StatusOpVerb::Delegate, &["main"]),
            (StatusOpVerb::State, &["main", "orch:a"]),
            (StatusOpVerb::Attach, &["main", "orch:a"]),
            (StatusOpVerb::Detach, &["main", "orch:a"]),
            (StatusOpVerb::Next, &["main", "orch:a"]),
            (StatusOpVerb::AskOpen, &["main"]),
            (StatusOpVerb::AskClosed, &["main"]),
            (StatusOpVerb::PrOpen, &["main"]),
            (StatusOpVerb::Documents, &["main", "orch:a"]),
            (StatusOpVerb::Drill, &["main"]),
        ];
        for (verb, writers) in table {
            for w in writers {
                let writer = Writer::try_from(*w).unwrap();
                assert_eq!(writer_may_write(&writer, verb), Ok(()), "{verb} by {w}");
            }
        }
    }
}
