//! The drill on replays (ticket 54; spec "The B2 stall, replayed", "The
//! Claupit iOS incidents, replayed"; DRL-5): matt-board's replay scenarios,
//! each re-expressed over the T3 frames ticket 24 recorded from a real T3
//! 0.1.15 (`crates/t3/fixtures/t3-0.1.15/`) in place of the harness's
//! transcripts. Each moment of an incident is a thread row of a recorded
//! scene pushed by the fake T3 at that moment on the test clock, with only
//! the fields the moment names changed: the step a turn left running is
//! `waiting-background.jsonl`'s `sleep 40`; a turn that died on an API error
//! is `failed-api-error.jsonl`'s; a turn is `launch-thread.jsonl`'s; the
//! model's last message is the synthetic `synthetic-assistant-reply.jsonl`'s
//! (the recorder keeps no message text). A step's end is its leaving the
//! thread's background tasks, and the item T3 writes for it after the turn
//! ended (ticket 52's proxy: T3 gives no step's end).
//!
//! Each world's clock starts at the incident's first moment; a moment is
//! named by its wall time in the incident.
//!
//! Ported from matt-board's `test/seam1/47-drill-replays.test.ts`. Not
//! ported: a step's exit code and the memory reaper's kill in the reason
//! (read from the step's output file and its end line, native-lane facts
//! T3 does not give: a step that ended is `a step ended with it idle`,
//! whatever its exit); a lane's transcript holding a 1.3 MB record (no
//! transcript is read; the case here is a 1.3 MB message in a thread row);
//! and the replay sets' text-body grep (the recorded frames are T3's own,
//! with the recording box's paths, by design: the folder's README).

use serde_json::json;

use crate::drill::{EFFORT, World};
use crate::drill_rows::{
    API_ERROR_SCENE, STEP_SCENE, TURN_SCENE, assert_reason, assert_row, committed, items,
    lane_thread, record_printed, said, show, step, uncommitted, until_reason, until_row,
};
use crate::support::clock::T0;

/// The wake's action on a step left running.
const WAKE_STEP: &str = "wake: \"wait on your step inside your turn\"";

/// An incident's clock: its first moment is the world's start.
struct Incident {
    /// Its first moment, `hh:mm:ss` of its day, in seconds.
    first: u64,
}

impl Incident {
    /// An incident whose first moment is `first`.
    fn starting(w: &World, first: &str) -> Incident {
        w.clock().set(T0);
        Incident {
            first: seconds(first),
        }
    }

    /// The test clock's reading at `moment`.
    fn at(&self, moment: &str) -> u64 {
        T0 + (seconds(moment) - self.first) * 1000
    }

    /// Moves the world's clock on to `moment`.
    fn go(&self, w: &World, moment: &str) {
        let at = self.at(moment);
        assert!(at >= w.clock().now(), "{moment} is past");
        w.clock().set(at);
    }
}

/// `hh:mm` or `hh:mm:ss` as seconds of the day.
fn seconds(moment: &str) -> u64 {
    let parts: Vec<u64> = moment
        .split(':')
        .map(|p| p.parse().expect("a time's part"))
        .collect();
    parts[0] * 3600 + parts[1] * 60 + parts.get(2).copied().unwrap_or(0)
}

/// Lane `n` attached as `Lane-NN`, owning `owns`, working.
fn lane_owning(w: &World, n: u32, owns: &[&str]) {
    w.lane(n);
    w.build(n, owns, &[]);
}

/// T3 shows lane `n` idle with the recorded step running (as recorded: its
/// turn awaits it).
fn step_running(w: &World, n: u32) {
    show(w, &lane_thread(n), STEP_SCENE, &[]);
}

/// The step of lane `n` leaves its background tasks, with nothing written
/// (T3's thread row, its turn ended); `items` it then writes for the step's
/// end, a second later, when given.
fn step_left(w: &World, n: u32, end_item: bool) {
    let subject = format!("B{n}");
    show(
        w,
        &lane_thread(n),
        STEP_SCENE,
        &[("pendingBackgroundTasks", json!([])), items(8)],
    );
    until_reason(w, &subject, "idle, nothing running");
    if end_item {
        w.advance(1000);
        show(
            w,
            &lane_thread(n),
            STEP_SCENE,
            &[("pendingBackgroundTasks", json!([])), items(9)],
        );
        until_reason(w, &subject, "a step ended with it idle");
    }
}

