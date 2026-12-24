//! The effort graph (ADR 0004, 0007): nodes, blocking edges, Swimlanes and
//! blocking depth, Groups and Stages, from every Status Record folded at the
//! end of the effort and at the moment compiled.
//!
//! - **Shape from the end, state from the moment.** Each node's Swimlane and
//!   depth come from the whole effort, so the Scrubber never moves a node. A
//!   ticket recorded after the moment is a ghost in its final place, with its
//!   final header; every other ticket shows its header, state and edges as
//!   recorded at the moment. The PR node is the same: a ghost before
//!   `pr-open`.
//! - **Edges are blocking edges only, rooted at main:** main to every
//!   decision ticket with no blocker in the graph; a ticket's blockers to it;
//!   the decision tickets nothing else waits on to the spec (main to the spec
//!   while there are none); the spec to every build ticket with no build
//!   blocker; the build tickets nothing else waits on to the PR. Before any
//!   build ticket exists, the spec leads to the dashed build placeholder and
//!   that to the PR (the PR placeholder until `pr-open`). An Orch shows in
//!   its Group's lane label, never as an edge.
//! - **Headers, states and agents** come from `crate::ownership`. Next and
//!   ready to start are derived here and never recorded: a ticket whose
//!   recorded state is open (or none) is working while an agent is attached
//!   (an Orch serves its whole Group, so it makes no ticket working and shows
//!   on main and its Group, never under a ticket), next while a blocker is
//!   unfinished, else ready to start.
//! - **Waiting on Bernardo.** A ticket an open ask names (a hard stop, a
//!   Consent ask or a Secret Card) waits, whatever its state; so does a
//!   decision ticket whose room waits for a Send, unless it is done. On a
//!   Finished effort an open ask is history. Main waits while an open ask
//!   names no ticket.
//! - **Agents under their ticket.** A ticket carries its room, lane,
//!   Reviewer and helpers; main carries the Orchs it launched, and a Group
//!   its Orch. Every one names its provider, model and Harness.
//! - **Ticket type, room kind and last worker** (ADR 0049). A build ticket
//!   is build; a decision ticket takes its room's type and kind once the
//!   room exists, before that its header's Type line (`<kind> (<type>)`,
//!   `research`). The last worker is the last room or lane among its past
//!   agents, or a research ticket's last helper, so a closed ticket keeps
//!   its model. The lead is the agent the node draws first: its attached
//!   room or lane (or research helper), else its last worker, past.
//! - **The spec node** is done once a build ticket exists, working while
//!   every decision ticket is resolved or dropped, and next otherwise.
//! - **Documents.** Each ticket lists its own file, then the Documents every
//!   Record names, placed by path: a recorded ticket's file on that ticket;
//!   the research a resolved decision ticket names on it; `spec.md` on the
//!   spec node; `CONTEXT.md` on main; anything else on main. A basename is
//!   listed once per node, and main and the spec share the `main` segment.
//!   A resolved room adds its RESOLVED file and its ADR to its ticket.
//! - **Groups and Stages.** A Group is the build tickets one Orch directs,
//!   one per Orch Record and per Orch a ticket names; a Stage is the build
//!   tickets that name it. Which tickets a block holds comes from the whole
//!   effort; its rolled-up state from the moment; its collapse default from
//!   the end (a replayed lane is as tall as a live one).
//! - **Broken nodes** (ADR 0002). A Status Record line that fails
//!   re-validation, or that its Record refuses, breaks the node of the
//!   ticket it names from the line's time, while it is the latest line of
//!   its Record naming that ticket. A line naming no ticket on the graph
//!   breaks main's node when it is main's; an Orch's shows only in the
//!   model's broken list. A ticket header that fails still gives its ticket
//!   a node, so a ticket never silently disappears. Two owners' conflict
//!   keeps its claims first. A state write on a ticket no Record records
//!   belongs to no node.
//!
//! Ported from matt-board's `server/src/compiler/graph.ts` and `groups.ts`.

use std::collections::{BTreeMap, BTreeSet};

use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::model::{
    AdrRef, AttachedAgent, BlockBase, BrokenState, CollapseKey, DerivedState, DocTicket,
    DocumentKind, DocumentName, DocumentRef, Edge, EffortPhase, Group, Lane, LaneKey, LeadAgent,
    MainNode, MainThread, ModelNode, NodeBase, NodeId, NodePhase, PastAgent, PlaceholderId,
    PlaceholderNode, PrNode, PrView, RecordedState, RoomSummary, SpecNode, Stage, TicketNode,
};
use agent_flow_schema::status_record::Resolution;
use agent_flow_schema::vocab::{
    AbsPath, AgentName, AgentRole, EffortId, EpochMs, Line, RoomKind, RoomStatus, RoomType,
    TicketId, TicketKind, TicketState, TicketType, Writer, WriterRole,
};

use crate::compile::RoomAt;
use crate::fold_room::room_adr;
use crate::fold_status::{FoldedStatus, StateRecord, TicketRecord};
use crate::markdown::{LinkContext, parse};
use crate::ownership::{
    Attachment, PastAttachment, RecordSet, agents_of, owner_at, resolve_states, tickets_of,
};

/// A Status Record line the fold could not take, and the ticket it names
/// (read from the line when it can be).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenStatusLine {
    /// Its Record.
    pub writer: Writer,
    /// `<writer>'s Status Record, line N: <why>`.
    pub error: String,
    /// Its stamp, or the effort's `open` when the line has none.
    pub since: EpochMs,
    /// The ticket it names.
    pub ticket: Option<TicketId>,
    /// A failed ticket header: what of it reads.
    pub header: Option<BrokenHeader>,
}

/// What of a failed ticket header reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrokenHeader {
    /// Its title, when it is one line.
    pub title: Option<Line>,
    /// Its Type, when it is one line.
    pub ticket_type: Option<Line>,
    /// The Group it names.
    pub group: Option<AgentName>,
}

/// Recorded states a ticket is finished in.
pub fn is_done(state: TicketState) -> bool {
    matches!(
        state,
        TicketState::Resolved
            | TicketState::Dropped
            | TicketState::Merged
            | TicketState::Cancelled
            | TicketState::Superseded
    )
}

/// The phase a recorded state draws as; `None` for open (derived instead).
fn recorded_phase(state: Option<&StateRecord>) -> Option<NodePhase> {
    // One arm per state, so a new state cannot draw silently as working.
    match state?.state {
        TicketState::Open => None,
        TicketState::Claimed
        | TicketState::Working
        | TicketState::Blocked
        | TicketState::Ready
        | TicketState::Accepted => Some(NodePhase::Working),
        TicketState::Resolved
        | TicketState::Dropped
        | TicketState::Merged
        | TicketState::Cancelled
        | TicketState::Superseded => Some(NodePhase::Done),
    }
}

/// Whether a ticket's header names it research ([`header_type`]'s reading).
fn is_research(t: &TicketRecord) -> bool {
    t.ticket_type
        .as_ref()
        .is_some_and(|ty| header_type(ty.as_str()).1 == Some(TicketType::Research))
}

/// What a ticket header's Type line reads as (ADR 0049): `<kind> (<type>)`
/// names the room's kind and the Ticket type it decides, `research` the
/// research type, and a bare kind its kind alone. In any case and spacing;
/// any other line reads as neither.
fn header_type(line: &str) -> (Option<RoomKind>, Option<TicketType>) {
    let line = line.trim().to_ascii_lowercase();
    if line == "research" {
        return (None, Some(TicketType::Research));
    }
    let kind_of = |word: &str| word.trim().parse::<RoomKind>().ok();
    let Some((kind, rest)) = line.split_once('(') else {
        return (kind_of(&line), None);
    };
    let (Some(kind), Some(room_type)) = (
        kind_of(kind),
        rest.strip_suffix(')')
            .filter(|inner| !inner.contains(['(', ')']))
            .and_then(|inner| inner.trim().parse::<RoomType>().ok()),
    ) else {
        return (None, None);
    };
    (Some(kind), Some(decided(room_type)))
}

/// The Ticket type a room's type decides.
const fn decided(room_type: RoomType) -> TicketType {
    match room_type {
        RoomType::Domain => TicketType::Domain,
        RoomType::Technical => TicketType::Technical,
        RoomType::Experience => TicketType::Experience,
    }
}

