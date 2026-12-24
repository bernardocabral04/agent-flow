//! Who owns a ticket, what its state is, who is attached to it, and which
//! paths it owns, across every Status Record of an effort (ADR 0004; OP-3).
//!
//! - **Order.** Writes of several Records are read in one order: by time,
//!   then main's before the Orchs' (by name) before the rooms' (by number),
//!   then each Record's own order. Where two writes compete, the later in
//!   that order stands ([`compare_writes`]). The scrubber's moments span
//!   every Record in the same order.
//! - **Owner.** Each ticket has one owner at a time: main, until main's
//!   Record delegates it to an Orch; from that write on, that Orch (the
//!   latest delegation wins). Only the owner records a ticket's header again,
//!   writes its state and attaches agents to it; main also attaches the Orch
//!   it launches (role `orch`).
//! - **Header.** A `ticket` write counts only if its writer owned the ticket
//!   when it wrote it; the latest such header stands. A ticket only
//!   non-owners recorded still shows, with the latest of their headers. A
//!   delegated ticket is in its owner's Group; any other in the Group its
//!   standing header names.
//! - **State.** No source has priority: each Record's latest claim on a
//!   ticket stands. A claim made by the ticket's owner then is sound, and the
//!   latest sound claim is the recorded state. A standing claim by a writer
//!   that did not own the ticket then breaks the ticket's node from the time
//!   it was written: it carries the conflicting claims and no recorded state.
//! - **Agents.** `attach` and `detach` are read in the one order across
//!   Records. A re-launch is a `detach` and a new `attach`. A sound state
//!   write that resolves, merges or cancels a ticket detaches every agent on
//!   it, whichever Record attached it, except two: an Orch serves its whole
//!   Group, and a Reviewer stays attached until its own archive, the
//!   `detach` of its `reviewer` attach (ADR 0036).
//! - **Owned files and Stray paths.** Two owned-file entries overlap when
//!   they are equal or one is a directory holding the other. A Stray path is
//!   a path a lane changed that no entry of its ticket owns.
//!
//! Everything here is a pure function of Records folded at one moment, so
//! the command (checking a write before it lands, [`check_write`]) and the
//! compiler (at any moment of the scrubber) share it.
//!
//! Ported from matt-board's `server/src/compiler/ownership.ts` and the
//! owned-file matching of `server/src/liveness/drill/diagnose.ts`.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::model::Claim;
use agent_flow_schema::status_record::{StatusOp, StatusWrite};
use agent_flow_schema::vocab::{
    AgentName, AgentRole, EpochMs, OwnedEntry, RepoPath, TicketId, Writer, WriterRole,
};

use crate::fold_status::{AgentWrite, AttachWrite, FoldedStatus, StateRecord, TicketRecord};

/// Every Status Record of an effort, folded at one moment: main's first,
/// then the Orchs' by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSet {
    /// Main's Record.
    pub main: FoldedStatus,
    /// Each Orch's Record, by name.
    pub orchs: Vec<FoldedStatus>,
}

impl RecordSet {
    /// A set from main's Record and the Orchs', in the Record order.
    pub fn new(main: FoldedStatus, mut orchs: Vec<FoldedStatus>) -> Self {
        orchs.sort_by(|a, b| compare_writers(&a.writer, &b.writer));
        Self { main, orchs }
    }

    /// Every Record, main's first.
    pub fn records(&self) -> impl Iterator<Item = &FoldedStatus> {
        std::iter::once(&self.main).chain(self.orchs.iter())
    }

    /// The Record of `writer`, when the set holds it.
    pub fn record(&self, writer: &Writer) -> Option<&FoldedStatus> {
        self.records().find(|r| &r.writer == writer)
    }
}

/// The Record order: main first, then the Orchs by name, then the rooms by
/// number.
pub fn compare_writers(a: &Writer, b: &Writer) -> Ordering {
    let rank = |w: &Writer| match w.role() {
        WriterRole::Main => 0,
        WriterRole::Orch(_) => 1,
        WriterRole::Room(_) => 2,
    };
    let by_rank = rank(a).cmp(&rank(b));
    if by_rank != Ordering::Equal {
        return by_rank;
    }
    if let (WriterRole::Room(x), WriterRole::Room(y)) = (a.role(), b.role()) {
        let number = |n: &str| n.parse::<u64>().unwrap_or(u64::MAX);
        let by_number = number(x).cmp(&number(y));
        if by_number != Ordering::Equal {
            return by_number;
        }
    }
    a.as_str().cmp(b.as_str())
}