// ---------------------------------------------------------------------------
// The B2 stall, replayed (garden, Claude Code 2.1.322)

/// The B2 world: its lane spawned 12:39:12, owning the evals folder, its
/// last commit 13:07:55, its runs uncommitted.
fn b2_world() -> (World, Incident) {
    let w = World::live();
    let incident = Incident::starting(&w, "12:39:12");
    lane_owning(&w, 2, &[".scratch/garden/evals/"]);
    committed(&w, 2, incident.at("13:07:55"));
    uncommitted(
        &w,
        2,
        &[".scratch/garden/evals/runs/baseline/F7a-1.grade.json"],
    );
    (w, incident)
}

#[test]
fn the_b2_stall_13_10_then_13_37_on_rung_2_then_13_45_stalled_on_rung_2_then_14_05_ok_and_code_0() {
    // from test/seam1/47-drill-replays.test.ts ("13:10, then 13:37 with the
    // 13:10 row recorded, then 13:45 STALLED rung 2, then 14:05 OK and back
    // to code 0").
    let (w, incident) = b2_world();
    incident.go(&w, "13:10");
    step_running(&w, 2);
    let r1310 = until_row(&w, "B2", "UNATTENDED-STEP");
    assert_row(&r1310, "B2", "ACT", "lane", "UNATTENDED-STEP");
    assert_eq!(r1310.row("B2").rung, Some(1));
    assert_reason(
        &r1310,
        "B2",
        "idle, and a command step of its own is running",
    );
    assert_eq!(r1310.row("B2").action.as_deref(), Some(WAKE_STEP));
    assert!(r1310.record.is_some());
    assert_eq!(r1310.code(), 1);
    record_printed(&w, &r1310);

    // Main recorded and woke it at 13:10; it stayed idle: the idle grace has
    // passed, so rung 2.
    incident.go(&w, "13:37");
    let r1337 = w.drill();
    assert_row(&r1337, "B2", "ACT", "lane", "UNATTENDED-STEP");
    assert_eq!(r1337.row("B2").rung, Some(2));
    assert!(r1337.record.is_some());

    // 13:45: the step was killed; with the 13:10 row on record, rung 2.
    incident.go(&w, "13:45");
    step_left(&w, 2, true);
    let r1345 = w.drill();
    assert_row(&r1345, "B2", "ACT", "lane", "STALLED");
    assert_eq!(r1345.row("B2").rung, Some(2));
    assert_reason(
        &r1345,
        "B2",
        "a step ended with it idle; 1 uncommitted: .scratch/garden/evals/runs/baseline/F7a-1.grade.json",
    );
    record_printed(&w, &r1345);

    // 14:05: main has woken it; it is in a turn.
    incident.go(&w, "14:05");
    show(&w, &lane_thread(2), TURN_SCENE, &[]);
    let r1405 = until_row(&w, "B2", "OK");
    assert_row(&r1405, "B2", "ok", "lane", "OK");
    assert_eq!(r1405.code(), 0);
    assert_eq!(
        r1405.record,
        Some(vec![format!(
            "RECORD agent-flow status --effort {EFFORT} --as main drill 0"
        )])
    );
}

#[test]
fn the_b2_stall_at_13_37_as_it_happened_main_never_drilled_so_rung_1_and_the_same_record() {
    // from test/seam1/47-drill-replays.test.ts ("13:37 as it happened: main
    // never drilled, so the same row on rung 1 and the same RECORD line").
    let (w, incident) = b2_world();
    incident.go(&w, "13:10");
    step_running(&w, 2);
    incident.go(&w, "13:37");
    let r = until_row(&w, "B2", "UNATTENDED-STEP");
    assert_eq!(r.row("B2").rung, Some(1));
    assert_eq!(r.row("B2").action.as_deref(), Some(WAKE_STEP));
    let rows = r.record_rows();
    assert_eq!(
        (&rows[0]["subject"], &rows[0]["diagnosis"], &rows[0]["rung"]),
        (&json!("B2"), &json!("UNATTENDED-STEP"), &json!(1)),
        "{rows}"
    );
}