/// A ticket's Ticket type and its room's kind (ADR 0049): a build ticket is
/// build; a decision ticket with a room takes its room's Record (an old
/// room with no type gives none); before its room, its header's Type line.
/// A room whose Record has no line yet (a moment before its first write)
/// or never folded is no room here: a folded Record always names its kind.
fn type_and_kind(
    kind: TicketKind,
    room: Option<&RoomSummary>,
    line: Option<&Line>,
) -> (Option<TicketType>, Option<RoomKind>) {
    match (kind, room.filter(|r| r.kind.is_some())) {
        (TicketKind::Build, _) => (Some(TicketType::Build), None),
        (TicketKind::Decision, Some(room)) => (room.room_type.map(decided), room.kind),
        (TicketKind::Decision, None) => {
            let (kind, ticket_type) = line.map_or((None, None), |l| header_type(l.as_str()));
            (ticket_type, kind)
        }
    }
}

/// The agent that did a ticket's work (ADR 0049): the last room or lane
/// among its past agents, or on a research ticket its last helper (the
/// research agent). Never a past Reviewer, nor a helper on another ticket.
fn last_worker<'a>(
    past: impl Iterator<Item = &'a PastAttachment>,
    ticket_type: Option<TicketType>,
) -> Option<AttachedAgent> {
    let research = ticket_type == Some(TicketType::Research);
    past.filter(|p| match p.attachment.attach.role {
        AgentRole::Room | AgentRole::Lane => true,
        AgentRole::Helper => research,
        AgentRole::Orch | AgentRole::Reviewer => false,
    })
    .max_by_key(|p| (p.attachment.attach.at, p.until))
    .map(|p| attached_agent(&p.attachment))
}

/// The agent a ticket's node leads with (ADR 0049): its first attached room
/// or lane, else on a research ticket its first attached helper (the
/// research agent); else its last worker, past. A Reviewer or another helper
/// never leads.
fn lead_agent<'a>(
    attached: impl Iterator<Item = &'a Attachment> + Clone,
    last_worker: Option<&AttachedAgent>,
    ticket_type: Option<TicketType>,
) -> Option<LeadAgent> {
    let research = ticket_type == Some(TicketType::Research);
    let mut helpers = attached
        .clone()
        .filter(|a| a.attach.role == AgentRole::Helper);
    let live = attached
        .clone()
        .find(|a| matches!(a.attach.role, AgentRole::Room | AgentRole::Lane))
        .or_else(|| if research { helpers.next() } else { None });
    match live {
        Some(a) => Some(LeadAgent {
            agent: attached_agent(a),
            past: false,
        }),
        None => last_worker.map(|agent| LeadAgent {
            agent: agent.clone(),
            past: true,
        }),
    }
}

/// A node id from a fixed word.
fn node_id(text: &str) -> Result<NodeId, InvalidValue> {
    NodeId::try_from(text)
}

/// A ticket's Swimlane key.
fn lane_of(t: &TicketRecord) -> Result<LaneKey, InvalidValue> {
    let key = match (t.id.kind(), &t.group, &t.stage) {
        (TicketKind::Decision, _, _) if is_research(t) => "research".to_owned(),
        (TicketKind::Decision, _, _) => "decisions".to_owned(),
        (TicketKind::Build, Some(group), _) => format!("group:{group}"),
        (TicketKind::Build, None, Some(stage)) => format!("stage:{stage}"),
        (TicketKind::Build, None, None) => "build".to_owned(),
    };
    LaneKey::try_from(key)
}

/// A Swimlane's place, top to bottom: main, research, decisions, spec, each
/// Group, each Stage, build, ship.
fn lane_order(key: &LaneKey) -> u8 {
    let key = key.as_str();
    if key.starts_with("group:") {
        return 4;
    }
    if key.starts_with("stage:") {
        return 5;
    }
    match key {
        "main" => 0,
        "research" => 1,
        "decisions" => 2,
        "spec" => 3,
        "ship" => 7,
        _ => 6,
    }
}

/// A fixed Swimlane's title.
fn lane_title(key: &str) -> &str {
    match key {
        "main" => "Main session",
        "research" => "Research",
        "decisions" => "Decisions",
        "spec" => "Spec",
        "build" => "Build",
        "ship" => "Ship",
        other => other.split_once(':').map_or(other, |(_, name)| name),
    }
}

/// The edges over a set of tickets, each with the header `header_of` gives it.
fn edges_over<'a>(
    ids: &[TicketId],
    header_of: &dyn Fn(&TicketId) -> Option<&'a TicketRecord>,
    placeholders: bool,
    pr: bool,
) -> Result<Vec<Edge>, InvalidValue> {
    let present: BTreeSet<&TicketId> = ids.iter().collect();
    let blockers_in = |id: &TicketId| -> Vec<TicketId> {
        header_of(id)
            .into_iter()
            .flat_map(|h| &h.blockers)
            .filter(|b| present.contains(b))
            .cloned()
            .collect()
    };
    let (main, spec) = (NodeId::main(), node_id("spec")?);
    let decisions: Vec<&TicketId> = ids
        .iter()
        .filter(|id| id.kind() == TicketKind::Decision)
        .collect();
    let builds: Vec<&TicketId> = ids
        .iter()
        .filter(|id| id.kind() == TicketKind::Build)
        .collect();
    let waited_on: BTreeSet<TicketId> = ids.iter().flat_map(blockers_in).collect();
    let mut edges = Vec::new();
    let edge = |from: NodeId, to: NodeId| Edge { from, to };
    for id in &decisions {
        if blockers_in(id).is_empty() {
            edges.push(edge(main.clone(), NodeId::ticket(id)));
        }
    }
    for id in ids {
        for b in blockers_in(id) {
            edges.push(edge(NodeId::ticket(&b), NodeId::ticket(id)));
        }
    }
    let sinks: Vec<&&TicketId> = decisions
        .iter()
        .filter(|id| !waited_on.contains(**id))
        .collect();
    if sinks.is_empty() {
        edges.push(edge(main.clone(), spec.clone()));
    }
    for id in sinks {
        edges.push(edge(NodeId::ticket(id), spec.clone()));
    }
    for id in &builds {
        if blockers_in(id).is_empty() {
            edges.push(edge(spec.clone(), NodeId::ticket(id)));
        }
    }
    let pr_id = node_id("pr")?;
    if placeholders {
        let build = node_id(PlaceholderId::Build.into())?;
        edges.push(edge(spec, build.clone()));
        let to = if pr {
            pr_id
        } else {
            node_id(PlaceholderId::Pr.into())?
        };
        edges.push(edge(build, to));
    } else if pr {
        for id in builds.iter().filter(|id| !waited_on.contains(**id)) {
            edges.push(edge(NodeId::ticket(id), pr_id.clone()));
        }
    }
    Ok(edges)
}

/// The longest path from main along the edges (main is depth 0).
fn depths(edges: &[Edge]) -> BTreeMap<NodeId, u32> {
    fn depth(
        id: &NodeId,
        preds: &BTreeMap<&NodeId, Vec<&NodeId>>,
        memo: &mut BTreeMap<NodeId, u32>,
        visiting: &mut BTreeSet<NodeId>,
    ) -> u32 {
        if let Some(known) = memo.get(id) {
            return *known;
        }
        if !visiting.insert(id.clone()) {
            return 0;
        }
        let d = preds.get(id).map_or(0, |ps| {
            ps.iter()
                .map(|p| depth(p, preds, memo, visiting))
                .max()
                .map_or(0, |m| m + 1)
        });
        visiting.remove(id);
        memo.insert(id.clone(), d);
        d
    }
    let mut preds: BTreeMap<&NodeId, Vec<&NodeId>> = BTreeMap::new();
    for e in edges {
        preds.entry(&e.to).or_default().push(&e.from);
    }
    let mut memo = BTreeMap::from([(NodeId::main(), 0)]);
    let mut visiting = BTreeSet::new();
    for e in edges {
        depth(&e.to, &preds, &mut memo, &mut visiting);
    }
    memo
}

/// The tickets only failed headers name, each with a header to lay it out
/// by: what the first failed header gives (its label when it has no title),
/// no blockers and no file.
pub fn broken_headers(
    lines: &[BrokenStatusLine],
    recorded: &BTreeMap<TicketId, TicketRecord>,
) -> BTreeMap<TicketId, TicketRecord> {
    let mut out = BTreeMap::new();
    for line in lines {
        let (Some(ticket), Some(header)) = (&line.ticket, &line.header) else {
            continue;
        };
        if recorded.contains_key(ticket) || out.contains_key(ticket) {
            continue;
        }
        let Some(title) = header
            .title
            .clone()
            .or_else(|| Line::try_from(ticket.label()).ok())
        else {
            continue;
        };
        let group = match (ticket.kind(), line.writer.role()) {
            (TicketKind::Decision, _) => None,
            (TicketKind::Build, WriterRole::Orch(name)) => AgentName::try_from(name).ok(),
            (TicketKind::Build, _) => header.group.clone(),
        };
        out.insert(
            ticket.clone(),
            TicketRecord {
                id: ticket.clone(),
                path: None,
                title,
                ticket_type: header.ticket_type.clone(),
                blockers: Vec::new(),
                owns: Vec::new(),
                follows: Vec::new(),
                pin: None,
                size: None,
                stage: None,
                group,
                since: line.since,
                at: line.since,
                seq: u32::MAX,
            },
        );
    }
    out
}