/// Where a write stands in the one write order.
#[derive(Debug, Clone, Copy)]
pub struct WriteKey<'a> {
    /// Its stamp.
    pub at: EpochMs,
    /// Its Record.
    pub writer: &'a Writer,
    /// Its sequence number in its Record.
    pub seq: u32,
}

/// The one write order across Records: by time, then the Record order, then
/// the Record's own order.
pub fn compare_writes(a: WriteKey<'_>, b: WriteKey<'_>) -> Ordering {
    a.at.cmp(&b.at)
        .then_with(|| compare_writers(a.writer, b.writer))
        .then_with(|| a.seq.cmp(&b.seq))
}

/// The owner of `ticket` as of `at` (inclusive; the end when `None`), from
/// main's delegations.
pub fn owner_at(main: &FoldedStatus, ticket: &TicketId, at: Option<EpochMs>) -> Writer {
    main.delegations
        .iter()
        .rev()
        .find(|d| &d.ticket == ticket && at.is_none_or(|at| d.at <= at))
        .map_or_else(Writer::main, |d| Writer::orch(&d.orch))
}

/// The Orch main delegated `ticket` to last.
pub fn delegated_to<'a>(main: &'a FoldedStatus, ticket: &TicketId) -> Option<&'a AgentName> {
    main.delegations
        .iter()
        .rev()
        .find(|d| &d.ticket == ticket)
        .map(|d| &d.orch)
}

/// The latest of some ticket headers in the write order.
fn latest_header<'a>(
    items: impl Iterator<Item = (&'a Writer, &'a TicketRecord)>,
) -> Option<(&'a Writer, &'a TicketRecord)> {
    items.max_by(|(wa, a), (wb, b)| {
        compare_writes(
            WriteKey {
                at: a.at,
                writer: wa,
                seq: a.seq,
            },
            WriteKey {
                at: b.at,
                writer: wb,
                seq: b.seq,
            },
        )
    })
}

/// Every recorded ticket across the Records, each with its standing header
/// (see the module doc).
pub fn tickets_of(set: &RecordSet) -> BTreeMap<TicketId, TicketRecord> {
    let mut headers: BTreeMap<TicketId, Vec<(&Writer, &TicketRecord)>> = BTreeMap::new();
    for record in set.records() {
        for header in &record.header_log {
            headers
                .entry(header.id.clone())
                .or_default()
                .push((&record.writer, header));
        }
    }
    let mut out = BTreeMap::new();
    for (id, all) in headers {
        let sound = latest_header(
            all.iter()
                .copied()
                .filter(|(w, h)| **w == owner_at(&set.main, &id, Some(h.at))),
        );
        let Some((_, standing)) = sound.or_else(|| latest_header(all.iter().copied())) else {
            continue;
        };
        let since = all
            .iter()
            .map(|(_, h)| h.since)
            .min()
            .unwrap_or(standing.since);
        let group = match delegated_to(&set.main, &id) {
            Some(orch) => Some(orch.clone()),
            None if sound.is_some() => standing.group.clone(),
            None => None,
        };
        out.insert(
            id,
            TicketRecord {
                since,
                group,
                ..standing.clone()
            },
        );
    }
    out
}

/// A ticket whose standing claims conflict: why, since when, and the claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateConflict {
    /// Why, in one line.
    pub error: String,
    /// Since the first unsound claim that still stands was written.
    pub since: EpochMs,
    /// The latest sound claim, then the conflicting one, in write order.
    pub claims: Vec<Claim>,
}

/// Every ticket's state, resolved from the claims of all Records.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TicketStates {
    /// Each unbroken ticket's recorded state (its latest sound claim).
    pub recorded: BTreeMap<TicketId, StateRecord>,
    /// Each broken ticket's conflict.
    pub broken: BTreeMap<TicketId, StateConflict>,
}

/// A state write as a broken node shows it.
pub fn claim_of(state: &StateRecord) -> Claim {
    Claim {
        writer: state.writer.clone(),
        state: state.state,
        sha: state.sha.clone(),
        at: state.at,
    }
}

/// One state write with where it stands in the write order.
struct Claimed<'a> {
    record: &'a StateRecord,
    seq: u32,
}

impl Claimed<'_> {
    fn key(&self) -> WriteKey<'_> {
        WriteKey {
            at: self.record.at,
            writer: &self.record.writer,
            seq: self.seq,
        }
    }
}

