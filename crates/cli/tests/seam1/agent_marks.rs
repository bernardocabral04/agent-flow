//! Agent marks (ticket 45; OP-11, ADR 0028, 0033), through the binary and
//! the `effort` route: `attach` records each agent's provider, model and
//! Harness, a Sub-session's thread and brief, a helper's agent id, and the
//! graph draws them on the ticket's `agents` (an Orch on main's `agents`,
//! its Group's `orchAgent` and its Swimlane's `orch`). A detached agent
//! keeps its marks in `pastAgents`. A scrubbed model carries no liveness and
//! no T3 link on any agent.
//!
//! New in agent-flow (ticket 45), replacing matt-board's
//! `test/seam1/32-agent-marks.test.ts`, whose Mod-era liveness marks are not
//! ported. The running, idle and Offline marks from T3's thread state are
//! ticket 51's (`liveness.rs`). The fixture tickets are
//! `fixtures/records/32-agent-marks/`.

use serde_json::{Value, json};

use crate::status_record::{World, agent_names, lines, node, ops};
use crate::support::clock::T0;

const CLAUDE: [&str; 6] = [
    "--provider",
    "anthropic",
    "--model",
    "claude-opus-5-5",
    "--harness",
    "claude-t3",
];
const CODEX: [&str; 6] = [
    "--provider",
    "openai",
    "--model",
    "gpt-6.2-sol",
    "--harness",
    "codex-t3",
];

/// What the model draws for [`CLAUDE`].
fn claude() -> Value {
    json!({ "provider": "anthropic", "model": "claude-opus-5-5" })
}

/// What the model draws for [`CODEX`].
fn codex() -> Value {
    json!({ "provider": "openai", "model": "gpt-6.2-sol" })
}

/// An effort with decision ticket 01 and build ticket B1 in alpha's Group,
/// delegated to alpha, and the briefs and the lane's worktree path.
struct Effort {
    w: World,
    effort: String,
    brief: String,
    worktree: String,
}

/// The effort, each write a second after the last.
fn effort() -> Effort {
    let w = World::new();
    let files = w.place("32-agent-marks");
    let effort = w.open(&[]);
    let brief = w.write("BRIEF.md", "# Brief\n");
    let worktree = w.repo.join(".worktrees/01").display().to_string();
    let e = Effort {
        w,
        effort,
        brief,
        worktree,
    };
    e.at(1);
    e.w.record(
        &e.effort,
        "main",
        &["ticket", &files["issues/01-storage.md"]],
    );
    e.at(2);
    e.w.record(
        &e.effort,
        "main",
        &[
            "ticket",
            &files["build-issues/01-ledger-store.md"],
            "--group",
            "alpha",
        ],
    );
    e.at(3);
    e.w.record(&e.effort, "orch:alpha", &["group", "Ledger"]);
    e.at(4);
    e.w.record(&e.effort, "main", &["delegate", "B1", "alpha"]);
    e
}

impl Effort {
    /// Sets the test clock to `T0 + k` seconds.
    fn at(&self, k: u64) {
        self.w.clock().set(T0 + 1000 * k);
    }

    /// `attach` by `writer` with `args`, then `model`, landing with its
    /// confirmation.
    fn attach(&self, writer: &str, args: &[&str], model: &[&str]) -> String {
        let all: Vec<&str> = std::iter::once("attach")
            .chain(args.iter().copied())
            .chain(model.iter().copied())
            .collect();
        self.w.record(&self.effort, writer, &all)
    }

    /// Every agent of the effort: Room-01 and Helper-1 on 01 (main's), the
    /// Orch alpha (main's), Lane-B1 and Reviewer-B1 on B1 (alpha's).
    fn attach_all(&self) {
        let (brief, worktree) = (self.brief.as_str(), self.worktree.as_str());
        self.at(10);
        assert_eq!(
            self.attach(
                "main",
                &[
                    "Room-01",
                    "room",
                    "01",
                    "--thread",
                    "t-room-01",
                    "--brief",
                    brief
                ],
                &CLAUDE
            ),
            "attached Room-01 to 01"
        );
        self.at(11);
        assert_eq!(
            self.attach(
                "main",
                &["Helper-1", "helper", "01", "--agent-id", "a1b2-c3"],
                &CODEX
            ),
            "attached Helper-1 to 01"
        );
        self.at(12);
        assert_eq!(
            self.attach(
                "main",
                &[
                    "alpha", "orch", "B1", "--thread", "t-alpha", "--brief", brief
                ],
                &CODEX
            ),
            "attached alpha to B1"
        );
        self.at(13);
        assert_eq!(
            self.attach(
                "orch:alpha",
                &[
                    "Lane-B1",
                    "lane",
                    "B1",
                    "--thread",
                    "t-lane-b1",
                    "--brief",
                    brief,
                    "--worktree",
                    worktree,
                    "--branch",
                    "feat/01",
                    "--base",
                    "feat/ledger",
                ],
                &CODEX,
            ),
            "attached Lane-B1 to B1"
        );
        self.at(14);
        assert_eq!(
            self.attach(
                "orch:alpha",
                &[
                    "Reviewer-B1",
                    "reviewer",
                    "B1",
                    "--thread",
                    "t-reviewer-b1",
                    "--brief",
                    brief
                ],
                &CLAUDE,
            ),
            "attached Reviewer-B1 to B1"
        );
    }
}