/// Which part of the effort is live, from its Status Records at a moment,
/// their broken lines then, and the decision tickets that have a room then
/// (a ticket with a room is never research): ship once the PR is open,
/// build once a build ticket exists, spec once every decision is done.
pub fn effort_phase(
    set: &RecordSet,
    room_tickets: &BTreeSet<TicketId>,
    broken: &[BrokenStatusLine],
) -> EffortPhase {
    let recorded = tickets_of(set);
    let failed = broken_headers(broken, &recorded);
    let tickets: Vec<&TicketRecord> = recorded.values().chain(failed.values()).collect();
    if set.main.pr.is_some() {
        return EffortPhase::Ship;
    }
    if tickets.iter().any(|t| t.id.kind() == TicketKind::Build) {
        return EffortPhase::Build;
    }
    let states = resolve_states(set).recorded;
    let decisions: Vec<&&TicketRecord> = tickets
        .iter()
        .filter(|t| t.id.kind() == TicketKind::Decision)
        .collect();
    let open: Vec<&&&TicketRecord> = decisions
        .iter()
        .filter(|t| !states.get(&t.id).is_some_and(|s| is_done(s.state)))
        .collect();
    if !decisions.is_empty() && open.is_empty() {
        return EffortPhase::Spec;
    }
    if open
        .iter()
        .all(|t| !room_tickets.contains(&t.id) && is_research(t))
    {
        EffortPhase::Research
    } else {
        EffortPhase::Decisions
    }
}

/// [`effort_phase`] after each write of a replay (the Scrubber's moments):
/// the same phase, read again only when a write moved what it reads, and
/// never once a build ticket exists (ticket 50).
///
/// A replay only appends: each Record's header, state and delegation logs
/// and the broken lines only grow, and main's PR, once open, stays open. So
/// the phase stands until one of those grows or a room opens. A build
/// ticket, recorded or named by a failed header, stays too: the phase is
/// build from then until the PR opens, and ship from then on.
#[derive(Debug, Default)]
pub struct PhaseFold {
    /// The phase last read, and what it was read from.
    last: Option<(EffortPhase, PhaseInputs)>,
}

/// How far a replay's inputs to [`effort_phase`] had grown.
#[derive(Debug)]
struct PhaseInputs {
    /// Per Record, in the set's order: its header, state and delegation
    /// logs' lengths.
    logs: Vec<[usize; 3]>,
    /// The broken lines' count.
    broken: usize,
    /// The decision tickets with a room.
    rooms: BTreeSet<TicketId>,
}

impl PhaseInputs {
    fn lengths(r: &FoldedStatus) -> [usize; 3] {
        [r.header_log.len(), r.state_log.len(), r.delegations.len()]
    }

    fn of(set: &RecordSet, room_tickets: &BTreeSet<TicketId>, broken: &[BrokenStatusLine]) -> Self {
        Self {
            logs: set.records().map(Self::lengths).collect(),
            broken: broken.len(),
            rooms: room_tickets.clone(),
        }
    }

    /// Whether the inputs are still these.
    fn same(
        &self,
        set: &RecordSet,
        room_tickets: &BTreeSet<TicketId>,
        broken: &[BrokenStatusLine],
    ) -> bool {
        self.broken == broken.len()
            && &self.rooms == room_tickets
            && set
                .records()
                .map(Self::lengths)
                .eq(self.logs.iter().copied())
    }
}

impl PhaseFold {
    /// The phase after the write just applied: [`effort_phase`] of the
    /// replay's Records, broken lines and rooms as they stand now. The set,
    /// the lines and the rooms are the ones the previous call saw, grown.
    pub fn after(
        &mut self,
        set: &RecordSet,
        room_tickets: &BTreeSet<TicketId>,
        broken: &[BrokenStatusLine],
    ) -> EffortPhase {
        if set.main.pr.is_some() {
            return EffortPhase::Ship;
        }
        if let Some((phase, read)) = &self.last
            && (*phase == EffortPhase::Build || read.same(set, room_tickets, broken))
        {
            return *phase;
        }
        let phase = effort_phase(set, room_tickets, broken);
        self.last = Some((phase, PhaseInputs::of(set, room_tickets, broken)));
        phase
    }
}

/// A block's rolled-up phase: waiting if anything waits, working if anything
/// works (or its Orch is attached), done when all is done, ready to start if
/// anything is, `None` before any ticket exists, else next.
pub fn roll_up(phases: &[Option<NodePhase>], orch_working: bool) -> Option<NodePhase> {
    let has = |p: NodePhase| phases.contains(&Some(p));
    if has(NodePhase::Waiting) {
        return Some(NodePhase::Waiting);
    }
    if has(NodePhase::Working) || orch_working {
        return Some(NodePhase::Working);
    }
    if !phases.is_empty() && phases.iter().all(|p| *p == Some(NodePhase::Done)) {
        return Some(NodePhase::Done);
    }
    if has(NodePhase::ReadyToStart) {
        return Some(NodePhase::ReadyToStart);
    }
    if phases.iter().all(Option::is_none) {
        return None;
    }
    Some(NodePhase::Next)
}

/// A block starts collapsed when nothing in it is live.
pub fn collapsed_by_default(state: Option<NodePhase>) -> bool {
    matches!(state, None | Some(NodePhase::Done | NodePhase::Next))
}

/// An attachment as a node draws it. Liveness and "Open in T3" are the live
/// compile's, never the graph's.
pub fn attached_agent(a: &Attachment) -> AttachedAgent {
    let w = &a.attach;
    AttachedAgent {
        name: w.name.clone(),
        role: w.role,
        sub_session: w.role.is_sub_session(),
        since: w.at,
        writer: a.writer.clone(),
        thread: w.thread.clone(),
        agent_id: w.agent_id.clone(),
        agent: w.agent.clone(),
        harness: w.harness,
        branch: w.branch.clone(),
        base: w.base.clone(),
        worktree: w.worktree.clone(),
        t3: None,
        liveness: None,
    }
}

fn past_agent(p: &PastAttachment) -> PastAgent {
    let w = &p.attachment.attach;
    PastAgent {
        name: w.name.clone(),
        role: w.role,
        agent: w.agent.clone(),
        harness: w.harness,
        writer: p.attachment.writer.clone(),
        since: w.at,
        until: p.until,
    }
}

/// What the graph is built from.
#[derive(Debug, Clone, Copy)]
pub struct GraphInput<'a> {
    /// The effort.
    pub effort: &'a EffortId,
    /// The repo root, the base of relative links.
    pub repo_root: &'a AbsPath,
    /// Every Status Record folded over the whole effort.
    pub end: &'a RecordSet,
    /// Every Status Record folded at the moment compiled.
    pub at: &'a RecordSet,
    /// Every Status Record's broken lines over the whole effort.
    pub broken_end: &'a [BrokenStatusLine],
    /// Every Status Record's broken lines at the moment compiled.
    pub broken_at: &'a [BrokenStatusLine],
    /// Those that still stand then (what shows broken).
    pub standing: &'a [BrokenStatusLine],
    /// Every room at the moment compiled.
    pub rooms: &'a [RoomAt],
    /// Every room at the end of the effort, for the collapse defaults.
    pub rooms_end: &'a [RoomAt],
    /// The effort is Finished at the moment compiled.
    pub finished_at: bool,
    /// The effort is Finished at its end.
    pub finished_end: bool,
    /// The effort's PR as the model quotes it, at the moment.
    pub pr_at: Option<&'a PrView>,
    /// Whether a PR is recorded by the end.
    pub pr_end: bool,
}

/// The graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// Every node, main first.
    pub nodes: Vec<ModelNode>,
    /// Every edge.
    pub edges: Vec<Edge>,
    /// The Swimlanes, top to bottom.
    pub lanes: Vec<Lane>,
    /// The decisions block.
    pub decisions: BlockBase,
    /// The Groups.
    pub groups: Vec<Group>,
    /// The Stages.
    pub stages: Vec<Stage>,
    /// The one link context, from every node's Document list.
    pub link_context: LinkContext,
    /// State writes on a ticket no Record records at the moment: why, since
    /// when, and the standing claim (they belong to no node).
    pub stray: Vec<(String, EpochMs, Vec<agent_flow_schema::model::Claim>)>,
}