/// Resolve every ticket's state from the claims of all Records.
pub fn resolve_states(set: &RecordSet) -> TicketStates {
    let mut by_ticket: BTreeMap<&TicketId, Vec<Claimed<'_>>> = BTreeMap::new();
    for record in set.records() {
        for w in &record.state_log {
            by_ticket.entry(&w.ticket).or_default().push(Claimed {
                record: &w.record,
                seq: w.seq,
            });
        }
    }
    let mut states = TicketStates::default();
    for (ticket, mut writes) in by_ticket {
        writes.sort_by(|a, b| compare_writes(a.key(), b.key()));
        let owns =
            |c: &Claimed<'_>| c.record.writer == owner_at(&set.main, ticket, Some(c.record.at));
        let mut standing: Vec<&Claimed<'_>> = Vec::new();
        let mut since: Option<EpochMs> = None;
        for w in &writes {
            standing.retain(|c| c.record.writer != w.record.writer);
            standing.push(w);
            if standing.iter().all(|c| owns(c)) {
                since = None;
            } else if since.is_none() {
                since = Some(w.record.at);
            }
        }
        let latest = |sound: bool| {
            standing
                .iter()
                .filter(|c| owns(c) == sound)
                .max_by(|a, b| compare_writes(a.key(), b.key()))
                .copied()
        };
        let sound = latest(true);
        let Some(since) = since else {
            if let Some(sound) = sound {
                states.recorded.insert(ticket.clone(), sound.record.clone());
            }
            continue;
        };
        let Some(conflict) = latest(false) else {
            continue;
        };
        let owner = owner_at(&set.main, ticket, None);
        let label = ticket.label();
        let error = match sound {
            None => format!(
                "{} wrote {label}'s state, but {owner} owns it",
                conflict.record.writer
            ),
            Some(sound) => format!(
                "{} and {} both claim {label}'s state; {owner} owns it",
                sound.record.writer, conflict.record.writer
            ),
        };
        let mut claims: Vec<&Claimed<'_>> = sound.into_iter().chain([conflict]).collect();
        claims.sort_by(|a, b| compare_writes(a.key(), b.key()));
        states.broken.insert(
            ticket.clone(),
            StateConflict {
                error,
                since,
                claims: claims.iter().map(|c| claim_of(c.record)).collect(),
            },
        );
    }
    states
}

/// An agent attached to a ticket, and the Record that attached it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// The `attach` write.
    pub attach: AttachWrite,
    /// The Record that wrote it.
    pub writer: Writer,
}

/// An agent detached, explicitly or by its ticket's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastAttachment {
    /// Its attachment.
    pub attachment: Attachment,
    /// When it was detached.
    pub until: EpochMs,
}

/// Who is attached now and who was before.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Agents {
    /// Attached now, in the order they were attached.
    pub attached: Vec<Attachment>,
    /// Detached, in the order they were detached.
    pub past: Vec<PastAttachment>,
}

