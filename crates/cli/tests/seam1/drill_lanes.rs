//! The lane table through the binary (ticket 54; ADR 0016, 0019, 0022,
//! 0030, 0033; DRL-5): the drill reads a lane's thread as T3 shows it and its
//! worktree as git names it, and says which of the things that look alike
//! is true. One world per row and per threshold edge, just under and just
//! over, on `drill_rows.rs`'s rows world: each thread a row recorded from a
//! real T3 0.1.15, with only the fields a case names changed (its run
//! state, its model's last message, its background steps, its item count,
//! its parent); each worktree the git fake's answer.
//!
//! Here: `AWAITING-MAIN`, `UNATTENDED-STEP`, every `STALLED` cause and the
//! idle grace, `QUIET` and the quiet time, `OVERRUN` and the step limit,
//! `OWNS-MISSING`, `STRAYED` and the steer grace, the ride-along rows, the
//! `UNKNOWN` cases, and the ladder for lanes. The replays are
//! `drill_replays.rs`'s.
//!
//! Ported from matt-board's `test/seam1/46-drill-lanes.test.ts`, without the
//! native-lane cases (ADR 0033: every lane is a Sub-session, read from its
//! T3 thread): a step's output file, its end line and the process holding
//! it (T3's `pendingBackgroundTasks` says a step runs, and an idle thread's
//! item count moving after its turn ended is a step's end, ticket 52); a
//! transcript's tail, its records and its size; a transcript found under a
//! session main's Mod speaks for, or split across a `/clear`; the fallbacks
//! with no linked Mod (main's tick, main's transcript, the cron tools: the
//! tick rows are retired, DRL-4); a real git worktree's ignored files and a
//! merge of its base (git is a fake here; `programs::git`'s own tests read
//! a real one). Nor a lane with no address on record: an `attach` of a lane
//! without its thread, worktree, branch and base is refused (OP-3), so git
//! failing in its worktree stands for its files not read.

use serde_json::{Value, json};

use agent_flow_compiler::drill::{QUIET_TIME, STEER_GRACE, STEP_LIMIT};

use crate::drill::{MIN, World};
use crate::drill_rows::{
    API_ERROR_SCENE, B1_HARD_STOP, IDLE, IDLE_SCENE, SEC, TURN_SCENE, assert_reason, assert_row,
    child_of, committed, items, lane_thread, record_printed, said, show, step, uncommitted,
    until_reason, until_row,
};
use crate::support::programs::Answer;

/// The quiet time, in milliseconds.
const QUIET: u64 = QUIET_TIME.0;
/// The step limit, in milliseconds.
const STEP: u64 = STEP_LIMIT.0;
/// The steer grace, in milliseconds.
const STEER: u64 = STEER_GRACE.0;

/// The wake's action.
const WAKE: &str = "wake it with the cause, its uncommitted files and its exact next step";
/// Rung 2's action on a row that is not `OFFLINE`.
const RESPAWN: &str =
    "stop it first, then re-spawn it from its brief, same name; recovery report first";

/// Lane `n`, working, T3 showing its thread as `scene` with `fields`; the
/// report once the drill reads it as `diagnosis`.
fn lane_seen(
    w: &World,
    n: u32,
    scene: &str,
    fields: &[(&str, Value)],
    diagnosis: &str,
) -> crate::drill::Report {
    w.lane(n);
    show(w, &lane_thread(n), scene, fields);
    until_row(w, &format!("B{n}"), diagnosis)
}

/// Git fails in lane `n`'s worktree: its owned files cannot be read.
fn git_fails(w: &World, n: u32) {
    w.git_answers(
        &World::worktree(n),
        &["log"],
        Answer::new(&[])
            .stderr("fatal: not a git repository\n")
            .exit(128),
    );
}

// ---------------------------------------------------------------------------
// Idle lanes

