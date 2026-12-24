//! The live watch (ticket 63; spec "The watchdog"; ADR 0016, 0019, 0020,
//! 0030): the daemon's watchdog runs the drill itself, on a T3 push, a file
//! event and its named deadlines, and the model carries its rows. Read
//! where Bernardo reads them (the `effort` route), where main reads them
//! (`agent-flow drill`, `show`, `eta`), and the daemon's work from its
//! `watchdog: passed` lines and the git fake's calls, counted; a negative counts up to a
//! barrier pass (`Board::barrier`), never a timer. The board and its worlds are `fixture_worlds.rs`'s.
//!
//! Ported from matt-board's `test/seam1/49-live-watch.test.ts`. "The
//! watch's kept file is its own background state" (matt-board's fixture
//! `snapshot` left it out) is ported as the watchdog's own write of its
//! kept state running no pass, in
//! `a_t3_change_runs_a_pass_at_once_and_a_request_or_the_watchdogs_own_write_runs_none`.
//!
//! Not ported:
//! - "with the Mod's cron flags off the tick rows are skipped ... with the
//!   turn flag off, turn state unknown": the watch tick and the Mod
//!   retired (ADR 0030).
//! - "the B2 stall, replayed on the Board": a transcript, and a step the
//!   memory reaper killed, which T3's thread state does not show
//!   (`drill_replays.rs` replays recorded T3 frames through the verb; the
//!   two since times are `both_since_times_survive_...` here).
//! - "/proc is scanned only while a step has no end trailer", and the
//!   transcript and `/proc` halves of "across passes with nothing
//!   changed": transcripts (T3's thread state replaced them).
//! - "an unparseable transcript gives its lane an UNKNOWN row":
//!   transcripts (the T3 form, a thread failed for a cause T3 does not
//!   give, is `watchdog.rs`'s
//!   `an_unknown_row_rings_main_as_any_row_asking_for_an_action`).

use std::time::Duration;

use agent_flow_schema::vocab::{EffortId, EpochMs, HttpsUrl};
use agent_flow_store::pr_fact::record_merged;
use serde_json::{Value, json};

use crate::drill::Report;
use crate::fixture_worlds::{Board, GRACE, IDLE, TURN, diagnoses, node, row};

/// Writes `effort`, main on `main`, with build:0`n` worked on by a lane
/// whose thread is in a turn (`OK` while its worktree reads calm).
fn working_lane(board: &Board, effort: &str, main: &str, n: u32) {
    let ticket = format!("build:{n:02}");
    let thread = format!("{main}-lane-{n}");
    board.show(&thread, TURN);
    board.write(
        effort,
        "main",
        json!({
            "verb": "ticket", "path": format!("/home/b/issues/{n:02}-t.md"), "id": ticket,
            "title": format!("Ticket {n}"), "type": null, "blockers": [],
            "owns": [format!("src/{n}.rs")]
        }),
    );
    board.write(
        effort,
        "main",
        json!({ "verb": "state", "ticket": ticket, "state": "working" }),
    );
    board.write(
        effort,
        "main",
        json!({
            "verb": "attach", "name": format!("lane-{n}"), "role": "lane", "ticket": ticket,
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "thread": thread,
            "brief": format!("/home/b/briefs/lane-{n}.md"),
            "worktree": worktree(effort, n), "branch": format!("feat/{effort}-{n}"), "base": "main"
        }),
    );
}

/// Lane `n`'s worktree in `effort`.
fn worktree(effort: &str, n: u32) -> String {
    format!("/home/b/wt/{effort}-{n}")
}

/// A row as the verb prints it: subject, diagnosis, rung, reason, action.
type RowWords = (String, String, Option<u8>, String, Option<String>);

/// Each drill row on the model as the verb prints it: subject (the node's
/// label, `main` for the effort's own), diagnosis, rung, reason, action.
fn model_rows(model: &Value) -> Vec<RowWords> {
    let mut rows: Vec<_> = model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| !n["drill"].is_null())
        .map(|n| {
            let r = &n["drill"];
            let subject = if n["type"] == "main" {
                "main".to_owned()
            } else {
                n["label"].as_str().expect("a label").to_owned()
            };
            (
                subject,
                r["diagnosis"].as_str().expect("a diagnosis").to_owned(),
                r["rung"].as_u64().map(|x| u8::try_from(x).expect("a rung")),
                r["reason"].as_str().expect("a reason").to_owned(),
                r["action"].as_str().map(str::to_owned),
            )
        })
        .collect();
    rows.sort();
    rows
}