/// One event of the agents' replay.
enum AgentEvent<'a> {
    Attach(&'a AttachWrite),
    Detach(&'a AgentName),
    Detaching(&'a TicketId),
}

/// Replay attach, detach and detaching state writes across the Records in
/// the one write order.
pub fn agents_of(set: &RecordSet) -> Agents {
    let mut events: Vec<(EpochMs, &Writer, u32, AgentEvent<'_>)> = Vec::new();
    for record in set.records() {
        for write in &record.agent_log {
            match write {
                AgentWrite::Attach(a) => {
                    events.push((a.at, &record.writer, a.seq, AgentEvent::Attach(a)));
                }
                AgentWrite::Detach { name, at, seq } => {
                    events.push((*at, &record.writer, *seq, AgentEvent::Detach(name)));
                }
            }
        }
        for s in &record.state_log {
            if s.record.state.detaches()
                && s.record.writer == owner_at(&set.main, &s.ticket, Some(s.record.at))
            {
                events.push((
                    s.record.at,
                    &record.writer,
                    s.seq,
                    AgentEvent::Detaching(&s.ticket),
                ));
            }
        }
    }
    events.sort_by(|a, b| {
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
    let mut agents = Agents::default();
    let end = |agents: &mut Agents, index: usize, until: EpochMs| {
        let attachment = agents.attached.remove(index);
        agents.past.push(PastAttachment { attachment, until });
    };
    for (at, writer, _, event) in events {
        match event {
            AgentEvent::Attach(a) => {
                // Read leniently: a name attached again without a detach moves.
                if let Some(i) = agents
                    .attached
                    .iter()
                    .position(|x| &x.writer == writer && x.attach.name == a.name)
                {
                    end(&mut agents, i, at);
                }
                agents.attached.push(Attachment {
                    attach: a.clone(),
                    writer: writer.clone(),
                });
            }
            AgentEvent::Detach(name) => {
                if let Some(i) = agents
                    .attached
                    .iter()
                    .position(|x| &x.writer == writer && &x.attach.name == name)
                {
                    end(&mut agents, i, at);
                }
            }
            AgentEvent::Detaching(ticket) => {
                // An Orch serves its whole Group: its ticket's end does not
                // end it (the Sub-session count drops it once the Group is
                // all merged). A Reviewer ends only with its archive's
                // `detach` (ADR 0036).
                while let Some(i) = agents.attached.iter().position(|x| {
                    &x.attach.ticket == ticket
                        && !matches!(x.attach.role, AgentRole::Orch | AgentRole::Reviewer)
                }) {
                    end(&mut agents, i, at);
                }
            }
        }
    }
    agents
}

/// The cross-Record checks the command makes before it appends `write` to
/// its writer's Record: `set` holds every Record as it stands, the writer's
/// own included. `Ok` when the write may land, else the one-line reason.
pub fn check_write(set: &RecordSet, write: &StatusWrite) -> Result<(), WriteRefused> {
    let tickets = tickets_of(set);
    let owner = |ticket: &TicketId| owner_at(&set.main, ticket, Some(write.at));
    let recorded = |ticket: &TicketId| {
        if tickets.contains_key(ticket) {
            Ok(())
        } else {
            Err(WriteRefused::not_found(format!(
                "ticket {} is not recorded in any Status Record",
                ticket.label()
            )))
        }
    };
    let attached_here = |name: &AgentName| {
        agents_of(set)
            .attached
            .into_iter()
            .find(|a| a.writer == write.writer && &a.attach.name == name)
    };
    match &write.op {
        StatusOp::State(op) => {
            recorded(&op.ticket)?;
            if let Some(waits_on) = &op.waits_on {
                recorded(waits_on)?;
            }
            let o = owner(&op.ticket);
            if o == write.writer {
                Ok(())
            } else {
                Err(WriteRefused::conflict(format!(
                    "{} is owned by {o}: only its Status Record writes the ticket's state",
                    op.ticket.label()
                )))
            }
        }
        StatusOp::Ticket(op) => {
            let o = owner(&op.id);
            if o == write.writer {
                Ok(())
            } else {
                Err(WriteRefused::conflict(format!(
                    "{} is owned by {o}: only its owner records it again",
                    op.id.label()
                )))
            }
        }
        StatusOp::Attach(op) => {
            recorded(&op.ticket)?;
            let o = owner(&op.ticket);
            let main_launches_orch = write.writer == Writer::main() && op.role == AgentRole::Orch;
            if o != write.writer && !main_launches_orch {
                return Err(WriteRefused::conflict(format!(
                    "{} is owned by {o}: only its owner attaches agents to it",
                    op.ticket.label()
                )));
            }
            match attached_here(&op.name) {
                None => Ok(()),
                Some(already) => Err(WriteRefused::conflict(format!(
                    "{} is already attached to {}; detach it first",
                    op.name,
                    already.attach.ticket.label()
                ))),
            }
        }
        StatusOp::Detach(op) => match attached_here(&op.name) {
            Some(_) => Ok(()),
            None => Err(WriteRefused::not_found(format!(
                "no agent named {} is attached in {}'s Status Record",
                op.name, write.writer
            ))),
        },
        StatusOp::AskOpen(op) => op.ticket.as_ref().map_or(Ok(()), recorded),
        StatusOp::Open(_)
        | StatusOp::MainThread(_)
        | StatusOp::Group(_)
        | StatusOp::Delegate(_)
        | StatusOp::Next(_)
        | StatusOp::AskClosed(_)
        | StatusOp::PrOpen(_)
        | StatusOp::Documents(_)
        | StatusOp::Drill(_) => Ok(()),
    }
}

/// Whether two owned-file entries overlap: equal, or one is a directory
/// that holds the other.
pub fn overlaps(a: &OwnedEntry, b: &OwnedEntry) -> bool {
    let holds = |dir: &OwnedEntry, other: &OwnedEntry| {
        dir.is_dir() && other.as_str().starts_with(dir.as_str())
    };
    a == b || holds(a, b) || holds(b, a)
}

/// The entries of `mine` that overlap any of `theirs`.
pub fn overlapping<'a>(mine: &'a [OwnedEntry], theirs: &[OwnedEntry]) -> Vec<&'a OwnedEntry> {
    mine.iter()
        .filter(|m| theirs.iter().any(|t| overlaps(m, t)))
        .collect()
}

/// Whether `owns` covers `path`: an entry names it, or a directory entry
/// holds it.
pub fn owns_path(owns: &[OwnedEntry], path: &RepoPath) -> bool {
    owns.iter().any(|o| {
        if o.is_dir() {
            path.as_str().starts_with(o.as_str())
        } else {
            o.as_str() == path.as_str()
        }
    })
}

/// The Stray paths of a lane: each changed path its ticket's owned files do
/// not cover, in the order given.
pub fn stray_paths(owns: &[OwnedEntry], changed: &[RepoPath]) -> Vec<RepoPath> {
    changed
        .iter()
        .filter(|p| !owns_path(owns, p))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::vocab::TicketState;
    use serde_json::{Value, json};

    use agent_flow_schema::vocab::EffortId;

    use super::*;
    use crate::fold_status::apply_status_write;

    fn effort() -> EffortId {
        EffortId::try_from("e-2026-12-12").unwrap()
    }

    /// A Status Record write from `[writer, at, op]`.
    fn status_write(line: &Value) -> StatusWrite {
        let write = json!({ "v": 2, "at": line[1], "effort": "e-2026-12-12", "writer": line[0], "op": line[2] });
        serde_json::from_value(write).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    /// Folds `[writer, at, op]` lines into main's and each Orch's Record
    /// (refused lines are skipped, as replay keeps them broken) and returns
    /// the set.
    fn set_of(lines: &[Value]) -> RecordSet {
        let mut records: BTreeMap<String, FoldedStatus> = BTreeMap::new();
        for line in lines {
            let write = status_write(line);
            let record = records
                .entry(write.writer.to_string())
                .or_insert_with(|| FoldedStatus::empty(effort(), write.writer.clone()));
            let _ = apply_status_write(record, &write);
        }
        let main = records.remove("main").unwrap();
        RecordSet::new(main, records.into_values().collect())
    }

    fn open() -> Value {
        json!(["main", 1, {
            "verb": "open", "repoRoot": "/r", "scratchDir": "/r/s", "environment": "box",
            "main": { "harness": "claude-t3", "threadId": "t-main" }
        }])
    }

    fn ticket(writer: &str, at: u64, id: &str, title: &str) -> Value {
        json!([writer, at, {
            "verb": "ticket", "path": format!("/r/i/{id}.md"), "id": id, "title": title,
            "type": null, "blockers": []
        }])
    }

    fn attach(writer: &str, at: u64, name: &str, role: &str, ticket: &str) -> Value {
        let mut op = json!({
            "verb": "attach", "name": name, "role": role, "ticket": ticket,
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" }, "harness": "claude-t3"
        });
        if role == "helper" {
            op["agentId"] = json!("a1b2");
        } else {
            op["thread"] = json!(format!("t-{name}"));
            op["brief"] = json!(format!("/r/briefs/{name}.md"));
        }
        json!([writer, at, op])
    }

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

    fn id(text: &str) -> TicketId {
        TicketId::try_from(text).unwrap()
    }

    /// The one write order: time, then main before Orchs before rooms (rooms
    /// by number), then the Record's own order.
    /// Follows matt-board's `compareWrites` (server/src/compiler/ownership.ts),
    /// which no matt-board test pinned; the room Records are new in agent-flow.
    #[test]
    fn writes_order_by_time_then_record_then_sequence() {
        let w = |s: &str| Writer::try_from(s).unwrap();
        let (main, orch_a, orch_b, room_4, room_10) = (
            w("main"),
            w("orch:a"),
            w("orch:b"),
            w("room:04"),
            w("room:10"),
        );
        let key = |at: u64, writer, seq| WriteKey {
            at: EpochMs(at),
            writer,
            seq,
        };
        let table = [
            (key(1, &orch_a, 0), key(2, &main, 0), Ordering::Less),
            (key(2, &main, 5), key(2, &orch_a, 0), Ordering::Less),
            (key(2, &orch_a, 0), key(2, &orch_b, 0), Ordering::Less),
            (key(2, &orch_b, 0), key(2, &room_4, 0), Ordering::Less),
            (key(2, &room_10, 0), key(2, &room_4, 0), Ordering::Greater),
            (key(2, &main, 3), key(2, &main, 1), Ordering::Greater),
        ];
        for (a, b, expected) in table {
            assert_eq!(compare_writes(a, b), expected, "{a:?} vs {b:?}");
        }
    }

    /// The owner moves with each delegation, at its time; the header that
    /// stands is the owner's, and a delegated ticket is in its Orch's Group.
    /// Ported from matt-board's test/seam1/04-status-record.test.ts
    /// ("delegation hands the ticket on").
    #[test]
    fn the_owner_moves_with_delegation_and_its_header_stands() {
        let set = set_of(&[
            open(),
            ticket("main", 2, "build:05", "by main"),
            json!(["main", 3, { "verb": "delegate", "ticket": "build:05", "orch": "a" }]),
            json!(["orch:a", 4, { "verb": "group", "title": "A" }]),
            ticket("orch:a", 5, "build:05", "by orch a"),
            json!(["orch:b", 6, { "verb": "group", "title": "B" }]),
            json!(["main", 7, { "verb": "ticket", "path": "/r/i/6.md", "id": "build:06", "title": "t", "type": null, "blockers": [], "group": "b" }]),
        ]);
        let t5 = id("build:05");
        assert_eq!(owner_at(&set.main, &t5, Some(EpochMs(2))), Writer::main());
        assert_eq!(owner_at(&set.main, &t5, None).as_str(), "orch:a");
        let tickets = tickets_of(&set);
        assert_eq!(tickets[&t5].title.as_str(), "by orch a");
        assert_eq!(tickets[&t5].since, EpochMs(2));
        assert_eq!(
            tickets[&t5].group.as_ref().map(AgentName::as_str),
            Some("a")
        );
        assert_eq!(
            tickets[&id("build:06")]
                .group
                .as_ref()
                .map(AgentName::as_str),
            Some("b")
        );
    }

    /// Each Record's latest claim stands; an unsound standing claim breaks
    /// the ticket from its time, and a later sound one by the same writer
    /// heals it. Ported from matt-board's test/seam1/06-revalidate.test.ts
    /// ("two owners make a broken node").
    #[test]
    fn states_resolve_from_sound_claims_and_two_owners_break() {
        let delegate =
            json!(["main", 3, { "verb": "delegate", "ticket": "build:05", "orch": "a" }]);
        let group = json!(["orch:a", 4, { "verb": "group", "title": "A" }]);
        // Recorded: (state, writer); broken: (error, since, claims).
        type Claims = Vec<(&'static str, TicketState)>;
        type Outcome = Result<(TicketState, &'static str), (&'static str, u64, Claims)>;
        let table: Vec<(&str, Vec<Value>, Outcome)> = vec![
            (
                "the owner's claim",
                vec![
                    delegate.clone(),
                    group.clone(),
                    state("orch:a", 5, "build:05", "working"),
                ],
                Ok((TicketState::Working, "orch:a")),
            ),
            (
                "a non-owner's standing claim breaks it",
                vec![
                    delegate.clone(),
                    group,
                    state("orch:a", 5, "build:05", "working"),
                    state("main", 6, "build:05", "cancelled"),
                ],
                Err((
                    "orch:a and main both claim B5's state; orch:a owns it",
                    6,
                    vec![
                        ("orch:a", TicketState::Working),
                        ("main", TicketState::Cancelled),
                    ],
                )),
            ),
            (
                "main's claim before the delegation stays sound",
                vec![
                    json!(["main", 2, { "verb": "state", "ticket": "build:05", "state": "working" }]),
                    delegate,
                ],
                Ok((TicketState::Working, "main")),
            ),
        ];
        type Got<'a> = Result<(TicketState, &'a str), (&'a str, u64, Vec<(&'a str, TicketState)>)>;
        let t5 = id("build:05");
        for (row, extra, expected) in table {
            let mut lines = vec![open(), ticket("main", 2, "build:05", "t")];
            lines.extend(extra);
            let states = resolve_states(&set_of(&lines));
            let got: Got<'_> = match (states.recorded.get(&t5), states.broken.get(&t5)) {
                (Some(r), None) => Ok((r.state, r.writer.as_str())),
                (None, Some(b)) => Err((
                    b.error.as_str(),
                    b.since.0,
                    b.claims
                        .iter()
                        .map(|c| (c.writer.as_str(), c.state))
                        .collect(),
                )),
                other => panic!("{row}: {other:?}"),
            };
            assert_eq!(got, expected, "{row}");
        }
    }

    /// A re-launch is a detach and a new attach; resolving, merging or
    /// cancelling by the owner detaches the ticket's agents but its Orch and
    /// its Reviewer; a Reviewer's archive is its detach (ADR 0036). Ported from matt-board's
    /// test/seam1/04-status-record.test.ts ("agents attach and detach").
    #[test]
    fn agents_attach_detach_and_detach_implicitly() {
        let set = set_of(&[
            open(),
            ticket("main", 2, "build:03", "t"),
            ticket("main", 2, "decision:04", "d"),
            attach("main", 3, "lane-3", "lane", "build:03"),
            attach("main", 3, "helper-x", "helper", "build:03"),
            // A re-launch.
            json!(["main", 4, { "verb": "detach", "name": "lane-3" }]),
            attach("main", 5, "lane-3", "lane", "build:03"),
            attach("main", 6, "rev-3", "reviewer", "build:03"),
            // A Reviewer's archive.
            json!(["main", 7, { "verb": "detach", "name": "rev-3" }]),
            attach("main", 8, "room-4", "room", "decision:04"),
            // Merging detaches the lane and the helper; resolving the room.
            state("main", 9, "build:03", "merged"),
            state("main", 10, "decision:04", "resolved"),
        ]);
        let agents = agents_of(&set);
        assert!(agents.attached.is_empty(), "{:?}", agents.attached);
        let past: Vec<(&str, u64, u64)> = agents
            .past
            .iter()
            .map(|p| {
                (
                    p.attachment.attach.name.as_str(),
                    p.attachment.attach.at.0,
                    p.until.0,
                )
            })
            .collect();
        assert_eq!(
            past,
            [
                ("lane-3", 3, 4),
                ("rev-3", 6, 7),
                ("helper-x", 3, 9),
                ("lane-3", 5, 9),
                ("room-4", 8, 10),
            ]
        );

        // Which state writes detach the lane: resolve, merge and cancel by
        // the owner; never another state, a non-owner's cancel, or an Orch.
        let lane = |extra: &[Value]| {
            let mut lines = vec![
                open(),
                ticket("main", 2, "build:03", "t"),
                ticket("main", 2, "decision:04", "d"),
                attach("main", 3, "lane-3", "lane", "build:03"),
                attach("main", 3, "room-4", "room", "decision:04"),
            ];
            lines.extend_from_slice(extra);
            let attached: Vec<String> = agents_of(&set_of(&lines))
                .attached
                .iter()
                .map(|a| a.attach.name.to_string())
                .collect();
            attached
        };
        let delegated =
            json!(["main", 5, { "verb": "delegate", "ticket": "build:03", "orch": "a" }]);
        let table: Vec<(&str, Vec<Value>, Vec<&str>)> = vec![
            (
                "blocked",
                vec![state("main", 4, "build:03", "blocked")],
                vec!["lane-3", "room-4"],
            ),
            (
                "dropped",
                vec![state("main", 4, "decision:04", "dropped")],
                vec!["lane-3", "room-4"],
            ),
            (
                "resolved",
                vec![state("main", 4, "decision:04", "resolved")],
                vec!["lane-3"],
            ),
            (
                "merged",
                vec![state("main", 4, "build:03", "merged")],
                vec!["room-4"],
            ),
            (
                "owner's cancel",
                vec![state("main", 4, "build:03", "cancelled")],
                vec!["room-4"],
            ),
            (
                "non-owner's cancel",
                vec![delegated.clone(), state("main", 6, "build:03", "cancelled")],
                vec!["lane-3", "room-4"],
            ),
            (
                "the Orch outlives its ticket",
                vec![
                    attach("main", 4, "orch-a", "orch", "build:03"),
                    delegated,
                    json!(["orch:a", 6, { "verb": "group", "title": "A" }]),
                    state("orch:a", 7, "build:03", "merged"),
                ],
                vec!["room-4", "orch-a"],
            ),
            (
                "a Reviewer outlives its ticket's merge",
                vec![
                    attach("main", 4, "rev-3", "reviewer", "build:03"),
                    state("main", 5, "build:03", "merged"),
                ],
                vec!["room-4", "rev-3"],
            ),
            (
                "a Reviewer outlives its ticket's cancel",
                vec![
                    attach("main", 4, "rev-3", "reviewer", "build:03"),
                    state("main", 5, "build:03", "cancelled"),
                ],
                vec!["room-4", "rev-3"],
            ),
            (
                "a Reviewer ends with its archive",
                vec![
                    attach("main", 4, "rev-3", "reviewer", "build:03"),
                    state("main", 5, "build:03", "merged"),
                    json!(["main", 6, { "verb": "detach", "name": "rev-3" }]),
                ],
                vec!["room-4"],
            ),
        ];
        for (row, extra, expected) in table {
            assert_eq!(lane(&extra), expected, "{row}");
        }
        // After the merge the Reviewer's archive `detach` is accepted.
        let merged = set_of(&[
            open(),
            ticket("main", 2, "build:03", "t"),
            attach("main", 3, "rev-3", "reviewer", "build:03"),
            state("main", 4, "build:03", "merged"),
        ]);
        let archive = status_write(&json!(["main", 5, { "verb": "detach", "name": "rev-3" }]));
        assert!(check_write(&merged, &archive).is_ok());
    }

    /// The command's cross-Record checks, each refusal one line. Ported
    /// from matt-board's test/seam1/04-status-record.test.ts.
    #[test]
    fn check_write_refuses_across_records() {
        let set = set_of(&[
            open(),
            ticket("main", 2, "build:03", "t"),
            ticket("main", 2, "build:05", "t"),
            json!(["main", 3, { "verb": "delegate", "ticket": "build:05", "orch": "a" }]),
            json!(["orch:a", 4, { "verb": "group", "title": "A" }]),
            attach("main", 5, "lane-3", "lane", "build:03"),
        ]);
        let table: Vec<(Value, Option<&str>)> = vec![
            (state("main", 9, "build:03", "working"), None),
            (
                state("main", 9, "build:09", "working"),
                Some("ticket B9 is not recorded in any Status Record"),
            ),
            (
                json!(["main", 9, { "verb": "state", "ticket": "build:03", "state": "blocked", "waitsOn": "decision:07" }]),
                Some("ticket 07 is not recorded in any Status Record"),
            ),
            (
                state("main", 9, "build:05", "working"),
                Some("B5 is owned by orch:a: only its Status Record writes the ticket's state"),
            ),
            (state("orch:a", 9, "build:05", "working"), None),
            (
                ticket("main", 9, "build:05", "again"),
                Some("B5 is owned by orch:a: only its owner records it again"),
            ),
            (ticket("orch:a", 9, "build:05", "again"), None),
            (
                attach("main", 9, "lane-5", "lane", "build:05"),
                Some("B5 is owned by orch:a: only its owner attaches agents to it"),
            ),
            (attach("main", 9, "orch-a", "orch", "build:05"), None),
            (
                attach("main", 9, "lane-3", "lane", "build:03"),
                Some("lane-3 is already attached to B3; detach it first"),
            ),
            (
                json!(["main", 9, { "verb": "detach", "name": "lane-3" }]),
                None,
            ),
            (
                json!(["orch:a", 9, { "verb": "detach", "name": "lane-3" }]),
                Some("no agent named lane-3 is attached in orch:a's Status Record"),
            ),
            (
                json!(["main", 9, { "verb": "ask-open", "kind": "hard-stop", "ticket": "build:08", "card": { "title": "t", "body": "", "options": [] } }]),
                Some("ticket B8 is not recorded in any Status Record"),
            ),
        ];
        for (line, expected) in table {
            let got = check_write(&set, &status_write(&line))
                .err()
                .map(|e| e.to_string());
            assert_eq!(got.as_deref(), expected, "{line}");
        }
    }

    /// Owned-file entries overlap when equal or when a directory holds the
    /// other; a Stray path is a changed path no entry covers. Ported from
    /// matt-board's server/src/liveness/drill/diagnose.ts (`overlaps`) as
    /// exercised by test/seam1/39-drill-records.test.ts.
    #[test]
    fn owned_files_overlap_and_stray_paths() {
        let e = |s: &str| OwnedEntry::try_from(s).unwrap();
        let p = |s: &str| RepoPath::try_from(s).unwrap();
        let table = [
            ("src/a.rs", "src/a.rs", true),
            ("src/", "src/a.rs", true),
            ("src/a.rs", "src/", true),
            ("src/", "src/sub/", true),
            ("src/a.rs", "src/b.rs", false),
            ("src/", "srcx/a.rs", false),
            ("src/a", "src/a.rs", false),
        ];
        for (a, b, expected) in table {
            assert_eq!(overlaps(&e(a), &e(b)), expected, "{a} {b}");
        }
        let owns = [e("crates/compiler/src/"), e("Cargo.toml")];
        assert_eq!(
            overlapping(&owns, &[e("crates/compiler/src/lib.rs"), e("README.md")]),
            [&owns[0]]
        );
        let changed = [
            p("crates/compiler/src/graph.rs"),
            p("Cargo.toml"),
            p("crates/schema/src/model.rs"),
            p("app/[id]/page.tsx"),
        ];
        assert_eq!(
            stray_paths(&owns, &changed),
            [p("crates/schema/src/model.rs"), p("app/[id]/page.tsx")]
        );
        assert!(stray_paths(&[], &[]).is_empty());
    }
}
