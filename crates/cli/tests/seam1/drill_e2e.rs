//! The drill end to end, once, with every piece real that has landed
//! (ticket 54; spec "Testing Decisions"; ADR 0016, 0019, 0030): the built
//! binary and the daemon as a child process, the fake T3 pushing a thread
//! row recorded from a real T3 0.1.15, git a fake per worktree, the RECORD
//! block run through a shell exactly as printed, and the effort route
//! serving the model.
//!
//! One path: a lane's turn dies on an API error; the daemon's reach reads
//! it, and the model the effort route serves shows the lane stalled; the
//! drill, run as main, prints its row with a RECORD block; main records it,
//! and the model at that moment serves the recorded row as the drill
//! printed it; main never acts, and 45 min on the drill prints the same row
//! on no rung, with no RECORD block (a row that only ages); main wakes the
//! lane, T3 shows it in a turn, the drill is clean and records code 0.
//!
//! The lane's turn died on an API error: a `STALLED` row with no rung, so
//! the recovery ladder never climbs it to a row main has not seen.
//!
//! The watchdog's half (ticket 93), over the real watchdog (62) and pushes
//! (64), on a [`Board`] with the push fakes: the watchdog's own pass shows
//! the stalled row; the idle main is rung once; main takes a turn, drills
//! and records; 45 min after the row first asked, Drill late by the ticket
//! rule, not a second before, with its row; one Normal push 2 min on;
//! Bernardo opens the effort, where its Banner shows, and no Emergency
//! push follows; main is never rung again for the recorded row. Time moves
//! only by the clock's wake, and every "nothing happened" counts up to a
//! barrier pass, whose push plan runs inside it.
//!
//! Reading the `effort` route is the effort's open (spec "Escalation"):
//! between the raise and the open the alarm is read on home and through
//! `agent-flow show`.
//!
//! Ported from matt-board's `test/seam1/52-drill-end-to-end.test.ts`. Not
//! ported: main's watch tick (retired, ADR 0030), and the real Mod under
//! the fake-`$` harness (the T3 reach replaced the Mod, ADR 0030): the
//! ring is the `dispatchCommand` the fake T3 receives.

use std::os::unix::fs::symlink;
use std::process::Command;
use std::time::Instant;

use serde_json::{Value, json};

use crate::api::WRITE;
use crate::drill::{EFFORT, MIN, Report, World};
use crate::drill_rows::{
    API_ERROR_SCENE, TURN_SCENE, assert_reason, assert_row, lane_thread, show, until_row,
};
use crate::fixture::{ARRIVAL, BINARY, Outcome, POLL};
use crate::fixture_worlds::{self, Board, IDLE, TURN};
use crate::support::push_fakes::{self, APP_TOKEN, PushFakes, Subscriber, USER_KEY};

/// The effort's model the effort route serves, live or at `at`.
fn model(w: &World, at: Option<u64>) -> Value {
    let path = match at {
        Some(at) => format!("/api/efforts/{EFFORT}?at={at}"),
        None => format!("/api/efforts/{EFFORT}"),
    };
    let answer = w.fixture.http().get(&path, &[]);
    assert_eq!(answer.status, 200, "{path}: {answer:?}");
    answer.body
}

/// Ticket `id`'s node in `model`.
fn ticket<'m>(model: &'m Value, id: &str) -> &'m Value {
    model["nodes"]
        .as_array()
        .and_then(|nodes| nodes.iter().find(|n| n["id"] == id))
        .unwrap_or_else(|| panic!("no node {id}: {}", model["nodes"]))
}