/// The agent named `name` in a list of agents.
fn agent<'a>(agents: &'a Value, name: &str) -> &'a Value {
    agents
        .as_array()
        .expect("agents")
        .iter()
        .find(|a| a["name"] == name)
        .unwrap_or_else(|| panic!("no agent {name} in {agents}"))
}

/// The model's Group of Orch `orch`.
fn group<'a>(model: &'a Value, orch: &str) -> &'a Value {
    model["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .find(|g| g["orch"] == orch)
        .unwrap_or_else(|| panic!("no Group {orch} in {}", model["groups"]))
}

/// The model's Swimlane `key`.
fn lane<'a>(model: &'a Value, key: &str) -> &'a Value {
    model["lanes"]
        .as_array()
        .expect("lanes")
        .iter()
        .find(|l| l["key"] == key)
        .unwrap_or_else(|| panic!("no Swimlane {key} in {}", model["lanes"]))
}

/// Every attached agent the model draws: on each ticket, on main, on each
/// Group and on each Swimlane.
fn every_agent(model: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for n in model["nodes"].as_array().expect("nodes") {
        if let Some(agents) = n["agents"].as_array() {
            out.extend(agents.iter().cloned());
        }
    }
    for g in model["groups"].as_array().expect("groups") {
        if !g["orchAgent"].is_null() {
            out.push(g["orchAgent"].clone());
        }
    }
    for l in model["lanes"].as_array().expect("lanes") {
        if !l["orch"].is_null() {
            out.push(l["orch"].clone());
        }
    }
    out
}

