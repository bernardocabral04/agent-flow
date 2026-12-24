//! Requires attention (ADR 0028; spec "Crate: compiler", "What it computes
//! that is new"): the one set of items that wait on Bernardo, computed once
//! per compile, longest waiting first. Every view reads this set, and a
//! node's `attention` flag is set from [`attention_nodes`] only.
//!
//! The items, each with where Bernardo acts:
//!
//! - **The alarm** (`down` or `late`, in T3): the standing alarm the compile
//!   passes, live only. A Main-down effort counts once its alarm is raised,
//!   not the moment main lapses (CONTEXT "Requires attention"); a Drill late
//!   alarm stands only while main is live, so the two never come together.
//!   Since the alarm's `since`.
//! - **Each open ask** (`ask/<n>`, on the Board): one row per ask whose
//!   status is open (an answer sent and not yet recorded no longer waits on
//!   him), naming its kind, the ticket it stops (a hard stop names its
//!   ticket) and its Card's title. Since it opened.
//! - **Each thread waiting on a person in T3** (`prompt/<thread>`, in T3):
//!   a pending runtime request (a permission prompt) on main's thread or on
//!   any agent's, a lane's, a room's, an Orch's or a Reviewer's, live only.
//!   Since the liveness read's `since` (ticket 51 fills it from the facts).
//! - **Each room waiting for a Send** (`room/<NN>`, on the Board): a room
//!   whose Record says waiting and whose Cards are not read-only (not
//!   resolved, not on a `dropped` ticket, not in a Finished or Legacy
//!   effort). An Offline room still counts, marked `offline`: Bernardo can
//!   answer it on the Board and the Send queues. Since its Record's `since`.
//!   Live and scrubbed alike: under the Scrubber only Records speak.
//!
//! A Finished or Legacy effort has an empty set. The order is how long each
//! item has waited, oldest `since` first; items that began at the
//! same moment keep the order above (the alarm, asks by number, prompts with
//! main's first, then each agent's in node order and each room's, rooms by
//! number).
//!
//! Ported from matt-board's `server/src/compiler/attention.ts`. Not ported:
//! the `queued` and `offline` kinds and `under` nesting (an Offline room is
//! now a room item marked offline, and a queued Send is main's to deliver),
//! and the resume command (main is in T3: the item carries "Open in T3").

use std::collections::BTreeSet;

use agent_flow_schema::model::{
    ActWhere, Alarm, AlarmKind, AskStatus, AskView, AttentionItem, AttentionRoom, AttentionSubject,
    CardHead, ModelNode, NodeId, PromptThread, ThreadLiveness, WebLink,
};
use agent_flow_schema::vocab::{
    AgentName, AgentRole, CardStatus, EffortId, EpochMs, RoomStatus, ThreadId, TicketId,
};

use crate::compile::RoomAt;
use crate::graph::one_line;
use crate::liveness::LiveRead;
use crate::markdown::{LinkContext, parse};

/// What the Requires-attention set is computed from: what the compile
/// already holds.
#[derive(Debug, Clone, Copy)]
pub struct AttentionInputs<'a> {
    /// The effort.
    pub effort: &'a EffortId,
    /// Its title, as items name it.
    pub effort_title: &'a str,
    /// Compiled live (a scrubbed model has the set of its moment).
    pub live: bool,
    /// The moment compiled.
    pub at: EpochMs,
    /// The effort is Finished at the moment: nothing requires attention.
    pub finished: bool,
    /// A Legacy effort: nothing requires attention.
    pub legacy: bool,
    /// Every room at the moment, with its folded Record.
    pub rooms: &'a [RoomAt],
    /// Main's asks at the moment, as the model shows them.
    pub asks: &'a [AskView],
    /// Every node.
    pub nodes: &'a [ModelNode],
    /// Liveness, live only (empty otherwise).
    pub live_read: &'a LiveRead,
    /// The standing alarm, live only.
    pub alarm: Option<&'a Alarm>,
    /// "Open in T3" on main's thread.
    pub main_t3: Option<&'a WebLink>,
    /// The link context agent text parses against.
    pub links: &'a LinkContext,
}