/// The live model once lane 1's agent reads `liveness`.
fn lane_reads(w: &World, liveness: &str) -> Value {
    let started = Instant::now();
    loop {
        let live = model(w, None);
        let agents = &ticket(&live, "build:01")["agents"];
        let reads = agents
            .as_array()
            .is_some_and(|a| a.iter().any(|agent| agent["liveness"] == liveness));
        if reads {
            return live;
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "lane 1 never read {liveness}: {agents}"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn a_stalled_lane_the_row_the_drill_prints_its_record_the_model_at_that_moment_and_the_wake() {
    // from test/seam1/52-drill-end-to-end.test.ts ("the row the Board shows
    // is the row the drill prints; one ring, none after main's record; …"):
    // the drill's half, end to end through the binary.
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), API_ERROR_SCENE, &[]);

    // The daemon's reach reads the dead turn: the model shows the lane stalled.
    lane_reads(&w, "stalled");

    // Main drills, as main: the row, with a RECORD block.
    let report = until_row(&w, "B1", "STALLED");
    assert_eq!(report.code(), 1, "{:?}", report.outcome);
    assert_row(&report, "B1", "ACT", "lane", "STALLED");
    assert_eq!(report.row("B1").rung, None);
    assert_reason(&report, "B1", "its turn died on an API error");
    assert!(report.record.is_some());
    let landed = w.record(&report);
    assert_eq!(landed.out, ["recorded drill 1"], "{landed:?}");
    let recorded_at = w.clock().now();

    // The model at that moment serves the row as recorded: what the drill printed.
    let then = model(&w, Some(recorded_at));
    let row = &ticket(&then, "build:01")["drill"];
    assert_eq!(row["diagnosis"], "STALLED", "{row}");
    assert_eq!(row["reason"], report.row("B1").reason.as_str(), "{row}");
    assert!(row["rung"].is_null(), "{row}");

    // Main never acts: 45 min on, the same row, on no rung, and no RECORD
    // block: a row that only ages asks for no new record.
    w.advance(45 * MIN);
    let later = w.drill();
    assert_row(&later, "B1", "ACT", "lane", "STALLED");
    assert_eq!(later.row("B1").rung, None);
    assert_eq!(later.record, None);
    assert_eq!(later.code(), 1);

    // Main wakes it: T3 shows it in a turn; the drill is clean and records 0.
    show(&w, &lane_thread(1), TURN_SCENE, &[]);
    let woken = until_row(&w, "B1", "OK");
    assert_eq!(woken.code(), 0, "{:?}", woken.outcome);
    assert_eq!(w.record(&woken).out, ["recorded drill 0"]);
    let clean = w.drill();
    assert_eq!(clean.record, None);
    assert_eq!(clean.then, crate::drill::THEN_CLEAN);
    lane_reads(&w, "in-turn");
}

// ---------------------------------------------------------------------------
// The watchdog's half

/// The ring's text (ADR 0030; RCH-4).
const RING: &str = "RING · from the Board · created by agent-flow · run the drill";

/// The effort, main's thread and the lane's.
const LATE: &str = "late-e2e-2026-12-13";
const LATE_MAIN: &str = "t-late-e2e-main";
const LATE_LANE: &str = "t-late-e2e-lane-1";

/// The thread of each ring the fake T3 received, in order.
fn rings(board: &Board) -> Vec<String> {
    board
        .fixture
        .t3()
        .requests_of("orchestration.dispatchCommand")
        .iter()
        .filter(|frame| frame["payload"]["text"] == RING)
        .map(|frame| {
            frame["payload"]["threadId"]
                .as_str()
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

/// The daemon's `pushes: planned` lines.
fn plans(board: &Board) -> Vec<String> {
    board
        .daemon()
        .stderr()
        .lines()
        .filter(|l| l.contains("pushes: planned"))
        .map(str::to_owned)
        .collect()
}

/// Asserts no plan after the first `from` sent anything: the plans up to a
/// barrier, whose own plan runs inside its pass.
fn no_sends_since(board: &Board, from: usize, what: &str) {
    board.barrier();
    let since: Vec<String> = plans(board).into_iter().skip(from).collect();
    assert!(!since.is_empty(), "{what}: no plan up to the barrier");
    for line in &since {
        assert!(
            line.split_whitespace().any(|w| w == "sends=0"),
            "{what}: {line}"
        );
    }
}

/// The item of `effort`'s home card holding its alarm, if any.
fn alarm_row(board: &Board, effort: &str) -> Option<Value> {
    board.home()["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .filter(|card| card["effort"] == effort)
        .flat_map(|card| card["waiting"].as_array().expect("a card's items"))
        .find(|item| ["down", "late"].contains(&item["subject"]["kind"].as_str().unwrap_or("")))
        .cloned()
}

/// A build ticket, a lane attached on it and its state, as main writes them.
fn stalled_lane(board: &Board) {
    board.write(
        LATE,
        "main",
        json!({ "verb": "ticket", "path": "/home/b/issues/build-01.md", "id": "build:01",
            "title": "t", "type": null, "blockers": [], "owns": ["src/1.rs"] }),
    );
    board.write(
        LATE,
        "main",
        json!({ "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "thread": LATE_LANE, "brief": "/home/b/briefs/LANE-01.md",
            "worktree": "/home/b/wt/lane-1", "branch": "feat/01", "base": "main" }),
    );
    board.write(
        LATE,
        "main",
        json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
    );
}

/// Runs `report`'s RECORD block through `/bin/sh` exactly as printed, a
/// folder holding only `agent-flow` first on the fixture's PATH.
fn record(board: &Board, report: &Report) -> Outcome {
    let block = report.record.as_ref().expect("a RECORD block").join("\n");
    let script = block
        .strip_prefix("RECORD ")
        .expect("RECORD opens the block");
    let bin = board.fixture.root().join("shell-bin");
    if !bin.exists() {
        std::fs::create_dir_all(&bin).expect("the shell's bin");
        symlink(BINARY, bin.join("agent-flow")).expect("agent-flow on the shell's PATH");
    }
    let mut env = board.fixture.env();
    let path = format!("{}:{}", bin.display(), env["PATH"]);
    env.insert("PATH".to_owned(), path);
    let output = Command::new("/bin/sh")
        .args(["-c", &format!("{script}\n")])
        .env_clear()
        .envs(env)
        .current_dir(board.fixture.home())
        .output()
        .expect("the shell runs");
    Outcome::of(&output)
}

#[test]
fn the_watchdog_shows_the_row_rings_once_raises_drill_late_at_45_min_pushes_once_and_never_escalates_once_opened()
 {
    // from test/seam1/52-drill-end-to-end.test.ts ("the row the Board shows
    // is the row the drill prints; one ring, none after main's record; Drill
    // late at 45 min with its row, its Banner and one push; no emergency
    // push once the effort is opened"): the watchdog's half.
    let board = Board::running_with(push_fakes::install);
    let fakes = board.fixture.get::<PushFakes>().clone();
    let pushover = board
        .fixture
        .command(&["pushover", "set"])
        .write_stdin(format!("{APP_TOKEN}\n{USER_KEY}\n"))
        .output()
        .expect("the binary runs");
    assert!(pushover.status.success(), "{pushover:?}");
    let body = json!({ "optIn": true, "subscription": Subscriber::fixture().subscription(),
        "quietHours": null });
    let settings = board
        .fixture
        .http()
        .post("/api/push-settings", &WRITE, &body.to_string());
    assert_eq!(settings.status, 200, "{settings:?}");

    // Main in a turn while the world is laid, so no row of a half-laid
    // world rings: the lane's turn died on an API error.
    board.show(LATE_MAIN, TURN);
    board.show(LATE_LANE, API_ERROR_SCENE);
    board.after(LATE, "main=busy", || board.open(LATE, LATE_MAIN));
    stalled_lane(&board);
    // The watchdog's own pass shows the row.
    let stalled = board.until(LATE, "build:01 STALLED", |m| {
        fixture_worlds::row(m, "build:01")["diagnosis"] == "STALLED"
    });
    let shown = fixture_worlds::row(&stalled, "build:01").clone();
    assert_eq!(shown["kind"], "lane", "{shown}");
    assert!(shown["rung"].is_null(), "{shown}");
    let why = shown["reason"].as_str().unwrap_or_default();
    assert!(why.contains("turn died on an API error"), "{shown}");
    let asking_since = shown["askingSince"].as_u64().expect("the row asks");
    board.barrier();
    assert!(rings(&board).is_empty(), "rung while main was in a turn");

    // Main's turn ends: it is rung once, on its thread.
    board.after(LATE, "rung=1", || board.show(LATE_MAIN, IDLE));
    assert_eq!(rings(&board), [LATE_MAIN]);

    // A minute on, the ring makes main take a turn: it drills, as main,
    // the row the model serves, and records it.
    board.advance(std::time::Duration::from_secs(60));
    board.after(LATE, "main=busy", || board.show(LATE_MAIN, TURN));
    let report = Report::of(board.run(&["drill", LATE]));
    assert_eq!(report.code(), 1, "{:?}", report.outcome);
    let printed = report.row("B1");
    assert_eq!(
        (
            printed.tag.as_str(),
            printed.kind.as_str(),
            printed.diagnosis.as_str()
        ),
        ("ACT", "lane", "STALLED"),
        "{printed:?}"
    );
    assert_eq!(printed.rung, None);
    let served = fixture_worlds::row(&board.model(LATE), "build:01").clone();
    assert_eq!(served["diagnosis"], printed.diagnosis.as_str(), "{served}");
    assert_eq!(served["reason"], printed.reason.as_str(), "{served}");
    let landed = record(&board, &report);
    assert_eq!(landed.out, ["recorded drill 1"], "{landed:?}");
    board.after(LATE, "main=idle", || board.show(LATE_MAIN, IDLE));

    // Main never acts on the row. A second under 45 min from its first
    // asking: no alarm, the same row still asking, and no ring since.
    let limit = asking_since + 45 * MIN;
    board.at(limit - 1000);
    board.barrier();
    assert_eq!(alarm_row(&board, LATE), None);
    let under = fixture_worlds::row(&board.model(LATE), "build:01").clone();
    assert_eq!(under["diagnosis"], "STALLED", "{under}");
    assert_eq!(under["askingSince"], asking_since, "{under}");
    assert_eq!(rings(&board), [LATE_MAIN]);

    // 45 min: Drill late, by the ticket rule, with its row on home.
    let reason = "ticket rule: B1 STALLED has asked main for an action for 45 min";
    let raised_plans = plans(&board).len();
    board.at(limit);
    board.barrier();
    let late = alarm_row(&board, LATE).expect("Drill late at 45 min");
    assert_eq!(late["subject"]["kind"], "late", "{late}");
    let alarm = &late["subject"]["alarm"];
    assert_eq!(alarm["kind"], "drill-late", "{alarm}");
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(alarm["since"], limit, "{alarm}");
    assert_eq!(alarm["reason"], reason, "{alarm}");
    assert_eq!(alarm["pushNotSent"], Value::Null, "{alarm}");
    let shown = board.run(&["show", LATE]);
    assert_eq!(shown.code, 0, "{shown:?}");
    assert!(shown.out.iter().any(|l| l.contains(reason)), "{shown:?}");

    // One Normal push, 2 min after the raise, and none before.
    board.at(limit + 2 * MIN - 1000);
    no_sends_since(&board, raised_plans, "a push before the 2 min");
    assert!(fakes.web_push.received().is_empty());
    board.at(limit + 2 * MIN);
    let pushes = fakes.web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body),
        json!({
            "title": "Drill late",
            "body": format!("{LATE}: {reason}"),
            "link": format!("/e/{}/{LATE}", board.environment())
        })
    );

    // Bernardo opens the effort on the paired device: the alarm and its
    // Banner show.
    board.at(limit + 10 * MIN);
    let opened = board.model(LATE);
    assert_eq!(opened["alarm"]["kind"], "drill-late", "{}", opened["alarm"]);
    assert_eq!(opened["alarm"]["rule"], "ticket", "{}", opened["alarm"]);
    let banners: Vec<&Value> = opened["banners"]
        .as_array()
        .expect("banners")
        .iter()
        .map(|b| &b["kind"])
        .collect();
    assert!(banners.contains(&&json!("drill-late")), "{banners:?}");

    // Past 30 min from the raise: no Emergency push follows, the alarm
    // stands, and main was never rung again.
    let opened_plans = plans(&board).len();
    board.at(limit + 30 * MIN);
    board.at(limit + 31 * MIN);
    no_sends_since(&board, opened_plans, "an Emergency after the open");
    assert!(fakes.pushover.received().is_empty(), "an Emergency push");
    assert_eq!(fakes.web_push.received().len(), 1);
    let row = alarm_row(&board, LATE).expect("the alarm stands");
    assert_eq!(row["subject"]["alarm"]["kind"], "drill-late");
    assert_eq!(rings(&board), [LATE_MAIN]);
    let last = board.passes(LATE).pop().expect("a pass");
    assert!(last.split_whitespace().any(|w| w == "main=idle"), "{last}");
}