#[test]
fn attach_records_provider_model_and_harness_and_the_graph_draws_them_on_every_agent() {
    // new in agent-flow (ticket 45), replacing test/seam1/32-agent-marks.test.ts
    let e = effort();
    e.attach_all();

    // The journal holds each agent's provider, model and Harness, and a
    // Sub-session's thread and brief.
    let main_attaches: Vec<Value> = ops(&e.w.journal(&e.effort))
        .into_iter()
        .filter(|op| op["verb"] == "attach")
        .collect();
    assert_eq!(
        main_attaches[0],
        json!({ "verb": "attach", "name": "Room-01", "role": "room", "ticket": "decision:01",
                "thread": "t-room-01", "agent": claude(), "harness": "claude-t3", "brief": e.brief })
    );
    assert_eq!(
        main_attaches[1],
        json!({ "verb": "attach", "name": "Helper-1", "role": "helper", "ticket": "decision:01",
                "agentId": "a1b2-c3", "agent": codex(), "harness": "codex-t3" })
    );
    let lane_attach = ops(&e.w.orch_journal(&e.effort, "alpha"))
        .into_iter()
        .find(|op| op["name"] == "Lane-B1")
        .expect("Lane-B1's attach");
    assert_eq!(
        lane_attach,
        json!({ "verb": "attach", "name": "Lane-B1", "role": "lane", "ticket": "build:01",
                "thread": "t-lane-b1", "agent": codex(), "harness": "codex-t3", "brief": e.brief,
                "worktree": e.worktree, "branch": "feat/01", "base": "feat/ledger" })
    );

    let m = e.w.model(&e.effort, None);
    // The decision ticket: its room and its helper, in the order attached.
    let d01 = node(&m, "decision:01");
    assert_eq!(agent_names(d01), ["Room-01", "Helper-1"]);
    let room = agent(&d01["agents"], "Room-01");
    assert_eq!(
        (
            &room["role"],
            &room["agent"],
            &room["harness"],
            &room["writer"],
            &room["since"]
        ),
        (
            &json!("room"),
            &claude(),
            &json!("claude-t3"),
            &json!("main"),
            &json!(T0 + 10_000)
        ),
        "{room}"
    );
    // The build ticket: its lane and its Reviewer, never its Orch.
    let b1 = node(&m, "build:01");
    assert_eq!(agent_names(b1), ["Lane-B1", "Reviewer-B1"]);
    let lane_b1 = agent(&b1["agents"], "Lane-B1");
    assert_eq!(
        (
            &lane_b1["role"],
            &lane_b1["agent"],
            &lane_b1["harness"],
            &lane_b1["writer"]
        ),
        (
            &json!("lane"),
            &codex(),
            &json!("codex-t3"),
            &json!("orch:alpha")
        ),
        "{lane_b1}"
    );
    assert_eq!(
        (&lane_b1["branch"], &lane_b1["base"], &lane_b1["worktree"]),
        (&json!("feat/01"), &json!("feat/ledger"), &json!(e.worktree)),
        "{lane_b1}"
    );
    let reviewer = agent(&b1["agents"], "Reviewer-B1");
    assert_eq!(
        (&reviewer["role"], &reviewer["agent"], &reviewer["harness"]),
        (&json!("reviewer"), &claude(), &json!("claude-t3")),
        "{reviewer}"
    );
    // The Orch main launched: on main, on its Group and on its Swimlane.
    let main = node(&m, "main");
    assert_eq!(agent_names(main), ["alpha"]);
    let orch = agent(&main["agents"], "alpha");
    assert_eq!(
        (
            &orch["role"],
            &orch["agent"],
            &orch["harness"],
            &orch["thread"],
            &orch["subSession"]
        ),
        (
            &json!("orch"),
            &codex(),
            &json!("codex-t3"),
            &json!("t-alpha"),
            &json!(true)
        ),
        "{orch}"
    );
    assert_eq!(&group(&m, "alpha")["orchAgent"], orch);
    assert_eq!(&lane(&m, "group:alpha")["orch"], orch);
    // Every agent drawn carries its provider, model and Harness.
    let all = every_agent(&m);
    assert_eq!(all.len(), 7, "{all:?}");
    for a in &all {
        assert!(
            a["agent"]["provider"].is_string() && a["agent"]["model"].is_string(),
            "{a}"
        );
        assert!(a["harness"].is_string(), "{a}");
    }
}

#[test]
fn a_helper_carries_its_agent_id_and_no_thread_and_a_sub_session_its_thread() {
    // new in agent-flow (ticket 45; ADR 0033): every lane is a Sub-session,
    // and only a helper is a native subagent
    let e = effort();
    e.attach_all();
    let m = e.w.model(&e.effort, None);
    let d01 = node(&m, "decision:01");
    let helper = agent(&d01["agents"], "Helper-1");
    assert_eq!(
        (
            &helper["agentId"],
            &helper["thread"],
            &helper["subSession"],
            &helper["role"]
        ),
        (
            &json!("a1b2-c3"),
            &Value::Null,
            &json!(false),
            &json!("helper")
        ),
        "{helper}"
    );
    let b1 = node(&m, "build:01");
    for (agents, name, thread) in [
        (&d01["agents"], "Room-01", "t-room-01"),
        (&b1["agents"], "Lane-B1", "t-lane-b1"),
        (&b1["agents"], "Reviewer-B1", "t-reviewer-b1"),
        (&node(&m, "main")["agents"], "alpha", "t-alpha"),
    ] {
        let a = agent(agents, name);
        assert_eq!(
            (&a["thread"], &a["subSession"], &a["agentId"]),
            (&json!(thread), &json!(true), &Value::Null),
            "{a}"
        );
    }
}

