//! The watchdog, its alarms and the ring through the binary (ticket 62; ADR
//! 0020, 0023, 0030; spec "The watchdog"). The daemon runs on the test
//! clock over the fake T3, which takes every dispatch; time moves only by
//! `advance_and_wake`, whose `pong` comes after every deadline then due has
//! fired and finished its pass. The ring is read where main (or an Orch)
//! reads it, as the `dispatchCommand` the fake T3 received; the alarm where
//! Bernardo reads it, the `effort` route's model. A pass that no deadline
//! fired (a Record written, T3 showing a thread) is awaited by its debug line,
//! `watchdog: passed`, naming the effort and how it read main.
//!
//! Worlds are written through `append_status_write` at the test clock,
//! after the daemon's start grace, so main is linked before any row asks.
//! Lanes here are `ready` or `blocked`, rows the ticket's state decides,
//! and so never ask about their worktrees.
//!
//! Ported from matt-board's `test/seam1/50-watchdog.test.ts`, without the
//! watch tick's cases (the tick retired, ADR 0030) and the Mod's (a ring is
//! a `dispatchCommand` now), and without pushes (ticket 64).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::version::CURRENT_VERSION;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::{Value, json};

use crate::fake_t3::{Dir, Verify, scene, whole_snapshot};
use crate::fixture::{ARRIVAL, Fixture, POLL, Spawned};
use crate::support::clock::{self, TestClock};
use crate::support::frames;
use crate::support::programs::{Answer, write_wrapper};

/// A minute, in milliseconds.
const MIN: u64 = 60_000;

/// The daemon start grace (spec "Named defaults").
const GRACE: Duration = Duration::from_secs(3 * 60);

/// The ring's text (ADR 0030; RCH-4).
const RING: &str = "RING · from the Board · created by agent-flow · run the drill";

/// A grace for the daemon to stop and let go of its socket.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// A fixture on the test clock whose reach follows the fake T3 (one
/// connection per daemon start), and its daemon.
struct Dog {
    fixture: Fixture,
    daemon: Option<Spawned>,
}

impl Dog {
    /// A fixture for `starts` daemon starts, its daemon not started.
    fn new(starts: usize) -> Dog {
        let scenes = vec!["shell-subscribe"; starts];
        let fixture = Fixture::builder()
            .t3_scenes(&scenes)
            .with(frames::reach)
            .with(clock::install)
            .env(
                agent_flow_daemon::LOG_VAR,
                "info,agent_flow_daemon::watchdog=debug,agent_flow_daemon::reach=debug",
            )
            .build();
        Dog {
            fixture,
            daemon: None,
        }
    }

    /// A started daemon, past its start grace.
    fn running() -> Dog {
        let mut dog = Dog::new(1);
        dog.start();
        dog.advance(GRACE);
        dog
    }

    /// Starts the daemon and waits for its reach's answer.
    fn start(&mut self) {
        let daemon = self.fixture.daemon();
        let answers = self.daemon_lines("t3 reach answers");
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr()
                .lines()
                .filter(|l| l.contains("t3 reach answers"))
                .count()
                > answers
        });
        self.fixture.t3().script_verify(Verify::default());
        self.daemon = Some(daemon);
    }

    /// Stops the daemon.
    fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            daemon.stop(STOP_GRACE);
        }
    }

    fn daemon(&self) -> &Spawned {
        self.daemon.as_ref().expect("the daemon runs")
    }

    /// How many lines of the running daemon's holding `what`.
    fn daemon_lines(&self, what: &str) -> usize {
        self.daemon.as_ref().map_or(0, |d| {
            d.stderr().lines().filter(|l| l.contains(what)).count()
        })
    }

    fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// Now, on the test clock.
    fn now(&self) -> u64 {
        self.clock().now()
    }

    /// Moves the clock on by `by` and waits for every deadline then due.
    fn advance(&self, by: Duration) {
        self.clock().advance_and_wake(&self.fixture, by);
    }

    /// Sets the clock to `at` and waits for every deadline then due.
    fn at(&self, at: u64) {
        self.clock().set(at);
        clock::wake(&self.fixture);
    }

    /// Writes `op` to `effort` as `writer`, at the clock.
    fn write(&self, effort: &str, writer: &str, op: Value) {
        let instance = self.fixture.instance();
        let id = EffortId::try_from(effort).expect("an effort id");
        if let Some(room) = writer.strip_prefix("room:") {
            let room = RoomNumber::try_from(room).expect("a room");
            let op: RoomOp = serde_json::from_value(op).expect("a room op");
            append_room_write(&instance, &id, &room, op).expect("the room write lands");
        } else {
            let writer = Writer::try_from(writer).expect("a writer");
            let op: StatusOp = serde_json::from_value(op).expect("a status op");
            append_status_write(&instance, &id, &writer, op).expect("the status write lands");
        }
    }

    /// Opens `effort`, main on `main`.
    fn open(&self, effort: &str, main: &str) {
        let environment = self
            .fixture
            .instance()
            .environment_id()
            .expect("the Environment id");
        self.write(
            effort,
            "main",
            json!({
                "verb": "open", "repoRoot": format!("/home/b/{effort}"),
                "scratchDir": format!("/home/b/{effort}/.scratch/e"), "title": effort,
                "environment": environment.as_str(),
                "main": { "harness": "claude-t3", "threadId": main }
            }),
        );
    }

    /// T3 shows `thread` as the last row of `scene`: `launch-thread` is in a
    /// turn, `dispatch` idle.
    fn show(&self, thread: &str, scene: &str) {
        self.fixture.t3().set_thread(&frames::with(
            frames::thread_row(scene, None),
            &[("id", json!(thread))],
        ));
    }

    /// T3 shows `thread` archived.
    fn archive(&self, thread: &str) {
        self.fixture.t3().set_archived_thread(&frames::with(
            frames::thread_row("dispatch", None),
            &[("id", json!(thread))],
        ));
    }

    /// Main takes a turn: in a turn, then idle.
    fn turn(&self, effort: &str, main: &str) {
        self.after(effort, "main=busy", || self.show(main, "launch-thread"));
        self.after(effort, "main=idle", || self.show(main, "dispatch"));
    }

    /// The lines of every pass of `effort`, this daemon's.
    fn passes(&self, effort: &str) -> Vec<String> {
        let effort = format!("effort={effort} ");
        self.daemon()
            .stderr()
            .lines()
            .filter(|l| l.contains("watchdog: passed") && l.contains(&effort))
            .map(str::to_owned)
            .collect()
    }

    /// How many passes of `effort` this daemon made so far: what
    /// [`Dog::next_pass`] waits beyond.
    fn mark(&self, effort: &str) -> usize {
        self.passes(effort).len()
    }

    /// Runs `act`, then waits for a pass of `effort` after it whose line
    /// holds every one of `fields` (space-separated); its line.
    fn after(&self, effort: &str, fields: &str, act: impl FnOnce()) -> String {
        let before = self.mark(effort);
        act();
        self.next_pass(effort, before, fields)
    }

    /// Waits for a pass of `effort` after the first `before`, holding
    /// `fields`.
    fn next_pass(&self, effort: &str, before: usize, fields: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(line) = self.passes(effort).into_iter().skip(before).find(|line| {
                fields
                    .split_whitespace()
                    .all(|field| line.split_whitespace().any(|w| w == field))
            }) {
                return line;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "no pass of {effort} with {fields}: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Waits until a pass of `effort` has rung `n` times in all, and has
    /// armed what follows its last ring.
    fn rung(&self, effort: &str, n: usize) {
        let started = Instant::now();
        loop {
            let rung = self
                .passes(effort)
                .iter()
                .filter(|line| line.split_whitespace().any(|w| w == "rung=1"))
                .count();
            if rung >= n {
                return;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{effort} rang {rung} times, not {n}: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The live model of `effort`.
    fn model(&self, effort: &str) -> Value {
        let path = format!("/api/efforts/{effort}");
        let answer = self.fixture.http().get(&path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }

    /// The standing alarm of `effort`, as the model carries it.
    fn alarm(&self, effort: &str) -> Value {
        self.model(effort)["alarm"].clone()
    }

    /// The model of `effort` once `ok` holds on it.
    fn until(&self, effort: &str, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let model = self.model(effort);
            if ok(&model) {
                return model;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{effort}: no {what}; alarm {}, banners {}: {}",
                model["alarm"],
                model["banners"],
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The model of `effort` once the reach has folded main's thread as
    /// archived. Archive main once the reach answers: the fake T3 sends a
    /// push queued before the shell's snapshot ahead of it, and the
    /// snapshot can drop it. The reach dates the archive by the clock when
    /// it folds the push, so a test that moves the clock first dates main's
    /// lapse later than it meant.
    fn until_archived(&self, effort: &str) -> Value {
        self.until(effort, "main read as archived", |m| {
            m["banners"][0]["kind"] == "main-down" && m["banners"][0]["reason"] == "archived"
        })
    }

    /// The model of `effort` once the reach has folded main's thread as
    /// live and each node's agent's thread as idle, before the clock moves
    /// on (see [`Dog::until_archived`]).
    fn until_live(&self, effort: &str) -> Value {
        self.until(effort, "main live and its agents idle", |m| {
            let agents: Vec<&Value> = m["nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|n| n["agents"].as_array().into_iter().flatten())
                .collect();
            m["liveness"]["mainLive"] == true
                && !agents.is_empty()
                && agents.iter().all(|a| a["liveness"] == "idle")
        })
    }

    /// The thread of each ring the fake T3 received, in order.
    fn rings(&self) -> Vec<String> {
        self.fixture
            .t3()
            .requests_of("orchestration.dispatchCommand")
            .iter()
            .filter(|frame| frame["payload"]["text"] == RING)
            .map(|frame| {
                frame["payload"]["threadId"]
                    .as_str()
                    .expect("a thread")
                    .to_owned()
            })
            .collect()
    }

    /// The rings once there are `n`.
    fn until_rings(&self, n: usize) -> Vec<String> {
        let started = Instant::now();
        loop {
            let rings = self.rings();
            if rings.len() >= n {
                return rings;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{} rings, not {n}: {}",
                rings.len(),
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The Orch `name`'s journal in `effort`, its lines.
    fn orch_journal(&self, effort: &str, name: &str) -> usize {
        let path = self
            .fixture
            .instance()
            .orch_status_journal(effort, name)
            .expect("the journal's path");
        std::fs::read_to_string(path)
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    /// Main's journal in `effort`, its lines.
    fn journal(&self, effort: &str) -> usize {
        let path = self
            .fixture
            .instance()
            .status_journal(effort)
            .expect("the journal's path");
        std::fs::read_to_string(path)
            .expect("main's journal")
            .lines()
            .count()
    }
}

/// The drill row of `subject` on the model: main's, a ticket's or a
/// Reviewer's.
fn row(model: &Value, subject: &str) -> Value {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .flat_map(|node| [&node["drill"], &node["reviewerDrill"]])
        .find(|row| row["subject"] == subject)
        .cloned()
        .unwrap_or(Value::Null)
}

/// A row's `askingSince`.
fn asking_since(model: &Value, subject: &str) -> u64 {
    row(model, subject)["askingSince"]
        .as_u64()
        .unwrap_or_else(|| panic!("{subject} asks for nothing: {}", row(model, subject)))
}

/// A build ticket owning `owns`.
fn build(n: u32, owns: &str) -> Value {
    let id = format!("build:{n:02}");
    json!({
        "verb": "ticket", "path": format!("/home/b/issues/{id}.md"), "id": id,
        "title": "t", "type": null, "blockers": [], "owns": [owns]
    })
}

/// A ticket's state; `ready` and `accepted` carry a commit.
fn state(ticket: &str, state: &str) -> Value {
    let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
    if ["ready", "accepted", "merged"].contains(&state) {
        op["sha"] = json!("abc1234");
    }
    op
}

/// A Sub-session attached on `thread`; a lane with its worktree.
fn attach(name: &str, role: &str, ticket: &str, thread: &str) -> Value {
    let mut op = json!({
        "verb": "attach", "name": name, "role": role, "ticket": ticket,
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "harness": "claude-t3", "thread": thread,
        "brief": format!("/home/b/briefs/{name}.md")
    });
    if role == "lane" {
        op["worktree"] = json!(format!("/home/b/wt/{name}"));
        op["branch"] = json!(format!("feat/{name}"));
        op["base"] = json!("main");
    }
    op
}

/// An ask of `kind`, naming `ticket` when given.
fn ask(kind: &str, ticket: Option<&str>) -> Value {
    let mut op = json!({ "verb": "ask-open", "kind": kind,
        "card": { "title": "Which?", "body": "", "options": [{ "letter": "A", "text": "x" }] } });
    if let Some(t) = ticket {
        op["ticket"] = json!(t);
    }
    op
}

/// Ask `n` closed: Bernardo answered it in the conversation.
pub fn close_ask(n: u32) -> Value {
    json!({ "verb": "ask-closed", "ask": n,
        "answer": { "kind": "text", "text": "noted" }, "via": { "kind": "conversation" } })
}

/// A drill record listing `rows` (subject, diagnosis).
fn drill_record(rows: &[(&str, &str)]) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|(subject, diagnosis)| json!({ "subject": subject, "diagnosis": diagnosis, "reason": "r" }))
        .collect();
    json!({ "verb": "drill", "code": 1, "rows": rows })
}

/// Writes a build in `effort`, main on `main`: build:01 with a lane in
/// `lane_state` (`ready` reads `READY-UNREVIEWED`, `blocked` `BLOCKED`),
/// its thread idle.
fn lane_world(dog: &Dog, effort: &str, main: &str, lane_state: &str) {
    let lane = format!("{main}-lane");
    dog.open(effort, main);
    dog.write(effort, "main", build(1, "src/a.rs"));
    dog.write(effort, "main", state("build:01", "working"));
    dog.write(effort, "main", attach("lane-1", "lane", "build:01", &lane));
    dog.write(effort, "main", state("build:01", lane_state));
    dog.show(&lane, "dispatch");
}

#[test]
fn a_row_that_starts_asking_rings_its_idle_main_once_and_at_most_once_per_ring_spacing() {
    // from test/seam1/50-watchdog.test.ts: "for a row main has not seen, to
    // an idle main, once; at most one every 5 min, a held one sent when they
    // pass; a row main's latest drill record lists is not rung again"
    let dog = Dog::running();
    let (effort, main) = ("ring-2026-12-13", "t-ring-main");
    // Main in a turn while build:01 starts asking: no ring.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let model = dog.model(effort);
    assert_eq!(row(&model, "build:01")["diagnosis"], "READY-UNREVIEWED");
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());

    // Its turn ends: rung once, on main's thread.
    dog.show(main, "dispatch");
    assert_eq!(dog.until_rings(1), vec![main]);
    dog.rung(effort, 1);
    let rung_at = dog.now();

    // A second row starts asking inside the ring spacing: held, even after
    // a turn of main's.
    dog.after(effort, "asking=2", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });
    dog.turn(effort, main);
    assert_eq!(dog.rings().len(), 1);
    dog.at(rung_at + 5 * MIN - 1000);
    assert_eq!(dog.rings().len(), 1);
    // The spacing passes: the held ring goes, with no other event.
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main]);

    // In a turn, main drills and records a third row that has just started
    // asking: when its turn ends, past the spacing, the row its drill
    // record lists is not rung for.
    dog.after(effort, "main=busy", || dog.show(main, "launch-thread"));
    dog.after(effort, "asking=3", || {
        dog.write(effort, "main", build(3, "src/c.rs"));
    });
    dog.write(
        effort,
        "main",
        drill_record(&[
            ("build:01", "READY-UNREVIEWED"),
            ("build:02", "DISPATCHABLE"),
            ("build:03", "DISPATCHABLE"),
        ]),
    );
    dog.advance(Duration::from_secs(6 * 60));
    dog.after(effort, "main=idle", || dog.show(main, "dispatch"));
    assert_eq!(dog.rings().len(), 2, "{}", dog.daemon().stderr());
    // A fourth row its record does not list: rung.
    dog.write(effort, "main", build(4, "src/d.rs"));
    assert_eq!(dog.until_rings(3), vec![main, main, main]);
    assert_eq!(dog.alarm(effort), Value::Null);
}

#[test]
fn an_orchs_group_row_rings_the_orch_and_never_raises_mains_drill_late() {
    // New in agent-flow (ADR 0030; spec "The watchdog"): Drill late is
    // main's alone, and a row that asks an Orch rings the Orch.
    let dog = Dog::running();
    let (effort, main, orch) = ("orch-2026-12-13", "t-orch-main", "t-orch-a");
    // Main in a turn while main delegates: a row of main's that asks for a
    // moment (build:01 dispatchable before its delegation) rings nobody.
    dog.show(main, "launch-thread");
    // The Orch in a turn: not rung until its turn ends.
    dog.show(orch, "launch-thread");
    dog.show("t-orch-lane", "dispatch");
    dog.open(effort, main);
    dog.write(effort, "main", build(1, "src/a.rs"));
    dog.write(effort, "main", attach("orch-a", "orch", "build:01", orch));
    dog.write(
        effort,
        "main",
        json!({ "verb": "delegate", "ticket": "build:01", "orch": "orch-a" }),
    );
    dog.write(
        effort,
        "orch:orch-a",
        json!({ "verb": "group", "title": "Group A" }),
    );
    dog.write(effort, "orch:orch-a", state("build:01", "working"));
    dog.write(
        effort,
        "orch:orch-a",
        attach("lane-o", "lane", "build:01", "t-orch-lane"),
    );
    dog.write(effort, "orch:orch-a", state("build:01", "ready"));
    dog.until(effort, "build:01 ready", |m| {
        row(m, "build:01")["diagnosis"] == "READY-UNREVIEWED"
    });
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());
    let orch_journal = dog.orch_journal(effort, "orch-a");
    let main_journal = dog.journal(effort);
    dog.show(orch, "dispatch");
    assert_eq!(dog.until_rings(1), vec![orch]);
    dog.after(effort, "main=idle", || dog.show(main, "dispatch"));
    assert_eq!(dog.rings(), vec![orch]);

    // Past every limit, and long after the ring: no Drill late, and main is
    // never rung.
    dog.advance(Duration::from_secs(100 * 60));
    assert_eq!(dog.alarm(effort), Value::Null);
    assert!(dog.rings().iter().all(|t| t == orch), "{:?}", dog.rings());
    assert_eq!(
        dog.orch_journal(effort, "orch-a"),
        orch_journal,
        "no Record"
    );
    assert_eq!(dog.journal(effort), main_journal, "no Record");
}

#[test]
fn ring_spacing_holds_per_recipient() {
    // New in agent-flow (ADR 0030; ruling on ticket 62): the spacing is per
    // recipient thread within an effort. The Orch is rung, then main within
    // the same minute; a second row of the Orch's inside its spacing waits.
    let dog = Dog::running();
    let (effort, main, orch) = ("spacing-2026-12-13", "t-spacing-main", "t-spacing-orch");
    dog.show(main, "launch-thread");
    dog.show(orch, "launch-thread");
    dog.open(effort, main);
    for n in [1, 2] {
        let ticket = format!("build:0{n}");
        dog.write(effort, "main", build(n, &format!("src/{n}.rs")));
        dog.write(
            effort,
            "main",
            json!({ "verb": "delegate", "ticket": ticket, "orch": "orch-p" }),
        );
    }
    dog.write(effort, "main", attach("orch-p", "orch", "build:01", orch));
    dog.after(effort, "main=busy", || {
        dog.write(
            effort,
            "orch:orch-p",
            json!({ "verb": "group", "title": "P" }),
        );
    });
    // build:01 and build:02 are the Orch's, both dispatchable: one ring.
    dog.show(orch, "dispatch");
    assert_eq!(dog.until_rings(1), vec![orch]);
    dog.rung(effort, 1);
    // A row of main's starts asking: main is rung at once.
    dog.show(main, "dispatch");
    dog.write(effort, "main", build(3, "src/3.rs"));
    assert_eq!(dog.until_rings(2), vec![orch, main]);
    // A new row of the Orch's inside its spacing: held.
    dog.after(effort, "asking=4", || {
        dog.write(effort, "main", build(4, "src/4.rs"));
        dog.write(
            effort,
            "main",
            json!({ "verb": "delegate", "ticket": "build:04", "orch": "orch-p" }),
        );
    });
    assert_eq!(dog.rings().len(), 2, "{:?}", dog.rings());
}

#[test]
fn drill_late_raises_on_the_ticket_rule_at_45_and_90_minutes_whatever_main_does() {
    // from test/seam1/50-watchdog.test.ts: "a 45 min diagnosis at 45 min, a
    // 90 min one at 90 min, each just under and just over, while main is in
    // a turn; an untimed row never"
    let dog = Dog::running();
    let (blocked, queued) = ("late-b-2026-12-13", "late-q-2026-12-13");
    let (main_b, main_q) = ("t-late-b", "t-late-q");
    dog.show(main_b, "launch-thread");
    dog.show(main_q, "launch-thread");
    dog.after(blocked, "main=busy asking=1", || {
        lane_world(&dog, blocked, main_b, "blocked");
    });
    dog.after(queued, "main=busy asking=1", || {
        lane_world(&dog, queued, main_q, "ready");
    });
    let model_b = dog.model(blocked);
    assert_eq!(row(&model_b, "build:01")["diagnosis"], "BLOCKED");
    let asked_b = asking_since(&model_b, "build:01");
    let asked_q = asking_since(&dog.model(queued), "build:01");

    dog.at(asked_b + 45 * MIN - 1000);
    assert_eq!(dog.alarm(blocked), Value::Null);
    dog.at(asked_b + 45 * MIN);
    let alarm = dog.alarm(blocked);
    assert_eq!(alarm["kind"], "drill-late", "{alarm}");
    assert_eq!(alarm["rule"], "ticket");
    assert_eq!(alarm["since"], asked_b + 45 * MIN);
    assert_eq!(
        alarm["reason"],
        "ticket rule: B1 BLOCKED has asked main for an action for 45 min"
    );
    assert_eq!(dog.alarm(queued), Value::Null);

    dog.at(asked_q + 90 * MIN - 1000);
    assert_eq!(dog.alarm(queued), Value::Null);
    dog.at(asked_q + 90 * MIN);
    let alarm = dog.alarm(queued);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(
        alarm["reason"],
        "ticket rule: B1 READY-UNREVIEWED has asked main for an action for 90 min"
    );
    // Main was in a turn the whole time: never rung.
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());

    // The row stops asking (the lane is reviewed, its ticket merged and its
    // thread archived): the alarm clears.
    dog.write(queued, "main", state("build:01", "accepted"));
    dog.write(queued, "main", state("build:01", "merged"));
    dog.archive(&format!("{main_q}-lane"));
    dog.until(queued, "the alarm cleared", |m| m["alarm"].is_null());
}

#[test]
fn drill_late_raises_on_the_ring_rule_when_main_takes_no_turn_five_minutes_after_a_ring() {
    // New in agent-flow (ADR 0030): Drill late keeps the ticket rule, plus
    // "main took no turn 5 minutes after a ring".
    let dog = Dog::running();
    let (effort, main) = ("answer-2026-12-13", "t-answer-main");
    dog.show(main, "dispatch");
    lane_world(&dog, effort, main, "ready");
    assert_eq!(dog.until_rings(1), vec![main]);
    dog.rung(effort, 1);
    let rung_at = dog.now();
    // A second row starts asking inside the spacing: held.
    dog.after(effort, "asking=2", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });

    dog.at(rung_at + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    // The spacing and the answer time pass together: the held row is rung,
    // and the answer time still counts from the first ring.
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings().len(), 2, "the held ring, once");
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["kind"], "drill-late", "{alarm}");
    assert_eq!(alarm["rule"], "ring");
    assert_eq!(alarm["since"], rung_at + 5 * MIN);
    assert_eq!(
        alarm["reason"],
        "ring rule: main was rung 5 min ago and has taken no turn"
    );
    // A later pass: it stands, its first since kept.
    dog.after(effort, "alarm=drill-late", || {
        dog.write(
            effort,
            "main",
            json!({ "verb": "next", "line": "dispatch B2" }),
        );
    });
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.rings().len(), 2, "a ring is not repeated for one row");

    // Main takes a turn: the ring rule no longer holds, and the ticket rule
    // does not yet.
    dog.show(main, "launch-thread");
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());
}