/// A ticket's phase, and its derived state while its recorded one is open.
type Phase = (NodePhase, Option<DerivedState>);

/// Each ticket's phase from Records folded at one time (see the module doc).
fn phases_of<'a>(
    ids: &[TicketId],
    records: &RecordSet,
    finished: bool,
    rooms: &[RoomAt],
    is_ghost: &dyn Fn(&TicketId) -> bool,
    header_of: &dyn Fn(&TicketId) -> Option<&'a TicketRecord>,
) -> BTreeMap<TicketId, Phase> {
    let states = resolve_states(records);
    let agents = agents_of(records);
    // A room waits on Bernardo only while no Send of his to it is
    // outstanding; with one outstanding its ticket works (ADR 0046).
    let room_waits = |id: &TicketId| {
        rooms.iter().any(|r| {
            &r.summary.ticket == id
                && r.summary.outstanding.is_none()
                && r.fold
                    .folded
                    .record
                    .as_ref()
                    .is_some_and(|rec| rec.status == RoomStatus::Waiting)
        })
    };
    let room_has_send = |id: &TicketId| {
        rooms
            .iter()
            .any(|r| &r.summary.ticket == id && r.summary.outstanding.is_some())
    };
    let state_of = |id: &TicketId| {
        if is_ghost(id) {
            None
        } else {
            states.recorded.get(id)
        }
    };
    let done = |id: &TicketId| recorded_phase(state_of(id)) == Some(NodePhase::Done);
    let stopped = |id: &TicketId| {
        !finished
            && records
                .main
                .asks
                .iter()
                .any(|a| a.is_open() && a.ticket.as_ref() == Some(id))
    };
    let mut out = BTreeMap::new();
    for id in ids {
        let phase = if is_ghost(id) {
            (NodePhase::Next, None)
        } else {
            let recorded = recorded_phase(state_of(id));
            if stopped(id) || (recorded != Some(NodePhase::Done) && room_waits(id)) {
                (NodePhase::Waiting, None)
            } else if recorded != Some(NodePhase::Done) && room_has_send(id) {
                (NodePhase::Working, None)
            } else if let Some(recorded) = recorded {
                (recorded, None)
            } else if agents
                .attached
                .iter()
                .any(|a| &a.attach.ticket == id && a.attach.role != AgentRole::Orch)
            {
                (NodePhase::Working, None)
            } else if header_of(id).is_none_or(|h| h.blockers.iter().all(done)) {
                (NodePhase::ReadyToStart, Some(DerivedState::ReadyToStart))
            } else {
                (NodePhase::Next, Some(DerivedState::Next))
            }
        };
        out.insert(id.clone(), phase);
    }
    out
}

fn base(lane: LaneKey, depth: u32, phase: NodePhase) -> NodeBase {
    NodeBase {
        lane,
        depth,
        phase,
        ghost: false,
        attention: false,
        documents: Vec::new(),
        broken: None,
        state_word: String::new(),
        needs_you: false,
        state_text: String::new(),
    }
}

/// A broken state from one line's parts.
pub fn broken_state(
    error: &str,
    since: EpochMs,
    claims: Vec<agent_flow_schema::model::Claim>,
) -> Result<BrokenState, InvalidValue> {
    Ok(BrokenState {
        error: one_line(error)?,
        since,
        claims,
    })
}

/// `text` as a [`Line`]: line breaks become spaces, and it is cut to 500
/// characters.
pub fn one_line(text: &str) -> Result<Line, InvalidValue> {
    let cleaned: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .take(500)
        .collect();
    Line::try_from(cleaned)
}

/// The Documents of every node, placed as the module doc says.
struct Documents {
    by_node: BTreeMap<String, Vec<DocumentRef>>,
}

impl Documents {
    fn add(&mut self, node: &str, segment: &DocTicket, kind: DocumentKind, path: &AbsPath) {
        let Some(name) = path.as_str().rsplit('/').next() else {
            return;
        };
        let Ok(document) = DocumentName::try_from(name) else {
            return;
        };
        let shared: &[&str] = if node == "main" || node == "spec" {
            &["main", "spec"]
        } else {
            &[node]
        };
        let listed = shared.iter().any(|n| {
            self.by_node
                .get(*n)
                .is_some_and(|docs| docs.iter().any(|d| d.document == document))
        });
        if listed {
            return;
        }
        self.by_node
            .entry(node.to_owned())
            .or_default()
            .push(DocumentRef {
                kind,
                ticket: segment.clone(),
                document,
                path: path.clone(),
            });
    }

    fn of(&self, node: &str) -> Vec<DocumentRef> {
        self.by_node.get(node).cloned().unwrap_or_default()
    }
}