#[test]
fn past_agents_keep_provider_model_and_harness_after_a_detach_a_resolve_or_a_merge() {
    // new in agent-flow (ticket 45): a detached agent keeps its marks
    let e = effort();
    e.attach_all();
    e.at(20);
    assert_eq!(
        e.w.record(&e.effort, "main", &["detach", "Helper-1"]),
        "detached Helper-1"
    );
    let adr = e.w.write("docs/adr/0001-storage.md", "# Storage\n");
    e.at(21);
    e.w.record(
        &e.effort,
        "main",
        &["state", "01", "resolved", "--adr", &adr],
    );
    e.at(22);
    e.w.record(
        &e.effort,
        "orch:alpha",
        &["state", "B1", "merged", "--sha", "a41c9e2"],
    );

    let m = e.w.model(&e.effort, None);
    let d01 = node(&m, "decision:01");
    assert_eq!(d01["agents"], json!([]), "{d01}");
    let past: Vec<(Value, Value, Value, Value, Value, Value)> = d01["pastAgents"]
        .as_array()
        .expect("pastAgents")
        .iter()
        .map(|p| {
            (
                p["name"].clone(),
                p["role"].clone(),
                p["agent"].clone(),
                p["harness"].clone(),
                p["writer"].clone(),
                p["until"].clone(),
            )
        })
        .collect();
    assert!(
        past.contains(&(
            json!("Helper-1"),
            json!("helper"),
            codex(),
            json!("codex-t3"),
            json!("main"),
            json!(T0 + 20_000)
        )),
        "{past:?}"
    );
    assert!(
        past.contains(&(
            json!("Room-01"),
            json!("room"),
            claude(),
            json!("claude-t3"),
            json!("main"),
            json!(T0 + 21_000)
        )),
        "{past:?}"
    );
    // A merge detaches the lane; its Reviewer stays until its own archive
    // (ADR 0036), and the Orch serves its whole Group.
    let b1 = node(&m, "build:01");
    assert_eq!(agent_names(b1), ["Reviewer-B1"]);
    let lane_b1 = agent(&b1["pastAgents"], "Lane-B1");
    assert_eq!(
        (
            &lane_b1["role"],
            &lane_b1["agent"],
            &lane_b1["harness"],
            &lane_b1["writer"],
            &lane_b1["since"],
            &lane_b1["until"]
        ),
        (
            &json!("lane"),
            &codex(),
            &json!("codex-t3"),
            &json!("orch:alpha"),
            &json!(T0 + 13_000),
            &json!(T0 + 22_000)
        ),
        "{lane_b1}"
    );
    assert_eq!(agent_names(node(&m, "main")), ["alpha"]);
    assert_eq!(group(&m, "alpha")["orchAgent"]["agent"], codex());
}

#[test]
fn a_closed_ticket_serves_the_agent_that_did_the_work_as_its_last_worker() {
    // new in agent-flow (ticket 18; ADR 0049): a closed ticket keeps its
    // model, drawn as when live: the last room or lane among its past
    // agents, never its past helper or Reviewer.
    let e = effort();
    e.attach_all();
    let live = e.w.model(&e.effort, None);
    assert_eq!(node(&live, "decision:01")["lastWorker"], Value::Null);
    // While live, each node leads with its room or lane, never its helper
    // or Reviewer.
    let lead = |m: &Value, id: &str| {
        let l = &node(m, id)["lead"];
        json!([l["agent"]["name"], l["past"]])
    };
    assert_eq!(lead(&live, "decision:01"), json!(["Room-01", false]));
    assert_eq!(lead(&live, "build:01"), json!(["Lane-B1", false]));
    e.at(20);
    e.w.record(&e.effort, "main", &["detach", "Helper-1"]);
    let adr = e.w.write("docs/adr/0001-storage.md", "# Storage\n");
    e.at(21);
    e.w.record(
        &e.effort,
        "main",
        &["state", "01", "resolved", "--adr", &adr],
    );
    e.at(22);
    e.w.record(
        &e.effort,
        "orch:alpha",
        &["state", "B1", "merged", "--sha", "a41c9e2"],
    );
    e.at(23);
    e.w.record(&e.effort, "orch:alpha", &["detach", "Reviewer-B1"]);

    let m = e.w.model(&e.effort, None);
    let worker = |id: &str| {
        let w = &node(&m, id)["lastWorker"];
        json!([
            w["name"],
            w["role"],
            w["agent"],
            w["subSession"],
            w["harness"]
        ])
    };
    assert_eq!(
        worker("decision:01"),
        json!(["Room-01", "room", claude(), true, "claude-t3"])
    );
    assert_eq!(
        worker("build:01"),
        json!(["Lane-B1", "lane", codex(), true, "codex-t3"])
    );
    assert_eq!(node(&m, "build:01")["agents"], json!([]));
    // Closed, each leads with its last worker, past.
    assert_eq!(lead(&m, "decision:01"), json!(["Room-01", true]));
    assert_eq!(lead(&m, "build:01"), json!(["Lane-B1", true]));
}