#[test]
fn drill_late_raises_when_it_is_due_after_a_second_ring_for_another_row_with_no_other_event() {
    // Ticket 68: main is rung for build:01, whose row ends; build:02's
    // starts, and main takes no turn. The held second ring goes out as the
    // first ring's answer time passes, and Drill late is due in that pass:
    // it was left unraised until some other deadline of the effort fired.
    let dog = Dog::running();
    let (effort, main) = ("second-2026-12-13", "t-second-main");
    // Main in a turn while the world is written, so it is rung once, for
    // the row that ends.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    dog.after(effort, "main=idle rung=1", || dog.show(main, "dispatch"));
    let rung_at = dog.now();

    // Its lane is merged and archived, and another ticket is ready to start.
    dog.write(effort, "main", state("build:01", "accepted"));
    dog.write(effort, "main", state("build:01", "merged"));
    dog.write(effort, "main", build(2, "src/b.rs"));
    dog.archive(&format!("{main}-lane"));
    dog.until(effort, "only build:02 asking", |m| {
        row(m, "build:01")["askingSince"].is_null()
            && row(m, "build:02")["diagnosis"] == "DISPATCHABLE"
    });
    dog.after(effort, "asking=1 rung=0", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });

    dog.at(rung_at + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    assert_eq!(dog.rings().len(), 1, "the second ring is held");
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main], "the held ring");
    let alarm = dog.alarm(effort);
    assert_eq!(
        alarm["kind"],
        "drill-late",
        "{alarm}: {}",
        dog.daemon().stderr()
    );
    assert_eq!(alarm["rule"], "ring");
    assert_eq!(alarm["since"], rung_at + 5 * MIN);
    assert_eq!(
        alarm["reason"],
        "ring rule: main was rung 5 min ago and has taken no turn"
    );

    // It stands as raised, and nothing rings again for the same row.
    dog.advance(Duration::from_secs(6 * 60));
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.rings().len(), 2);
    assert_eq!(dog.daemon_lines("alarm raised"), 1);

    // Main takes a turn: cleared.
    dog.show(main, "launch-thread");
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());
}

#[test]
fn a_standing_drill_late_stands_when_its_row_ends_as_another_is_rung_for() {
    // Ticket 68: past the ring spacing, the row main was rung for ends as
    // another starts, in one pass. That pass rings for the new row, and main
    // has still taken no turn since the first ring: the alarm never cleared.
    let dog = Dog::running();
    let (effort, main) = ("stands-2026-12-13", "t-stands-main");
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    dog.after(effort, "main=idle rung=1", || dog.show(main, "dispatch"));
    dog.advance(Duration::from_secs(6 * 60));
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");

    // `READY-UNREVIEWED` ends and `ACCEPTED-UNMERGED` starts.
    dog.after(effort, "rung=1", || {
        dog.write(effort, "main", state("build:01", "accepted"));
    });
    assert_eq!(dog.rings(), vec![main, main]);
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(
        dog.daemon_lines("alarm cleared"),
        0,
        "{}",
        dog.daemon().stderr()
    );
    assert_eq!(dog.daemon_lines("alarm raised"), 1);
}

/// One effort whose idle main is rung once, for build:01's
/// `READY-UNREVIEWED`: the world is written while main is in a turn.
fn rung_world(dog: &Dog, effort: &str, main: &str) {
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(dog, effort, main, "ready");
    });
    dog.after(effort, "main=idle rung=1", || dog.show(main, "dispatch"));
}

/// build:01's row ends: accepted and merged. Its lane still shows, and
/// lingers, until T3 archives or drops its thread.
fn merge_lane(dog: &Dog, effort: &str) {
    dog.write(effort, "main", state("build:01", "accepted"));
    dog.write(effort, "main", state("build:01", "merged"));
}

/// T3 drops the daemon's socket now and answers again at `back`, its whole
/// shell then holding `idle` threads alone, each idle as before: what a
/// thread did in the gap was never seen. `during` runs in the gap. Returns
/// once `effort` was passed with its main linked again.
fn t3_gap(dog: &Dog, effort: &str, back: u64, idle: &[&str], during: impl FnOnce()) {
    let shown: Vec<(&str, &str)> = idle.iter().map(|thread| (*thread, "dispatch")).collect();
    t3_gap_showing(dog, effort, back, &shown, "main=idle", during);
}

/// [`t3_gap`], the shell then holding each thread of `shown` as its scene,
/// and main read as `main`.
fn t3_gap_showing(
    dog: &Dog,
    effort: &str,
    back: u64,
    shown: &[(&str, &str)],
    main: &str,
    during: impl FnOnce(),
) {
    let rows = shown
        .iter()
        .map(|(thread, scene)| {
            frames::with(frames::thread_row(scene, None), &[("id", json!(thread))])
        })
        .collect();
    let chunk = |item: Value| {
        let frame = json!({ "_tag": "Chunk", "requestId": "1", "values": [item] });
        (Dir::In, frame)
    };
    let t3 = dog.fixture.t3();
    let mut tape: Vec<_> = scene("shell-subscribe")
        .into_iter()
        .take_while(|(dir, _)| *dir == Dir::Out)
        .collect();
    tape.push(chunk(whole_snapshot(Vec::new(), rows)));
    tape.push(chunk(json!({ "kind": "synchronized" })));
    t3.replay(&tape);
    dog.after(effort, "main=down", || t3.stop_answering());
    dog.daemon().wait_for("the reconnect armed", ARRIVAL, |d| {
        d.stderr().contains("t3 reconnect armed")
    });
    during();
    t3.answer_again();
    dog.after(effort, main, || dog.at(back));
}

#[test]
fn a_ring_main_may_have_answered_unseen_in_a_t3_gap_is_not_held_against_it() {
    // Ticket 68 (ADR 0030, "main took no turn 5 minutes after a ring"): main
    // is rung for build:01; T3 drops the socket, and what main does in the
    // gap is never seen: its run state reads the same after it. build:01's
    // row ended meanwhile and build:02's starts: main is rung for it, and
    // has its full answer time from that ring.
    let dog = Dog::running();
    let (effort, main) = ("gap-2026-12-13", "t-gap-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    dog.at(rung_at + MIN);
    t3_gap(&dog, effort, rung_at + 3 * MIN, &[main], || {
        merge_lane(&dog, effort);
    });
    dog.at(rung_at + 4 * MIN);
    dog.after(effort, "asking=1", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });
    assert_eq!(dog.rings().len(), 1, "the second ring is held");

    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main]);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(rung_at + 10 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(rung_at + 10 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], rung_at + 10 * MIN);
    assert_eq!(
        alarm["reason"],
        "ring rule: main was rung 5 min ago and has taken no turn"
    );
}