#[test]
fn awaiting_main_idle_its_last_message_opens_a_reply_word_and_main_has_sent_nothing_since() {
    // from test/seam1/46-drill-lanes.test.ts ("AWAITING-MAIN: idle, its last
    // message to main opens %s, and main has sent nothing since"): the
    // thread's last message is the model's, opening the word.
    for word in ["READY", "BLOCKED", "QUESTION"] {
        let w = World::live();
        let at = w.clock().now();
        let r = lane_seen(
            &w,
            1,
            IDLE_SCENE,
            &[said(&format!("{word} Lane-01"), at)],
            "AWAITING-MAIN",
        );
        assert_row(&r, "B1", "ACT", "lane", "AWAITING-MAIN");
        assert_eq!(
            r.row("B1").action.as_deref(),
            Some("read its last message and reply now")
        );
        assert_reason(
            &r,
            "B1",
            &format!("idle; its last message opens {word}, and main has sent it nothing since"),
        );
        // Main answered, the lane said something else and ended its turn:
        // nothing is owed, so it is stalled.
        w.advance(SEC);
        show(
            &w,
            &lane_thread(1),
            IDLE_SCENE,
            &[said("Lane-01: done with that", w.clock().now()), items(12)],
        );
        until_row(&w, "B1", "STALLED");
    }
}

#[test]
fn the_tickets_state_is_read_before_liveness_a_ready_on_a_ready_ticket_is_ready_unreviewed() {
    // from test/seam1/46-drill-lanes.test.ts ("ticket state is checked
    // before liveness: a READY on a ready ticket is READY-UNREVIEWED; one
    // main never recorded is AWAITING-MAIN").
    let w = World::live();
    let at = w.clock().now();
    w.lane(1);
    w.state("build:01", "ready");
    show(
        &w,
        &lane_thread(1),
        IDLE_SCENE,
        &[said("READY Lane-01", at)],
    );
    w.lane(2);
    show(
        &w,
        &lane_thread(2),
        IDLE_SCENE,
        &[said("READY Lane-02", at)],
    );
    let r = until_row(&w, "B2", "AWAITING-MAIN");
    assert_row(&r, "B1", "ACT", "lane", "READY-UNREVIEWED");
}

#[test]
fn unattended_step_idle_with_a_step_of_its_own_running_left_behind_or_awaited() {
    // from test/seam1/46-drill-lanes.test.ts ("UNATTENDED-STEP: idle, a step
    // of its own is running …; a step moved to the background on its
    // timeout counts"): T3's background task, left behind as the turn ended
    // (`completed`) or awaited by it (`waiting`).
    for awaited in [false, true] {
        let w = World::live();
        let r = lane_seen(&w, 1, IDLE_SCENE, &[step(awaited)], "UNATTENDED-STEP");
        assert_row(&r, "B1", "ACT", "lane", "UNATTENDED-STEP");
        assert_eq!(r.row("B1").rung, Some(1), "awaited {awaited}");
        assert_reason(&r, "B1", "idle, and a command step of its own is running");
        assert_eq!(
            r.row("B1").action.as_deref(),
            Some("wake: \"wait on your step inside your turn\"")
        );
        assert_eq!(r.code(), 1);
    }
}

#[test]
fn stalled_the_turn_died_on_an_api_error_with_no_idle_grace_and_no_rung_the_same_at_every_later_drill()
 {
    // from test/seam1/46-drill-lanes.test.ts ("STALLED: the turn died on an
    // API error, with no idle grace and no rung, the same at every later
    // drill"): the recorded `api_error_400`, and the 429 usage limit.
    for scene in [API_ERROR_SCENE, "synthetic-failed-usage-limit"] {
        let w = World::live();
        let first = lane_seen(&w, 1, scene, &[], "STALLED");
        assert_row(&first, "B1", "ACT", "lane", "STALLED");
        assert_eq!(first.row("B1").rung, None, "{scene}");
        assert_reason(&first, "B1", "its turn died on an API error");
        assert_eq!(first.row("B1").action.as_deref(), Some(WAKE));
        record_printed(&w, &first);
        for later in [IDLE, crate::drill_rows::GRACE, 30 * MIN] {
            w.advance(later);
            let r = w.drill();
            assert_row(&r, "B1", "ACT", "lane", "STALLED");
            assert_eq!(r.row("B1").rung, None, "{scene}: {:?}", r.outcome.out);
            record_printed(&w, &r);
        }
    }
}