#[test]
fn a_scrubbed_model_carries_no_liveness_and_no_t3_link_on_any_agent() {
    // new in agent-flow (ticket 45): liveness and "Open in T3" are live only
    let e = effort();
    e.attach_all();
    let scrubbed = e.w.model(&e.effort, Some(T0 + 14_000));
    let all = every_agent(&scrubbed);
    assert_eq!(all.len(), 7, "{all:?}");
    for a in &all {
        assert_eq!(
            (&a["liveness"], &a["t3"]),
            (&Value::Null, &Value::Null),
            "{a}"
        );
        // The marks are the Record's, so the moment carries them too.
        assert!(a["agent"].is_object() && a["harness"].is_string(), "{a}");
    }
    // Before an agent was attached, the moment draws none of it.
    let before = e.w.model(&e.effort, Some(T0 + 10_500));
    assert_eq!(agent_names(node(&before, "decision:01")), ["Room-01"]);
    assert_eq!(agent_names(node(&before, "build:01")), Vec::<String>::new());
    assert_eq!(before["groups"][0]["orchAgent"], Value::Null);
}

#[test]
fn agent_id_is_refused_for_every_role_but_helper_and_thread_for_a_helper() {
    // new in agent-flow (ticket 45; ADR 0033), every role of AttachOp::check
    let e = effort();
    let (brief, worktree) = (e.brief.as_str(), e.worktree.as_str());
    let journals = || {
        (
            lines(&e.w.journal(&e.effort)),
            lines(&e.w.orch_journal(&e.effort, "alpha")),
        )
    };
    let before = journals();
    let with = |args: &[&str], model: &[&str]| -> Vec<String> {
        std::iter::once("attach")
            .chain(args.iter().copied())
            .chain(model.iter().copied())
            .map(str::to_owned)
            .collect()
    };
    let cases: Vec<(&str, Vec<String>, &str)> = vec![
        (
            "main",
            with(
                &[
                    "Room-01",
                    "room",
                    "01",
                    "--thread",
                    "t-room-01",
                    "--brief",
                    brief,
                    "--agent-id",
                    "x1",
                ],
                &CLAUDE,
            ),
            "agentId: --agent-id is only for a helper, not a room",
        ),
        (
            "main",
            with(
                &[
                    "alpha",
                    "orch",
                    "B1",
                    "--thread",
                    "t-alpha",
                    "--brief",
                    brief,
                    "--agent-id",
                    "x2",
                ],
                &CODEX,
            ),
            "agentId: --agent-id is only for a helper, not a orch",
        ),
        (
            "orch:alpha",
            with(
                &[
                    "Lane-B1",
                    "lane",
                    "B1",
                    "--thread",
                    "t-lane-b1",
                    "--brief",
                    brief,
                    "--agent-id",
                    "x3",
                    "--worktree",
                    worktree,
                    "--branch",
                    "feat/01",
                    "--base",
                    "feat/ledger",
                ],
                &CODEX,
            ),
            "agentId: --agent-id is only for a helper, not a lane",
        ),
        (
            "orch:alpha",
            with(
                &[
                    "Reviewer-B1",
                    "reviewer",
                    "B1",
                    "--thread",
                    "t-rev",
                    "--brief",
                    brief,
                    "--agent-id",
                    "x4",
                ],
                &CLAUDE,
            ),
            "agentId: --agent-id is only for a helper, not a reviewer",
        ),
        (
            "main",
            with(
                &["Helper-1", "helper", "01", "--thread", "t-helper"],
                &CODEX,
            ),
            "thread: a helper has no thread of its own: give --agent-id",
        ),
        (
            "main",
            with(
                &[
                    "Helper-2",
                    "helper",
                    "01",
                    "--thread",
                    "t-helper",
                    "--agent-id",
                    "x5",
                ],
                &CODEX,
            ),
            "thread: a helper has no thread of its own: give --agent-id",
        ),
        (
            "main",
            with(
                &[
                    "Helper-3",
                    "helper",
                    "01",
                    "--agent-id",
                    "x6",
                    "--provider",
                    "openai",
                    "--model",
                    "gpt-6-luna",
                ],
                &[],
            ),
            "harness: an agent is attached with its harness",
        ),
    ];
    for (writer, args, line) in cases {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(
            e.w.refused(&e.effort, writer, &args),
            format!("agent-flow status: {line}"),
            "{args:?}"
        );
    }
    assert_eq!(journals(), before);
    // The same helper with its agent id alone lands.
    assert_eq!(
        e.attach(
            "main",
            &["Helper-1", "helper", "01", "--agent-id", "a1b2-c3"],
            &CODEX
        ),
        "attached Helper-1 to 01"
    );
}