#[test]
fn the_ring_answer_time_never_counts_from_before_main_last_linked() {
    // Ticket 68: as above, but build:01 still asks once T3 is back. It is
    // not rung for again, and main has the answer time from its link.
    let dog = Dog::running();
    let (effort, main) = ("linked-2026-12-13", "t-linked-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    dog.at(rung_at + 4 * MIN);
    let lane = format!("{main}-lane");
    let linked = rung_at + 6 * MIN;
    t3_gap(&dog, effort, linked, &[main, &lane], || {});
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], linked + 5 * MIN);
    assert_eq!(
        alarm["reason"],
        "ring rule: main was rung 11 min ago and has taken no turn in the last 5 min"
    );
    assert_eq!(dog.rings().len(), 1);
}

#[test]
fn a_second_ring_after_a_link_leaves_a_due_drill_late_standing() {
    // Ticket 71 (fix-forward of 68): main is rung for build:01 at 0, T3 drops
    // at 1 and is back at 3. build:01 still asks and main takes no turn: Drill
    // late comes at 8. A ring for build:02 at 9 gives main no more time.
    let dog = Dog::running();
    let (effort, main) = ("relink-2026-12-13", "t-relink-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    let lane = format!("{main}-lane");
    let linked = rung_at + 3 * MIN;
    dog.at(rung_at + MIN);
    t3_gap(&dog, effort, linked, &[main, &lane], || {});
    dog.at(linked + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], linked + 5 * MIN);

    dog.at(linked + 6 * MIN);
    dog.after(effort, "asking=2 rung=1", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });
    assert_eq!(dog.rings(), vec![main, main]);
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.daemon_lines("alarm cleared"), 0);
}

#[test]
fn a_ring_after_a_link_still_counts_for_a_row_that_began_within_its_answer_time() {
    // Ticket 71: as above, but build:02 rings main at 5, once it has linked.
    // Both rows end at 7 as build:03 starts, and main takes no turn: its ring
    // at 10 is one more it did not answer, and Drill late comes with it.
    let dog = Dog::running();
    let (effort, main) = ("chain-2026-12-13", "t-chain-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    let lane = format!("{main}-lane");
    dog.at(rung_at + MIN);
    t3_gap(&dog, effort, rung_at + 3 * MIN, &[main, &lane], || {});
    dog.at(rung_at + 4 * MIN);
    ready_lane(&dog, effort, main, 2);
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main]);

    dog.at(rung_at + 7 * MIN);
    merge_lane(&dog, effort);
    dog.write(effort, "main", state("build:02", "accepted"));
    dog.write(effort, "main", state("build:02", "merged"));
    dog.write(effort, "main", build(3, "src/c.rs"));
    dog.archive(&lane);
    dog.archive(&format!("{lane}-2"));
    dog.until(effort, "only build:03 asking", |m| {
        row(m, "build:01")["askingSince"].is_null()
            && row(m, "build:02")["askingSince"].is_null()
            && row(m, "build:03")["diagnosis"] == "DISPATCHABLE"
    });
    dog.after(effort, "asking=1 rung=0", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
    dog.at(rung_at + 10 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(rung_at + 10 * MIN);
    assert_eq!(dog.rings().len(), 3);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], rung_at + 10 * MIN);
}

#[test]
fn a_held_ring_t3_took_late_dates_drill_late_from_that_ring() {
    // Ticket 68: build:02's row keeps the first ring's count, but T3 refuses
    // the held second ring at 5 minutes and takes it only at the hour. Drill
    // late is due then, dated from that ring: its pushes are timed from its
    // `since`, and main had nothing to answer before it.
    let dog = Dog::running();
    let (effort, main) = ("late-ring-2026-12-13", "t-late-ring-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    merge_lane(&dog, effort);
    dog.write(effort, "main", build(2, "src/b.rs"));
    dog.archive(&format!("{main}-lane"));
    dog.until(effort, "only build:02 asking", |m| {
        row(m, "build:01")["askingSince"].is_null()
            && row(m, "build:02")["diagnosis"] == "DISPATCHABLE"
    });
    dog.fixture.t3().refuse_dispatches(true);
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.daemon_lines("ring not dispatched"), 1);
    dog.at(rung_at + 60 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null);

    dog.fixture.t3().refuse_dispatches(false);
    dog.after(effort, "rung=1 alarm=drill-late", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], rung_at + 60 * MIN);
}

#[test]
fn a_row_that_waited_on_something_else_asks_main_only_from_when_that_ends() {
    // Ticket 68: the ticket rule counts from when a row starts asking main,
    // never from when its state began. For 2 hours build:01's block waits on
    // Bernardo's Consent ask, and build:02 is queued behind build:01's files;
    // main could act on neither.
    let dog = Dog::running();
    let (effort, main) = ("waited-2026-12-13", "t-waited-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    lane_world(&dog, effort, main, "blocked");
    dog.write(effort, "main", build(2, "src/a.rs"));
    let mut op = ask("consent", Some("build:01"));
    op["card"]["consent"] = json!("A");
    dog.write(effort, "main", op);
    // `asking=0` alone also reads a pass from before the build.
    dog.until(effort, "nothing asking main", |m| {
        row(m, "build:01")["diagnosis"] == "REQUIRES-ATTENTION"
            && row(m, "build:02")["diagnosis"] == "QUEUED"
    });
    dog.advance(Duration::from_secs(2 * 60 * 60));

    let closed = dog.now();
    dog.after(effort, "asking=1", || {
        dog.write(effort, "main", close_ask(1));
    });
    let model = dog.model(effort);
    assert_eq!(row(&model, "build:01")["diagnosis"], "BLOCKED");
    assert_eq!(asking_since(&model, "build:01"), closed);
    assert_eq!(model["alarm"], Value::Null);

    dog.at(closed + MIN);
    let merged = dog.now();
    merge_lane(&dog, effort);
    dog.archive(&format!("{main}-lane"));
    let model = dog.until(effort, "only build:02 asking", |m| {
        row(m, "build:01")["askingSince"].is_null()
            && row(m, "build:02")["diagnosis"] == "DISPATCHABLE"
    });
    assert_eq!(asking_since(&model, "build:02"), merged);
    assert_eq!(model["alarm"], Value::Null);

    dog.at(merged + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(merged + 90 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(alarm["since"], merged + 90 * MIN);
}

#[test]
fn a_silence_on_bernardo_counts_toward_no_limit_of_mains() {
    // Ticket 68: main waits on Bernardo's answer to an FYI for 2 hours, and
    // the watchdog is silent. build:01 has been ready for review all along:
    // as the ask closes main is rung for the first time, and only then has
    // something to answer.
    let dog = Dog::running();
    let (effort, main) = ("silence-2026-12-13", "t-silence-main");
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    dog.after(effort, "main=busy asking=1", || {
        dog.write(effort, "main", ask("fyi", None));
    });
    dog.after(effort, "main=idle asking=1 rung=0", || {
        dog.show(main, "dispatch");
    });
    dog.advance(Duration::from_secs(2 * 60 * 60));
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());

    let closed = dog.now();
    dog.after(effort, "rung=1 alarm=none", || {
        dog.write(effort, "main", close_ask(1));
    });
    dog.at(closed + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(closed + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], closed + 5 * MIN);
}

/// build:01's lane state turns to `to`, and its row to `diagnosis`; the model
/// then. The row asks without a break, since `asked`.
fn turns(dog: &Dog, effort: &str, asked: u64, to: &str, diagnosis: &str) -> Value {
    dog.write(effort, "main", state("build:01", to));
    let model = dog.until(effort, diagnosis, |m| {
        row(m, "build:01")["diagnosis"] == diagnosis
    });
    assert_eq!(asking_since(&model, "build:01"), asked);
    model
}

#[test]
fn a_row_whose_new_action_is_already_due_is_late_at_once_and_only_from_then() {
    // Ticket 68: build:01 has waited 80 of the 90 minutes a review may, when
    // its diagnosis turns to one due in 45: late at once (ADR 0020), from
    // the pass that found it, never 35 minutes ago.
    let dog = Dog::running();
    let (effort, main) = ("sooner-2026-12-13", "t-sooner-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 80 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null);
    let alarm = turns(&dog, effort, asked, "blocked", "BLOCKED")["alarm"].clone();
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(alarm["since"], asked + 80 * MIN);
    assert_eq!(
        alarm["reason"],
        "ticket rule: B1 BLOCKED has asked main for an action for 80 min"
    );
}

#[test]
fn a_row_that_turns_between_actions_is_due_by_the_limit_of_the_one_it_has() {
    // Ticket 68: a row that asks without a break never wins time by turning.
    // Review (90 minutes), blocked (45) before its 45 and review again: due
    // at 90, not 90 from a turn.
    let dog = Dog::running();
    let (effort, main) = ("back-2026-12-13", "t-back-main");
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    let review = ("ready", "READY-UNREVIEWED");
    let blocked = ("blocked", "BLOCKED");
    for (at, (to, diagnosis)) in [(10, blocked), (20, review), (40, blocked), (44, review)] {
        dog.at(asked + at * MIN);
        let model = turns(&dog, effort, asked, to, diagnosis);
        assert_eq!(model["alarm"], Value::Null, "at {at}");
    }
    // Blocked past its 45 minutes: late at once; back to review, not yet.
    dog.at(asked + 55 * MIN);
    let model = turns(&dog, effort, asked, "blocked", "BLOCKED");
    assert_eq!(model["alarm"]["since"], asked + 55 * MIN, "{model}");
    let model = turns(&dog, effort, asked, "ready", "READY-UNREVIEWED");
    assert_eq!(model["alarm"], Value::Null);

    dog.at(asked + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(asked + 90 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(alarm["since"], asked + 90 * MIN);
}

#[test]
fn a_late_row_that_turns_to_an_action_due_sooner_stays_late() {
    // Ticket 68, the control: past its 90 minutes, a new diagnosis with a
    // shorter limit gives main no more time.
    let dog = Dog::running();
    let (effort, main) = ("stays-late-2026-12-13", "t-stays-late-main");
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 90 * MIN);
    dog.at(asked + 95 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["since"], asked + 90 * MIN, "{alarm}");
    dog.write(effort, "main", state("build:01", "blocked"));
    let model = dog.until(effort, "build:01 blocked", |m| {
        row(m, "build:01")["diagnosis"] == "BLOCKED"
    });
    assert_eq!(model["alarm"], alarm);
    assert_eq!(dog.daemon_lines("alarm cleared"), 0);
}

#[test]
fn a_long_silence_that_ends_while_the_daemon_is_stopped_restarts_mains_limits() {
    // Ticket 68: Drill late stands, an FYI silences the watchdog, and
    // Bernardo answers it 2 hours later while the daemon is stopped: no pass
    // ran inside the silence past the same-alarm time, nor could one. Main's
    // limits start anew with the first pass that decides.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("stopped-2026-12-13", "t-stopped-main");
    let lane = format!("{main}-lane");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 90 * MIN);
    assert_eq!(dog.alarm(effort)["rule"], "ticket");
    dog.write(effort, "main", ask("fyi", None));
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());
    // The write of the kept state follows the pass.
    let kept = dog.fixture.instance().watchdog_state();
    dog.daemon()
        .wait_for("the cleared alarm kept", ARRIVAL, |_| {
            std::fs::read_to_string(&kept).is_ok_and(|text| text.contains("\"cleared\""))
        });
    dog.stop();

    dog.advance_clock(Duration::from_secs(2 * 60 * 60));
    dog.write(effort, "main", close_ask(1));
    let started = dog.now();
    dog.start();
    let mark = dog.mark(effort);
    dog.show(main, "launch-thread");
    dog.show(&lane, "dispatch");
    dog.next_pass(effort, mark, "main=busy grace=true");
    dog.until_live(effort);
    let decides = started + 3 * MIN;
    dog.at(decides);
    let model = dog.model(effort);
    assert_eq!(asking_since(&model, "build:01"), asked);
    assert_eq!(model["alarm"], Value::Null);
    dog.at(decides + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(decides + 90 * MIN);
    assert_eq!(dog.alarm(effort)["since"], decides + 90 * MIN);
}

/// Waits until watchdog.json holds what `ok` reads for `effort` (it is
/// written after the pass that decided it).
fn until_kept(dog: &Dog, effort: &str, what: &str, ok: impl Fn(&Value) -> bool) {
    let path = dog.fixture.instance().watchdog_state();
    dog.daemon().wait_for(what, ARRIVAL, |_| {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|kept| ok(&kept["efforts"][effort]))
    });
}

/// Starts the daemon again: T3 shows main's thread as `main_scene` and its
/// lane's idle, and the first pass that reads both, in the grace, is over.
fn restart(dog: &mut Dog, effort: &str, main: &str, main_scene: &str) {
    dog.start();
    let mark = dog.mark(effort);
    dog.show(&format!("{main}-lane"), "dispatch");
    dog.show(main, main_scene);
    let read = if main_scene == "dispatch" {
        "main=idle grace=true"
    } else {
        "main=busy grace=true"
    };
    dog.next_pass(effort, mark, read);
    dog.until_live(effort);
}

/// A silence on Bernardo's answer to an FYI, seen only in the grace after a
/// restart: it opened with the daemon stopped (`opens_while_stopped`), or
/// before the stop, under a version that kept no word of it. It ends in the
/// grace, and main's limits start anew from the first pass that decides.
fn silence_only_the_grace_saw(effort: &str, opens_while_stopped: bool) {
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let main = format!("t-{effort}-main");
    // In a turn throughout: never rung.
    dog.show(&main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, &main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 10 * MIN);
    if !opens_while_stopped {
        dog.write(effort, "main", ask("fyi", None));
        until_kept(&dog, effort, "the silence kept", |e| e["silent"] == true);
    }
    dog.stop();
    if opens_while_stopped {
        dog.write(effort, "main", ask("fyi", None));
    } else {
        let path = dog.fixture.instance().watchdog_state();
        let text = std::fs::read_to_string(&path).expect("watchdog.json");
        let mut kept: Value = serde_json::from_str(&text).expect("JSON");
        let entry = kept["efforts"][effort].as_object_mut().expect("its entry");
        assert!(entry.remove("silent").is_some(), "{entry:?}");
        std::fs::write(&path, kept.to_string()).expect("written");
    }

    dog.advance_clock(Duration::from_secs(2 * 60 * 60));
    let started = dog.now();
    restart(&mut dog, effort, &main, "launch-thread");
    dog.at(started + MIN);
    dog.after(effort, "asking=1 grace=true", || {
        dog.write(effort, "main", close_ask(1));
    });
    let decides = started + 3 * MIN;
    dog.at(decides);
    let model = dog.model(effort);
    assert_eq!(asking_since(&model, "build:01"), asked);
    assert_eq!(model["alarm"], Value::Null);
    dog.at(decides + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(decides + 90 * MIN);
    assert_eq!(dog.alarm(effort)["since"], decides + 90 * MIN);
}

#[test]
fn a_silence_that_opens_with_the_daemon_stopped_and_outlasts_the_grace_restarts_mains_limits() {
    // Ticket 71: Drill late stands as the daemon stops, and an FYI opens. The
    // alarm clears only as the grace ends, 2 hours later, and the ask closes
    // 5 minutes after: it clears lately, but the silence was no short one.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("outlast-2026-12-13", "t-outlast-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "ready");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 90 * MIN);
    assert_eq!(dog.alarm(effort)["rule"], "ticket");
    until_kept(&dog, effort, "the alarm kept", |e| e["alarm"].is_object());
    dog.stop();
    dog.write(effort, "main", ask("fyi", None));
    dog.advance_clock(Duration::from_secs(2 * 60 * 60));
    let started = dog.now();
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(started + 3 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null, "silent");
    let spoke = started + 8 * MIN;
    dog.at(spoke);
    dog.write(effort, "main", close_ask(1));
    until_kept(&dog, effort, "the silence over", |e| e["silent"].is_null());
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(spoke + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(spoke + 90 * MIN);
    assert_eq!(dog.alarm(effort)["since"], spoke + 90 * MIN);
}

#[test]
fn a_short_silence_inside_the_grace_leaves_a_standing_drill_late_standing() {
    // Ticket 71: this daemon read the effort before the FYI opened, so the
    // silence is known to be short, as one past the grace would be.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("inside-2026-12-13", "t-inside-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "blocked");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 45 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    until_kept(&dog, effort, "the alarm kept", |e| e["alarm"].is_object());
    dog.stop();
    dog.advance_clock(Duration::from_secs(5 * 60));
    let started = dog.now();
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(started + MIN);
    dog.write(effort, "main", ask("fyi", None));
    until_kept(&dog, effort, "the silence kept", |e| e["silent"] == true);
    dog.at(started + 2 * MIN);
    dog.write(effort, "main", close_ask(1));
    dog.at(started + 3 * MIN);
    until_kept(&dog, effort, "the silence over", |e| e["silent"].is_null());
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.daemon_lines("alarm cleared"), 0);
}

#[test]
fn a_silence_that_opens_with_the_daemon_stopped_and_ends_in_the_grace_restarts_mains_limits() {
    // Ticket 71 (fix-forward of 68).
    silence_only_the_grace_saw("unseen-2026-12-13", true);
}

#[test]
fn a_silence_an_older_version_kept_no_word_of_restarts_mains_limits_when_it_ends_in_the_grace() {
    // Ticket 71 (fix-forward of 68).
    silence_only_the_grace_saw("older-2026-12-13", false);
}

/// build:`n` recorded with its lane, `ready` for main's review, and a pass
/// that read it so over: its row asks from now. Between the writes the row
/// asks and stops, so no pass before the last one says it.
fn ready_lane(dog: &Dog, effort: &str, main: &str, n: u32) {
    let (ticket, lane) = (format!("build:{n:02}"), format!("{main}-lane-{n}"));
    dog.show(&lane, "dispatch");
    dog.write(effort, "main", build(n, &format!("src/{n}.rs")));
    dog.write(effort, "main", state(&ticket, "working"));
    dog.write(
        effort,
        "main",
        attach(&format!("lane-{n}"), "lane", &ticket, &lane),
    );
    dog.write(effort, "main", state(&ticket, "ready"));
    let now = dog.now();
    dog.until(effort, "the lane's row asking", |m| {
        let row = row(m, &ticket);
        row["diagnosis"] == "READY-UNREVIEWED" && row["askingSince"] == now
    });
    dog.after(effort, "rung=0", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
}

#[test]
fn a_short_silence_keeps_the_limit_of_the_late_row_alone() {
    // Ticket 71 (fix-forward of 68): Drill late stands on build:01 when an
    // FYI silences the watchdog for 20 minutes. As it ends the same alarm
    // stands again, but the silence counts toward no other row's limit: not
    // build:02's, which asked 10 minutes before it, nor build:03's, which
    // began asking inside it.
    let dog = Dog::running();
    let (effort, main) = ("beside-2026-12-13", "t-beside-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(&dog, effort, main, "blocked");
    });
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.at(asked + 36 * MIN);
    ready_lane(&dog, effort, main, 2);
    dog.at(asked + 45 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["since"], asked + 45 * MIN, "{alarm}");

    dog.at(asked + 46 * MIN);
    dog.after(effort, "alarm=none", || {
        dog.write(effort, "main", ask("fyi", None));
    });
    dog.at(asked + 47 * MIN);
    ready_lane(&dog, effort, main, 3);
    let spoke = asked + 66 * MIN;
    dog.at(spoke);
    dog.after(effort, "alarm=drill-late", || {
        dog.write(effort, "main", close_ask(1));
    });
    let again = dog.alarm(effort);
    assert_eq!(again["since"], alarm["since"], "the same alarm: {again}");
    assert_eq!(
        again["reason"],
        "ticket rule: B1 BLOCKED has asked main for an action for 66 min"
    );

    // Main answers build:01, merges it and stops its lane.
    dog.at(spoke + MIN);
    merge_lane(&dog, effort);
    dog.archive(&format!("{main}-lane"));
    // Merged, its row asks on until its lane is gone.
    dog.until(effort, "build:01 asking nothing", |m| {
        m["alarm"].is_null() && row(m, "build:01")["askingSince"].is_null()
    });
    dog.after(effort, "asking=2 alarm=none", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
    dog.at(spoke + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null, "{}", dog.daemon().stderr());
    dog.at(spoke + 90 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(alarm["since"], spoke + 90 * MIN);
}

#[test]
fn a_ring_unanswered_as_the_daemon_stops_is_rung_again_and_drill_late_follows_it() {
    // Ticket 71: main is rung at 0 and takes no turn; the daemon restarts at
    // 1 and its grace ends at 4. What main did while it was stopped was never
    // seen: main is rung again once the spacing passes, at 5, and has the
    // answer time from there.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("again-2026-12-13", "t-again-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    until_kept(&dog, effort, "the ring kept", |e| {
        e["rings"]["main"]["at"] == rung_at
    });
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "dispatch");
    dog.at(rung_at + 4 * MIN);
    assert_eq!(dog.rings(), vec![main]);
    dog.at(rung_at + 5 * MIN - 1000);
    assert_eq!(dog.rings(), vec![main], "the spacing holds");
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main]);
    dog.at(rung_at + 10 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(rung_at + 10 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], rung_at + 10 * MIN);
    assert_eq!(dog.rings().len(), 2);
}