#[test]
fn a_lane_owed_a_reply_whose_turn_then_died_on_an_api_error_is_stalled_on_the_api_error() {
    // from test/seam1/46-drill-lanes.test.ts ("a lane owed a reply whose
    // turn then died on an API error is AWAITING-MAIN: main's reply wakes
    // it"), re-expressed by the spec's liveness table (its row "failed on an
    // API error … with no later run → STALLED, cause API error") and ADR
    // 0019's AWAITING-MAIN row, which needs the thread idle: a failed thread
    // is not idle, whatever its last message; the wake is main's message all
    // the same.
    let w = World::live();
    let at = w.clock().now();
    let r = lane_seen(
        &w,
        1,
        API_ERROR_SCENE,
        &[said("QUESTION which file?", at)],
        "STALLED",
    );
    assert_reason(&r, "B1", "its turn died on an API error");
    assert_eq!(r.row("B1").rung, None);
    assert_eq!(r.row("B1").action.as_deref(), Some(WAKE));
}

#[test]
fn stalled_a_step_ended_with_it_idle_with_no_idle_grace() {
    // from test/seam1/46-drill-lanes.test.ts ("STALLED, a step %s: no idle
    // grace" and "its most recent step, notified …, and nothing said to main
    // since: ended, no idle grace"): its step left the thread's background
    // tasks, and the item count moved after its turn ended.
    let w = World::live();
    lane_seen(&w, 1, IDLE_SCENE, &[step(false)], "UNATTENDED-STEP");
    w.advance(SEC);
    show(&w, &lane_thread(1), IDLE_SCENE, &[items(10)]);
    let r = until_row(&w, "B1", "STALLED");
    assert_row(&r, "B1", "ACT", "lane", "STALLED");
    assert_eq!(r.row("B1").rung, Some(1));
    assert_reason(&r, "B1", "a step ended with it idle");
    assert_eq!(r.row("B1").action.as_deref(), Some(WAKE));
}

#[test]
fn stalled_nothing_running_and_nothing_said_waits_out_the_idle_grace_just_under_and_just_over() {
    // from test/seam1/46-drill-lanes.test.ts ("a notified step the lane
    // reported on since, and a step stopped with TaskStop, are not causes:
    // nothing running and nothing said waits out the idle grace"): a turn
    // that ended with no step left and no reply word. A step that ended
    // and was reported on inside the turn wrote its items before the turn
    // ended, so nothing moved since: not a cause.
    let w = World::live();
    let under = lane_seen(&w, 1, IDLE_SCENE, &[], "OK");
    assert_reason(&under, "B1", "idle, nothing running, within the idle grace");
    w.advance(IDLE - SEC);
    assert_row(&w.drill(), "B1", "ok", "lane", "OK");
    w.advance(SEC);
    let over = w.drill();
    assert_row(&over, "B1", "ACT", "lane", "STALLED");
    assert_eq!(over.row("B1").rung, Some(1));
    assert_reason(&over, "B1", "idle, nothing running and nothing said");
}

#[test]
fn stalled_lists_its_uncommitted_files_in_its_reason() {
    // from test/seam1/46-drill-lanes.test.ts ("STALLED lists its uncommitted
    // files in its reason").
    let w = World::live();
    w.lane(1);
    w.build(1, &["src/"], &[]);
    uncommitted(&w, 1, &["src/a.rs", "src/b.rs", "src/c.rs"]);
    show(&w, &lane_thread(1), API_ERROR_SCENE, &[]);
    let r = until_row(&w, "B1", "STALLED");
    assert_reason(
        &r,
        "B1",
        "its turn died on an API error; 3 uncommitted: src/a.rs, src/b.rs, src/c.rs",
    );
}

// ---------------------------------------------------------------------------
// Lanes in a turn

