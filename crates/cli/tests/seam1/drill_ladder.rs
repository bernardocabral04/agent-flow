//! The recovery ladder through the binary (ticket 54; ADR 0016, 0019,
//! 0023; DRL-5): the drill keeps no memory of its own and reads main's drill
//! records, each written here by running the RECORD block exactly as the
//! drill printed it, on the test clock. And after `RELIEVED` the drill
//! judges no row. On `drill_rows.rs`'s rows world.
//!
//! A room's something new is a write to its Record; a lane's (a commit, a
//! reply word) is `drill_lanes.rs`'s ladder, so a lane here climbs on
//! `OFFLINE` alone.
//!
//! Ported from matt-board's `test/seam1/45-drill-ladder.test.ts`. Not
//! ported: the Board answer wait's block (a Board that answers late, the
//! 1 s default, the WARN naming the wait, the setting refused outside test
//! mode): the daemon answer wait is ticket 53's, in `drill.rs` and
//! `skeleton.rs`, and no control of the fake daemon holds an answer.

use serde_json::json;

use crate::drill::{EFFORT, MIN, Report, World};
use crate::drill_rows::{
    B1_HARD_STOP, GRACE, IDLE, IDLE_SCENE, SEC, ask, ask_closed, assert_reason, assert_row, detach,
    idle_room, lane_thread, record_printed, room, room_patch, show,
};

/// Rung 2's action on a room's row that is not `OFFLINE`.
const ROOM_RESPAWN: &str = "stop it first, then re-spawn it with the same prompt";
/// Rung 3's action on room 05.
const ROOM_HARD_STOP: &str = "hard stop: ask-open a hard stop naming 05";

/// Drills, checks `subject`'s diagnosis and rung, and runs the RECORD block
/// as printed when there is one.
fn step(w: &World, subject: &str, diagnosis: &str, rung: Option<u8>) -> Report {
    let r = w.drill();
    let row = r.row(subject);
    assert_eq!(
        (row.diagnosis.as_str(), row.rung),
        (diagnosis, rung),
        "{subject}: {:?}",
        r.outcome.out
    );
    record_printed(w, &r);
    r
}

// ---------------------------------------------------------------------------
// A room's ladder

#[test]
fn a_rooms_stall_climbs_rung_1_then_2_after_the_idle_grace_then_3_after_the_spawn_grace() {
    // from test/seam1/45-drill-ladder.test.ts ("STALLED rung 1, then 2 after
    // the idle grace, then 3 after the spawn grace; each grace just under
    // and just over").
    let w = World::live();
    idle_room(&w, 5);
    w.advance(IDLE);
    let r1 = step(&w, "05", "STALLED", Some(1));
    assert_eq!(
        r1.row("05").action.as_deref(),
        Some("the doorbell: send it exactly `PENDING 05`")
    );
    w.advance(IDLE - SEC);
    step(&w, "05", "STALLED", Some(1));
    w.advance(SEC);
    let r2 = step(&w, "05", "STALLED", Some(2));
    assert_eq!(r2.row("05").action.as_deref(), Some(ROOM_RESPAWN));
    w.advance(GRACE - SEC);
    step(&w, "05", "STALLED", Some(2));
    w.advance(SEC);
    let r3 = step(&w, "05", "STALLED", Some(3));
    assert_eq!(r3.row("05").action.as_deref(), Some(ROOM_HARD_STOP));
    w.advance(10 * MIN);
    step(&w, "05", "STALLED", Some(3));
}

#[test]
fn an_offline_room_starts_on_rung_2_and_climbs_to_3_after_the_spawn_grace() {
    // from test/seam1/45-drill-ladder.test.ts ("OFFLINE starts on rung 2
    // and climbs to 3 after the spawn grace"): T3 never showed its thread.
    let w = World::live();
    room(&w, 5);
    w.advance(GRACE);
    let r2 = step(&w, "05", "OFFLINE", Some(2));
    assert_eq!(
        r2.row("05").action.as_deref(),
        Some("re-spawn it with the same prompt")
    );
    w.advance(GRACE);
    let r3 = step(&w, "05", "OFFLINE", Some(3));
    assert_eq!(r3.row("05").action.as_deref(), Some(ROOM_HARD_STOP));
}

#[test]
fn something_new_in_the_rooms_record_starts_its_ladder_again_at_rung_1() {
    // from test/seam1/45-drill-ladder.test.ts ("something new in its Record
    // (a new Round) starts it again at rung 1").
    let w = World::live();
    idle_room(&w, 5);
    w.advance(IDLE);
    step(&w, "05", "STALLED", Some(1));
    w.advance(IDLE);
    step(&w, "05", "STALLED", Some(2));
    w.advance(MIN);
    room_patch(
        &w,
        5,
        json!({ "cards": [{ "id": "2.1", "round": 2, "title": "Next?", "body": "", "options": [] }] }),
    );
    w.advance(IDLE);
    step(&w, "05", "STALLED", Some(1));
}