#[test]
fn the_b2_stall_at_13_45_with_no_drill_record_stalled_on_rung_1_with_no_idle_grace_and_with_no_end_item_after_it()
 {
    // from test/seam1/47-drill-replays.test.ts ("13:45 with no drill record:
    // STALLED rung 1, killed by the memory reaper, no idle grace; its output
    // left out, still STALLED"): the step's end item read at once; with no
    // item for it, nothing running and nothing said, after the idle grace.
    let (w, incident) = b2_world();
    incident.go(&w, "13:10");
    step_running(&w, 2);
    until_row(&w, "B2", "UNATTENDED-STEP");
    incident.go(&w, "13:45");
    step_left(&w, 2, true);
    let r = w.drill();
    assert_row(&r, "B2", "ACT", "lane", "STALLED");
    assert_eq!(r.row("B2").rung, Some(1));
    assert_reason(&r, "B2", "a step ended with it idle");
    assert_eq!(r.code(), 1);

    let (gone, incident) = b2_world();
    incident.go(&gone, "13:10");
    step_running(&gone, 2);
    until_row(&gone, "B2", "UNATTENDED-STEP");
    incident.go(&gone, "13:45");
    step_left(&gone, 2, false);
    incident.go(&gone, "13:47");
    let g = gone.drill();
    assert_row(&g, "B2", "ACT", "lane", "STALLED");
    assert_eq!(g.row("B2").rung, Some(1));
    assert_reason(&g, "B2", "idle, nothing running and nothing said");
}

// ---------------------------------------------------------------------------
// The Claupit iOS incidents, replayed (Claude Code 2.1.319)

#[test]
fn a_lane_idle_41_min_with_3_uncommitted_files_b17_is_stalled_with_the_3_files() {
    // from test/seam1/47-drill-replays.test.ts ("a lane idle 41 min with 3
    // uncommitted files (B17): STALLED with the 3 files; its last step ended
    // unseen").
    let w = World::live();
    let incident = Incident::starting(&w, "11:30");
    lane_owning(&w, 17, &["ios/Blocks/"]);
    uncommitted(
        &w,
        17,
        &[
            "ios/Blocks/A.swift",
            "ios/Blocks/B.swift",
            "ios/Blocks/Mermaid.md",
        ],
    );
    incident.go(&w, "11:40");
    step_running(&w, 17);
    until_row(&w, "B17", "UNATTENDED-STEP");
    incident.go(&w, "11:40:30");
    step_left(&w, 17, true);
    incident.go(&w, "12:21:30");
    let r = w.drill();
    assert_row(&r, "B17", "ACT", "lane", "STALLED");
    assert_eq!(r.row("B17").rung, Some(1));
    assert_reason(
        &r,
        "B17",
        "a step ended with it idle; 3 uncommitted: ios/Blocks/A.swift, ios/Blocks/B.swift, ios/Blocks/Mermaid.md",
    );
}

#[test]
fn waiting_for_the_walk_run_b12_is_unattended_step_while_its_step_runs_and_stalled_once_it_ended() {
    // from test/seam1/47-drill-replays.test.ts ("'waiting for the walk run'
    // (B12): idle with the live step 13 min later is UNATTENDED-STEP, a
    // command moved to the background on its timeout; once it ended,
    // STALLED: a lane's word is not a step").
    let w = World::live();
    let incident = Incident::starting(&w, "12:00");
    w.lane(12);
    incident.go(&w, "13:26:53");
    let words = said(
        "Waiting for the walk run to finish",
        incident.at("13:26:53"),
    );
    show(
        &w,
        &lane_thread(12),
        STEP_SCENE,
        std::slice::from_ref(&words),
    );
    incident.go(&w, "13:39:53");
    let live = until_row(&w, "B12", "UNATTENDED-STEP");
    assert_row(&live, "B12", "ACT", "lane", "UNATTENDED-STEP");
    assert_eq!(live.row("B12").rung, Some(1));
    assert_eq!(live.row("B12").action.as_deref(), Some(WAKE_STEP));

    incident.go(&w, "14:30");
    show(
        &w,
        &lane_thread(12),
        STEP_SCENE,
        &[words.clone(), ("pendingBackgroundTasks", json!([]))],
    );
    until_reason(&w, "B12", "idle, nothing running");
    w.advance(1000);
    show(
        &w,
        &lane_thread(12),
        STEP_SCENE,
        &[words, ("pendingBackgroundTasks", json!([])), items(9)],
    );
    let ended = until_row(&w, "B12", "STALLED");
    assert_row(&ended, "B12", "ACT", "lane", "STALLED");
    assert_reason(&ended, "B12", "a step ended with it idle");
}