#[test]
fn quiet_nothing_written_for_the_quiet_time_just_under_and_just_over_and_a_helper_running_is_not_quiet()
 {
    // from test/seam1/46-drill-lanes.test.ts ("QUIET: nothing written for
    // the quiet time, just under and just over; a helper running is not
    // quiet"): a helper is a child thread of the lane's, in a turn.
    let w = World::live();
    lane_seen(&w, 1, TURN_SCENE, &[], "OK");
    w.advance(QUIET - SEC);
    assert_row(&w.drill(), "B1", "ok", "lane", "OK");
    w.advance(SEC);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "QUIET");
    assert_eq!(r.row("B1").rung, Some(1));
    assert_eq!(r.row("B1").action.as_deref(), Some("probe it in one line"));
    assert_reason(
        &r,
        "B1",
        "in a turn, nothing running, nothing written for the quiet time",
    );
    show(&w, "t-helper-1", TURN_SCENE, &[child_of(&lane_thread(1))]);
    let helped = until_row(&w, "B1", "OK");
    assert_reason(&helped, "B1", "in a turn, a helper running");
}

#[test]
fn overrun_a_step_past_the_step_limit_is_a_question_and_after_main_asks_ok_until_a_further_step_limit()
 {
    // from test/seam1/46-drill-lanes.test.ts ("OVERRUN: a step past the step
    // limit is a question; after main asks, OK until a further step limit").
    let w = World::live();
    let seen = lane_seen(&w, 1, TURN_SCENE, &[step(true)], "OK");
    assert_reason(&seen, "B1", "in a turn, a step running");
    w.advance(STEP - SEC);
    // A step running keeps the lane from QUIET, however long nothing is written.
    assert_row(&w.drill(), "B1", "ok", "lane", "OK");
    w.advance(SEC);
    let asked = w.drill();
    assert_row(&asked, "B1", "ACT", "lane", "OVERRUN");
    assert_eq!(asked.row("B1").rung, None);
    assert_eq!(
        asked.row("B1").action.as_deref(),
        Some("ask: is your step hung, or fine?")
    );
    assert_reason(
        &asked,
        "B1",
        "in a turn, a command step has run past the step limit",
    );
    record_printed(&w, &asked);
    w.advance(STEP - SEC);
    let fine = w.drill();
    assert_row(&fine, "B1", "ok", "lane", "OK");
    assert_reason(&fine, "B1", "in a turn, a step running");
    record_printed(&w, &fine);
    w.advance(SEC);
    let again = w.drill();
    assert_row(&again, "B1", "ACT", "lane", "OVERRUN");
    assert_eq!(again.row("B1").rung, None);
}

#[test]
fn owns_missing_in_a_turn_nothing_else_wrong_its_ticket_has_no_owned_files_and_needs_no_git() {
    // from test/seam1/46-drill-lanes.test.ts ("OWNS-MISSING: in a turn,
    // nothing else wrong, its ticket has no owned files" and "OWNS-MISSING
    // needs no git: a lane with no owned files and no address on record is
    // still OWNS-MISSING"): a lane is always attached with its address
    // (OP-3), so git failing in its worktree stands for git not read.
    let w = World::live();
    for n in [1, 2] {
        w.lane(n);
        w.build(n, &[], &[]);
        show(&w, &lane_thread(n), TURN_SCENE, &[]);
    }
    git_fails(&w, 2);
    let r = w.drill_until("both lanes read", |r| {
        ["B1", "B2"]
            .iter()
            .all(|s| r.find(s).is_some_and(|row| row.diagnosis == "OWNS-MISSING"))
    });
    for subject in ["B1", "B2"] {
        assert_row(&r, subject, "ACT", "lane", "OWNS-MISSING");
        assert_reason(&r, subject, "in a turn, and its ticket has no owned files");
        assert_eq!(
            r.row(subject).action.as_deref(),
            Some(
                "add the ticket's **Owns:** lines, from the lane's branch and uncommitted files, and record it again"
            )
        );
    }
}