#[test]
fn a_drill_late_after_a_ring_comes_back_as_the_same_alarm_when_main_stays_silent_after_a_restart() {
    // Ticket 71: the ring rule's Drill late stands as the daemon stops. The
    // grace ends with nothing seen of what main did: main is rung again and
    // the alarm clears; 5 minutes on with no turn, it is that alarm again.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("return-2026-12-13", "t-return-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    let since = rung_at + 5 * MIN;
    dog.at(since);
    assert_eq!(dog.alarm(effort)["since"], since);
    until_kept(&dog, effort, "the alarm kept", |e| {
        e["alarm"]["since"] == since
    });
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    let started = dog.now();
    restart(&mut dog, effort, main, "dispatch");
    assert_eq!(dog.alarm(effort)["since"], since, "kept in the grace");
    let decides = started + 3 * MIN;
    dog.at(decides);
    assert_eq!(dog.rings(), vec![main, main]);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(decides + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(decides + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], since, "the same alarm");
}

#[test]
fn a_ring_main_answered_in_the_grace_after_a_restart_is_not_rung_again() {
    // Ticket 71, the control: the daemon restarts at 1 with the ring
    // unanswered, and main takes a turn in the grace.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("graced-2026-12-13", "t-graced-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    until_kept(&dog, effort, "the ring kept", |e| {
        e["rings"]["main"]["at"] == rung_at
    });
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "dispatch");
    dog.at(rung_at + 2 * MIN);
    dog.turn(effort, main);
    dog.at(rung_at + 4 * MIN);
    dog.at(rung_at + 5 * MIN);
    dog.at(rung_at + 20 * MIN);
    assert_eq!(dog.rings(), vec![main]);
    assert_eq!(dog.alarm(effort), Value::Null);
}

/// One effort whose main is in a turn throughout, so never rung, and whose
/// lane on build:01 is `lane_state`; since when build:01 asks.
fn busy_world(dog: &Dog, effort: &str, main: &str, lane_state: &str) -> u64 {
    dog.show(main, "launch-thread");
    dog.after(effort, "main=busy asking=1", || {
        lane_world(dog, effort, main, lane_state);
    });
    asking_since(&dog.model(effort), "build:01")
}

/// Bernardo answers ask 1, and the pass that finds the silence over is past.
fn silence_ends(dog: &Dog, effort: &str) {
    dog.write(effort, "main", close_ask(1));
    until_kept(dog, effort, "the silence over", |e| e["silent"].is_null());
}

/// Moves the file at `path` out of the state directory, which the daemon
/// watches, and leaves a link to it: what happens to it from then on, its
/// mode included, is an event to nobody. Where it is. The journal is there
/// throughout: a pass in between reads it.
pub fn unwatched(fixture: &Fixture, path: &Path) -> PathBuf {
    let name = path.file_name().expect("a file");
    let aside = fixture.instance().config_dir().join(name);
    std::fs::hard_link(path, &aside).expect("the file aside");
    let link = path.with_extension("link");
    std::os::unix::fs::symlink(&aside, &link).expect("a link");
    std::fs::rename(&link, path).expect("the link in its place");
    aside
}

/// Sets the mode of `path`.
pub fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

#[test]
fn a_turn_after_the_grace_and_before_the_new_ring_goes_answers_the_old_one() {
    // Ticket 71, round 1: ring at 0, restart at 1, the grace ends at 4, and
    // main takes a turn at 4.5, before the spacing lets a ring go at 5.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("between-2026-12-13", "t-between-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    until_kept(&dog, effort, "the ring kept", |e| {
        e["rings"]["main"]["at"] == rung_at
    });
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "dispatch");
    dog.at(rung_at + 4 * MIN);
    dog.at(rung_at + 4 * MIN + 30_000);
    dog.turn(effort, main);
    for minute in [5, 10, 20] {
        dog.at(rung_at + minute * MIN);
        assert_eq!(dog.rings(), vec![main], "at {minute}");
        assert_eq!(dog.alarm(effort), Value::Null, "at {minute}");
    }
}

#[test]
fn a_late_row_that_turns_after_a_short_silence_is_due_from_when_it_began_asking() {
    // Ticket 71, round 1: BLOCKED at 0, late at 45, a silence from 46 to 50,
    // and READY at 51 without a break: due at 90.
    let dog = Dog::running();
    let (effort, main) = ("origin-2026-12-13", "t-origin-main");
    let asked = busy_world(&dog, effort, main, "blocked");
    dog.at(asked + 45 * MIN);
    assert_eq!(dog.alarm(effort)["rule"], "ticket");
    dog.at(asked + 46 * MIN);
    dog.after(effort, "alarm=none", || {
        dog.write(effort, "main", ask("fyi", None));
    });
    dog.at(asked + 50 * MIN);
    dog.after(effort, "alarm=drill-late", || {
        dog.write(effort, "main", close_ask(1));
    });
    dog.at(asked + 51 * MIN);
    dog.after(effort, "alarm=none", || {
        dog.write(effort, "main", state("build:01", "ready"));
    });
    dog.at(asked + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(asked + 90 * MIN);
    assert_eq!(dog.alarm(effort)["rule"], "ticket");
}

#[test]
fn a_failed_read_before_a_short_silence_restarts_no_limit() {
    // Ticket 71, round 1: late at 45, a read fails at 46, and an FYI is open
    // from 47 to 48: this run saw the effort before the silence.
    let dog = Dog::running();
    let (effort, main) = ("failed-2026-12-13", "t-failed-main");
    let asked = busy_world(&dog, effort, main, "blocked");
    dog.at(asked + 45 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    let journal = dog
        .fixture
        .instance()
        .status_journal(effort)
        .expect("the journal's path");
    let aside = unwatched(&dog.fixture, &journal);
    dog.after(effort, "main=busy alarm=drill-late", || {
        dog.show(&format!("{main}-lane"), "launch-thread");
    });
    dog.at(asked + 46 * MIN);
    chmod(&aside, 0o000);
    dog.show(&format!("{main}-lane"), "dispatch");
    dog.daemon().wait_for("a failed read", ARRIVAL, |d| {
        d.stderr().contains(&format!("{effort} was not read"))
    });
    // The next read that does not fail finds the FYI open.
    dog.at(asked + 47 * MIN);
    chmod(&aside, 0o600);
    dog.write(effort, "main", ask("fyi", None));
    dog.after(effort, "main=busy alarm=none", || {
        std::fs::rename(&aside, &journal).expect("its journal back");
    });
    dog.at(asked + 48 * MIN);
    silence_ends(&dog, effort);
    let again = dog.alarm(effort);
    assert_eq!(again["since"], alarm["since"], "the same alarm: {again}");
}

#[test]
fn a_short_silence_a_run_saw_open_stays_short_after_another_restart() {
    // Ticket 71, round 1: late at 45, restart at 46, an FYI open from 46.5 to
    // 47, restart at 48: the alarm stands as that grace ends, at 51.
    let mut dog = Dog::new(3);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("quick-2026-12-13", "t-quick-main");
    let asked = busy_world(&dog, effort, main, "blocked");
    dog.at(asked + 45 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    until_kept(&dog, effort, "the alarm kept", |e| e["alarm"].is_object());
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "launch-thread");
    dog.advance(Duration::from_secs(30));
    dog.write(effort, "main", ask("fyi", None));
    until_kept(&dog, effort, "the silence kept", |e| e["silent"] == true);
    dog.advance(Duration::from_secs(30));
    dog.after(effort, "asking=1 grace=true", || {
        dog.write(effort, "main", close_ask(1));
    });
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "launch-thread");
    dog.advance(GRACE);
    until_kept(&dog, effort, "the silence over", |e| e["silent"].is_null());
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.daemon_lines("alarm cleared"), 0);
}

#[test]
fn a_t3_gap_in_the_grace_restarts_mains_limits_from_its_link() {
    // Ticket 71, round 1: BLOCKED at 0, restart at 43, T3 gone from 44 to 45,
    // the grace ends at 46: main has its 45 minutes from 45.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("gracegap-2026-12-13", "t-gracegap-main");
    let lane = format!("{main}-lane");
    let asked = busy_world(&dog, effort, main, "blocked");
    until_kept(&dog, effort, "the row kept", |e| {
        e["rows"][0]["askingSince"] == asked
    });
    dog.at(asked + 40 * MIN);
    dog.stop();
    dog.advance_clock(Duration::from_secs(3 * 60));
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(asked + 44 * MIN);
    let linked = asked + 45 * MIN;
    let shown = [(main, "launch-thread"), (lane.as_str(), "dispatch")];
    t3_gap_showing(&dog, effort, linked, &shown, "main=busy", || {});
    dog.at(asked + 46 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN);
    assert_eq!(dog.alarm(effort)["since"], linked + 45 * MIN);
}