/// The verb's rows, as [`model_rows`].
fn report_rows(report: &Report) -> Vec<RowWords> {
    let mut rows: Vec<_> = report
        .rows
        .iter()
        .map(|r| {
            (
                r.subject.clone(),
                r.diagnosis.clone(),
                r.rung,
                r.reason.clone(),
                r.action.clone(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn the_served_model_carries_the_rows_agent_flow_drill_prints_row_for_row() {
    // from test/seam1/49-live-watch.test.ts: "the model the API serves
    // carries the real rows, equal row for row to what `matt-board drill`
    // prints"
    let board = Board::running();
    let (effort, main) = ("real-2026-12-13", "t-real-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    // The clock has not moved since the pass: every age is the same.
    let report = Report::of(board.run(&["drill", effort]));
    assert_eq!(
        model_rows(&model),
        report_rows(&report),
        "{:?}",
        report.outcome
    );
    assert_eq!(row(&model, "build:01")["diagnosis"], "READY-UNREVIEWED");
}

#[test]
fn while_main_is_down_the_model_carries_no_row_and_its_rows_return_when_main_links_again() {
    // from test/seam1/49-live-watch.test.ts: "while main is not linked the
    // model carries no diagnosis and no chip row; when main links again the
    // rows return within one pass"
    let board = Board::running();
    let (effort, main) = ("relink-2026-12-13", "t-relink-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    board.until_laid(effort);
    board.after(effort, "main=down", || board.archive(main));
    let down = board.model(effort);
    assert_eq!(diagnoses(&down), Vec::<(String, String)>::new());
    assert_eq!(down["mainLine"], Value::Null);
    // A pass while down (a lane's thread moves) shows nothing.
    board.advance(Duration::from_secs(60));
    board.after(effort, "main=down", || {
        board.show(&format!("{main}-lane-1"), TURN);
    });
    assert_eq!(
        diagnoses(&board.model(effort)),
        Vec::<(String, String)>::new()
    );
    // Main links again: one pass, and the rows are back.
    board.after(effort, "main=idle", || board.show(main, IDLE));
    let back = board.model(effort);
    assert_eq!(diagnoses(&back).len(), 5, "{}", back["nodes"]);
    assert!(!back["mainLine"].is_null());
}

#[test]
fn a_t3_change_runs_a_pass_at_once_and_a_request_or_the_watchdogs_own_write_runs_none() {
    // from test/seam1/49-live-watch.test.ts: "a link change in a watched
    // effort runs a pass at once, before the next interval; a request for
    // its model runs none", and "the watch's kept file is its own
    // background state" (its write wakes no pass)
    let board = Board::running();
    let (effort, main) = ("once-2026-12-13", "t-once-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    board.until_laid(effort);
    board.barrier();
    // With no clock move, T3 shows main in a turn: a pass, at once.
    board.after(effort, "main=busy", || board.show(main, TURN));
    let model = board.until(effort, "main in a turn", |m| {
        m["mainLine"]["turn"]["state"] == "in-turn"
    });
    assert_eq!(diagnoses(&model).len(), 5);
    // A pass that changes what the watchdog keeps (a new row starts
    // asking) writes the kept state; that write runs no pass of its own:
    // up to a barrier, only the barrier's pass is added.
    let kept = board.fixture.instance().watchdog_state();
    let before = std::fs::read_to_string(&kept).expect("the kept state");
    board.after(effort, "asking=5", || {
        board.write(
            effort,
            "main",
            json!({
                "verb": "ticket", "path": "/home/b/issues/05-t.md", "id": "build:05",
                "title": "Ticket 5", "type": null, "blockers": [], "owns": ["src/5.rs"]
            }),
        );
    });
    let after = std::fs::read_to_string(&kept).expect("the kept state");
    assert_ne!(before, after, "the pass wrote the kept state");
    assert!(after.contains("build:05"), "{after}");
    let passes = board.all_passes();
    board.barrier();
    assert_eq!(
        board.all_passes(),
        passes + 1,
        "{}",
        board.daemon().stderr()
    );
    // And no read runs one.
    let passes = board.all_passes();
    for _ in 0..5 {
        board.model(effort);
        board.home();
    }
    assert_eq!(board.run(&["show", effort]).code, 0);
    assert_eq!(board.run(&["eta", effort]).code, 0);
    board.barrier();
    assert_eq!(
        board.all_passes(),
        passes + 1,
        "{}",
        board.daemon().stderr()
    );
}

#[test]
fn parked_reads_the_same_on_the_watchdog_and_the_verb_main_in_a_turn_or_idle() {
    // from test/seam1/49-live-watch.test.ts: "on the Board PARKED holds only
    // while main is idle; the verb, inside main's turn, says PARKED either
    // way": in agent-flow main's own turn never counts as moving (spec "The
    // drill's rows"), so both say PARKED either way.
    let board = Board::running();
    let (effort, main) = ("parked-2026-12-13", "t-parked-main");
    board.show(main, TURN);
    board.open(effort, main);
    working_lane(&board, effort, main, 1);
    board.write(
        effort,
        "main",
        json!({ "verb": "state", "ticket": "build:01", "state": "merged", "sha": "abc1234" }),
    );
    // Its lane's thread archived: nothing lingers.
    board.archive(&format!("{main}-lane-1"));
    let busy = board.until(effort, "PARKED", |m| {
        row(m, "main")["diagnosis"] == "PARKED"
    });
    assert_eq!(busy["mainLine"]["turn"]["state"], "in-turn");
    let report = Report::of(board.run(&["drill", effort]));
    assert_eq!(report.row("main").diagnosis, "PARKED");
    assert_eq!(
        row(&busy, "main")["action"],
        report
            .row("main")
            .action
            .clone()
            .map_or(Value::Null, Value::from)
    );

    board.after(effort, "main=idle", || board.show(main, IDLE));
    let idle = board.model(effort);
    assert_eq!(row(&idle, "main")["diagnosis"], "PARKED");
    assert_eq!(row(&idle, "main")["action"], "do the NEXT: line now");
    assert_eq!(
        Report::of(board.run(&["drill", effort]))
            .row("main")
            .diagnosis,
        "PARKED"
    );
}

#[test]
fn after_relieved_only_the_efforts_row_and_a_finished_or_abandoned_effort_is_not_watched() {
    // from test/seam1/49-live-watch.test.ts: "after RELIEVED the effort
    // carries no diagnosis; a Finished or an Abandoned effort is not
    // watched": in agent-flow the drill gives the effort's row only from
    // the hand-back (spec "The watchdog").
    let board = Board::running();
    let (relieved, relieved_main) = ("relieved-2026-12-13", "t-relieved-main");
    board.show(relieved_main, TURN);
    board.lay("lanes", relieved, relieved_main);
    board.until_laid(relieved);
    board.write(
        relieved,
        "main",
        json!({ "verb": "next", "line": "RELIEVED: handed back" }),
    );
    let model = board.until(relieved, "the effort's row only", |m| {
        diagnoses(m).len() == 1
    });
    assert_eq!(diagnoses(&model)[0].0, "main");

    let (finished, finished_main) = ("finished-2026-12-13", "t-finished-main");
    let (abandoned, abandoned_main) = ("abandoned-2026-12-13", "t-abandoned-main");
    for (effort, main) in [(finished, finished_main), (abandoned, abandoned_main)] {
        board.show(main, TURN);
        board.lay("lanes", effort, main);
        board.until_laid(effort);
    }
    let instance = board.fixture.instance();
    record_merged(
        &instance,
        &EffortId::try_from(finished).expect("an effort id"),
        &HttpsUrl::try_from("https://github.com/b/finished/pull/1").expect("a URL"),
        EpochMs(board.now()),
    )
    .expect("the merged fact");
    board.after(abandoned, "main=down", || board.archive(abandoned_main));
    let answer = board.fixture.http().post(
        &format!("/api/efforts/{abandoned}/abandon"),
        &crate::api::WRITE,
        "{}",
    );
    assert_eq!(answer.status, 200, "{answer:?}");
    board.barrier();
    let marks = [board.mark(finished), board.mark(abandoned)];
    // Every deadline either armed passes, and T3's facts move: neither is
    // passed again, and neither carries a row.
    let pass = board.mark(relieved);
    board.show(relieved_main, IDLE);
    board.advance(Duration::from_secs(2 * 60 * 60));
    board.next_pass(relieved, pass, "main=idle");
    board.barrier();
    assert_eq!([board.mark(finished), board.mark(abandoned)], marks);
    for effort in [finished, abandoned] {
        let model = board.model(effort);
        assert_eq!(
            diagnoses(&model),
            Vec::<(String, String)>::new(),
            "{effort}"
        );
        assert_eq!(model["alarm"], Value::Null, "{effort}");
    }
}

#[test]
fn show_prints_the_rows_and_the_line_the_served_model_holds_and_eta_the_etas_text() {
    // from test/seam1/49-live-watch.test.ts: "`matt-board show` prints the
    // rows and the line the served model holds, and `matt-board eta` the
    // ETA the page shows"
    let board = Board::running();
    let (effort, main) = ("show-2026-12-13", "t-show-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    let shown = board.run(&["show", effort]);
    assert_eq!(shown.code, 0, "{shown:?}");
    for id in ["build:01", "build:02", "build:03", "decision:04"] {
        let n = node(&model, id);
        let label = n["label"].as_str().expect("a label");
        let line = shown
            .out
            .iter()
            .find(|l| l.starts_with(&format!("ticket: {label} · ")))
            .unwrap_or_else(|| panic!("no line for {label}: {:?}", shown.out));
        let r = &n["drill"];
        let diagnosis = r["diagnosis"].as_str().expect("a diagnosis");
        let reason = r["reason"].as_str().expect("a reason");
        let action = r["action"].as_str().expect("an action");
        assert!(
            line.contains(&format!(" · drill {diagnosis} 0m: ")),
            "{line}"
        );
        assert!(
            line.contains(&format!("{reason} · asks main: {action}")),
            "{line}"
        );
    }
    // Main's line: the turn and the tickets waiting the model holds.
    assert_eq!(model["mainLine"]["turn"]["state"], "idle");
    assert_eq!(model["mainLine"]["waiting"]["count"], 4);
    let main_shown = shown
        .out
        .iter()
        .find(|l| l.starts_with("main: "))
        .expect("main's line");
    assert!(main_shown.starts_with("main: idle "), "{main_shown}");
    assert!(
        main_shown.ends_with(" · 4 tickets waiting, oldest 0m · Sub-sessions 3 of 10"),
        "{main_shown}"
    );
    let eta = board.run(&["eta", effort]);
    assert_eq!(eta.code, 0, "{eta:?}");
    assert_eq!(
        eta.out[0],
        model["eta"]["text"].as_str().expect("the ETA's text")
    );
}

#[test]
fn both_since_times_survive_a_restart_and_reset_when_the_diagnosis_changes_or_it_stops_asking() {
    // from test/seam1/49-live-watch.test.ts: "both since times of a row
    // survive a restart of any length while it holds; they reset when its
    // diagnosis changes or it stops asking"
    let mut board = Board::new(2);
    board.start();
    board.advance(GRACE);
    let (effort, main) = ("since-2026-12-13", "t-since-main");
    board.show(main, TURN);
    board.lay("lanes", effort, main);
    let first = board.until_laid(effort);
    let seen = row(&first, "build:02")["since"].as_u64().expect("a since");
    assert_eq!(row(&first, "build:02")["askingSince"], seen);
    board.advance(Duration::from_secs(10 * 60));
    let model = board.model(effort);
    assert_eq!(row(&model, "build:02")["since"], seen);

    // The daemon is down three hours; the row still holds when it is back.
    board.stop();
    board.clock().advance(Duration::from_secs(3 * 60 * 60));
    board.start();
    board.show(main, TURN);
    board.show(&format!("{main}-lane-2"), IDLE);
    board.advance(GRACE);
    let after = board.until(effort, "build:02 after the restart", |m| {
        row(m, "build:02")["diagnosis"] == "BLOCKED"
    });
    assert_eq!(row(&after, "build:02")["since"], seen);
    assert_eq!(row(&after, "build:02")["askingSince"], seen);

    // The lane answers READY: a new diagnosis, still asking main.
    let now = board.now();
    board.write(
        effort,
        "main",
        json!({ "verb": "state", "ticket": "build:02", "state": "ready", "sha": "abc1234" }),
    );
    let ready = board.until(effort, "build:02 READY-UNREVIEWED", |m| {
        row(m, "build:02")["diagnosis"] == "READY-UNREVIEWED"
    });
    assert_eq!(row(&ready, "build:02")["since"], now);
    assert_eq!(row(&ready, "build:02")["askingSince"], seen);

    // It goes back to work: the row stops asking, and both reset.
    board.advance(Duration::from_secs(60));
    board.show(&format!("{main}-lane-2"), TURN);
    board.write(
        effort,
        "main",
        json!({ "verb": "state", "ticket": "build:02", "state": "working" }),
    );
    let ok = board.until(effort, "build:02 OK", |m| {
        row(m, "build:02")["diagnosis"] == "OK"
    });
    assert_eq!(row(&ok, "build:02")["askingSince"], Value::Null);
    assert!(
        row(&ok, "build:02")["since"].as_u64() > Some(seen),
        "{}",
        row(&ok, "build:02")
    );
}

#[test]
fn an_effort_with_no_lane_runs_no_git_and_a_lanes_worktree_is_read_at_most_once_a_minute() {
    // from test/seam1/49-live-watch.test.ts: "an effort with no lane and no
    // room: its effort row and its tickets' rows, and no harness file
    // opened" and "across passes with nothing changed ... git runs at most
    // once a minute per lane"
    let board = Board::running();
    let (bare, bare_main) = ("bare-2026-12-13", "t-bare-main");
    board.show(bare_main, IDLE);
    board.show("t-bare-orch", TURN);
    board.open(bare, bare_main);
    // An Orch begins the build: no lane, so no worktree.
    board.write(
        bare,
        "main",
        json!({
            "verb": "ticket", "path": "/home/b/issues/02-t.md", "id": "build:02",
            "title": "Ticket 2", "type": null, "blockers": [], "owns": ["src/2.rs"]
        }),
    );
    board.write(
        bare,
        "main",
        json!({
            "verb": "attach", "name": "orch-a", "role": "orch", "ticket": "build:02",
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "thread": "t-bare-orch", "brief": "/home/b/briefs/orch-a.md"
        }),
    );
    let model = board.until(bare, "build:02's row", |m| !row(m, "build:02").is_null());
    assert_eq!(row(&model, "build:02")["kind"], "ticket");
    assert_eq!(row(&model, "main")["kind"], "effort");
    assert_eq!(board.git().calls(), Vec::<Vec<String>>::new());

    let (effort, main) = ("reuse-2026-12-13", "t-reuse-main");
    board.show(main, TURN);
    board.open(effort, main);
    working_lane(&board, effort, main, 1);
    board.until(effort, "build:01 OK", |m| {
        row(m, "build:01")["diagnosis"] == "OK"
    });
    let lane = worktree(effort, 1);
    let reads = || board.git_reads().iter().filter(|w| **w == lane).count();
    assert_eq!(reads(), 1);
    // Passes inside the minute reuse the read; the next past it reads again.
    for scene in [IDLE, TURN, IDLE] {
        board.after(effort, "", || board.show(main, scene));
        board.advance(Duration::from_secs(15));
    }
    assert_eq!(reads(), 1);
    board.advance(Duration::from_secs(16));
    board.after(effort, "", || board.show(main, TURN));
    assert_eq!(reads(), 2);
}

#[test]
fn a_worktree_git_cannot_read_turns_only_its_lanes_row_unknown_logs_once_and_the_next_read_replaces_it()
 {
    // from test/seam1/49-live-watch.test.ts: "a pass that throws for one
    // effort turns its last rows UNKNOWN, naming the failure, keeps another
    // effort's rows fresh and writes one log line; the next good pass
    // replaces them, every age kept": in agent-flow a lane's worktree is
    // the read that can fail, and its failure stays in its own row.
    let board = Board::running();
    let (stuck, stuck_main) = ("stuck-2026-12-13", "t-stuck-main");
    let (other, other_main) = ("other-2026-12-13", "t-other-main");
    for (effort, main) in [(stuck, stuck_main), (other, other_main)] {
        board.show(main, TURN);
        board.open(effort, main);
        working_lane(&board, effort, main, 1);
        working_lane(&board, effort, main, 2);
        board.until(effort, "both lanes OK", |m| {
            row(m, "build:01")["diagnosis"] == "OK" && row(m, "build:02")["diagnosis"] == "OK"
        });
    }
    let calm = row(&board.model(stuck), "build:02")["since"].clone();
    board.git_fails(&worktree(stuck, 1), "fatal: not a git repository");
    board.advance(Duration::from_secs(61));
    board.after(stuck, "", || board.show(stuck_main, IDLE));
    let model = board.until(stuck, "build:01 UNKNOWN", |m| {
        row(m, "build:01")["diagnosis"] == "UNKNOWN"
    });
    let unknown = row(&model, "build:01");
    assert_eq!(unknown["kind"], "lane");
    assert!(!unknown["askingSince"].is_null(), "{unknown}");
    // The other lane of the same effort, and the other effort, stay fresh.
    assert_eq!(row(&model, "build:02")["diagnosis"], "OK");
    assert_eq!(row(&model, "build:02")["since"], calm);
    board.after(other, "", || board.show(other_main, IDLE));
    let fresh = board.model(other);
    assert_eq!(row(&fresh, "build:01")["diagnosis"], "OK");
    // Read again after the minute: still failing, still one log line.
    let lane = worktree(stuck, 1);
    let reads = || board.git_reads().iter().filter(|w| **w == lane).count();
    let read = reads();
    board.advance(Duration::from_secs(61));
    board.after(stuck, "", || board.show(stuck_main, TURN));
    assert!(reads() > read, "{:?}", board.git_reads());
    assert_eq!(row(&board.model(stuck), "build:01")["diagnosis"], "UNKNOWN");
    let logged = |d: &Board| {
        d.daemon()
            .stderr()
            .lines()
            .filter(|l| {
                l.contains("a lane's worktree was not read")
                    && l.contains(&format!("effort={stuck}"))
            })
            .count()
    };
    assert_eq!(logged(&board), 1, "{}", board.daemon().stderr());
    assert!(
        board
            .daemon()
            .stderr()
            .contains("fatal: not a git repository"),
        "{}",
        board.daemon().stderr()
    );

    // Git answers again: the next read replaces the UNKNOWN row.
    board.git_clean();
    board.advance(Duration::from_secs(61));
    board.after(stuck, "", || board.show(stuck_main, IDLE));
    let back = board.until(stuck, "build:01 OK again", |m| {
        row(m, "build:01")["diagnosis"] == "OK"
    });
    assert_eq!(row(&back, "build:01")["askingSince"], Value::Null);
    assert_eq!(row(&back, "build:02")["since"], calm);
    assert_eq!(logged(&board), 1);
}

#[test]
fn an_effort_that_cannot_be_read_logs_once_keeps_its_rows_and_leaves_another_effort_passing() {
    // from test/seam1/49-live-watch.test.ts: "a pass that throws for one
    // effort ... keeps another effort's rows fresh and writes one log line;
    // the next good pass replaces them, every age kept": an effort whose
    // journal cannot be read changes nothing the watchdog kept.
    let board = Board::running();
    let (stuck, stuck_main) = ("broken-2026-12-13", "t-broken-main");
    let (other, other_main) = ("fine-2026-12-13", "t-fine-main");
    for (effort, main) in [(stuck, stuck_main), (other, other_main)] {
        board.show(main, TURN);
        board.lay("lanes", effort, main);
        board.until_laid(effort);
    }
    let seen = row(&board.model(stuck), "build:02")["since"].clone();
    let journal = board
        .fixture
        .instance()
        .status_journal(stuck)
        .expect("the journal's path");
    let text = std::fs::read_to_string(&journal).expect("main's journal");
    // Each write whole, by a rename, so no pass reads a half-written file.
    let replace = |text: &str| {
        let tmp = journal.with_extension("tmp");
        std::fs::write(&tmp, text).expect("the journal's text");
        std::fs::rename(&tmp, &journal).expect("the journal replaced");
    };
    replace("not json\n");
    let logged = || {
        board
            .daemon()
            .stderr()
            .lines()
            .filter(|l| l.contains(&format!("{stuck} was not read")))
            .count()
    };
    // Two passes any event wakes, the effort unread in each: one line.
    for scene in [IDLE, TURN] {
        let mark = board.mark(other);
        board.show(stuck_main, scene);
        board.show(other_main, scene);
        board.next_pass(other, mark, "");
    }
    assert_eq!(logged(), 1, "{}", board.daemon().stderr());
    assert_eq!(diagnoses(&board.model(other)).len(), 5);

    // Read again: its rows as kept, every age kept.
    board.after(stuck, "", || {
        replace(&text);
    });
    let back = board.model(stuck);
    assert_eq!(diagnoses(&back).len(), 5, "{}", back["nodes"]);
    assert_eq!(row(&back, "build:02")["since"], seen);
    assert_eq!(logged(), 1);
}