#[test]
fn strayed_a_changed_path_outside_its_owned_files_a_rename_under_both_names_and_the_record_carries_them()
 {
    // from test/seam1/46-drill-lanes.test.ts ("STRAYED: a changed path
    // outside its owned files (overlap exact), a rename under both names"):
    // its branch's diff and its untracked file, as git names them.
    let w = World::live();
    w.lane(1);
    w.build(1, &["src/", "docs/a.md"], &[]);
    w.git_answers(
        &World::worktree(1),
        &["diff"],
        Answer::new(&[]).stdout(
            "M\u{0}src/x.rs\u{0}M\u{0}docs/a.md\u{0}R100\u{0}docs/old.md\u{0}docs/new.md\u{0}",
        ),
    );
    uncommitted(&w, 1, &["docs/a.md.bak"]);
    show(&w, &lane_thread(1), TURN_SCENE, &[]);
    let r = until_row(&w, "B1", "STRAYED");
    assert_row(&r, "B1", "ACT", "lane", "STRAYED");
    assert_eq!(r.row("B1").rung, Some(1));
    assert_reason(
        &r,
        "B1",
        "in a turn, with stray paths: docs/a.md.bak, docs/new.md, docs/old.md",
    );
    for owned in ["src/x.rs", "docs/a.md,"] {
        assert!(!r.row("B1").reason.contains(owned), "{:?}", r.row("B1"));
    }
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some(
            "steer it: name each stray path and the ticket that owns it; undo it, or send QUESTION saying why you need it"
        )
    );
    assert_eq!(
        r.record_rows()[0]["strays"],
        json!(["docs/a.md.bak", "docs/new.md", "docs/old.md"])
    );
}

#[test]
fn the_steer_grace_steered_paths_ask_nothing_for_30_min_then_rung_2_and_a_new_stray_path_asks_at_once()
 {
    // from test/seam1/46-drill-lanes.test.ts ("the steer grace: steered
    // paths ask nothing for 30 min, then rung 2; a path that turns stray
    // after the steer asks at once").
    // The lane's item count last moved at `seen`; main steers a minute
    // later, so the steer grace ends a minute after the quiet time would.
    let w = World::live();
    uncommitted(&w, 1, &["web/stray.rs"]);
    lane_seen(&w, 1, TURN_SCENE, &[], "STRAYED");
    let seen = w.clock().now();
    w.advance(MIN);
    let steer = w.drill();
    assert_row(&steer, "B1", "ACT", "lane", "STRAYED");
    assert_eq!(steer.row("B1").rung, Some(1));
    record_printed(&w, &steer);
    // It keeps writing just before the quiet time: past the quiet time from
    // `seen`, the drill reads it OK only if it read the new item count (with
    // the push ignored it is QUIET, and the wait fails).
    w.clock().set(seen + QUIET - SEC);
    show(&w, &lane_thread(1), TURN_SCENE, &[items(3)]);
    w.clock().set(seen + QUIET + SEC);
    let steered = until_reason(&w, "B1", "stray: web/stray.rs, steered");
    assert_row(&steered, "B1", "ok", "lane", "OK");
    // A new stray path asks at once, still on rung 1 (inside the steer's grace).
    uncommitted(&w, 1, &["web/second.rs", "web/stray.rs"]);
    let fresh = w.drill();
    assert_row(&fresh, "B1", "ACT", "lane", "STRAYED");
    assert_eq!(fresh.row("B1").rung, Some(1));
    // It undid the new one; the steer's grace has passed: rung 2.
    uncommitted(&w, 1, &["web/stray.rs"]);
    w.clock().set(seen + MIN + STEER);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "STRAYED");
    assert_eq!(r.row("B1").rung, Some(2), "{:?}", r.outcome.out);
    assert_eq!(r.row("B1").action.as_deref(), Some(RESPAWN));
}

// ---------------------------------------------------------------------------
// Stray paths ride along on every earlier row