#[test]
fn a_restart_with_no_gap_seen_restarts_no_limit() {
    // Ticket 71, round 1, the control: as above, with T3 answering.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("nogap-2026-12-13", "t-nogap-main");
    let asked = busy_world(&dog, effort, main, "blocked");
    until_kept(&dog, effort, "the row kept", |e| {
        e["rows"][0]["askingSince"] == asked
    });
    dog.at(asked + 40 * MIN);
    dog.stop();
    dog.advance_clock(Duration::from_secs(60));
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(asked + 45 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(asked + 45 * MIN);
    assert_eq!(dog.alarm(effort)["since"], asked + 45 * MIN);
}

#[test]
fn a_main_thread_that_leaves_t3s_shell_and_comes_back_idle_took_no_turn() {
    // Ticket 71, round 1: ring at 0, main's thread leaves the shell at 1 and
    // is back idle at 3. The ring counts from its link, so Drill late comes
    // at 8, and a ring for another row at 9 gives main no more time.
    let dog = Dog::running();
    let (effort, main) = ("left-2026-12-13", "t-left-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    dog.at(rung_at + MIN);
    dog.after(effort, "main=down", || {
        dog.fixture.t3().remove_thread(main);
    });
    let linked = rung_at + 3 * MIN;
    dog.at(linked);
    dog.after(effort, "main=idle", || dog.show(main, "dispatch"));
    dog.at(linked + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");
    assert_eq!(alarm["since"], linked + 5 * MIN);
    assert_eq!(dog.rings(), vec![main]);

    dog.at(linked + 6 * MIN);
    dog.after(effort, "asking=2 rung=1", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });
    assert_eq!(dog.alarm(effort), alarm);
    // A turn answers it, as it does any ring.
    dog.show(main, "launch-thread");
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());
}

#[test]
fn a_rung_row_that_turns_after_a_link_or_a_silence_keeps_the_answer_time() {
    // Ticket 71, round 1 (the pairs walked by hand): main is rung for build:01
    // at 0 and takes no turn, and the row turns from one diagnosis to another
    // without a break. The ring for the new one gives main no more time.
    let dog = Dog::running();
    let (effort, main) = ("turnlink-2026-12-13", "t-turnlink-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    let lane = format!("{main}-lane");
    dog.at(rung_at + MIN);
    let linked = rung_at + 3 * MIN;
    t3_gap(&dog, effort, linked, &[main, &lane], || {});
    dog.at(rung_at + 4 * MIN);
    dog.after(effort, "asking=1 rung=0", || {
        dog.write(effort, "main", state("build:01", "blocked"));
    });
    until_kept(&dog, effort, "the turned row", |e| {
        e["rows"][0]["diagnosis"] == "BLOCKED"
    });
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, main]);
    dog.at(linked + 5 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 5 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ring", "{alarm}");

    // The row turns while the spacing holds its ring: the alarm stands.
    dog.at(rung_at + 9 * MIN);
    dog.after(effort, "asking=1 rung=0 alarm=drill-late", || {
        dog.write(effort, "main", state("build:01", "ready"));
    });
    until_kept(&dog, effort, "the row turned back", |e| {
        e["rows"][0]["diagnosis"] == "READY-UNREVIEWED"
    });
    assert_eq!(dog.alarm(effort), alarm);
    dog.at(rung_at + 10 * MIN);
    assert_eq!(dog.rings().len(), 3);

    // Late, silent for 2 minutes, and turned again inside them.
    dog.at(rung_at + 11 * MIN);
    dog.after(effort, "alarm=none", || {
        dog.write(effort, "main", ask("fyi", None));
    });
    dog.at(rung_at + 12 * MIN);
    dog.write(effort, "main", state("build:01", "blocked"));
    until_kept(&dog, effort, "the row turned again", |e| {
        e["rows"][0]["diagnosis"] == "BLOCKED"
    });
    dog.at(rung_at + 13 * MIN);
    dog.after(effort, "alarm=drill-late", || {
        dog.write(effort, "main", close_ask(1));
    });
    assert_eq!(dog.alarm(effort)["since"], alarm["since"], "the same alarm");
}

/// BLOCKED at 0, T3 gone from 44 to 45, and `effort`'s reads fail from 43, or
/// (`read_in_gap`) from 44.5, once a pass read it with main down. It reads
/// again at 50: main has its 45 minutes from 45.
fn link_nobody_could_read(effort: &str, read_in_gap: bool) {
    let dog = Dog::running();
    let main = &format!("t-{effort}-main");
    let lane = format!("{main}-lane");
    let asked = busy_world(&dog, effort, main, "blocked");
    let journal = dog
        .fixture
        .instance()
        .status_journal(effort)
        .expect("the journal's path");
    let aside = unwatched(&dog.fixture, &journal);
    dog.after(effort, "main=busy", || dog.show(&lane, "launch-thread"));
    // A second effort's passes tell that the daemon saw the gap.
    let (other, other_main) = ("other-2026-12-13", "t-other-main");
    dog.show(other_main, "dispatch");
    dog.after(other, "main=idle", || dog.open(other, other_main));
    if !read_in_gap {
        dog.at(asked + 43 * MIN);
        chmod(&aside, 0o000);
        dog.show(&lane, "dispatch");
        dog.daemon().wait_for("a failed read", ARRIVAL, |d| {
            d.stderr().contains(&format!("{effort} was not read"))
        });
    }
    dog.at(asked + 44 * MIN);
    let before = dog.mark(effort);
    t3_gap_showing(
        &dog,
        other,
        asked + 45 * MIN,
        &[
            (other_main, "dispatch"),
            (main, "launch-thread"),
            (&lane, "dispatch"),
        ],
        "main=idle",
        || {
            if read_in_gap {
                dog.next_pass(effort, before, "main=down");
                dog.at(asked + 44 * MIN + 30_000);
                chmod(&aside, 0o000);
            }
        },
    );
    // Each failed read is logged once: a second effort's pass after its own
    // says it was tried since the link.
    dog.after(other, "main=idle", || {
        dog.write(other, "main", json!({ "verb": "next", "line": "wait" }));
    });
    assert_eq!(dog.daemon_lines(&format!("{effort} was not read")), 1);
    dog.at(asked + 50 * MIN);
    chmod(&aside, 0o600);
    dog.after(effort, "main=busy alarm=none", || {
        std::fs::rename(&aside, &journal).expect("its journal back");
    });
    dog.at(asked + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(asked + 90 * MIN);
    assert_eq!(dog.alarm(effort)["since"], asked + 90 * MIN);
}

#[test]
fn a_t3_gap_while_an_effort_cannot_be_read_restarts_mains_limits() {
    // Ticket 71, round 1 (the pairs walked by hand).
    link_nobody_could_read("blindgap-2026-12-13", false);
}

#[test]
fn a_link_nobody_could_read_after_a_gap_a_pass_saw_is_where_mains_limits_count_from() {
    // Ticket 71, round 2.
    link_nobody_could_read("blindlink-2026-12-13", true);
}

#[test]
fn a_silence_that_ends_after_a_gap_nobody_could_read_counts_from_its_end() {
    // Ticket 71, round 1: BLOCKED at 0, an FYI at 10, reads fail from 12, T3
    // is gone from 13 to 14, and Bernardo answers at 69. The effort reads
    // again at 70: main waited on him until then, whenever it linked.
    let dog = Dog::running();
    let (effort, main) = ("blindhush-2026-12-13", "t-blindhush-main");
    let lane = format!("{main}-lane");
    let asked = busy_world(&dog, effort, main, "blocked");
    let (other, other_main) = ("other-2026-12-13", "t-other-main");
    dog.show(other_main, "dispatch");
    dog.after(other, "main=idle", || dog.open(other, other_main));
    let journal = dog
        .fixture
        .instance()
        .status_journal(effort)
        .expect("the journal's path");
    dog.at(asked + 10 * MIN);
    dog.write(effort, "main", ask("fyi", None));
    until_kept(&dog, effort, "the silence kept", |e| e["silent"] == true);
    let aside = unwatched(&dog.fixture, &journal);
    dog.after(effort, "main=busy", || dog.show(&lane, "launch-thread"));
    dog.at(asked + 12 * MIN);
    chmod(&aside, 0o000);
    dog.show(&lane, "dispatch");
    dog.daemon().wait_for("a failed read", ARRIVAL, |d| {
        d.stderr().contains(&format!("{effort} was not read"))
    });
    dog.at(asked + 13 * MIN);
    let shown = [
        (other_main, "dispatch"),
        (main, "launch-thread"),
        (lane.as_str(), "dispatch"),
    ];
    t3_gap_showing(&dog, other, asked + 14 * MIN, &shown, "main=idle", || {});
    dog.after(other, "main=idle", || {
        dog.write(other, "main", json!({ "verb": "next", "line": "wait" }));
    });
    dog.at(asked + 69 * MIN);
    chmod(&aside, 0o600);
    dog.write(effort, "main", close_ask(1));
    let reads = asked + 70 * MIN;
    dog.at(reads);
    std::fs::rename(&aside, &journal).expect("its journal back");
    until_kept(&dog, effort, "the silence over", |e| e["silent"].is_null());
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(reads + 45 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(reads + 45 * MIN);
    assert_eq!(dog.alarm(effort)["since"], reads + 45 * MIN);
}

/// Main is rung for build:01 at 0 and takes a turn at 1, in which it leaves
/// that row asking as it was, or (`accepts`) accepts the ticket and drills. At
/// 10 it is rung for build:02 alone, which ends at 12: nothing it was rung for
/// since its turn still asks, so nothing is late at 15.
fn answered_before(effort: &str, accepts: bool) {
    let dog = Dog::running();
    let main = &format!("t-{effort}-main");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    dog.at(rung_at + MIN);
    dog.after(effort, "main=busy", || dog.show(main, "launch-thread"));
    if accepts {
        dog.write(effort, "main", state("build:01", "accepted"));
        dog.write(
            effort,
            "main",
            drill_record(&[("build:01", "ACCEPTED-UNMERGED")]),
        );
    }
    dog.at(rung_at + 10 * MIN);
    ready_lane(&dog, effort, main, 2);
    dog.after(effort, "main=idle rung=1", || dog.show(main, "dispatch"));
    dog.at(rung_at + 12 * MIN);
    dog.write(effort, "main", state("build:02", "accepted"));
    dog.write(effort, "main", state("build:02", "merged"));
    dog.archive(&format!("{main}-lane-2"));
    dog.until(effort, "build:02 asking nothing", |m| {
        row(m, "build:02")["askingSince"].is_null()
    });
    dog.after(effort, "asking=1 rung=0", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
    let model = dog.model(effort);
    assert_eq!(asking_since(&model, "build:01"), rung_at, "asking on");
    dog.at(rung_at + 15 * MIN);
    dog.at(rung_at + 20 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null);
    assert_eq!(dog.rings(), vec![main.as_str(), main]);
}

#[test]
fn a_ring_for_one_row_is_not_unanswered_for_another_main_answered_before() {
    // Ticket 71, round 1.
    answered_before("answered-2026-12-13", true);
}

#[test]
fn a_ring_for_one_row_is_not_unanswered_for_one_main_answered_and_left_as_it_was() {
    // Ticket 71, round 2.
    answered_before("leftas-2026-12-13", false);
}

#[test]
fn a_link_in_the_grace_is_where_mains_limits_count_from_after_another_restart() {
    // Ticket 71, round 2: BLOCKED at 0, restart at 43, T3 gone from 44 to 45,
    // and a second restart at 45.5, its grace over at 48.5: due at 90.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("gracelink-2026-12-13", "t-gracelink-main");
    let lane = format!("{main}-lane");
    let asked = busy_world(&dog, effort, main, "blocked");
    until_kept(&dog, effort, "the row kept", |e| {
        e["rows"][0]["askingSince"] == asked
    });
    dog.at(asked + 40 * MIN);
    dog.stop();
    dog.advance_clock(Duration::from_secs(3 * 60));
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(asked + 44 * MIN);
    let linked = asked + 45 * MIN;
    let shown = [(main, "launch-thread"), (lane.as_str(), "dispatch")];
    t3_gap_showing(&dog, effort, linked, &shown, "main=busy", || {});
    dog.stop();
    dog.advance_clock(Duration::from_secs(30));
    // The gap took a connection of its own: one more for this start.
    dog.fixture.t3().replay(&scene("shell-subscribe"));
    restart(&mut dog, effort, main, "launch-thread");
    dog.at(asked + 48 * MIN + 30_000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN);
    assert_eq!(dog.alarm(effort)["since"], linked + 45 * MIN);
}

#[test]
fn a_main_t3_shows_archived_as_the_daemon_starts_has_its_limits_from_its_link() {
    // Ticket 71, round 1 (the pairs walked by hand): BLOCKED at 0, the daemon
    // stops at 40 and starts at 43, main archived meanwhile, and main is back
    // at 45: T3 showed it down, so it has its 45 minutes from 45, not one.
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("putaway-2026-12-13", "t-putaway-main");
    let asked = busy_world(&dog, effort, main, "blocked");
    until_kept(&dog, effort, "the row kept", |e| {
        e["rows"][0]["askingSince"] == asked
    });
    dog.at(asked + 40 * MIN);
    dog.stop();
    dog.advance_clock(Duration::from_secs(3 * 60));
    dog.start();
    dog.show(&format!("{main}-lane"), "dispatch");
    dog.archive(main);
    dog.until_archived(effort);
    let linked = asked + 45 * MIN;
    dog.at(asked + 44 * MIN);
    until_kept(&dog, effort, "main down", |e| e["linkedSince"].is_null());
    dog.at(linked);
    dog.after(effort, "main=busy grace=true", || {
        dog.show(main, "launch-thread");
    });
    dog.at(asked + 46 * MIN);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(linked + 45 * MIN);
    assert_eq!(dog.alarm(effort)["since"], linked + 45 * MIN);
}

#[test]
fn a_new_main_is_rung_for_what_the_old_one_never_answered() {
    // Ticket 71, round 1: main is rung at 0 and a new main records itself at
    // 2, idle: that ring never reached it. It is rung once the spacing
    // passes, at 5, and has the answer time from there.
    let dog = Dog::running();
    let (effort, main, next) = ("handed-2026-12-13", "t-handed-main", "t-handed-next");
    rung_world(&dog, effort, main);
    let rung_at = dog.now();
    dog.at(rung_at + 2 * MIN);
    dog.show(next, "dispatch");
    dog.write(
        effort,
        "main",
        json!({ "verb": "main-thread",
            "main": { "harness": "claude-t3", "threadId": next } }),
    );
    dog.until(effort, "the new main", |m| {
        m.to_string().contains(next) && m["liveness"]["mainLive"] == true
    });
    dog.after(effort, "main=idle", || {
        dog.write(effort, "main", json!({ "verb": "next", "line": "wait" }));
    });
    dog.at(rung_at + 5 * MIN);
    assert_eq!(dog.rings(), vec![main, next]);
    dog.at(rung_at + 10 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(rung_at + 10 * MIN);
    assert_eq!(dog.alarm(effort)["rule"], "ring");
}

/// build:01, recorded already, gets its lane, `ready` for main's review.
fn lane_world_starts(dog: &Dog, effort: &str, main: &str) {
    let lane = format!("{main}-lane");
    dog.write(effort, "main", state("build:01", "working"));
    dog.write(effort, "main", attach("lane-1", "lane", "build:01", &lane));
    dog.write(effort, "main", state("build:01", "ready"));
    dog.show(&lane, "dispatch");
}

#[test]
fn a_ticket_ready_long_before_the_build_asks_main_only_from_the_first_dispatch() {
    // Ticket 68: the drill runs from the first dispatch, so nothing asked
    // main before it. build:02 has been ready for 3 hours when build:01 gets
    // its lane.
    let dog = Dog::running();
    let (effort, main) = ("early-ready-2026-12-13", "t-early-ready-main");
    // In a turn throughout: never rung.
    dog.show(main, "launch-thread");
    dog.open(effort, main);
    dog.write(effort, "main", build(1, "src/a.rs"));
    dog.after(effort, "main=busy asking=0", || {
        dog.write(effort, "main", build(2, "src/b.rs"));
    });
    dog.advance(Duration::from_secs(3 * 60 * 60));

    let first = dog.now();
    lane_world_starts(&dog, effort, main);
    let model = dog.until(effort, "build:02 dispatchable", |m| {
        row(m, "build:02")["diagnosis"] == "DISPATCHABLE"
    });
    assert_eq!(asking_since(&model, "build:02"), first);
    assert_eq!(model["alarm"], Value::Null);
    dog.at(first + 90 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(first + 90 * MIN);
    assert_eq!(dog.alarm(effort)["since"], first + 90 * MIN);
}

#[test]
fn a_turn_within_the_ring_answer_time_raises_no_drill_late() {
    // New in agent-flow (ADR 0030): the ring rule's control. Main takes a
    // turn 2 minutes after the ring: 5 minutes after it, no alarm.
    let dog = Dog::running();
    let (effort, main) = ("turned-2026-12-13", "t-turned-main");
    dog.show(main, "dispatch");
    lane_world(&dog, effort, main, "ready");
    assert_eq!(dog.until_rings(1), vec![main]);
    dog.rung(effort, 1);
    let rung_at = dog.now();
    dog.at(rung_at + 2 * MIN);
    dog.turn(effort, main);
    dog.at(rung_at + 5 * MIN);
    dog.advance(Duration::from_secs(10 * 60));
    assert_eq!(dog.alarm(effort), Value::Null);
    assert_eq!(dog.rings().len(), 1);
}

#[test]
fn main_down_raises_three_minutes_after_main_went_down_and_the_same_alarm_comes_back() {
    // from test/seam1/50-watchdog.test.ts: "raised 3 min after main was last
    // heard, not before; its row comes with it, the Banner from the lapse;
    // cleared when main links" and "the same alarm within 30 min"
    let dog = Dog::running();
    let (effort, main) = ("down-2026-12-13", "t-down-main");
    dog.show(main, "dispatch");
    dog.after(effort, "main=idle", || dog.open(effort, main));

    let down = dog.now();
    dog.after(effort, "main=down", || dog.archive(main));
    let lapsed = dog.model(effort);
    assert_eq!(
        lapsed["banners"][0]["kind"], "main-down",
        "{}",
        lapsed["banners"]
    );
    assert_eq!(lapsed["alarm"], Value::Null);
    dog.at(down + 3 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(down + 3 * MIN);
    let model = dog.model(effort);
    assert_eq!(
        model["alarm"],
        json!({
            "kind": "main-down", "rule": null, "since": down + 3 * MIN,
            "reason": "main has been down for 3 min", "pushNotSent": null
        })
    );
    assert_eq!(
        model["banners"].as_array().map(Vec::len),
        Some(1),
        "{}",
        model["banners"]
    );

    // Main is back: cleared.
    dog.show(main, "dispatch");
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());

    // Down again 10 minutes later: after its 3 minutes, the same alarm.
    dog.advance(Duration::from_secs(10 * 60));
    let again = dog.now();
    dog.after(effort, "main=down", || dog.archive(main));
    dog.at(again + 3 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["kind"], "main-down", "{alarm}");
    assert_eq!(alarm["since"], down + 3 * MIN, "the same alarm");

    // Back, and down again past the same-alarm time: a new alarm.
    dog.show(main, "dispatch");
    dog.until(effort, "the alarm cleared", |m| m["alarm"].is_null());
    dog.advance(Duration::from_secs(31 * 60));
    let later_down = dog.now();
    dog.after(effort, "main=down", || dog.archive(main));
    dog.at(later_down + 3 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["since"], later_down + 3 * MIN, "a new alarm: {alarm}");
}

#[test]
fn a_threshold_crossing_with_no_other_event_rings_on_time() {
    // New in agent-flow (spec choice): a deadline at the next moment a drill
    // row may cross a threshold. An Orch attached and never seen in T3 is
    // STARTING for the spawn grace, then OFFLINE, which asks main for a
    // re-spawn.
    let dog = Dog::running();
    let (effort, main) = ("spawn-2026-12-13", "t-spawn-main");
    dog.show(main, "dispatch");
    dog.open(effort, main);
    dog.write(effort, "main", build(1, "src/a.rs"));
    let attached = dog.now();
    // Delegated first, so no row of main's asks when the build begins.
    dog.after(effort, "main=idle asking=1", || {
        dog.write(
            effort,
            "main",
            json!({ "verb": "delegate", "ticket": "build:01", "orch": "orch-s" }),
        );
        dog.write(
            effort,
            "main",
            attach("orch-s", "orch", "build:01", "t-spawn-orch"),
        );
    });
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());

    dog.at(attached + 2 * MIN - 1000);
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());
    // The spawn grace passes, and nothing else happens: the deadline rings.
    dog.at(attached + 2 * MIN);
    assert_eq!(dog.rings(), vec![main]);
}

#[test]
fn the_watchdog_is_silent_under_a_pr_or_fyi_ask_after_the_hand_back_and_with_nothing_to_serve() {
    // from test/seam1/50-watchdog.test.ts: "Finished, Abandoned, an open pr
    // ask and an open fyi ask: no alarm while main is down past 3 min, and
    // none for a row past its limit", "after RELIEVED: no Drill late and no
    // ring; Main down is still raised", and "under a hard stop: silent while
    // nothing is left for main to serve, with main linked and with Main
    // down; with a ticket dispatchable both alarms work"
    let dog = Dog::running();
    // Silent: each a build whose one lane is blocked on main.
    let silent = [
        ("pr-2026-12-13", "t-pr-main"),
        ("fyi-2026-12-13", "t-fyi-main"),
        ("stop-2026-12-13", "t-stop-main"),
    ];
    let relieved = ("relieved-2026-12-13", "t-relieved-main");
    // Watched: a hard stop with another lane left, a hard stop with a
    // ticket ready to start left (read from the Records, so it holds while
    // main is down), and a Consent ask (it never silences).
    let watched = [
        ("lane-2026-12-13", "t-lane-main"),
        ("ready-2026-12-13", "t-ready-main"),
        ("consent-2026-12-13", "t-consent-main"),
    ];
    let all: Vec<(&str, &str)> = silent
        .iter()
        .chain([&relieved])
        .chain(watched.iter())
        .copied()
        .collect();
    // Written while each main is in a turn, so nothing rings mid-way.
    for (effort, main) in &all {
        dog.show(main, "launch-thread");
        dog.write_quiet(effort, main);
    }
    for (effort, main) in &all {
        dog.after(effort, "main=idle", || dog.show(main, "dispatch"));
    }
    dog.advance(Duration::from_secs(2 * 60 * 60));
    for (effort, _) in silent.iter().chain([&relieved]) {
        assert_eq!(dog.alarm(effort), Value::Null, "{effort}");
    }
    // With work left, main is late; under the Consent ask its one lane
    // waits on Bernardo, so nothing asks main, but it is not silenced.
    for (effort, _) in &watched[..2] {
        assert_eq!(dog.alarm(effort)["kind"], "drill-late", "{effort}");
    }
    assert_eq!(dog.alarm(watched[2].0), Value::Null);
    let rung = dog.rings();
    for (_, main) in silent.iter().chain([&relieved]) {
        assert!(!rung.iter().any(|t| t == main), "{main} rung: {rung:?}");
    }

    // Every main goes down: Main down for the handed-back effort and for
    // each that still has something to serve, none for the silent ones.
    let marks: Vec<usize> = all.iter().map(|(effort, _)| dog.mark(effort)).collect();
    for (_, main) in &all {
        dog.archive(main);
    }
    for ((effort, _), mark) in all.iter().zip(marks) {
        dog.next_pass(effort, mark, "main=down");
    }
    dog.advance(Duration::from_secs(4 * 60));
    for (effort, _) in &silent {
        assert_eq!(dog.alarm(effort), Value::Null, "{effort}");
    }
    for (effort, _) in watched.iter().chain([&relieved]) {
        assert_eq!(dog.alarm(effort)["kind"], "main-down", "{effort}");
    }
}

impl Dog {
    /// A build whose lane on build:01 is blocked on main, with what
    /// `effort`'s name says: an open `pr` or `fyi` ask, a hard stop on
    /// build:01 (alone, or with another lane, or with a ticket ready to
    /// start), a Consent ask on build:01, or the hand-back.
    fn write_quiet(&self, effort: &str, main: &str) {
        lane_world(self, effort, main, "blocked");
        let kind = effort.split('-').next().unwrap_or_default();
        let op = match kind {
            "pr" => ask("pr", None),
            "fyi" => ask("fyi", None),
            "stop" | "lane" | "ready" => ask("hard-stop", Some("build:01")),
            "consent" => {
                let mut op = ask("consent", Some("build:01"));
                op["card"]["consent"] = json!("A");
                op
            }
            _ => json!({ "verb": "next", "line": "RELIEVED: handed back" }),
        };
        self.write(effort, "main", op);
        match kind {
            "lane" => {
                self.write(effort, "main", build(2, "src/b.rs"));
                self.write(effort, "main", state("build:02", "working"));
                self.write(
                    effort,
                    "main",
                    attach("lane-2", "lane", "build:02", &format!("{main}-lane-2")),
                );
                self.write(effort, "main", state("build:02", "blocked"));
                self.show(&format!("{main}-lane-2"), "dispatch");
            }
            "ready" => self.write(effort, "main", build(2, "src/b.rs")),
            _ => {}
        }
    }

    /// Moves the clock on by `by` with no daemon to wake.
    fn advance_clock(&self, by: Duration) {
        self.clock().advance(by);
    }
}

#[test]
fn no_alarm_in_the_start_grace_and_what_was_kept_survives_a_restart_never_as_a_record() {
    // from test/seam1/50-watchdog.test.ts: "a kept alarm keeps its row and
    // Banner through the start grace; after a restart of any length nothing
    // is pushed again or forgotten"
    let mut dog = Dog::new(2);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("kept-2026-12-13", "t-kept-main");
    dog.show(main, "dispatch");
    lane_world(&dog, effort, main, "ready");
    assert_eq!(dog.until_rings(1), vec![main]);
    dog.rung(effort, 1);
    let journal = dog.journal(effort);
    let asked = asking_since(&dog.model(effort), "build:01");
    dog.turn(effort, main);
    dog.at(asked + 90 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(dog.journal(effort), journal, "the watchdog wrote no Record");
    let kept =
        std::fs::read_to_string(dog.fixture.instance().watchdog_state()).expect("the kept state");
    assert!(kept.contains("\"drill-late\""), "{kept}");

    // A second effort, whose main goes down while the daemon is stopped.
    let (gone, gone_main) = ("gone-2026-12-13", "t-gone-main");
    dog.show(gone_main, "dispatch");
    dog.after(gone, "main=idle", || dog.open(gone, gone_main));
    dog.stop();
    dog.advance_clock(Duration::from_secs(60 * 60));
    let started = dog.now();
    dog.start();
    let mark = dog.mark(gone);
    dog.show(main, "dispatch");
    dog.show(&format!("{main}-lane"), "dispatch");
    dog.archive(gone_main);

    // In the grace: the kept alarm stands with its first since, the row
    // keeps its age, nothing is rung again, and the main that is down
    // raises nothing.
    dog.next_pass(gone, mark, "main=down grace=true");
    dog.until_archived(gone);
    dog.until_live(effort);
    let model = dog.until(effort, "the kept alarm", |m| m["alarm"] == alarm);
    assert_eq!(asking_since(&model, "build:01"), asked);
    dog.at(started + 3 * MIN - 1000);
    assert_eq!(dog.alarm(gone), Value::Null);
    assert_eq!(dog.rings().len(), 1);
    // The grace ends: Main down, counted from the start.
    dog.at(started + 3 * MIN);
    assert_eq!(dog.alarm(gone)["kind"], "main-down");
    assert_eq!(dog.alarm(effort), alarm);
    assert_eq!(dog.rings().len(), 1);
    assert_eq!(dog.journal(effort), journal, "the watchdog wrote no Record");
}

#[test]
fn on_the_first_start_an_effort_main_down_when_the_grace_ends_stands_under_a_main_down_from_before()
{
    // from test/seam1/50-watchdog.test.ts: "on the first start a Main-down
    // effort keeps its row and its Banner through the start grace and after
    // it" (ADR 0023's ship day, read as the ADR words it: Main down when the
    // start grace ends; no alarm in the grace) and "the spell ends when its
    // main links; a later lapse is a new alarm, with its 3 min"
    let mut dog = Dog::new(1);
    let (effort, main) = ("ship-2026-12-13", "t-ship-main");
    dog.open(effort, main);
    dog.start();
    let started = dog.now();
    dog.archive(main);
    let model = dog.until_archived(effort);
    assert_eq!(model["banners"][0]["since"], started, "down from the start");
    assert_eq!(dog.alarm(effort), Value::Null, "no alarm in the grace");
    dog.at(started + 3 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(started + 3 * MIN);
    let model = dog.model(effort);
    assert_eq!(model["alarm"]["kind"], "main-down", "{}", model["alarm"]);
    assert_eq!(model["alarm"]["since"], started + 3 * MIN);
    assert!(
        model["attention"].to_string().contains("main-down"),
        "{}",
        model["attention"]
    );

    // Main links: the spell ends. A later lapse within the same-alarm time
    // is a new alarm, after its 3 minutes: a spell from before is never the
    // same alarm.
    dog.show(main, "dispatch");
    dog.until(effort, "the spell ended", |m| m["alarm"].is_null());
    dog.advance(Duration::from_secs(60));
    let down = dog.now();
    dog.after(effort, "main=down", || dog.archive(main));
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(down + 3 * MIN);
    let alarm = dog.alarm(effort);
    assert_eq!(alarm["since"], down + 3 * MIN, "{alarm}");
}

/// Main down's Banner and the alarm of an effort whose main T3's shell
/// never showed (the recorded shell holds no thread at all).
fn unseen(dog: &Dog, effort: &str) -> (Value, Value) {
    let model = dog.until(effort, "the Main down Banner", |m| {
        m["banners"][0]["kind"] == "main-down"
    });
    (model["banners"][0].clone(), model["alarm"].clone())
}

#[test]
fn a_main_t3_never_showed_is_down_from_the_reachs_start_and_raises_main_down_when_the_grace_ends() {
    // New in agent-flow (ticket 49): a main the reach never saw is missing
    // since its view began, never since the current pass, so its lapse
    // reaches the alarm's limit.
    let mut dog = Dog::new(1);
    let (effort, main) = ("unseen-2026-12-21", "t-unseen-main");
    dog.open(effort, main);
    dog.start();
    let started = dog.now();
    // A pass found it down before the clock moves.
    dog.next_pass(effort, 0, "main=down grace=true");
    let (banner, alarm) = unseen(&dog, effort);
    assert_eq!(banner["reason"], "missing", "{banner}");
    assert_eq!(banner["since"], started, "down from the reach's start");
    assert_eq!(alarm, Value::Null, "no alarm in the grace");

    // The clock moves, and each read and pass with it: the lapse's start
    // stays where it was.
    dog.at(started + 3 * MIN - 1000);
    let (banner, alarm) = unseen(&dog, effort);
    assert_eq!(banner["since"], started, "{banner}");
    assert_eq!(alarm, Value::Null);

    // The grace ends: Main down, from before (the watchdog's first start).
    dog.at(started + 3 * MIN);
    let model = dog.model(effort);
    assert_eq!(
        model["alarm"],
        json!({
            "kind": "main-down", "rule": null, "since": started + 3 * MIN,
            "reason": "main has been down for 3 min", "pushNotSent": null
        })
    );
    assert_eq!(
        model["banners"][0]["since"], started,
        "{}",
        model["banners"]
    );
    assert!(
        model["attention"].to_string().contains("main-down"),
        "{}",
        model["attention"]
    );

    // A pass after it keeps the alarm as raised.
    dog.advance(Duration::from_secs(60));
    let mark = dog.mark(effort);
    dog.write(effort, "main", json!({ "verb": "next", "line": "lane 01" }));
    dog.next_pass(effort, mark, "main=down alarm=main-down");
    assert_eq!(dog.alarm(effort)["since"], started + 3 * MIN);
}

#[test]
fn a_main_t3_never_showed_counts_its_lapse_from_the_later_start_across_a_daemon_restart() {
    // New in agent-flow (ticket 49): the lapse's start survives a restart
    // as every Main down does, counted from the later of the lapse and the
    // daemon's start (ADR 0023), never from each pass. The watchdog decided
    // past its grace before the stop, so this start is not its first: the
    // alarm is a new one, never from before.
    let mut dog = Dog::new(2);
    let (effort, main) = ("unseen-2026-12-21", "t-unseen-main");
    dog.start();
    dog.advance(GRACE);
    let opened = dog.now();
    dog.after(effort, "main=down grace=false", || dog.open(effort, main));
    dog.at(opened + MIN);
    assert_eq!(dog.alarm(effort), Value::Null, "down a minute: no alarm");
    dog.stop();
    dog.advance_clock(Duration::from_secs(60 * 60));

    dog.start();
    let started = dog.now();
    dog.next_pass(effort, 0, "main=down grace=true");
    let (banner, alarm) = unseen(&dog, effort);
    assert_eq!(banner["reason"], "missing", "{banner}");
    assert_eq!(banner["since"], started, "the restarted reach's start");
    assert_eq!(
        alarm,
        Value::Null,
        "an hour away raises nothing in the grace"
    );
    dog.at(started + 3 * MIN - 1000);
    let (banner, alarm) = unseen(&dog, effort);
    assert_eq!(banner["since"], started, "{banner}");
    assert_eq!(alarm, Value::Null);
    dog.at(started + 3 * MIN);
    assert_eq!(
        dog.alarm(effort),
        json!({
            "kind": "main-down", "rule": null, "since": started + 3 * MIN,
            "reason": "main has been down for 3 min", "pushNotSent": null
        })
    );
}

#[test]
fn a_main_t3_never_showed_on_an_effort_opened_later_is_down_from_when_the_watchdog_first_found_it()
{
    // New in agent-flow (ticket 49): the reach's view began before the
    // effort was opened; its lapse starts when a pass first found it
    // missing, so its alarm still waits its 3 minutes.
    let dog = Dog::running();
    let (effort, main) = ("later-2026-12-21", "t-later-main");
    let opened = dog.now();
    dog.after(effort, "main=down", || dog.open(effort, main));
    assert_eq!(dog.alarm(effort), Value::Null, "not at once");
    dog.at(opened + 3 * MIN - 1000);
    assert_eq!(dog.alarm(effort), Value::Null);
    dog.at(opened + 3 * MIN);
    assert_eq!(
        dog.alarm(effort),
        json!({
            "kind": "main-down", "rule": null, "since": opened + 3 * MIN,
            "reason": "main has been down for 3 min", "pushNotSent": null
        })
    );
}

/// Main's Status Record of an effort, kept outside the state directory and
/// hard-linked into the effort's folder: a line added here is on disk with
/// no file-system event for the daemon, as one written before a new folder's
/// watch is.
struct Unreported {
    record: PathBuf,
    effort: String,
}

impl Unreported {
    /// `effort`'s folder with an empty Record, laid before the daemon starts:
    /// it names no thread, and no event tells of it.
    fn new(fixture: &Fixture, effort: &str) -> Unreported {
        let outside = fixture.root().join("unreported");
        std::fs::create_dir_all(&outside).expect("the folder");
        let record = outside.join("status.jsonl");
        std::fs::write(&record, "").expect("the Record");
        let instance = fixture.instance();
        std::fs::create_dir_all(instance.effort_dir(effort).expect("its path"))
            .expect("the effort's folder");
        let journal = instance.status_journal(effort).expect("its path");
        std::fs::hard_link(&record, journal).expect("the link");
        Unreported {
            record,
            effort: effort.to_owned(),
        }
    }

    /// Adds `op` to the Record, at `at`.
    fn write(&self, at: u64, op: &Value) {
        use std::io::Write as _;
        let line = json!({ "v": CURRENT_VERSION, "at": at, "effort": self.effort,
            "writer": "main", "op": op });
        std::fs::OpenOptions::new()
            .append(true)
            .open(&self.record)
            .and_then(|mut file| writeln!(file, "{line}"))
            .expect("the line lands");
    }

    /// Asks for one pass of the effort and holds it while `during` runs: the
    /// ask log it makes is a pipe, outside too, so the pass took T3's facts
    /// and waits to read it. The log is left empty.
    fn held_pass(&self, dog: &Dog, during: impl FnOnce()) {
        let pipe = self.record.with_file_name("asks");
        let _ = std::fs::remove_file(&pipe);
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("mkfifo runs").success());
        let passes = dog.mark(&self.effort);
        std::os::unix::fs::symlink(&pipe, self.asks(dog)).expect("the ask log");
        // Whoever opens the pipe to write finds the daemon reading it.
        let writer = std::fs::OpenOptions::new()
            .write(true)
            .open(&pipe)
            .expect("the daemon reads the pipe");
        during();
        // Swapped outside, so no event asks for another pass.
        let empty = pipe.with_extension("empty");
        std::fs::write(&empty, "").expect("an empty ask log");
        std::fs::rename(&empty, &pipe).expect("the pipe goes");
        assert_eq!(dog.mark(&self.effort), passes, "still read");
        drop(writer);
    }

    /// The ask log goes: a change that asks for a pass and names no thread.
    fn unask(&self, dog: &Dog) {
        std::fs::remove_file(self.asks(dog)).expect("the ask log goes");
    }

    fn asks(&self, dog: &Dog) -> PathBuf {
        let instance = dog.fixture.instance();
        instance.ask_log(&self.effort).expect("its path")
    }
}

#[test]
fn a_thread_t3_shows_while_its_effort_is_first_read_or_named_anew_is_passed() {
    // Ticket 60: the daemon read an effort's threads before the line that
    // names one was on disk, and a pass read that line with T3's facts from
    // before the thread. T3's push of it moved nothing then, and no later
    // pass came: main read down until something else moved.
    let (effort, main, orch) = ("first-2026-12-13", "t-first-main", "t-first-orch");
    let mut dog = Dog::new(1);
    let record = Unreported::new(&dog.fixture, effort);
    dog.start();
    dog.advance(GRACE);
    // The first thread T3 ever shows moves a fact every effort reads, and so
    // passes them all: that is behind once a later write's pass is.
    let other = "zz-2026-12-13";
    dog.after(other, "main=down", || dog.open(other, "t-zz"));
    dog.after(other, "main=idle", || dog.show("t-zz", "dispatch"));
    dog.after(other, "main=idle", || {
        dog.write(other, "main", json!({ "verb": "next", "line": "on" }));
    });
    let until_facts = |threads: &str| {
        dog.daemon()
            .wait_for("the thread in the facts", ARRIVAL, |d| {
                d.stderr().contains(&format!("t3 facts {threads}"))
            });
    };
    let instance = dog.fixture.instance();
    record.write(
        dog.now(),
        &json!({
            "verb": "open", "repoRoot": "/home/b/first", "scratchDir": "/home/b/first/.scratch/e",
            "title": "first", "environment": instance.environment_id().expect("its id").as_str(),
            "main": { "harness": "claude-t3", "threadId": main }
        }),
    );

    // The effort's first read.
    record.held_pass(&dog, || {
        dog.show(main, "dispatch");
        until_facts("threads=2 ");
    });
    dog.next_pass(effort, 0, "main=idle");

    // Main goes down and a new one takes over, on a thread T3 shows during
    // the pass that reads so. Down before and after, that pass changes nothing
    // the watchdog keeps, so no write of its own has the effort looked at
    // again, as the first read's did.
    dog.after(effort, "main=down", || dog.archive(main));
    dog.after(effort, "main=down", || record.unask(&dog));
    record.write(
        dog.now(),
        &json!({ "verb": "main-thread",
            "main": { "harness": "claude-t3", "threadId": "t-first-main-2" } }),
    );
    let before = dog.mark(effort);
    record.held_pass(&dog, || {
        dog.show("t-first-main-2", "dispatch");
        until_facts("threads=3 ");
    });
    let down = dog.next_pass(effort, before, "main=down");
    assert!(down.contains("alarm=none"), "{down}");
    dog.next_pass(effort, before, "main=idle");

    // A later write names a new thread, an Orch's, read by a pass that a
    // change to another file asked for: past the spawn grace its row asks,
    // beside its ticket's, which has no lane.
    record.write(dog.now(), &build(1, "src/a.rs"));
    record.write(dog.now(), &attach("orch-a", "orch", "build:01", orch));
    record.write(
        dog.now(),
        &json!({ "verb": "delegate", "ticket": "build:01", "orch": "orch-a" }),
    );
    dog.advance(Duration::from_secs(10 * 60));
    dog.after(effort, "asking=2", || record.unask(&dog));
    // T3 shows it, in a turn: its row asks no more.
    dog.after(effort, "asking=1", || dog.show(orch, "launch-thread"));
}

#[test]
fn an_unknown_row_rings_main_as_any_row_asking_for_an_action() {
    // New in agent-flow (ADR 0030; spec "The watchdog"): an `UNKNOWN` row
    // counts. A lane whose thread failed for a cause T3 does not give reads
    // `UNKNOWN`, and asks main to ask it directly.
    let mut dog = Dog::new(1);
    write_wrapper(dog.fixture.bin(), "git");
    git_answers(&dog, &["src/a.rs"]);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("unknown-2026-12-13", "t-unknown-main");
    dog.show(main, "dispatch");
    dog.show("t-unknown-lane", "synthetic-failed-unknown");
    dog.open(effort, main);
    dog.write(effort, "main", build(1, "src/a.rs"));
    dog.write(effort, "main", state("build:01", "working"));
    dog.write(
        effort,
        "main",
        attach("lane-1", "lane", "build:01", "t-unknown-lane"),
    );
    assert_eq!(dog.until_rings(1), vec![main]);
    // The ring goes out before its pass keeps the row the model shows.
    dog.rung(effort, 1);
    let unknown = row(&dog.model(effort), "build:01");
    assert_eq!(unknown["diagnosis"], "UNKNOWN", "{unknown}");
    assert!(
        unknown["reason"]
            .as_str()
            .is_some_and(|r| r.contains("failed for a cause T3 does not give")),
        "{unknown}"
    );
}

/// The git fake's answers for a worktree whose branch changes `changed`
/// against its base, with nothing uncommitted.
fn git_answers(dog: &Dog, changed: &[&str]) {
    git_status(dog, changed, "");
}

/// The git fake's answers: the branch changes `changed` against its base,
/// and `git status` prints `status`.
fn git_status(dog: &Dog, changed: &[&str], status: &str) {
    let git = dog.fixture.programs().program("git");
    let diff: String = changed.iter().map(|p| format!("M\0{p}\0")).collect();
    let mut script = git.current();
    script.answers.clear();
    git.script(&script);
    git.answer(
        Answer::new(&["-C", "*", "--no-optional-locks", "log", "**"]).stdout("1765500000\n"),
    )
    .answer(
        Answer::new(&["-C", "*", "--no-optional-locks", "merge-base", "**"]).stdout("abc1234\n"),
    )
    .answer(Answer::new(&["-C", "*", "--no-optional-locks", "diff", "**"]).stdout(&diff))
    .answer(Answer::new(&["-C", "*", "--no-optional-locks", "status", "**"]).stdout(status));
}

#[test]
fn a_lane_read_through_git_rings_nothing_while_calm_and_rings_main_on_a_stray_path() {
    // New in agent-flow: the watchdog reads each lane's worktree through
    // git (EXE-3), so a calm working lane reads OK, not UNKNOWN; a stray
    // path it has not been steered about asks main to steer it.
    let mut dog = Dog::new(1);
    write_wrapper(dog.fixture.bin(), "git");
    git_answers(&dog, &["src/a.rs"]);
    dog.start();
    dog.advance(GRACE);
    let (effort, main, lane) = ("git-2026-12-13", "t-git-main", "t-git-lane");
    dog.show(main, "dispatch");
    dog.show(lane, "launch-thread");
    dog.after(effort, "main=idle", || {
        dog.open(effort, main);
        dog.write(effort, "main", build(1, "src/a.rs"));
        dog.write(effort, "main", state("build:01", "working"));
        dog.write(effort, "main", attach("lane-1", "lane", "build:01", lane));
    });
    dog.until(effort, "build:01 OK", |m| {
        row(m, "build:01")["diagnosis"] == "OK"
    });
    let calls = dog.fixture.programs().program("git").calls();
    assert!(
        calls
            .iter()
            .any(|argv| argv[..3] == ["-C", "/home/b/wt/lane-1", "--no-optional-locks"]),
        "{calls:?}"
    );
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());

    // The lane makes a file it does not own, uncommitted: once the worktree
    // is read again, its row is STRAYED, and main is rung.
    git_status(&dog, &["src/a.rs"], "?? src/z.rs\0");
    dog.advance(Duration::from_secs(61));
    // A turn of main's: a pass, which reads the worktree again; the ring
    // waits for main's turn to end.
    dog.after(effort, "main=busy asking=1", || {
        dog.show(main, "launch-thread")
    });
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());
    dog.show(main, "dispatch");
    let model = dog.until(effort, "build:01 STRAYED", |m| {
        row(m, "build:01")["diagnosis"] == "STRAYED"
    });
    assert_eq!(row(&model, "build:01")["strays"], json!(["src/z.rs"]));
    assert_eq!(dog.until_rings(1), vec![main]);
}

#[test]
fn a_corrupt_kept_state_reads_field_by_field_and_is_not_lost_wholesale() {
    // New in agent-flow (spec "The watchdog": kept beside the display
    // state, read tolerantly): a mistyped top-level field and one broken
    // effort entry drop only themselves; the good entry stands, and the
    // next write keeps it.
    let mut dog = Dog::new(1);
    let (effort, main) = ("good-2026-12-13", "t-good-main");
    dog.open(effort, main);
    let since = clock::T0 - 10 * MIN;
    let kept = json!({
        "started": "oops",
        "efforts": {
            effort: { "alarm": {
                "kind": "main-down", "rule": null, "since": since, "raisedAt": since,
                "reason": "main has been down for 3 min", "fromBefore": false
            } },
            "bad-2026-12-13": { "rows": 7 }
        }
    });
    let path = dog.fixture.instance().watchdog_state();
    std::fs::create_dir_all(path.parent().expect("the state dir")).expect("the state dir");
    std::fs::write(&path, kept.to_string()).expect("the kept state");
    dog.start();
    let started = dog.now();
    dog.archive(main);
    dog.until_archived(effort);
    // In the grace, the good entry's alarm stands as kept.
    let model = dog.until(effort, "the kept alarm", |m| !m["alarm"].is_null());
    assert_eq!(model["alarm"]["since"], since, "{}", model["alarm"]);
    // The grace ends: still standing, and the file now written keeps it.
    dog.at(started + 3 * MIN);
    assert_eq!(dog.alarm(effort)["since"], since);
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("the kept state"))
            .expect("JSON");
    assert_eq!(written["started"], true, "{written}");
    assert_eq!(
        written["efforts"][effort]["alarm"]["since"], since,
        "{written}"
    );
    assert!(
        written["efforts"].get("bad-2026-12-13").is_none(),
        "{written}"
    );
}

/// At most this many `git` processes run at once across the watchdog's
/// lane reads (ticket 51).
const GIT_AT_ONCE: usize = 2;

/// How long one git call may take before the daemon kills it (EXE-3).
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long each call of the timing git fake holds before it answers, so
/// calls that run together overlap.
const GIT_HOLD_MS: u64 = 100;

/// How long each call of a hung worktree holds: past any timeout.
const GIT_HANG_MS: u64 = 600_000;

/// How long each call of a slow worktree holds: far longer than the other
/// lanes' calls, far short of [`GIT_TIMEOUT`].
const GIT_SLOW_MS: u64 = 1_500;

/// How long the wait for a pass's `git` calls lasts: many of them one after
/// another, and a hung one's whole timeout, on a loaded box.
const GIT_WAIT: Duration = Duration::from_secs(60);

/// One edge of a timing git call.
#[derive(Debug, Clone, serde::Deserialize)]
struct GitEdge {
    edge: String,
    pid: u32,
    worktree: String,
    sub: String,
    /// The wall clock, in milliseconds.
    at: f64,
}

/// One timing git call: its worktree and subcommand, when it started, and
/// when it ended (`None`: killed, or still running).
#[derive(Debug, Clone)]
struct GitCall {
    worktree: String,
    sub: String,
    start: f64,
    end: Option<f64>,
}

/// Puts the timing git fake on the fixture's PATH, every call in a worktree
/// of `held` holding `hold_ms`, any other [`GIT_HOLD_MS`]; its log's path.
///
/// The shared fake logs each argv as a call starts, never its end, so it
/// cannot tell how many run at once. This one notes both edges of each call,
/// one JSON line each, and answers as [`git_answers`] would: lane `lane-N`
/// changes `src/N.rs` against its base, nothing uncommitted. It is plain
/// `sh`, as the drill's budget has one: `bun` once took a loaded box past
/// [`GIT_TIMEOUT`] to start.
fn timing_git(dog: &Dog, held: &[&str], hold_ms: u64) -> PathBuf {
    let log = dog.fixture.fakes().join("timing-git.log");
    let seconds = |ms: u64| format!("{}.{:03}", ms / 1000, ms % 1000);
    let held: String = held
        .iter()
        .map(|w| format!("  {w}) hold={} ;;\n", seconds(hold_ms)))
        .collect();
    let script = format!(
        r#"#!/bin/sh
worktree=$2 sub=$4 hold={hold}
case $worktree in
{held}  *) ;;
esac
note() {{
  printf '{{"edge":"%s","pid":%s,"worktree":"%s","sub":"%s","at":%s}}\n' \
    "$1" "$$" "$worktree" "$sub" "$(/bin/date +%s%3N)" >> '{log}'
}}
note start
/bin/sleep "$hold"
note end
case $sub in
  log) echo 1765500000 ;;
  merge-base) echo abc1234 ;;
  diff) printf 'M\000src/%s.rs\000' "${{worktree##*-}}" ;;
  status) ;;
  *) echo "timing git: no answer for $sub" >&2; exit 1 ;;