#[test]
fn two_lanes_accepted_and_held_at_the_barrier_b16_b18_are_accepted_unmerged() {
    // from test/seam1/47-drill-replays.test.ts ("two lanes accepted and held
    // at the barrier (B16, B18): ACCEPTED-UNMERGED, run the merge gate and
    // merge").
    let w = World::live();
    Incident::starting(&w, "12:00");
    for n in [16, 18] {
        w.lane(n);
        show(&w, &lane_thread(n), crate::drill_rows::IDLE_SCENE, &[]);
        w.state(&format!("build:{n:02}"), "ready");
        w.state(&format!("build:{n:02}"), "accepted");
    }
    let r = w.drill();
    for subject in ["B16", "B18"] {
        assert_row(&r, subject, "ACT", "lane", "ACCEPTED-UNMERGED");
        assert_eq!(
            r.row(subject).action.as_deref(),
            Some("run the merge gate and merge")
        );
    }
}

#[test]
fn three_tickets_with_merged_blockers_and_no_lane_b19_to_b21_owns_missing_then_dispatchable() {
    // from test/seam1/47-drill-replays.test.ts ("three tickets with merged
    // blockers and no lane (B19 to B21): OWNS-MISSING as recorded then;
    // DISPATCHABLE once their owned files are recorded and clear").
    let w = World::quiet();
    Incident::starting(&w, "12:40");
    w.build(16, &["ios/Chat/Cards/"], &[]);
    w.state("build:16", "merged");
    for n in [19, 20, 21] {
        w.build(n, &[], &[16]);
    }
    let then = w.drill();
    for subject in ["B19", "B20", "B21"] {
        assert_row(&then, subject, "ACT", "ticket", "OWNS-MISSING");
    }
    w.build(19, &["ios/Drafts/"], &[16]);
    w.build(20, &["ios/Terminal/"], &[16]);
    w.build(21, &["ios/Chat/Find/"], &[16]);
    let now = w.drill();
    for subject in ["B19", "B20", "B21"] {
        assert_row(&now, subject, "ACT", "ticket", "DISPATCHABLE");
    }
}

#[test]
fn six_lanes_whose_turn_died_on_an_api_error_and_sat_80_min_are_stalled_with_no_rung_at_every_drill()
 {
    // from test/seam1/47-drill-replays.test.ts ("six lanes whose turn died
    // on an API error and sat 80 min: STALLED, turn died on an API error, no
    // rung, the same at every later drill"): the recorded `api_error_400`.
    let w = World::live();
    let incident = Incident::starting(&w, "16:00");
    let lanes = [19, 20, 21, 23, 24, 28];
    for n in lanes {
        w.lane(n);
    }
    incident.go(&w, "16:10");
    for n in lanes {
        show(&w, &lane_thread(n), API_ERROR_SCENE, &[]);
    }
    until_row(&w, "B28", "STALLED");
    for moment in ["17:30", "17:45", "18:10"] {
        incident.go(&w, moment);
        let r = w.drill();
        for n in lanes {
            let subject = format!("B{n}");
            assert_row(&r, &subject, "ACT", "lane", "STALLED");
            assert_eq!(r.row(&subject).rung, None, "{moment}");
            assert_reason(&r, &subject, "its turn died on an API error");
        }
        if r.record.is_some() {
            record_printed(&w, &r);
        }
    }
}