#[test]
fn each_earlier_row_lists_its_stray_paths_its_action_covers_them_and_its_record_carries_them() {
    // from test/seam1/46-drill-lanes.test.ts ("each earlier row lists its
    // stray paths in its reason, its action covers them, and its record
    // carries them").
    let w = World::live();
    let at = w.clock().now();
    for n in 1..=6 {
        w.lane(n);
        uncommitted(&w, n, &["web/stray.rs"]);
    }
    w.state("build:02", "ready");
    w.state("build:03", "ready");
    w.state("build:03", "accepted");
    w.state("build:06", "blocked");
    show(&w, &lane_thread(1), API_ERROR_SCENE, &[]);
    show(&w, &lane_thread(2), IDLE_SCENE, &[]);
    show(&w, &lane_thread(3), IDLE_SCENE, &[]);
    show(
        &w,
        &lane_thread(4),
        IDLE_SCENE,
        &[said("QUESTION Lane-04", at)],
    );
    show(&w, &lane_thread(5), TURN_SCENE, &[]);
    show(&w, &lane_thread(6), IDLE_SCENE, &[]);
    until_row(&w, "B5", "STRAYED");
    w.advance(QUIET);
    let r = w.drill();
    let expected = [
        ("B1", "STALLED", "the wake carries the steer"),
        (
            "B2",
            "READY-UNREVIEWED",
            "never accept it with a stray path: reject it, or first add the path to its owned files",
        ),
        (
            "B3",
            "ACCEPTED-UNMERGED",
            "the merge gate refuses a stray path",
        ),
        ("B4", "AWAITING-MAIN", "the reply carries the steer"),
        ("B5", "QUIET", "the probe carries the steer"),
        ("B6", "BLOCKED", "the reply carries the steer"),
    ];
    for (subject, diagnosis, covers) in expected {
        assert_row(&r, subject, "ACT", "lane", diagnosis);
        assert_reason(&r, subject, "stray: web/stray.rs");
        let action = r.row(subject).action.clone().unwrap_or_default();
        assert!(
            action.ends_with(&format!("; {covers}")),
            "{subject}: {action}"
        );
    }
    let rows = r.record_rows();
    let b1 = rows
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["subject"] == "B1"))
        .cloned()
        .expect("B1 recorded");
    assert_eq!(b1["strays"], json!(["web/stray.rs"]));
}

#[test]
fn a_lane_with_no_owned_files_rides_along_the_same_way_and_one_whose_files_cannot_be_read_says_not_checked()
 {
    // from test/seam1/46-drill-lanes.test.ts ("a ticket with a lane and no
    // owned files rides along the same way; STRAYED is its own row only when
    // the lane is otherwise fine" and "an earlier row of a lane whose files
    // cannot be read says 'owned files not checked'").
    let w = World::live();
    w.lane(1);
    w.build(1, &[], &[]);
    show(&w, &lane_thread(1), API_ERROR_SCENE, &[]);
    w.lane(2);
    git_fails(&w, 2);
    show(&w, &lane_thread(2), API_ERROR_SCENE, &[]);
    let r = w.drill_until("both lanes stalled", |r| {
        ["B1", "B2"]
            .iter()
            .all(|s| r.find(s).is_some_and(|row| row.diagnosis == "STALLED"))
    });
    assert_reason(&r, "B1", ", the ticket has no owned files");
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some(&*format!("{WAKE}; first add the ticket's **Owns:** lines"))
    );
    assert_reason(&r, "B2", ", owned files not checked");
}

// ---------------------------------------------------------------------------
// UNKNOWN

#[test]
fn unknown_a_thread_failed_for_a_cause_t3_does_not_give_and_the_reports_other_rows_are_decided() {
    // from test/seam1/46-drill-lanes.test.ts ("a condition that cannot be
    // decided: the source that failed names itself; the report's other rows
    // are decided"): a failure T3 does not classify, in place of a
    // transcript that cannot be read.
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), "synthetic-failed-unknown", &[]);
    w.lane(2);
    show(&w, &lane_thread(2), TURN_SCENE, &[]);
    let r = w.drill_until("both lanes read", |r| {
        r.find("B1").is_some_and(|b1| b1.diagnosis == "UNKNOWN")
            && r.find("B2").is_some_and(|b2| b2.diagnosis == "OK")
    });
    assert_row(&r, "B1", "ASK", "lane", "UNKNOWN");
    assert_reason(
        &r,
        "B1",
        "lane Lane-01's thread failed for a cause T3 does not give",
    );
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("ask it directly, in one line: what are you doing, and what is running?")
    );
    assert_eq!(r.code(), 2);
}