esac
"#,
        hold = seconds(GIT_HOLD_MS),
        log = log.display(),
    );
    // Over the shared fake's wrapper, which is executable already.
    let git = write_wrapper(dog.fixture.bin(), "git");
    std::fs::write(git, script).expect("the timing git fake");
    log
}

/// Every call the timing git fake logged, in start order.
fn git_calls(log: &Path) -> Vec<GitCall> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let edges: Vec<GitEdge> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_str(l).expect("a timing git line"))
        .collect();
    let mut calls: Vec<GitCall> = edges
        .iter()
        .filter(|e| e.edge == "start")
        .map(|s| GitCall {
            worktree: s.worktree.clone(),
            sub: s.sub.clone(),
            start: s.at,
            end: edges
                .iter()
                .find(|e| e.edge == "end" && e.pid == s.pid)
                .map(|e| e.at),
        })
        .collect();
    calls.sort_by(|a, b| a.start.total_cmp(&b.start));
    calls
}

/// The most calls among `calls` that ran at one moment, each from its
/// start to its end (a call with no end still runs).
fn most_at_once(calls: &[&GitCall]) -> usize {
    let mut edges: Vec<(f64, i32)> = calls
        .iter()
        .flat_map(|c| [(c.start, 1), (c.end.unwrap_or(f64::INFINITY), -1)])
        .collect();
    // An end before a start at the same moment: back to back is not at once.
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut now, mut most) = (0i32, 0i32);
    for (_, step) in edges {
        now += step;
        most = most.max(now);
    }
    usize::try_from(most).unwrap_or_default()
}