#[test]
fn a_step_stopped_with_its_turn_ended_b23_is_not_running_and_not_a_cause_nothing_running_and_nothing_said()
 {
    // from test/seam1/47-drill-replays.test.ts ("a step stopped with
    // TaskStop is not running and not a cause (B23, its outputs ending
    // [killed]): nothing running and nothing said"): the step left the
    // thread's tasks and wrote nothing.
    let w = World::live();
    let incident = Incident::starting(&w, "16:00");
    w.lane(23);
    step_running(&w, 23);
    until_row(&w, "B23", "UNATTENDED-STEP");
    incident.go(&w, "20:07");
    step_left(&w, 23, false);
    incident.go(&w, "20:10");
    let r = w.drill();
    assert_row(&r, "B23", "ACT", "lane", "STALLED");
    assert_eq!(r.row("B23").rung, Some(1));
    assert_reason(&r, "B23", "idle, nothing running and nothing said");
}

#[test]
fn a_step_that_exited_cleanly_and_was_never_notified_b19_is_a_step_ended() {
    // from test/seam1/47-drill-replays.test.ts ("a step that exited cleanly
    // and was never notified (B19): step … ended (exit 0)"): a step its
    // turn left behind (not awaited), then its end item.
    let w = World::live();
    let incident = Incident::starting(&w, "13:00");
    w.lane(19);
    show(&w, &lane_thread(19), STEP_SCENE, &[step(false)]);
    until_row(&w, "B19", "UNATTENDED-STEP");
    incident.go(&w, "14:09");
    step_left(&w, 19, true);
    incident.go(&w, "14:10");
    let r = w.drill();
    assert_row(&r, "B19", "ACT", "lane", "STALLED");
    assert_reason(&r, "B19", "a step ended with it idle");
}

#[test]
fn a_lane_re_spawned_under_its_old_name_with_two_threads_b24_reads_the_recorded_threads() {
    // from test/seam1/47-drill-replays.test.ts ("a lane re-spawned under its
    // old name, with two transcripts (B24): the row reads the recorded agent
    // id's"): two threads in T3, the old one dead on an API error, the new
    // one in a turn; the row reads the thread the last attach recorded.
    for fresh in [true, false] {
        let w = World::live();
        Incident::starting(&w, "16:00");
        w.lane(24);
        let old = lane_thread(24);
        let new = "t-lane-24-again";
        show(&w, &old, API_ERROR_SCENE, &[]);
        show(&w, new, TURN_SCENE, &[]);
        if fresh {
            crate::drill_rows::detach(&w, "Lane-24");
            w.main(json!({
                "verb": "attach", "name": "Lane-24", "role": "lane", "ticket": "build:24",
                "thread": new,
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "harness": "claude-t3", "brief": "/home/b/drill/.scratch/e/LANE-24-BRIEF.md",
                "worktree": World::worktree(24), "branch": "feat/24", "base": "feat/e"
            }));
        }
        let expected = if fresh { "OK" } else { "STALLED" };
        let r = until_row(&w, "B24", expected);
        if fresh {
            assert_reason(&r, "B24", "in a turn");
        } else {
            assert_reason(&r, "B24", "its turn died on an API error");
        }
    }
}

#[test]
fn a_thread_row_holding_a_1_3_mb_message_is_read_no_unknown() {
    // from test/seam1/47-drill-replays.test.ts ("a transcript holding a
    // 1.3 MB record is parsed: no UNKNOWN"): the model's last message, 1.3 MB,
    // in the thread row T3 pushes.
    let w = World::live();
    let incident = Incident::starting(&w, "16:00");
    w.lane(29);
    let text = format!("QUESTION {}", "x".repeat(1_300_000));
    show(
        &w,
        &lane_thread(29),
        crate::drill_rows::IDLE_SCENE,
        &[said(&text, incident.at("16:00"))],
    );
    let r = until_row(&w, "B29", "AWAITING-MAIN");
    assert_row(&r, "B29", "ACT", "lane", "AWAITING-MAIN");
    assert_reason(&r, "B29", "its last message opens QUESTION");
}