#[test]
fn unknown_the_lane_would_be_ok_and_git_cannot_read_its_files() {
    // from test/seam1/46-drill-lanes.test.ts ("the lane would be OK and its
    // files cannot be read: no address on record (attach it again), or git
    // fails (ask it)"): git fails. A lane with no address on record is
    // refused at its attach (OP-3), so that half is not ported.
    let w = World::live();
    w.lane(1);
    git_fails(&w, 1);
    show(&w, &lane_thread(1), TURN_SCENE, &[]);
    let r = until_row(&w, "B1", "UNKNOWN");
    assert_row(&r, "B1", "ASK", "lane", "UNKNOWN");
    assert_reason(
        &r,
        "B1",
        "lane Lane-01, and its owned files cannot be read: git",
    );
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("ask it directly, in one line: what are you doing, and what is running?")
    );
}

#[test]
fn the_drills_git_takes_no_optional_lock_on_any_lane() {
    // from test/seam1/46-drill-lanes.test.ts ("the drill writes into no
    // harness file and no worktree: its git takes no optional lock, so a
    // stale index is never rewritten"): every git call the drill makes.
    let w = World::quiet();
    for n in 1..=3 {
        w.lane(n);
    }
    w.drill();
    let calls = w.git().calls();
    assert_eq!(calls.len(), 9, "three calls per lane: {calls:?}");
    assert!(
        calls.iter().all(|c| c[2] == "--no-optional-locks"),
        "{calls:?}"
    );
}

// ---------------------------------------------------------------------------
// The ladder for lanes, on the test clock

#[test]
fn stalled_unattended_step_quiet_and_strayed_climb_rungs_1_2_and_3_from_mains_drill_records() {
    // from test/seam1/46-drill-lanes.test.ts ("%s: rungs 1, 2 and 3 from
    // main's drill records"): each rung's grace from the record that first
    // carried the rung below, its RECORD block run as printed; rung 3 after
    // a re-spawn waits the spawn grace, or the steer grace after a STRAYED
    // re-spawn (its brief names the paths). The stall is the silent one: a
    // turn that died on an API error never climbs.
    for diagnosis in ["STALLED", "UNATTENDED-STEP", "QUIET", "STRAYED"] {
        let w = World::live();
        let mut written = 9;
        // A lane in a turn that keeps writing is never QUIET.
        let keep_writing = |written: &mut u32| {
            if diagnosis == "STRAYED" {
                *written += 1;
                show(&w, &lane_thread(1), TURN_SCENE, &[items(*written)]);
                w.drill_until("its writing read", |r| {
                    r.find("B1").is_some_and(|b1| b1.diagnosis != "QUIET")
                });
            }
        };
        let grace = match diagnosis {
            "STALLED" => {
                lane_seen(&w, 1, IDLE_SCENE, &[], "OK");
                w.advance(IDLE);
                IDLE
            }
            "UNATTENDED-STEP" => {
                lane_seen(&w, 1, IDLE_SCENE, &[step(false)], diagnosis);
                IDLE
            }
            "QUIET" => {
                lane_seen(&w, 1, TURN_SCENE, &[], "OK");
                w.advance(QUIET);
                IDLE
            }
            _ => {
                uncommitted(&w, 1, &["web/stray.rs"]);
                lane_seen(&w, 1, TURN_SCENE, &[], diagnosis);
                STEER
            }
        };
        let one = w.drill();
        assert_row(&one, "B1", "ACT", "lane", diagnosis);
        assert_eq!(one.row("B1").rung, Some(1), "{diagnosis}");
        record_printed(&w, &one);
        w.advance(grace);
        keep_writing(&mut written);
        let two = w.drill();
        assert_row(&two, "B1", "ACT", "lane", diagnosis);
        assert_eq!(
            two.row("B1").rung,
            Some(2),
            "{diagnosis}: {:?}",
            two.outcome.out
        );
        assert_eq!(
            two.row("B1").action.as_deref(),
            Some(RESPAWN),
            "{diagnosis}"
        );
        record_printed(&w, &two);
        // A re-spawn's brief names the stray paths: a steer, which holds
        // the next rung for the steer grace; any other, the spawn grace.
        let third = if diagnosis == "STRAYED" {
            STEER
        } else {
            crate::drill_rows::GRACE
        };
        w.advance(third - SEC);
        keep_writing(&mut written);
        let under = w.drill();
        if diagnosis == "STRAYED" {
            assert_row(&under, "B1", "ok", "lane", "OK");
            assert_reason(&under, "B1", "stray: web/stray.rs, steered");
        } else {
            assert_eq!(under.row("B1").rung, Some(2), "{diagnosis}");
        }
        w.advance(SEC);
        let three = w.drill();
        assert_row(&three, "B1", "ACT", "lane", diagnosis);
        assert_eq!(three.row("B1").rung, Some(3), "{diagnosis}");
        assert_eq!(three.row("B1").action.as_deref(), Some(B1_HARD_STOP));
    }
}