/// Waits until `ok` holds on the timing git fake's calls; them.
fn until_git(dog: &Dog, log: &Path, what: &str, ok: impl Fn(&[GitCall]) -> bool) -> Vec<GitCall> {
    let started = Instant::now();
    loop {
        let calls = git_calls(log);
        if ok(&calls) {
            return calls;
        }
        assert!(
            started.elapsed() < GIT_WAIT,
            "git: no {what}: {calls:?}\n{}",
            dog.daemon().stderr()
        );
        std::thread::sleep(POLL);
    }
}

/// Whether `worktree`'s four reads all ended.
fn lane_read(calls: &[GitCall], worktree: &str) -> bool {
    ["log", "merge-base", "diff", "status"].iter().all(|sub| {
        calls
            .iter()
            .any(|c| c.worktree == worktree && c.sub == *sub && c.end.is_some())
    })
}

/// The one call of `sub` in `worktree`.
fn git_call<'a>(calls: &'a [GitCall], worktree: &str, sub: &str) -> &'a GitCall {
    let found: Vec<&GitCall> = calls
        .iter()
        .filter(|c| c.worktree == worktree && c.sub == sub)
        .collect();
    assert_eq!(found.len(), 1, "one {sub} in {worktree}: {calls:?}");
    found[0]
}