/// The Requires-attention set, longest waiting first. Pure.
pub fn attention_items(inputs: &AttentionInputs<'_>) -> Vec<AttentionItem> {
    if inputs.finished || inputs.legacy {
        return Vec::new();
    }
    let mut items = Vec::new();
    if let Some(alarm) = inputs.alarm.filter(|_| inputs.live) {
        items.push(alarm_item(inputs, alarm));
    }
    items.extend(
        inputs
            .asks
            .iter()
            .filter(|a| a.status == AskStatus::Open && !a.left_open)
            .map(|a| ask_item(inputs, a)),
    );
    if inputs.live {
        items.extend(prompt_items(inputs));
    }
    items.extend(inputs.rooms.iter().filter_map(|r| room_item(inputs, r)));
    // Stable: items that began at the same moment keep the order above.
    items.sort_by_key(|i| i.since);
    items
}

/// The nodes the set flags as requiring attention: a room's ticket, the
/// ticket an ask or a prompt names, main for the alarm, an ask that names no
/// ticket and main's own prompt. An Orch's prompt flags no node (an Orch is
/// its Group's header, not a node).
pub fn attention_nodes(items: &[AttentionItem]) -> BTreeSet<NodeId> {
    items
        .iter()
        .filter_map(|item| match &item.subject {
            AttentionSubject::Room { room } => Some(NodeId::ticket(&room.ticket)),
            AttentionSubject::Ask { ticket, .. } => {
                Some(ticket.as_ref().map_or_else(NodeId::main, NodeId::ticket))
            }
            AttentionSubject::Prompt { thread } => match (&thread.ticket, thread.role) {
                (Some(ticket), _) => Some(NodeId::ticket(ticket)),
                (None, None) => Some(NodeId::main()),
                (None, Some(_)) => None,
            },
            AttentionSubject::Down { .. } | AttentionSubject::Late { .. } => Some(NodeId::main()),
        })
        .collect()
}

/// An item of the effort.
fn item(
    inputs: &AttentionInputs<'_>,
    what: &str,
    since: EpochMs,
    act_where: ActWhere,
    subject: AttentionSubject,
) -> AttentionItem {
    AttentionItem {
        id: format!("{}/{what}", inputs.effort),
        effort: inputs.effort.clone(),
        effort_title: inputs.effort_title.to_owned(),
        since,
        act_where,
        subject,
    }
}

/// The standing alarm's item: Main down or Drill late, acted on in T3.
fn alarm_item(inputs: &AttentionInputs<'_>, alarm: &Alarm) -> AttentionItem {
    let t3 = inputs.main_t3.cloned();
    let (what, subject) = match alarm.kind {
        AlarmKind::MainDown => (
            "down",
            AttentionSubject::Down {
                alarm: alarm.clone(),
                t3,
            },
        ),
        AlarmKind::DrillLate => (
            "late",
            AttentionSubject::Late {
                alarm: alarm.clone(),
                t3,
            },
        ),
    };
    item(inputs, what, alarm.since, ActWhere::T3, subject)
}

/// One open ask's item, answered on the Board.
fn ask_item(inputs: &AttentionInputs<'_>, ask: &AskView) -> AttentionItem {
    item(
        inputs,
        &format!("ask/{}", ask.ask.get()),
        ask.since,
        ActWhere::Board,
        AttentionSubject::Ask {
            ask: ask.ask,
            ask_kind: ask.kind,
            ticket: ask.ticket.clone(),
            title: ask.card.as_ref().map(|c| c.title.clone()),
        },
    )
}

/// A thread the T3 reach may read as waiting on a person: whose it is.
struct Whose {
    role: Option<AgentRole>,
    name: Option<AgentName>,
    ticket: Option<TicketId>,
    thread: ThreadId,
}

/// Every thread of the effort, main's first, then each agent's in node
/// order, then each room's not attached on a node; each once.
fn threads(inputs: &AttentionInputs<'_>) -> Vec<Whose> {
    let mut out: Vec<Whose> = Vec::new();
    let mut seen: BTreeSet<ThreadId> = BTreeSet::new();
    let mut push = |whose: Whose, out: &mut Vec<Whose>| {
        if seen.insert(whose.thread.clone()) {
            out.push(whose);
        }
    };
    for node in inputs.nodes {
        let (agents, ticket) = match node {
            ModelNode::Main(m) => {
                if let Some(address) = &m.address {
                    push(
                        Whose {
                            role: None,
                            name: None,
                            ticket: None,
                            thread: address.thread_id.clone(),
                        },
                        &mut out,
                    );
                }
                (&m.agents, None)
            }
            ModelNode::Ticket(t) => (&t.agents, Some(&t.id)),
            ModelNode::Spec(_) | ModelNode::Pr(_) | ModelNode::Placeholder(_) => continue,
        };
        for agent in agents {
            let Some(thread) = &agent.thread else {
                continue;
            };
            let ticket = match agent.role {
                AgentRole::Orch => None,
                _ => ticket.cloned(),
            };
            push(
                Whose {
                    role: Some(agent.role),
                    name: Some(agent.name.clone()),
                    ticket,
                    thread: thread.clone(),
                },
                &mut out,
            );
        }
    }
    for room in inputs.rooms {
        let Some(thread) = &room.summary.thread else {
            continue;
        };
        let name = room
            .summary
            .name
            .as_ref()
            .and_then(|n| AgentName::try_from(n.as_str()).ok());
        push(
            Whose {
                role: Some(AgentRole::Room),
                name,
                ticket: Some(room.summary.ticket.clone()),
                thread: thread.clone(),
            },
            &mut out,
        );
    }
    out
}