#[test]
fn a_commit_on_its_branch_restarts_the_ladder_and_a_message_with_another_first_word_does_not() {
    // from test/seam1/46-drill-lanes.test.ts ("a commit on its branch, or a
    // READY, BLOCKED or QUESTION to main, restarts the ladder; a message with
    // another first word does not"). An idle lane whose last message opens a
    // reply word is owed a reply (`AWAITING-MAIN`), so the reply word's
    // restart shows on a row in a turn: the next case.
    for restart in ["commit", "other"] {
        let w = World::live();
        lane_seen(&w, 1, IDLE_SCENE, &[], "OK");
        w.advance(IDLE);
        let one = w.drill();
        assert_row(&one, "B1", "ACT", "lane", "STALLED");
        assert_eq!(one.row("B1").rung, Some(1));
        record_printed(&w, &one);
        w.advance(IDLE);
        if restart == "commit" {
            committed(&w, 1, w.clock().now());
        } else {
            show(
                &w,
                &lane_thread(1),
                IDLE_SCENE,
                &[said("Lane-01: still on it", w.clock().now()), items(10)],
            );
            w.drill_until("the message read", |r| {
                r.find("B1")
                    .is_some_and(|b1| b1.reason.contains("a step ended with it idle"))
            });
        }
        w.advance(IDLE);
        let r = w.drill();
        assert_row(&r, "B1", "ACT", "lane", "STALLED");
        let rung = if restart == "commit" { 1 } else { 2 };
        assert_eq!(
            r.row("B1").rung,
            Some(rung),
            "{restart}: {:?}",
            r.outcome.out
        );
    }
}

#[test]
fn strayed_a_commit_elsewhere_does_not_restart_it_and_a_question_does() {
    // from test/seam1/46-drill-lanes.test.ts ("STRAYED: a commit elsewhere
    // does not restart it; a QUESTION does").
    for restart in ["commit", "QUESTION"] {
        let w = World::live();
        uncommitted(&w, 1, &["web/stray.rs"]);
        let one = lane_seen(&w, 1, TURN_SCENE, &[], "STRAYED");
        assert_eq!(one.row("B1").rung, Some(1));
        record_printed(&w, &one);
        w.advance(STEER);
        let now = w.clock().now();
        if restart == "commit" {
            committed(&w, 1, now);
            show(&w, &lane_thread(1), TURN_SCENE, &[items(5)]);
        } else {
            show(
                &w,
                &lane_thread(1),
                TURN_SCENE,
                &[said("QUESTION may I keep web/stray.rs?", now), items(5)],
            );
        }
        let rung = if restart == "commit" { 2 } else { 1 };
        let r = w.drill_until(&format!("rung {rung}"), |r| {
            r.find("B1")
                .is_some_and(|b1| b1.diagnosis == "STRAYED" && b1.rung == Some(rung))
        });
        assert_row(&r, "B1", "ACT", "lane", "STRAYED");
    }
}