/// When the one call of `sub` in `worktree` ended.
fn git_end(calls: &[GitCall], worktree: &str, sub: &str) -> f64 {
    git_call(calls, worktree, sub)
        .end
        .unwrap_or_else(|| panic!("{sub} in {worktree} never ended: {calls:?}"))
}

/// Whether a lane's row reads `UNKNOWN` for a git that did not answer (a
/// ticket with no lane attached yet is `UNKNOWN` too, for another reason).
fn git_unread(row: &Value) -> bool {
    row["diagnosis"] == "UNKNOWN"
        && row["reason"]
            .as_str()
            .is_some_and(|r| r.contains("git: no answer within 10 s"))
}

/// Lane `k`'s worktree, as [`attach`] writes it.
fn wt(k: u32) -> String {
    format!("/home/b/wt/lane-{k}")
}

/// Writes a build in `effort`, main on `main`: `n` working tickets, each
/// owning `src/N.rs`, each with a lane `lane-N` on `/home/b/wt/lane-N`
/// whose thread is in a turn. Once each lane has been read, it empties the
/// timing git fake's log, moves the clock past the git reuse and ends main's
/// turn: one pass, which reads every lane again, each call in a worktree of
/// `held` holding `hold_ms`. The fake's log.
fn stale_lanes(
    dog: &Dog,
    effort: &str,
    main: &str,
    n: u32,
    held: &[&str],
    hold_ms: u64,
) -> PathBuf {
    timing_git(dog, &[], 0);
    // In a turn while the world is written: a pass between a ticket's
    // `working` and its lane's attach finds a row that asks, and would ring
    // an idle main.
    dog.show(main, "launch-thread");
    dog.open(effort, main);
    for k in 1..=n {
        let (ticket, lane, thread) = (
            format!("build:{k:02}"),
            format!("lane-{k}"),
            format!("{main}-lane-{k}"),
        );
        dog.show(&thread, "launch-thread");
        dog.write(effort, "main", build(k, &format!("src/{k}.rs")));
        dog.write(effort, "main", state(&ticket, "working"));
        dog.write(effort, "main", attach(&lane, "lane", &ticket, &thread));
    }
    // Read, or its read failed (a box that stalls past the git timeout): the
    // pass to come reads it again either way. A row comes from a pass whose
    // reads have all ended, so no call is left running.
    dog.until(effort, "every lane read once", |m| {
        (1..=n).all(|k| {
            let row = row(m, &format!("build:{k:02}"));
            row["diagnosis"] == "OK" || git_unread(&row)
        })
    });
    let log = timing_git(dog, held, hold_ms);
    std::fs::write(&log, "").expect("the timing git log emptied");
    dog.advance(Duration::from_secs(61));
    dog.show(main, "dispatch");
    log
}

/// Waits for the pass [`stale_lanes`] set off, then for its rows: lanes
/// `read` `OK`, lanes `unread` `UNKNOWN` for a git that did not answer.
fn until_rows(dog: &Dog, effort: &str, read: &[u32], unread: &[u32]) {
    dog.next_pass(effort, 0, "main=idle");
    dog.until(effort, "every lane's row", |m| {
        let row = |k: &u32| row(m, &format!("build:{k:02}"));
        read.iter().all(|k| row(k)["diagnosis"] == "OK")
            && unread.iter().all(|k| git_unread(&row(k)))
    });
}

#[test]
fn six_stale_lanes_are_read_through_git_at_most_two_calls_at_once() {
    // Ticket 51 (investigation 50, option 4): the daemon's cgroup holds its
    // `git` children too, so the watchdog runs at most two at once across
    // every lane it reads, and still reads every lane, as before.
    let mut dog = Dog::new(1);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("six-2026-12-13", "t-six-main");
    let log = stale_lanes(&dog, effort, main, 6, &[], 0);
    let worktrees: Vec<String> = (1..=6).map(wt).collect();
    let calls = until_git(&dog, &log, "read of every lane", |calls| {
        worktrees.iter().all(|w| lane_read(calls, w))
    });
    assert!(calls.iter().all(|c| c.end.is_some()), "{calls:?}");
    let all: Vec<&GitCall> = calls.iter().collect();
    assert_eq!(
        most_at_once(&all),
        GIT_AT_ONCE,
        "at most {GIT_AT_ONCE} git calls at once, and the bound used: {calls:?}"
    );
    // What a pass reads is unchanged: each lane's row reads its own
    // worktree, no stray in it, and nothing rings.
    until_rows(&dog, effort, &[1, 2, 3, 4, 5, 6], &[]);
    assert!(dog.rings().is_empty(), "{:?}", dog.rings());
}

/// How early, before its own noted start plus [`GIT_TIMEOUT`], a hung call
/// may be killed: the daemon's timeout counts from the spawn, and a loaded
/// box can take its time from there to the note. A call no slot held back
/// would begin at once, far earlier than this allows.
const KILL_SLACK_MS: f64 = 5_000.0;

#[test]
fn a_hung_lanes_git_holds_its_slot_only_until_its_timeout_and_the_others_queue_in_order() {
    // Ticket 51: lanes 1 and 2 hang on their first git call, so they hold
    // both slots; the other lanes wait, never starting a third call, and
    // read once each timeout frees its slot, in the lanes' order. A hung
    // lane reads as unread.
    let mut dog = Dog::new(1);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("hung-2026-12-13", "t-hung-main");
    let hung = ["/home/b/wt/lane-1", "/home/b/wt/lane-2"];
    let log = stale_lanes(&dog, effort, main, 6, &hung, GIT_HANG_MS);
    let rest: Vec<String> = (3..=6).map(wt).collect();
    let calls = until_git(&dog, &log, "read of every other lane", |calls| {
        rest.iter().all(|w| lane_read(calls, w))
    });
    let hangs: Vec<&GitCall> = calls
        .iter()
        .filter(|c| hung.contains(&c.worktree.as_str()))
        .collect();
    assert_eq!(hangs.len(), 2, "each hung lane made one call: {calls:?}");
    assert!(
        hangs.iter().all(|c| c.sub == "log" && c.end.is_none()),
        "{calls:?}"
    );
    let held_from = hangs.iter().map(|c| c.start).fold(f64::MIN, f64::max);
    let others: Vec<&GitCall> = calls
        .iter()
        .filter(|c| !hung.contains(&c.worktree.as_str()))
        .collect();
    // Nothing else started while both slots were held: the first other call
    // came only once a hung call's timeout freed its slot.
    let first_other = others
        .first()
        .map(|c| c.start)
        .expect("the other lanes' calls");
    let timeout_ms = GIT_TIMEOUT.as_secs_f64() * 1000.0;
    assert!(
        first_other >= held_from + timeout_ms - KILL_SLACK_MS,
        "a third call began {} ms after both slots were held: {calls:?}",
        first_other - held_from
    );
    // Each hung call counted as running until the earliest it may have been
    // killed: never more than two at once.
    let killed: Vec<GitCall> = hangs
        .iter()
        .map(|c| GitCall {
            end: Some(c.start + timeout_ms - KILL_SLACK_MS),
            ..(*c).clone()
        })
        .collect();
    let mut all = others.clone();
    all.extend(killed.iter());
    assert!(most_at_once(&all) <= GIT_AT_ONCE, "{calls:?}");
    // The queue is fair: lanes 3 and 4 asked first, so lanes 5 and 6 began
    // only as a first call of theirs ended; and every lane's first call was
    // ahead of any lane's second. Each is read against an end, not another
    // start: how soon a spawned fake notes its start varies.
    let first_end =
        |a: u32, b: u32| git_end(&calls, &wt(a), "log").min(git_end(&calls, &wt(b), "log"));
    for k in [5, 6] {
        assert!(
            git_call(&calls, &wt(k), "log").start >= first_end(3, 4),
            "lane {k} went before lanes 3 and 4: {calls:?}"
        );
    }
    for k in 3..=6 {
        assert!(
            git_call(&calls, &wt(k), "merge-base").start >= first_end(5, 6),
            "lane {k}'s second call went before a lane's first: {calls:?}"
        );
    }
    // Each hung lane reads as unread, the others as read.
    until_rows(&dog, effort, &[3, 4, 5, 6], &[1, 2]);
}

#[test]
fn two_slow_lanes_that_never_time_out_let_the_other_lanes_calls_run_in_between() {
    // Ticket 51: the slot is a call's, not a lane's. Lanes 1 and 2 answer
    // every call slowly, short of the timeout: each queues again for its
    // next call, behind the other lanes, so it never keeps a slot for its
    // whole read.
    let mut dog = Dog::new(1);
    dog.start();
    dog.advance(GRACE);
    let (effort, main) = ("slow-2026-12-13", "t-slow-main");
    let slow = [wt(1), wt(2)];
    let held = [slow[0].as_str(), slow[1].as_str()];
    let log = stale_lanes(&dog, effort, main, 6, &held, GIT_SLOW_MS);
    let calls = until_git(&dog, &log, "read of every lane", |calls| {
        (1..=6).all(|k| lane_read(calls, &wt(k)))
    });
    let all: Vec<&GitCall> = calls.iter().collect();
    assert_eq!(most_at_once(&all), GIT_AT_ONCE, "{calls:?}");
    // The other four lanes' first calls were queued before a slow lane's
    // second: all four had a slot by then, and at most one still ran. (The
    // log holds this pass alone, so each one that ended by then ran after
    // the slow lane had asked for its first.)
    for lane in &slow {
        let second = git_call(&calls, lane, "merge-base").start;
        let between = calls
            .iter()
            .filter(|c| !slow.contains(&c.worktree))
            .filter(|c| c.end.is_some_and(|end| end <= second))
            .count();
        assert!(
            between >= 3,
            "{between} other calls ran before {lane}'s second: {calls:?}"
        );
    }
    // A slow lane is read, never failed.
    until_rows(&dog, effort, &[1, 2, 3, 4, 5, 6], &[]);
}