/// Each thread waiting on a person in T3 (a pending runtime request).
fn prompt_items(inputs: &AttentionInputs<'_>) -> Vec<AttentionItem> {
    let read = inputs.live_read;
    threads(inputs)
        .into_iter()
        .filter_map(|whose| {
            let thread_read = if whose.role.is_none() {
                read.main.as_ref()
            } else {
                read.threads.get(&whose.thread)
            }?;
            (thread_read.liveness == ThreadLiveness::Prompt).then(|| {
                item(
                    inputs,
                    &format!("prompt/{}", whose.thread),
                    thread_read.since,
                    ActWhere::T3,
                    AttentionSubject::Prompt {
                        thread: PromptThread {
                            role: whose.role,
                            name: whose.name,
                            ticket: whose.ticket,
                            thread: whose.thread,
                            t3: thread_read.t3.clone(),
                        },
                    },
                )
            })
        })
        .collect()
}

/// A room waiting for a Send, answered on the Board; none for a room with
/// no folded Record, one not waiting, one whose Cards are read-only, or one
/// with a Send of Bernardo's outstanding (ADR 0046; CHIP-17).
fn room_item(inputs: &AttentionInputs<'_>, room: &RoomAt) -> Option<AttentionItem> {
    let summary = &room.summary;
    let record = room.fold.folded.record.as_ref()?;
    if summary.read_only.is_some()
        || record.status != RoomStatus::Waiting
        || summary.outstanding.is_some()
    {
        return None;
    }
    let node = inputs.nodes.iter().find_map(|n| match n {
        ModelNode::Ticket(t) if t.id == summary.ticket => Some(t.as_ref()),
        _ => None,
    });
    let title = match node {
        Some(t) => t.title.clone(),
        None => one_line(&summary.label).ok()?,
    };
    let open_cards: Vec<CardHead> = record
        .cards
        .iter()
        .filter(|c| matches!(c.status, CardStatus::Open | CardStatus::Reopened))
        .map(|c| CardHead {
            id: c.id.clone(),
            title: parse(c.title.as_str(), inputs.links),
        })
        .collect();
    let offline = inputs.live
        && (summary.liveness == Some(ThreadLiveness::Offline)
            || inputs.live_read.main_down.is_some());
    Some(item(
        inputs,
        &format!("room/{}", summary.room),
        record.since,
        ActWhere::Board,
        AttentionSubject::Room {
            room: AttentionRoom {
                room: summary.room.clone(),
                ticket: summary.ticket.clone(),
                label: summary.label.clone(),
                title,
                name: summary.name.clone(),
                kind: record.kind,
                room_type: record.room_type,
                agent: record.agent.clone(),
                next_card: open_cards.first().cloned(),
                open_cards,
                prototype: record.prototype.as_ref().map(|p| p.version),
                offline,
            },
        },
    ))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use std::collections::BTreeMap;

    use agent_flow_schema::logs::AskLogLine;
    use agent_flow_schema::model::{AlarmRule, EffortModel, MainDownReason};
    use agent_flow_schema::room_record::RoomWrite;
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{Line, RoomNumber, Writer};
    use serde_json::{Value, json};

    use super::*;
    use crate::compile::{
        DeviceDisplay, Entry, Moment, PrFact, RoomSource, SettledFact, Sources, StatusSource,
        compile, links_of,
    };
    use crate::fold_room::fold_room;
    use crate::liveness::{MainDown, ThreadRead};

    // -- Fixtures ----------------------------------------------------------

    const EFFORT: &str = "e-2026-12-12";

    fn write_value(line: &Value) -> Value {
        json!({ "v": 2, "at": line[1], "effort": EFFORT, "writer": line[0], "op": line[2] })
    }

    /// Sources from `[writer, at, op]` lines, and the ask log.
    fn sources(lines: &[Value], asks: &[Value]) -> Sources {
        let mut main = Vec::new();
        let mut rooms: BTreeMap<String, Vec<Entry<RoomWrite>>> = BTreeMap::new();
        for line in lines {
            let writer = line[0].as_str().unwrap();
            if let Some(room) = writer.strip_prefix("room:") {
                let journal = rooms.entry(room.to_owned()).or_default();
                let n = u32::try_from(journal.len()).unwrap() + 1;
                journal.push(Entry::read(
                    n,
                    serde_json::from_value(write_value(line)).unwrap(),
                ));
            } else {
                let n = u32::try_from(main.len()).unwrap() + 1;
                let write: StatusWrite = serde_json::from_value(write_value(line))
                    .unwrap_or_else(|e| panic!("{e}: {line}"));
                main.push(Entry::read(n, write));
            }
        }
        Sources {
            effort: EffortId::try_from(EFFORT).unwrap(),
            main: StatusSource {
                writer: Writer::main(),
                journal: main,
            },
            orchs: Vec::new(),
            rooms: rooms
                .into_iter()
                .map(|(r, record)| RoomSource {
                    room: RoomNumber::try_from(r.as_str()).unwrap(),
                    record,
                    sends: Vec::new(),
                })
                .collect(),
            asks: asks
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let line: AskLogLine = serde_json::from_value(a.clone()).unwrap();
                    Entry::read(u32::try_from(i).unwrap() + 1, line)
                })
                .collect(),
            pr: PrFact::default(),
            settled: SettledFact::default(),
            display: DeviceDisplay::default(),
            watch: None,
            harness: Vec::new(),
            secret_paths: BTreeMap::new(),
        }
    }

    fn ticket(at: u64, id: &str) -> Value {
        json!(["main", at, {
            "verb": "ticket", "path": format!("/home/b/agent-flow/.scratch/e/issues/{id}.md"),
            "id": id, "title": format!("Ticket {id}"), "type": null, "blockers": []
        }])
    }

    fn attach(at: u64, name: &str, role: &str, ticket: &str) -> Value {
        let mut op = json!({
            "verb": "attach", "name": name, "role": role, "ticket": ticket,
            "agent": { "provider": "openai", "model": "gpt-6.2-sol" }, "harness": "codex-t3",
            "thread": format!("t-{name}"), "brief": format!("/home/b/briefs/{name}.md")
        });
        if role == "lane" {
            op["worktree"] = json!(format!("/home/b/wt/{name}"));
            op["branch"] = json!(format!("feat/{name}"));
            op["base"] = json!("main");
        }
        json!(["main", at, op])
    }

    fn ask(at: u64, kind: &str, ticket: Option<&str>) -> Value {
        let mut op = json!({ "verb": "ask-open", "kind": kind,
            "card": { "title": format!("Ask {kind}"), "body": "", "options": [{ "letter": "A", "text": "x" }] } });
        if let Some(t) = ticket {
            op["ticket"] = json!(t);
        }
        json!(["main", at, op])
    }

    /// Room `NN`'s create, then a patch to `status` with `cards`, at `at`.
    fn room(nn: &str, at: u64, status: &str, cards: &Value) -> [Value; 2] {
        let address = json!({ "harness": "claude-t3", "threadId": format!("t-room-{nn}") });
        [
            json!([format!("room:{nn}"), at, {
                "verb": "create", "address": address,
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": format!("decision:{nn}"), "name": format!("Room-{nn}"), "kind": "grilling",
                "resolvedPath": format!("/home/b/agent-flow/.scratch/e/RESOLVED-{nn}.md")
            }]),
            json!([format!("room:{nn}"), at, {
                "verb": "patch", "address": address,
                "patch": { "status": status, "cards": cards }
            }]),
        ]
    }

    fn card(id: &str, title: &str) -> Value {
        json!({ "id": id, "round": 1, "title": title })
    }

    /// The effort every case reads: rooms 04 (waiting since 6, Cards 1.1
    /// open, 1.2 answered, 1.3 reopened), 05 (working), 06 (waiting, its
    /// ticket dropped) and 08 (waiting since 3); lane 7, its Reviewer and Orch A; asks 1
    /// (hard stop on B7, at 4), 2 (fyi, at 5), 3 (pr, closed) and 4 (fyi,
    /// answered on the Board, not yet recorded).
    fn effort_lines() -> Vec<Value> {
        let mut lines = vec![
            json!(["main", 1, {
                "verb": "open", "repoRoot": "/home/b/agent-flow", "scratchDir": "/home/b/agent-flow/.scratch/e",
                "title": "the flow", "environment": "box",
                "main": { "harness": "claude-t3", "threadId": "t-main" }
            }]),
            ticket(2, "decision:04"),
            ticket(2, "decision:05"),
            ticket(2, "decision:06"),
            ticket(2, "decision:08"),
            ticket(2, "build:07"),
            attach(2, "lane-7", "lane", "build:07"),
            attach(2, "orch-a", "orch", "build:07"),
            attach(2, "rev-7", "reviewer", "build:07"),
            ask(4, "hard-stop", Some("build:07")),
            ask(5, "fyi", None),
            ask(5, "pr", None),
            json!(["main", 5, { "verb": "ask-closed", "ask": 3, "via": { "kind": "log", "n": 9 } }]),
            ask(5, "fyi", None),
            json!(["main", 6, { "verb": "state", "ticket": "decision:06", "state": "dropped" }]),
        ];
        lines.extend(room("08", 3, "waiting", &json!([card("1.1", "Eight?")])));
        lines.extend(room("05", 6, "working", &json!([card("1.1", "Five?")])));
        lines.extend(room("06", 6, "waiting", &json!([card("1.1", "Six?")])));
        lines.extend(room(
            "04",
            6,
            "waiting",
            &json!([
                card("1.1", "Where?"),
                card("1.2", "How wide?"),
                card("1.3", "**Which** one?")
            ]),
        ));
        lines.push(json!(["room:04", 6, {
            "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-room-04" },
            "patch": { "cards": [
                { "id": "1.2", "status": "answered", "answer": { "choice": { "kind": "accept" }, "via": { "kind": "conversation" } } },
                { "id": "1.3", "status": "reopened" }
            ] }
        }]));
        lines
    }

    /// Ask 4's answer, sent from the Board.
    fn ask_log() -> Vec<Value> {
        vec![json!({
            "type": "answer", "v": 2, "n": 1, "at": 6, "ask": 4,
            "answer": { "kind": "option", "option": "A" }, "device": "phone"
        })]
    }

    /// What a case overrides on the compiled inputs.
    #[derive(Default, Clone)]
    struct Case {
        scrubbed: bool,
        finished: bool,
        legacy: bool,
        main_down: bool,
        alarm: Option<Alarm>,
        prompts: Vec<(&'static str, u64)>,
        main_prompt: Option<u64>,
        offline_rooms: Vec<&'static str>,
        /// Rooms with a Send of Bernardo's logged and not yet handled.
        sent_rooms: Vec<&'static str>,
    }

    fn alarm(kind: AlarmKind, since: u64) -> Alarm {
        Alarm {
            kind,
            rule: (kind == AlarmKind::DrillLate).then_some(AlarmRule::Ticket),
            since: EpochMs(since),
            reason: Line::try_from("why").unwrap(),
            push_not_sent: None,
        }
    }

    fn t3(thread: &str) -> WebLink {
        serde_json::from_value(json!(format!("https://t3.example/t/{thread}"))).unwrap()
    }

    fn read(liveness: ThreadLiveness, since: u64, thread: &str) -> ThreadRead {
        ThreadRead {
            liveness,
            t3: Some(t3(thread)),
            agent: None,
            since: EpochMs(since),
            parent: None,
        }
    }

    /// The compiled model (for its nodes, rooms and asks) and the set the
    /// case gives.
    fn items(case: &Case) -> (EffortModel, Vec<AttentionItem>) {
        let mut s = sources(&effort_lines(), &ask_log());
        for r in s.rooms.iter_mut() {
            if case.sent_rooms.contains(&r.room.as_str()) {
                let line = json!({ "type": "send", "v": 2, "n": 1, "at": 7,
                    "address": { "harness": "claude-t3", "threadId": format!("t-room-{}", r.room) },
                    "actions": [{ "kind": "defer", "card": "1.1" }] });
                r.sends
                    .push(Entry::read(1, serde_json::from_value(line).unwrap()));
            }
        }
        let moment = if case.scrubbed {
            Moment::At(EpochMs(9))
        } else {
            Moment::Live { now: EpochMs(9) }
        };
        let model = compile(&s, None, moment).unwrap();
        let links = links_of(&model);
        let t = case.scrubbed.then_some(EpochMs(9));
        let rooms: Vec<RoomAt> = s
            .rooms
            .iter()
            .map(|r| {
                let mut summary = model
                    .rooms
                    .iter()
                    .find(|m| m.room == r.room)
                    .cloned()
                    .unwrap();
                if case.offline_rooms.contains(&r.room.as_str()) {
                    summary.liveness = Some(ThreadLiveness::Offline);
                }
                RoomAt {
                    summary,
                    fold: fold_room(r, &s.effort, t),
                }
            })
            .collect();
        let mut live_read = LiveRead::default();
        for (thread, since) in &case.prompts {
            live_read.threads.insert(
                ThreadId::try_from(*thread).unwrap(),
                read(ThreadLiveness::Prompt, *since, thread),
            );
        }
        live_read.threads.insert(
            ThreadId::try_from("t-lane-quiet").unwrap(),
            read(ThreadLiveness::InTurn, 0, "t-lane-quiet"),
        );
        live_read.main = Some(match case.main_prompt {
            Some(since) => read(ThreadLiveness::Prompt, since, "t-main"),
            None => read(ThreadLiveness::Idle, 0, "t-main"),
        });
        if case.main_down {
            live_read.main_down = Some(MainDown {
                since: EpochMs(7),
                reason: MainDownReason::Archived,
            });
        }
        let main_t3 = t3("t-main");
        let got = attention_items(&AttentionInputs {
            effort: &s.effort,
            effort_title: "agent-flow",
            live: !case.scrubbed,
            at: EpochMs(9),
            finished: case.finished,
            legacy: case.legacy,
            rooms: &rooms,
            asks: &model.asks,
            nodes: &model.nodes,
            live_read: &live_read,
            alarm: case.alarm.as_ref(),
            main_t3: Some(&main_t3),
            links: &links,
        });
        (model, got)
    }

    /// An item as (id after the effort, since, where).
    type Shape = (String, u64, ActWhere);

    /// An item's [`Shape`].
    fn shape(item: &AttentionItem) -> Shape {
        let id = item
            .id
            .strip_prefix(&format!("{EFFORT}/"))
            .unwrap()
            .to_owned();
        (id, item.since.0, item.act_where)
    }

    // -- Tests -------------------------------------------------------------

    /// Each source of Requires attention gives its item, longest waiting
    /// first (oldest first; the same moment keeps alarm, asks, prompts,
    /// rooms): each open ask (not a closed one, nor one answered on the
    /// Board), a room waiting for a Send (not a working one, nor one on a
    /// dropped ticket), a thread waiting on a person in T3, and the alarm;
    /// scrubbed, only Records speak; a Finished or Legacy effort has none.
    /// Ported from matt-board's test/seam1/09-attention.test.ts ("each item
    /// kind appears for its situation", "a room on a dropped ticket, and a
    /// live working room, have no item", "the scrubbed set").
    #[test]
    fn each_source_gives_its_item_longest_waiting_first() {
        use ActWhere::{Board, T3};
        let quiet = vec![
            ("ask/1".to_owned(), 4, Board),
            ("ask/2".to_owned(), 5, Board),
            ("room/04".to_owned(), 6, Board),
        ];
        let with_room_08 = |mut v: Vec<Shape>| {
            v.insert(0, ("room/08".to_owned(), 3, Board));
            v
        };
        let table: Vec<(&str, Case, Vec<Shape>)> = vec![
            (
                "asks and rooms, live",
                Case::default(),
                with_room_08(quiet.clone()),
            ),
            (
                "a Main down alarm comes first by its since",
                Case {
                    main_down: true,
                    alarm: Some(alarm(AlarmKind::MainDown, 1)),
                    ..Case::default()
                },
                [
                    vec![("down".to_owned(), 1, T3)],
                    with_room_08(quiet.clone()),
                ]
                .concat(),
            ),
            (
                "a Drill late alarm; at the same moment as an ask, the alarm first",
                Case {
                    alarm: Some(alarm(AlarmKind::DrillLate, 4)),
                    ..Case::default()
                },
                with_room_08([vec![("late".to_owned(), 4, T3)], quiet.clone()].concat()),
            ),
            (
                "prompts on main, a lane, a Reviewer, an Orch and a room, each by its \
                 since; a tie in node order, main's agents first",
                Case {
                    prompts: vec![
                        ("t-rev-7", 2),
                        ("t-lane-7", 2),
                        ("t-orch-a", 2),
                        ("t-room-05", 8),
                    ],
                    main_prompt: Some(6),
                    ..Case::default()
                },
                vec![
                    ("prompt/t-orch-a".to_owned(), 2, T3),
                    ("prompt/t-lane-7".to_owned(), 2, T3),
                    ("prompt/t-rev-7".to_owned(), 2, T3),
                    ("room/08".to_owned(), 3, Board),
                    ("ask/1".to_owned(), 4, Board),
                    ("ask/2".to_owned(), 5, Board),
                    ("prompt/t-main".to_owned(), 6, T3),
                    ("room/04".to_owned(), 6, Board),
                    ("prompt/t-room-05".to_owned(), 8, T3),
                ],
            ),
            (
                "scrubbed: no alarm and no prompt, whatever is passed",
                Case {
                    scrubbed: true,
                    alarm: Some(alarm(AlarmKind::DrillLate, 1)),
                    prompts: vec![("t-lane-7", 2)],
                    ..Case::default()
                },
                with_room_08(quiet.clone()),
            ),
            (
                "a room with a Send of Bernardo's outstanding gives none (ADR 0046)",
                Case {
                    sent_rooms: vec!["08"],
                    ..Case::default()
                },
                quiet,
            ),
            (
                "Finished: nothing",
                Case {
                    finished: true,
                    alarm: Some(alarm(AlarmKind::MainDown, 1)),
                    ..Case::default()
                },
                vec![],
            ),
            (
                "Legacy: nothing",
                Case {
                    legacy: true,
                    ..Case::default()
                },
                vec![],
            ),
        ];
        for (row, case, expected) in table {
            let (_, got) = items(&case);
            let got: Vec<_> = got.iter().map(shape).collect();
            assert_eq!(got, expected, "{row}");
        }
    }

    /// An ask names its kind, the ticket it stops and its Card's title; a
    /// room names its ticket, title, next open Card and every open one in
    /// order, and is marked offline when its thread is or main is down; a
    /// prompt names whose thread it is and its T3 link; the alarm carries
    /// itself and main's T3 link. Ported from matt-board's
    /// test/seam1/09-attention.test.ts ("main's ask item carries its kind",
    /// "a room item names the room, its next open Card and its link").
    #[test]
    fn each_item_names_what_bernardo_needs() {
        // (case, item id) → the subject as a compact value
        let table: Vec<(&str, Case, &str, Value)> = vec![
            (
                "a hard stop names its ticket",
                Case::default(),
                "ask/1",
                json!({ "kind": "ask", "ask": 1, "askKind": "hard-stop", "ticket": "build:07", "title": "Ask hard-stop" }),
            ),
            (
                "an fyi names none",
                Case::default(),
                "ask/2",
                json!({ "kind": "ask", "ask": 2, "askKind": "fyi", "ticket": null, "title": "Ask fyi" }),
            ),
            (
                "a live room",
                Case::default(),
                "room/04",
                json!({ "room": "04", "ticket": "decision:04", "title": "Ticket decision:04",
                    "next": "1.1", "open": ["1.1", "1.3"], "offline": false }),
            ),
            (
                "an Offline room",
                Case {
                    offline_rooms: vec!["04"],
                    ..Case::default()
                },
                "room/04",
                json!({ "room": "04", "ticket": "decision:04", "title": "Ticket decision:04",
                    "next": "1.1", "open": ["1.1", "1.3"], "offline": true }),
            ),
            (
                "a room while main is down",
                Case {
                    main_down: true,
                    ..Case::default()
                },
                "room/08",
                json!({ "room": "08", "ticket": "decision:08", "title": "Ticket decision:08",
                    "next": "1.1", "open": ["1.1"], "offline": true }),
            ),
            (
                "scrubbed, a room is never offline",
                Case {
                    scrubbed: true,
                    offline_rooms: vec!["04"],
                    ..Case::default()
                },
                "room/04",
                json!({ "room": "04", "ticket": "decision:04", "title": "Ticket decision:04",
                    "next": "1.1", "open": ["1.1", "1.3"], "offline": false }),
            ),
            (
                "a lane's prompt",
                Case {
                    prompts: vec![("t-lane-7", 2)],
                    ..Case::default()
                },
                "prompt/t-lane-7",
                json!({ "role": "lane", "name": "lane-7", "ticket": "build:07", "thread": "t-lane-7",
                    "t3": "https://t3.example/t/t-lane-7" }),
            ),
            (
                "a Reviewer's prompt names its ticket",
                Case {
                    prompts: vec![("t-rev-7", 2)],
                    ..Case::default()
                },
                "prompt/t-rev-7",
                json!({ "role": "reviewer", "name": "rev-7", "ticket": "build:07", "thread": "t-rev-7",
                    "t3": "https://t3.example/t/t-rev-7" }),
            ),
            (
                "an Orch's prompt names no ticket",
                Case {
                    prompts: vec![("t-orch-a", 2)],
                    ..Case::default()
                },
                "prompt/t-orch-a",
                json!({ "role": "orch", "name": "orch-a", "ticket": null, "thread": "t-orch-a",
                    "t3": "https://t3.example/t/t-orch-a" }),
            ),
            (
                "main's prompt",
                Case {
                    main_prompt: Some(3),
                    ..Case::default()
                },
                "prompt/t-main",
                json!({ "role": null, "name": null, "ticket": null, "thread": "t-main",
                    "t3": "https://t3.example/t/t-main" }),
            ),
            (
                "a room's prompt",
                Case {
                    prompts: vec![("t-room-05", 2)],
                    ..Case::default()
                },
                "prompt/t-room-05",
                json!({ "role": "room", "name": "Room-05", "ticket": "decision:05", "thread": "t-room-05",
                    "t3": "https://t3.example/t/t-room-05" }),
            ),
            (
                "the Drill late alarm",
                Case {
                    alarm: Some(alarm(AlarmKind::DrillLate, 1)),
                    ..Case::default()
                },
                "late",
                json!({ "kind": "late", "rule": "ticket", "t3": "https://t3.example/t/t-main" }),
            ),
            (
                "the Main down alarm",
                Case {
                    main_down: true,
                    alarm: Some(alarm(AlarmKind::MainDown, 1)),
                    ..Case::default()
                },
                "down",
                json!({ "kind": "down", "rule": null, "t3": "https://t3.example/t/t-main" }),
            ),
        ];
        for (row, case, id, expected) in table {
            let (_, got) = items(&case);
            let item = got
                .iter()
                .find(|i| i.id == format!("{EFFORT}/{id}"))
                .unwrap_or_else(|| panic!("{row}: no {id}"));
            assert_eq!(item.effort.as_str(), EFFORT, "{row}");
            assert_eq!(item.effort_title, "agent-flow", "{row}");
            let subject = serde_json::to_value(&item.subject).unwrap();
            let compact = match &item.subject {
                AttentionSubject::Ask { .. } => json!({
                    "kind": subject["kind"], "ask": subject["ask"], "askKind": subject["askKind"],
                    "ticket": subject["ticket"], "title": subject["title"]
                }),
                AttentionSubject::Room { room } => json!({
                    "room": room.room.as_str(), "ticket": room.ticket.as_str(), "title": room.title.as_str(),
                    "next": room.next_card.as_ref().map(|c| c.id.as_str()),
                    "open": room.open_cards.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
                    "offline": room.offline
                }),
                AttentionSubject::Prompt { .. } => subject["thread"].clone(),
                AttentionSubject::Down { alarm, t3 } | AttentionSubject::Late { alarm, t3 } => {
                    json!({
                        "kind": subject["kind"], "rule": alarm.rule, "t3": t3
                    })
                }
            };
            assert_eq!(compact, expected, "{row}");
        }
    }

    /// The nodes flagged come from the set alone: a room's ticket, the
    /// ticket an ask or prompt names, main for the alarm, an ask naming no
    /// ticket and main's prompt; an Orch's prompt flags none. Ported from
    /// matt-board's test/seam1/09-attention.test.ts ("the nodes that require
    /// attention are flagged from the same set").
    #[test]
    fn the_flagged_nodes_come_from_the_set() {
        let table: Vec<(&str, Case, Vec<&str>)> = vec![
            (
                "asks and rooms",
                Case::default(),
                vec!["build:07", "decision:04", "decision:08", "main"],
            ),
            (
                "an Orch's prompt flags nothing more; a lane's flags its ticket",
                Case {
                    prompts: vec![("t-orch-a", 2), ("t-room-05", 2)],
                    ..Case::default()
                },
                vec![
                    "build:07",
                    "decision:04",
                    "decision:05",
                    "decision:08",
                    "main",
                ],
            ),
            (
                "Legacy",
                Case {
                    legacy: true,
                    ..Case::default()
                },
                vec![],
            ),
        ];
        for (row, case, expected) in table {
            let (_, got) = items(&case);
            let flagged: Vec<String> = attention_nodes(&got)
                .iter()
                .map(|n| n.as_str().to_owned())
                .collect();
            assert_eq!(flagged, expected, "{row}");
        }
        // A main-only set flags main alone.
        let (_, got) = items(&Case {
            alarm: Some(alarm(AlarmKind::DrillLate, 1)),
            ..Case::default()
        });
        let late: Vec<AttentionItem> = got
            .into_iter()
            .filter(|i| i.id.ends_with("/late"))
            .collect();
        assert_eq!(
            attention_nodes(&late)
                .iter()
                .map(NodeId::as_str)
                .collect::<Vec<_>>(),
            ["main"]
        );
    }
}