#[test]
fn a_closed_hard_stop_starts_the_rooms_ladder_again() {
    // from test/seam1/45-drill-ladder.test.ts ("a closed hard stop starts
    // the ladder again").
    let w = World::live();
    idle_room(&w, 5);
    w.advance(IDLE);
    step(&w, "05", "STALLED", Some(1));
    w.advance(IDLE);
    step(&w, "05", "STALLED", Some(2));
    w.advance(GRACE);
    step(&w, "05", "STALLED", Some(3));
    ask(&w, "hard-stop", Some("decision:05"));
    assert_row(&w.drill(), "05", "ok", "room", "REQUIRES-ATTENTION");
    w.advance(MIN);
    ask_closed(&w, 1);
    step(&w, "05", "STALLED", Some(1));
}

// ---------------------------------------------------------------------------
// An offline lane's ladder

#[test]
fn an_offline_lane_climbs_rung_2_then_rung_3_after_the_spawn_grace_and_rung_3_is_the_last_act_row()
{
    // from test/seam1/45-drill-ladder.test.ts ("OFFLINE rung 2, then rung 3
    // with the hard-stop action after the spawn grace, just under and just
    // over").
    let w = World::live();
    w.lane(1);
    w.build(2, &["src/two.rs"], &[]);
    w.advance(GRACE);
    step(&w, "B1", "OFFLINE", Some(2));
    w.advance(GRACE - SEC);
    step(&w, "B1", "OFFLINE", Some(2));
    w.advance(SEC);
    let r = step(&w, "B1", "OFFLINE", Some(3));
    assert_eq!(r.row("B1").action.as_deref(), Some(B1_HARD_STOP));
    // Rung 3 is class 9: after every other ACT row.
    let acts: Vec<&str> = r
        .rows
        .iter()
        .filter(|row| row.tag == "ACT")
        .map(|row| row.subject.as_str())
        .collect();
    assert_eq!(acts, ["B2", "B1"], "{:?}", r.outcome.out);
}

#[test]
fn a_re_spawn_that_stays_offline_climbs_and_a_closed_hard_stop_starts_the_ladder_again_at_rung_2() {
    // from test/seam1/45-drill-ladder.test.ts ("a re-spawn that stays
    // offline climbs; a closed hard stop starts the ladder again at rung
    // 2"): the re-spawn is a detach and an attach on a new thread, which T3
    // never shows.
    let w = World::live();
    w.lane(1);
    w.advance(GRACE);
    step(&w, "B1", "OFFLINE", Some(2));
    detach(&w, "Lane-01");
    w.main(json!({
        "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
        "thread": "t-lane-1-again",
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" }, "harness": "claude-t3",
        "brief": "/home/b/drill/.scratch/e/LANE-01-BRIEF.md",
        "worktree": World::worktree(1), "branch": "feat/01", "base": "feat/e"
    }));
    assert_eq!(w.drill().row("B1").diagnosis, "STARTING");
    w.advance(GRACE);
    step(&w, "B1", "OFFLINE", Some(3));
    w.state("build:01", "blocked");
    ask(&w, "hard-stop", Some("build:01"));
    assert_row(&w.drill(), "B1", "ok", "lane", "REQUIRES-ATTENTION");
    w.advance(MIN);
    ask_closed(&w, 1);
    w.state("build:01", "working");
    step(&w, "B1", "OFFLINE", Some(2));
}

#[test]
fn a_lane_offline_because_main_restarted_is_never_counted_and_prints_no_rung() {
    // from test/seam1/45-drill-ladder.test.ts ("a lane offline because main
    // restarted is never counted and prints no rung"): main's new thread
    // recorded, in place of its new session.
    let w = World::live();
    w.lane(1);
    w.advance(MIN);
    w.main(json!({
        "verb": "main-thread", "main": { "harness": "claude-t3", "threadId": "t-main-2" }
    }));
    w.advance(GRACE);
    let r1 = step(&w, "B1", "OFFLINE", None);
    assert_reason(&r1, "B1", "attached before main's latest thread");
    w.advance(GRACE + MIN);
    step(&w, "B1", "OFFLINE", None);
}

// ---------------------------------------------------------------------------
// After RELIEVED

#[test]
fn after_relieved_the_drill_judges_no_row_one_handed_back_line_result_0_and_one_record_back_to_code_0()
 {
    // from test/seam1/45-drill-ladder.test.ts ("the header and one
    // handed-back line, result 0, whatever the lanes and the tick are; one
    // RECORD back to code 0").
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    w.build(2, &["src/two.rs"], &[]);
    w.advance(GRACE + IDLE);
    let before = w.drill();
    assert_eq!(before.code(), 1, "{:?}", before.outcome);
    assert_eq!(w.record(&before).out, ["recorded drill 1"]);
    w.next("RELIEVED: handed back to init");
    let r = w.drill();
    assert_eq!(r.code(), 0);
    assert_eq!(
        r.outcome.out,
        [
            format!("DRILL {EFFORT} result 0: 0 to act, 0 unknown, 1 fine"),
            format!("RECORD agent-flow status --effort {EFFORT} --as main drill 0"),
            "ok main effort OK — handed back".to_owned(),
            crate::drill::THEN_RECORD.to_owned(),
        ]
    );
    assert_eq!(w.record(&r).out, ["recorded drill 0"]);
    assert_eq!(
        w.drill().outcome.out,
        [
            format!("DRILL {EFFORT} result 0: 0 to act, 0 unknown, 1 fine"),
            "ok main effort OK — handed back".to_owned(),
            crate::drill::THEN_CLEAN.to_owned(),
        ]
    );
}