/// Build the graph (see the module doc).
pub fn build_graph(input: &GraphInput<'_>) -> Result<Graph, InvalidValue> {
    let recorded_end = tickets_of(input.end);
    let recorded_at = tickets_of(input.at);
    let mut end_tickets = broken_headers(input.broken_end, &recorded_end);
    end_tickets.extend(recorded_end);
    let mut at_tickets = broken_headers(input.broken_at, &recorded_at);
    at_tickets.extend(recorded_at);
    let by_number = |a: &TicketId, b: &TicketId| a.number().cmp(&b.number());
    let mut decisions: Vec<TicketId> = end_tickets
        .keys()
        .filter(|id| id.kind() == TicketKind::Decision)
        .cloned()
        .collect();
    decisions.sort_by(by_number);
    let mut builds: Vec<TicketId> = end_tickets
        .keys()
        .filter(|id| id.kind() == TicketKind::Build)
        .cloned()
        .collect();
    builds.sort_by(by_number);
    let ordered: Vec<TicketId> = decisions.iter().chain(builds.iter()).cloned().collect();
    let placeholders = builds.is_empty();

    // Borrowed, never copied: a header may own dozens of paths, and the
    // graph asks for each many times over (ticket 50).
    let final_header = |id: &TicketId| end_tickets.get(id);
    let header_at = |id: &TicketId| at_tickets.get(id).or_else(|| end_tickets.get(id));
    let is_ghost = |id: &TicketId| !at_tickets.contains_key(id);

    let depth_of = depths(&edges_over(
        &ordered,
        &final_header,
        placeholders,
        input.pr_end,
    )?);
    let edges = edges_over(&ordered, &header_at, placeholders, input.pr_end)?;
    let depth = |id: &NodeId| depth_of.get(id).copied().unwrap_or(0);

    let states = resolve_states(input.at);
    let agents = agents_of(input.at);
    let state_of = |id: &TicketId| {
        if is_ghost(id) {
            None
        } else {
            states.recorded.get(id)
        }
    };

    let phase_of = phases_of(
        &ordered,
        input.at,
        input.finished_at,
        input.rooms,
        &is_ghost,
        &header_at,
    );
    let end_phase_of = phases_of(
        &ordered,
        input.end,
        input.finished_end,
        input.rooms_end,
        &|_| false,
        &final_header,
    );
    let phase_at = |id: &TicketId| {
        if is_ghost(id) {
            None
        } else {
            phase_of.get(id).map(|p| p.0)
        }
    };

    // Documents, every node's, before any string is parsed.
    let main_segment = DocTicket::try_from("main")?;
    let mut docs = Documents {
        by_node: BTreeMap::new(),
    };
    for id in &ordered {
        if let Some(path) = header_at(id).and_then(|h| h.path.as_ref()) {
            docs.add(
                id.as_str(),
                &DocTicket::ticket(id),
                DocumentKind::Ticket,
                path,
            );
        }
    }
    let ticket_by_path: BTreeMap<AbsPath, TicketId> = ordered
        .iter()
        .filter_map(|id| {
            header_at(id)
                .and_then(|h| h.path.clone())
                .map(|p| (p, id.clone()))
        })
        .collect();
    let mut research_by_path: BTreeMap<AbsPath, TicketId> = BTreeMap::new();
    for id in &decisions {
        if let Some(Resolution::Research { path }) =
            state_of(id).and_then(|s| s.resolution.as_ref())
        {
            research_by_path.insert(path.clone(), id.clone());
        }
    }
    for record in input.at.records() {
        for path in record.documents.iter().flat_map(|d| &d.value) {
            let name = path.as_str().rsplit('/').next().unwrap_or_default();
            if let Some(ticket) = ticket_by_path.get(path) {
                docs.add(
                    ticket.as_str(),
                    &DocTicket::ticket(ticket),
                    DocumentKind::Ticket,
                    path,
                );
            } else if let Some(research) = research_by_path.get(path) {
                docs.add(
                    research.as_str(),
                    &DocTicket::ticket(research),
                    DocumentKind::Research,
                    path,
                );
            } else if name == "spec.md" {
                docs.add("spec", &main_segment, DocumentKind::Spec, path);
            } else if name == "CONTEXT.md" {
                docs.add("main", &main_segment, DocumentKind::Context, path);
            } else {
                docs.add("main", &main_segment, DocumentKind::Other, path);
            }
        }
    }
    for (path, id) in &research_by_path {
        docs.add(
            id.as_str(),
            &DocTicket::ticket(id),
            DocumentKind::Research,
            path,
        );
    }
    let room_of = |id: &TicketId| input.rooms.iter().find(|r| &r.summary.ticket == id);
    let mut adr_of: BTreeMap<TicketId, (AbsPath, Option<Line>)> = BTreeMap::new();
    for id in &decisions {
        let Some(record) = room_of(id).and_then(|r| r.fold.folded.record.as_ref()) else {
            continue;
        };
        if is_ghost(id) || record.status != RoomStatus::Resolved {
            continue;
        }
        docs.add(
            id.as_str(),
            &DocTicket::ticket(id),
            DocumentKind::Resolved,
            &record.resolved_path,
        );
        if let Some((path, title)) = room_adr(record) {
            docs.add(
                id.as_str(),
                &DocTicket::ticket(id),
                DocumentKind::Adr,
                &path,
            );
            adr_of.insert(id.clone(), (path, title));
        }
    }
    let link_context = LinkContext {
        effort: input.effort.clone(),
        base: input.repo_root.clone(),
        documents: docs.by_node.values().flatten().cloned().collect(),
    };

    // Each node's first standing broken line; main's takes main's lines
    // that name no node shown at the moment.
    let on_graph: BTreeSet<&TicketId> = ordered.iter().filter(|id| !is_ghost(id)).collect();
    let mut broken_line: BTreeMap<String, BrokenState> = BTreeMap::new();
    for line in input.standing {
        let node = match &line.ticket {
            Some(t) if on_graph.contains(t) => Some(t.as_str().to_owned()),
            _ if line.writer == Writer::main() => Some("main".to_owned()),
            _ => None,
        };
        if let Some(node) = node
            && !broken_line.contains_key(&node)
        {
            broken_line.insert(node, broken_state(&line.error, line.since, Vec::new())?);
        }
    }

    // Main.
    let at_main = &input.at.main;
    let ask_flag = !input.finished_at
        && at_main
            .asks
            .iter()
            .any(|a| a.is_open() && a.ticket.is_none());
    let orchs: Vec<AttachedAgent> = agents
        .attached
        .iter()
        .filter(|a| a.attach.role == AgentRole::Orch)
        .map(attached_agent)
        .collect();
    let main_lane = LaneKey::try_from("main")?;
    let main = MainNode {
        node: NodeBase {
            documents: docs.of("main"),
            broken: broken_line.get("main").cloned(),
            ..base(
                main_lane,
                0,
                if ask_flag {
                    NodePhase::Waiting
                } else {
                    NodePhase::Working
                },
            )
        },
        address: at_main.main_address().cloned(),
        threads: at_main
            .mains
            .iter()
            .filter_map(|m| {
                m.address
                    .clone()
                    .map(|address| MainThread { address, at: m.at })
            })
            .collect(),
        agent: None,
        t3: None,
        live: None,
        down_since: None,
        liveness: None,
        ask_flag,
        pr: input.pr_at.cloned(),
        agents: orchs,
        drill: None,
    };

    // Tickets.
    let mut tickets: Vec<TicketNode> = Vec::new();
    for id in &ordered {
        let (Some(header), Some(last)) = (header_at(id), final_header(id)) else {
            continue;
        };
        let ghost = is_ghost(id);
        let recorded = state_of(id).map(|s| RecordedState {
            state: s.state,
            sha: s.sha.clone(),
            resolution: s.resolution.clone(),
            note: s.note.clone(),
            note_md: s.note.as_ref().map(|n| parse(n.as_str(), &link_context)),
            other_provider_unavailable: s.other_provider_unavailable.clone(),
            at: s.at,
            writer: s.writer.clone(),
        });
        let (phase, derived) = phase_of.get(id).copied().unwrap_or((NodePhase::Next, None));
        let broken = if ghost {
            None
        } else if let Some(conflict) = states.broken.get(id) {
            Some(broken_state(
                &conflict.error,
                conflict.since,
                conflict.claims.clone(),
            )?)
        } else {
            broken_line.get(id.as_str()).cloned()
        };
        let on_ticket =
            |a: &&Attachment| &a.attach.ticket == id && a.attach.role != AgentRole::Orch;
        let adr = adr_of.get(id).map(|(path, title)| AdrRef {
            path: path.clone(),
            title: title.clone(),
            document: docs
                .of(id.as_str())
                .into_iter()
                .find(|d| &d.path == path)
                .map(|d| d.document),
        });
        let owner = if ghost {
            owner_at(&input.end.main, id, None)
        } else {
            owner_at(at_main, id, None)
        };
        let asks = if input.finished_at || ghost {
            Vec::new()
        } else {
            at_main
                .asks
                .iter()
                .filter(|a| a.is_open() && a.ticket.as_ref() == Some(id))
                .map(|a| a.number)
                .collect()
        };
        let past_on_ticket = || {
            agents.past.iter().filter(|p| {
                &p.attachment.attach.ticket == id && p.attachment.attach.role != AgentRole::Orch
            })
        };
        let room = room_of(id).map(|r| r.summary.clone());
        let (type_badge, room_kind) =
            type_and_kind(id.kind(), room.as_ref(), header.ticket_type.as_ref());
        let worker = if ghost {
            None
        } else {
            last_worker(past_on_ticket(), type_badge)
        };
        tickets.push(TicketNode {
            id: id.clone(),
            kind: id.kind(),
            number: id.number(),
            label: id.label(),
            title: header.title.clone(),
            ticket_type: header.ticket_type.clone(),
            type_badge,
            room_kind,
            lead: if ghost {
                None
            } else {
                lead_agent(
                    agents.attached.iter().filter(on_ticket),
                    worker.as_ref(),
                    type_badge,
                )
            },
            last_worker: worker,
            node: NodeBase {
                ghost,
                documents: docs.of(id.as_str()),
                broken,
                ..base(lane_of(last)?, depth(&NodeId::ticket(id)), phase)
            },
            recorded,
            derived,
            size: header.size,
            stage: header.stage.clone(),
            group: last.group.clone(),
            owner,
            pin: header.pin.clone(),
            owns: header.owns.clone(),
            follows: header.follows.clone(),
            agents: if ghost {
                Vec::new()
            } else {
                agents
                    .attached
                    .iter()
                    .filter(on_ticket)
                    .map(attached_agent)
                    .collect()
            },
            past_agents: if ghost {
                Vec::new()
            } else {
                past_on_ticket().map(past_agent).collect()
            },
            adr,
            blockers: header.blockers.clone(),
            unblocks: ordered
                .iter()
                .filter(|other| header_at(other).is_some_and(|h| h.blockers.contains(id)))
                .cloned()
                .collect(),
            room,
            asks,
            since: header.since,
            drill: None,
            reviewer_drill: None,
        });
    }

    // The spec, the placeholders and the PR.
    let live_decisions: Vec<&TicketId> = decisions.iter().filter(|id| !is_ghost(id)).collect();
    let spec_phase = if builds.iter().any(|id| !is_ghost(id)) {
        NodePhase::Done
    } else if !live_decisions.is_empty()
        && live_decisions
            .iter()
            .all(|id| recorded_phase(state_of(id)) == Some(NodePhase::Done))
    {
        NodePhase::Working
    } else {
        NodePhase::Next
    };
    let spec_id = node_id("spec")?;
    let spec = SpecNode {
        node: NodeBase {
            documents: docs.of("spec"),
            ..base(
                LaneKey::try_from("spec")?,
                depth_of.get(&spec_id).copied().unwrap_or(1),
                spec_phase,
            )
        },
    };
    let mut nodes: Vec<ModelNode> = vec![ModelNode::Main(Box::new(main))];
    let (decision_nodes, build_nodes): (Vec<TicketNode>, Vec<TicketNode>) = tickets
        .into_iter()
        .partition(|t| t.kind == TicketKind::Decision);
    nodes.extend(
        decision_nodes
            .into_iter()
            .map(|t| ModelNode::Ticket(Box::new(t))),
    );
    nodes.push(ModelNode::Spec(Box::new(spec)));
    nodes.extend(
        build_nodes
            .into_iter()
            .map(|t| ModelNode::Ticket(Box::new(t))),
    );
    let ship = LaneKey::try_from("ship")?;
    if placeholders {
        let id = node_id(PlaceholderId::Build.into())?;
        nodes.push(ModelNode::Placeholder(Box::new(PlaceholderNode {
            id: PlaceholderId::Build,
            node: base(LaneKey::try_from("build")?, depth(&id), NodePhase::Next),
        })));
        if !input.pr_end {
            let id = node_id(PlaceholderId::Pr.into())?;
            nodes.push(ModelNode::Placeholder(Box::new(PlaceholderNode {
                id: PlaceholderId::Pr,
                node: base(ship.clone(), depth(&id), NodePhase::Next),
            })));
        }
    }
    if input.pr_end {
        let ghost = input.pr_at.is_none();
        nodes.push(ModelNode::Pr(Box::new(PrNode {
            node: NodeBase {
                ghost,
                ..base(
                    ship,
                    depth(&node_id("pr")?),
                    if ghost {
                        NodePhase::Next
                    } else {
                        NodePhase::Working
                    },
                )
            },
            pr: input.pr_at.cloned(),
        })));
    }

    // Groups and Stages.
    let end_agents = agents_of(input.end);
    let orch_of = |attached: &[Attachment], orch: &str| {
        attached
            .iter()
            .find(|a| {
                a.writer == Writer::main()
                    && a.attach.role == AgentRole::Orch
                    && a.attach.name.as_str() == orch
            })
            .map(attached_agent)
    };
    let mut orch_names: BTreeSet<String> = input
        .end
        .orchs
        .iter()
        .filter_map(|r| r.orch().map(str::to_owned))
        .collect();
    for id in &builds {
        if let Some(group) = final_header(id).and_then(|h| h.group.as_ref()) {
            orch_names.insert(group.to_string());
        }
    }
    let mut groups = Vec::new();
    for orch in &orch_names {
        let Ok(name) = AgentName::try_from(orch.as_str()) else {
            continue;
        };
        let members: Vec<TicketId> = builds
            .iter()
            .filter(|id| final_header(id).and_then(|h| h.group.as_ref()) == Some(&name))
            .cloned()
            .collect();
        let orch_agent = orch_of(&agents.attached, orch);
        let state = roll_up(
            &members.iter().map(phase_at).collect::<Vec<_>>(),
            orch_agent.is_some(),
        );
        let collapsed = collapsed_by_default(roll_up(
            &members
                .iter()
                .map(|id| end_phase_of.get(id).map(|p| p.0))
                .collect::<Vec<_>>(),
            orch_of(&end_agents.attached, orch).is_some(),
        ));
        let writer = Writer::orch(&name);
        groups.push(Group {
            block: BlockBase {
                key: CollapseKey::try_from(format!("group:{orch}"))?,
                state,
                collapsed_by_default: collapsed,
                collapsed,
                tickets: members,
            },
            orch: name,
            orch_agent,
            title: input
                .at
                .record(&writer)
                .and_then(|r| r.group.as_ref())
                .map(|g| g.value.clone()),
        });
    }
    let mut stage_names: Vec<Line> = Vec::new();
    for id in &builds {
        if let Some(stage) = final_header(id).and_then(|h| h.stage.as_ref())
            && !stage_names.contains(stage)
        {
            stage_names.push(stage.clone());
        }
    }
    let mut stages = Vec::new();
    for name in stage_names {
        let members: Vec<TicketId> = builds
            .iter()
            .filter(|id| final_header(id).and_then(|h| h.stage.as_ref()) == Some(&name))
            .cloned()
            .collect();
        let state = roll_up(&members.iter().map(phase_at).collect::<Vec<_>>(), false);
        let collapsed = collapsed_by_default(roll_up(
            &members
                .iter()
                .map(|id| end_phase_of.get(id).map(|p| p.0))
                .collect::<Vec<_>>(),
            false,
        ));
        stages.push(Stage {
            block: BlockBase {
                key: CollapseKey::try_from(format!("stage:{name}"))?,
                state,
                collapsed_by_default: collapsed,
                collapsed,
                tickets: members,
            },
            name,
        });
    }

    // Swimlanes.
    let mut lane_keys: Vec<LaneKey> = Vec::new();
    for n in &nodes {
        let key = &n.base().lane;
        if !lane_keys.contains(key) {
            lane_keys.push(key.clone());
        }
    }
    lane_keys.sort_by_key(lane_order);
    let lanes = lane_keys
        .into_iter()
        .map(|key| {
            let group = key
                .as_str()
                .strip_prefix("group:")
                .and_then(|orch| groups.iter().find(|g| g.orch.as_str() == orch));
            let title = group
                .and_then(|g| g.title.as_ref())
                .map_or_else(|| lane_title(key.as_str()).to_owned(), Line::to_string);
            Lane {
                title,
                orch: group.and_then(|g| g.orch_agent.clone()),
                key,
            }
        })
        .collect();

    let decisions_state = roll_up(&decisions.iter().map(phase_at).collect::<Vec<_>>(), false);
    let decisions_collapsed = collapsed_by_default(roll_up(
        &decisions
            .iter()
            .map(|id| end_phase_of.get(id).map(|p| p.0))
            .collect::<Vec<_>>(),
        false,
    ));

    // State writes on a ticket no Record records at the moment.
    let mut stray = Vec::new();
    for record in input.at.records() {
        let mut seen: BTreeSet<&TicketId> = BTreeSet::new();
        for w in &record.state_log {
            if at_tickets.contains_key(&w.ticket) || !seen.insert(&w.ticket) {
                continue;
            }
            let Some(standing) = record.state_log.iter().rev().find(|x| x.ticket == w.ticket)
            else {
                continue;
            };
            stray.push((
                format!(
                    "{}'s Status Record writes {}'s state, but no Status Record records the ticket",
                    record.writer,
                    w.ticket.label()
                ),
                w.record.at,
                vec![crate::ownership::claim_of(&standing.record)],
            ));
        }
    }

    Ok(Graph {
        nodes,
        edges,
        lanes,
        decisions: BlockBase {
            key: CollapseKey::try_from("decisions")?,
            state: decisions_state,
            collapsed_by_default: decisions_collapsed,
            collapsed: decisions_collapsed,
            tickets: decisions,
        },
        groups,
        stages,
        link_context,
        stray,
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

    use agent_flow_schema::model::{DerivedState, EffortModel, ModelNode, NodePhase};
    use agent_flow_schema::vocab::{EpochMs, TicketState};
    use serde_json::{Value, json};

    use std::collections::BTreeMap;

    use agent_flow_schema::model::TicketNode;
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{EffortId, Writer};

    use crate::compile::{
        DeviceDisplay, Entry, Moment, PrFact, SettledFact, Sources, StatusSource, compile,
    };

    // -- Fixtures ----------------------------------------------------------

    /// A Status Record write from `[writer, at, op]`.
    fn status_write(line: &Value) -> StatusWrite {
        let write = json!({ "v": 2, "at": line[1], "effort": "e-2026-12-12", "writer": line[0], "op": line[2] });
        serde_json::from_value(write).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    /// Sources from `[writer, at, op]` Status Record lines, each writer's
    /// in its own journal.
    fn sources(lines: &[Value]) -> Sources {
        let mut status: BTreeMap<String, Vec<Entry<StatusWrite>>> = BTreeMap::new();
        for line in lines {
            let journal = status
                .entry(line[0].as_str().unwrap().to_owned())
                .or_default();
            let n = u32::try_from(journal.len()).unwrap() + 1;
            journal.push(Entry::read(n, status_write(line)));
        }
        Sources {
            effort: EffortId::try_from("e-2026-12-12").unwrap(),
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
            rooms: Vec::new(),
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

    fn live(s: &Sources, now: u64) -> EffortModel {
        compile(s, None, Moment::Live { now: EpochMs(now) }).unwrap()
    }

    type Row = (
        &'static str,
        Option<NodePhase>,
        Option<DerivedState>,
        Option<TicketState>,
    );

    /// Each node's phase, and for a ticket its derived and recorded state.
    fn phases(m: &EffortModel, ids: &[&'static str]) -> Vec<Row> {
        ids.iter()
            .map(|id| {
                let n = m.nodes.iter().find(|n| n.id().as_str() == *id);
                match n {
                    Some(ModelNode::Ticket(t)) => (
                        *id,
                        Some(t.node.phase),
                        t.derived,
                        t.recorded.as_ref().map(|r| r.state),
                    ),
                    Some(other) => (*id, Some(other.base().phase), None, None),
                    None => (*id, None, None, None),
                }
            })
            .collect()
    }

    /// Next while a blocker is unfinished, ready to start once every blocker
    /// is done; a recorded `ready` is a build ticket's review state, and
    /// `merged` unblocks; the spec works once every decision is done. Ported
    /// from matt-board's test/seam1/03-effort-graph.test.ts ("decision
    /// tickets: next while a blocker is unfinished…", "build tickets: a
    /// recorded ready is the review state…").
    #[test]
    fn next_and_ready_to_start_follow_the_blockers() {
        use DerivedState::{Next as DNext, ReadyToStart as DReady};
        use NodePhase::{Done, Next, ReadyToStart, Working};
        use TicketState::{Claimed, Dropped, Merged, Ready, Resolved};
        let base = vec![
            open(1),
            ticket("main", 2, "decision:01", &[]),
            ticket("main", 2, "decision:02", &[]),
            ticket("main", 2, "decision:03", &["decision:01", "decision:02"]),
        ];
        let ids = ["decision:01", "decision:02", "decision:03", "spec"];
        let table: Vec<(Vec<Value>, Vec<Row>)> = vec![
            (
                vec![],
                vec![
                    ("decision:01", Some(ReadyToStart), Some(DReady), None),
                    ("decision:02", Some(ReadyToStart), Some(DReady), None),
                    ("decision:03", Some(Next), Some(DNext), None),
                    ("spec", Some(Next), None, None),
                ],
            ),
            (
                vec![
                    state("main", 3, "decision:01", "resolved"),
                    state("main", 3, "decision:02", "claimed"),
                ],
                vec![
                    ("decision:01", Some(Done), None, Some(Resolved)),
                    ("decision:02", Some(Working), None, Some(Claimed)),
                    ("decision:03", Some(Next), Some(DNext), None),
                    ("spec", Some(Next), None, None),
                ],
            ),
            (
                vec![
                    state("main", 3, "decision:01", "resolved"),
                    state("main", 4, "decision:02", "resolved"),
                ],
                vec![
                    ("decision:01", Some(Done), None, Some(Resolved)),
                    ("decision:02", Some(Done), None, Some(Resolved)),
                    ("decision:03", Some(ReadyToStart), Some(DReady), None),
                    ("spec", Some(Next), None, None),
                ],
            ),
            (
                vec![
                    state("main", 3, "decision:01", "resolved"),
                    state("main", 4, "decision:02", "resolved"),
                    state("main", 5, "decision:03", "dropped"),
                ],
                vec![
                    ("decision:01", Some(Done), None, Some(Resolved)),
                    ("decision:02", Some(Done), None, Some(Resolved)),
                    ("decision:03", Some(Done), None, Some(Dropped)),
                    ("spec", Some(Working), None, None),
                ],
            ),
        ];
        for (i, (extra, expected)) in table.into_iter().enumerate() {
            let mut lines = base.clone();
            lines.extend(extra);
            assert_eq!(
                phases(&live(&sources(&lines), 9), &ids),
                expected,
                "row {i}"
            );
        }

        let builds = |extra: &[Value]| {
            let mut lines = vec![
                open(1),
                ticket("main", 2, "build:01", &[]),
                ticket("main", 2, "build:02", &["build:01"]),
            ];
            lines.extend_from_slice(extra);
            phases(&live(&sources(&lines), 9), &["build:01", "build:02"])
        };
        let table: Vec<(Vec<Value>, Vec<Row>)> = vec![
            (
                vec![],
                vec![
                    ("build:01", Some(ReadyToStart), Some(DReady), None),
                    ("build:02", Some(Next), Some(DNext), None),
                ],
            ),
            (
                vec![state("main", 3, "build:01", "ready")],
                vec![
                    ("build:01", Some(Working), None, Some(Ready)),
                    ("build:02", Some(Next), Some(DNext), None),
                ],
            ),
            (
                vec![state("main", 3, "build:01", "merged")],
                vec![
                    ("build:01", Some(Done), None, Some(Merged)),
                    ("build:02", Some(ReadyToStart), Some(DReady), None),
                ],
            ),
        ];
        for (i, (extra, expected)) in table.into_iter().enumerate() {
            assert_eq!(builds(&extra), expected, "build row {i}");
        }
    }

    /// Before any build ticket the model carries the build and PR
    /// placeholders, chained after the spec; once one is recorded they are
    /// gone, also scrubbed back to before it, where the build ticket is a
    /// ghost. Ported from matt-board's test/seam1/03-effort-graph.test.ts
    /// ("before any build ticket…", "once a build ticket is recorded…").
    #[test]
    fn placeholders_stand_in_until_a_build_ticket() {
        let decisions = vec![open(1), ticket("main", 2, "decision:01", &[])];
        let built = [decisions.clone(), vec![ticket("main", 10, "build:01", &[])]].concat();
        // (placeholders: id, lane, phase; edges touching one; B1 a ghost;
        // the lanes). The ship lane holds the PR placeholder until a build
        // ticket exists; matt-board's fixture ticket was a research one, this
        // one is not.
        type Shape = (
            Vec<(String, String, NodePhase)>,
            Vec<String>,
            Option<bool>,
            Vec<&'static str>,
        );
        let placeholder = |id: &str, lane: &str| (id.to_owned(), lane.to_owned(), NodePhase::Next);
        let table: Vec<(&[Value], Moment, Shape)> = vec![
            (
                &decisions,
                Moment::Live { now: EpochMs(3) },
                (
                    vec![
                        placeholder("placeholder:build", "build"),
                        placeholder("placeholder:pr", "ship"),
                    ],
                    vec![
                        "spec>placeholder:build".to_owned(),
                        "placeholder:build>placeholder:pr".to_owned(),
                    ],
                    None,
                    vec!["main", "decisions", "spec", "build", "ship"],
                ),
            ),
            (
                &built,
                Moment::Live { now: EpochMs(11) },
                (
                    vec![],
                    vec![],
                    Some(false),
                    vec!["main", "decisions", "spec", "build"],
                ),
            ),
            (
                &built,
                Moment::At(EpochMs(9)),
                (
                    vec![],
                    vec![],
                    Some(true),
                    vec!["main", "decisions", "spec", "build"],
                ),
            ),
        ];
        for (lines, moment, expected) in table {
            let m = compile(&sources(lines), None, moment).unwrap();
            let placeholders = m
                .nodes
                .iter()
                .filter(|n| matches!(n, ModelNode::Placeholder(_)))
                .map(|n| {
                    (
                        n.id().to_string(),
                        n.base().lane.to_string(),
                        n.base().phase,
                    )
                })
                .collect();
            let edges = m
                .edges
                .iter()
                .map(|e| format!("{}>{}", e.from, e.to))
                .filter(|e| e.contains("placeholder:"))
                .collect();
            let ghost = m.nodes.iter().find_map(|n| match n {
                ModelNode::Ticket(t) if t.id.as_str() == "build:01" => Some(t.node.ghost),
                _ => None,
            });
            let lanes: Vec<String> = m.lanes.iter().map(|l| l.key.to_string()).collect();
            let lanes: Vec<&str> = lanes.iter().map(String::as_str).collect();
            let (p, e, g, l) = expected;
            assert_eq!(
                (placeholders, edges, ghost, lanes),
                (p, e, g, l),
                "{moment:?}"
            );
        }
    }

    /// A broken Status Record line breaks the node it names until a later
    /// line of the same Record on that ticket folds; a header that fails
    /// re-validation gives a broken node, never a missing one, titled from
    /// what of it reads, and a ghost before it; a line naming no ticket
    /// breaks main's node. Every broken line stays in the model's list.
    /// Ported from matt-board's test/seam1/06-revalidate.test.ts ("a
    /// malformed Status Record line gives a broken node…", "a recorded
    /// ticket header that fails re-validation gives a broken node…").
    #[test]
    fn broken_lines_break_their_nodes() {
        let broken = |line: u32, at: u64, error: &str, op: Value| Entry::Broken {
            line,
            error: error.to_owned(),
            at: Some(EpochMs(at)),
            raw: Some(json!({ "v": 2, "at": at, "writer": "main", "op": op })),
        };
        let journal = |healed: bool| {
            let mut s = sources(&[
                open(1),
                ticket("main", 2, "decision:01", &[]),
                ticket("main", 2, "decision:02", &["decision:01"]),
            ]);
            s.main.journal.extend([
                broken(
                    4,
                    5,
                    "op.state: unknown variant `sideways`",
                    json!({ "verb": "state", "ticket": "decision:02", "state": "sideways" }),
                ),
                broken(
                    5,
                    6,
                    "op.path: must be an absolute path",
                    json!({ "verb": "ticket", "id": "decision:04", "path": "issues/04.md", "title": "Migration" }),
                ),
                Entry::Broken {
                    line: 6,
                    error: "not JSON".to_owned(),
                    at: None,
                    raw: None,
                },
            ]);
            if healed {
                s.main.journal.push(Entry::read(
                    7,
                    status_write(&state("main", 7, "decision:02", "claimed")),
                ));
            }
            s
        };
        let line_of = |b: Option<&agent_flow_schema::model::BrokenState>| {
            b.map(|b| {
                let text = b.error.as_str();
                let rest = &text[text.find("line ").unwrap() + 5..];
                rest[..rest.find(':').unwrap()].parse::<u32>().unwrap()
            })
        };
        // (a later good line on 02, moment) → (02's broken line, 04 a ghost,
        // 04's broken line, main's broken line, broken lines in the model)
        type Marks = (Option<u32>, bool, Option<u32>, Option<u32>, usize);
        let table: [(bool, Moment, Marks); 6] = [
            (
                false,
                Moment::Live { now: EpochMs(9) },
                (Some(4), false, Some(5), Some(6), 3),
            ),
            (
                false,
                Moment::At(EpochMs(5)),
                (Some(4), true, None, Some(6), 2),
            ),
            (
                false,
                Moment::At(EpochMs(4)),
                (None, true, None, Some(6), 1),
            ),
            (
                true,
                Moment::Live { now: EpochMs(9) },
                (None, false, Some(5), Some(6), 3),
            ),
            (
                true,
                Moment::At(EpochMs(6)),
                (Some(4), false, Some(5), Some(6), 3),
            ),
            (true, Moment::At(EpochMs(2)), (None, true, None, Some(6), 1)),
        ];
        for (healed, moment, expected) in table {
            let m = compile(&journal(healed), None, moment).unwrap();
            let d04 = node(&m, "decision:04");
            let got = (
                line_of(node(&m, "decision:02").node.broken.as_ref()),
                d04.node.ghost,
                line_of(d04.node.broken.as_ref()),
                line_of(m.main().unwrap().node.broken.as_ref()),
                m.broken.len(),
            );
            assert_eq!(got, expected, "{healed} {moment:?}");
            assert!(node(&m, "decision:01").node.broken.is_none());
        }

        // What a broken node carries: the line's error and stamp, and its
        // header as far as it reads.
        let m = live(&journal(false), 9);
        let d02 = node(&m, "decision:02").node.broken.clone().unwrap();
        assert_eq!(
            (d02.error.as_str(), d02.since),
            (
                "main's Status Record, line 4: op.state: unknown variant `sideways`",
                EpochMs(5)
            )
        );
        let d04 = node(&m, "decision:04");
        assert_eq!(
            (
                d04.label.as_str(),
                d04.title.as_str(),
                d04.node.lane.as_str(),
                d04.recorded.is_none()
            ),
            ("04", "Migration", "decisions", true)
        );
        assert_eq!(
            m.broken
                .iter()
                .map(|b| b.error.as_str())
                .collect::<Vec<_>>(),
            [
                "main's Status Record, line 4: op.state: unknown variant `sideways`",
                "main's Status Record, line 5: op.path: must be an absolute path",
                "main's Status Record, line 6: not JSON",
            ]
        );
    }

    /// A state write on a ticket no Status Record records is a broken line
    /// of its own, carrying its claim, from its time; it makes no node. New
    /// in agent-flow (Orchs' Records, ADR 0026): matt-board had one Record.
    #[test]
    fn a_state_write_on_an_unrecorded_ticket_is_stray() {
        let s = sources(&[
            open(1),
            ticket("main", 2, "build:01", &[]),
            json!(["main", 3, { "verb": "delegate", "ticket": "build:01", "orch": "a" }]),
            json!(["orch:a", 4, { "verb": "group", "title": "Alpha" }]),
            state("orch:a", 5, "build:09", "working"),
        ]);
        let stray = (
            "orch:a's Status Record writes B9's state, but no Status Record records the ticket",
            EpochMs(5),
            1,
        );
        let table = [
            (Moment::At(EpochMs(4)), vec![]),
            (Moment::At(EpochMs(5)), vec![stray]),
            (Moment::Live { now: EpochMs(9) }, vec![stray]),
        ];
        for (moment, expected) in table {
            let m = compile(&s, None, moment).unwrap();
            assert!(!m.nodes.iter().any(|n| n.id().as_str() == "build:09"));
            let got: Vec<(&str, EpochMs, usize)> = m
                .broken
                .iter()
                .map(|b| (b.error.as_str(), b.since, b.claims.len()))
                .collect();
            assert_eq!(got, expected, "{moment:?}");
        }
    }

    /// A ticket's Ticket type and room kind (ADR 0049): build for a build
    /// ticket; a decision ticket's from its room's Record once the room has
    /// one (an old room with no type gives none, whatever the header says);
    /// before that, with no room or a room whose Record has no line yet,
    /// from its header's Type line.
    #[test]
    fn the_type_and_kind_come_from_the_rooms_record_once_it_has_one_else_the_header() {
        use agent_flow_schema::model::RoomSummary;
        use agent_flow_schema::vocab::{Line, RoomKind, TicketKind, TicketType};
        // A room's summary as `rooms_at` builds it: every Record field null
        // while the room has no folded Record.
        let room = |kind: Option<&str>, room_type: Option<&str>| -> RoomSummary {
            serde_json::from_value(json!({
                "room": "04", "ticket": "decision:04", "label": "04",
                "name": kind.map(|_| "Room-04"), "kind": kind, "type": room_type,
                "status": kind.map(|_| "waiting"),
                "agent": null, "harness": null, "thread": null, "t3": null,
                "liveness": null, "readOnly": null, "broken": null, "outstanding": null,
            }))
            .unwrap()
        };
        type Row = (
            &'static str,
            TicketKind,
            Option<RoomSummary>,
            Option<&'static str>,
            (Option<TicketType>, Option<RoomKind>),
        );
        let table: [Row; 7] = [
            (
                "a build ticket",
                TicketKind::Build,
                None,
                Some("research"),
                (Some(TicketType::Build), None),
            ),
            (
                "no room: the header",
                TicketKind::Decision,
                None,
                Some("grilling (technical)"),
                (Some(TicketType::Technical), Some(RoomKind::Grilling)),
            ),
            (
                "no room, no Type line",
                TicketKind::Decision,
                None,
                None,
                (None, None),
            ),
            (
                "the room's Record wins over the header",
                TicketKind::Decision,
                Some(room(Some("prototype"), Some("experience"))),
                Some("grilling (technical)"),
                (Some(TicketType::Experience), Some(RoomKind::Prototype)),
            ),
            (
                "an old room whose Record names no type",
                TicketKind::Decision,
                Some(room(Some("grilling"), None)),
                Some("grilling (technical)"),
                (None, Some(RoomKind::Grilling)),
            ),
            (
                "a room with no Record yet: the header",
                TicketKind::Decision,
                Some(room(None, None)),
                Some("grilling (technical)"),
                (Some(TicketType::Technical), Some(RoomKind::Grilling)),
            ),
            (
                "a room with no Record yet, a research header",
                TicketKind::Decision,
                Some(room(None, None)),
                Some("research"),
                (Some(TicketType::Research), None),
            ),
        ];
        for (name, kind, room, line, expected) in table {
            let line = line.map(|l| Line::try_from(l).unwrap());
            assert_eq!(
                super::type_and_kind(kind, room.as_ref(), line.as_ref()),
                expected,
                "{name}"
            );
        }
    }

    /// The header's Type line in the forms ADR 0049 reads: `<kind> (<type>)`
    /// and `research`, in any case and spacing; a bare kind names its kind
    /// alone; anything else reads as neither.
    #[test]
    fn the_header_type_line_reads_as_a_kind_and_a_ticket_type() {
        use RoomKind::{Grilling, Prototype};
        use TicketType::{Domain, Experience, Research, Technical};
        use agent_flow_schema::vocab::{RoomKind, TicketType};
        let table = [
            ("grilling (technical)", (Some(Grilling), Some(Technical))),
            (
                "prototype (experience)",
                (Some(Prototype), Some(Experience)),
            ),
            ("grilling (domain)", (Some(Grilling), Some(Domain))),
            ("  Grilling ( Domain ) ", (Some(Grilling), Some(Domain))),
            ("prototype(experience)", (Some(Prototype), Some(Experience))),
            ("research", (None, Some(Research))),
            ("RESEARCH", (None, Some(Research))),
            ("grilling", (Some(Grilling), None)),
            ("prototype", (Some(Prototype), None)),
            ("grilling (technical) (pattern)", (None, None)),
            ("grilling (research)", (None, None)),
            ("grilling (build)", (None, None)),
            ("research (domain)", (None, None)),
            ("interview (technical)", (None, None)),
            ("build", (None, None)),
            ("grilling (", (None, None)),
            ("", (None, None)),
        ];
        for (line, expected) in table {
            assert_eq!(super::header_type(line), expected, "{line:?}");
        }
    }
}
