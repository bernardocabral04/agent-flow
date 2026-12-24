//! The watch in the served model (ticket 63; spec "The watchdog", "Main's
//! live line"; ADR 0020, 0023, 0030): the drill's rows on their nodes, main's
//! live line, the alarm with its Requires-attention row and its Banner, and
//! the drill records under the Scrubber. The watchdog of ticket 62 computes
//! what matt-board's test-mode watch file stood in for; every assertion
//! reads the model the `effort` route serves (and home), as the page reads
//! it, or `agent-flow show`, as main reads it. The board and its worlds are
//! `fixture_worlds.rs`'s.
//!
//! Ported from matt-board's `test/seam1/41-watch-model.test.ts`. Not ported:
//! - "a watch file the schema refuses publishes nothing", "with the watch
//!   file unset, the Board publishes nothing" and "taking the result away
//!   takes away every row": the test-mode watch file was a stand-in for the
//!   watch; the watchdog computes the rows now, so no behaviour is left.
//! - the tick's part of main's line: the watch tick retired (ADR 0030).
//! - "push not sent and why" on the Drill late row and Banner, and on the
//!   Main-down row and Banner under a Main down alarm: deferred to ticket
//!   64 (PSH-6), whose push plan writes `pushNotSent`.
//! - "one way for every Board live compile to get its facts": a scan of
//!   matt-board's server sources, not a Seam 1 behaviour; its behaviour is
//!   `live_watch.rs`'s "show prints the rows and the line the served model
//!   holds".

use std::time::Duration;

use serde_json::{Value, json};

use crate::fixture::T3_ENVIRONMENT;
use crate::fixture_worlds::{Board, GRACE, IDLE, MIN, TURN, diagnoses, node, row};

/// A build ticket owning `owns`.
fn build(n: u32, owns: &str) -> Value {
    json!({
        "verb": "ticket", "path": format!("/home/b/issues/{n:02}-t.md"),
        "id": format!("build:{n:02}"), "title": format!("Ticket {n}"), "type": null,
        "blockers": [], "owns": [owns]
    })
}

/// A ticket's state.
fn state(ticket: &str, state: &str) -> Value {
    json!({ "verb": "state", "ticket": ticket, "state": state })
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

/// Main closes ask `n`.
fn ask_closed(n: u32) -> Value {
    json!({
        "verb": "ask-closed", "ask": n, "via": { "kind": "conversation" },
        "answer": { "kind": "option", "option": "A" }
    })
}

/// Main takes a turn (so a ring's answer time never runs), then the clock
/// passes the ticket rule's 45 minutes for a row asking since `asked`. The
/// rule counts from the later of its asking and when main last linked,
/// which the daemon may see a moment after the world is laid: a minute's
/// margin covers it.
fn late(board: &Board, effort: &str, main: &str, asked: u64) {
    board.after(effort, "main=busy", || board.show(main, TURN));
    board.at(asked + 46 * MIN);
}

/// The ids of the model's Requires-attention items.
fn attention(model: &Value) -> Vec<String> {
    model["attention"]
        .as_array()
        .expect("attention")
        .iter()
        .map(|i| i["id"].as_str().expect("an id").to_owned())
        .collect()
}

/// The kinds of the model's Banners, in stacking order.
fn banners(model: &Value) -> Vec<String> {
    model["banners"]
        .as_array()
        .expect("banners")
        .iter()
        .map(|b| b["kind"].as_str().expect("a kind").to_owned())
        .collect()
}

/// The `main:` line `agent-flow show` prints for `effort`, if any.
fn shown_main_line(board: &Board, effort: &str) -> Option<String> {
    let shown = board.run(&["show", effort]);
    assert_eq!(shown.code, 0, "{shown:?}");
    shown.out.into_iter().find(|l| l.starts_with("main: "))
}

#[test]
fn before_the_build_the_model_carries_no_row_and_no_alarm_and_mains_line_waits_on_nothing() {
    // from test/seam1/41-watch-model.test.ts: "with no watch result, the
    // model carries no row, no line and no alarm": before the first
    // dispatch the drill does not run, so no row; main's line is live
    // whenever main is linked (spec "Main's live line").
    let board = Board::running();
    let (effort, main) = ("before-2026-12-13", "t-before-main");
    board.show(main, IDLE);
    board.open(effort, main);
    for n in 1..=3 {
        board.write(effort, "main", build(n, &format!("src/{n}.rs")));
    }
    // Every pass those writes asked for has run (the barrier), and the
    // daemon has T3's push showing main idle (a pass read it so; the
    // barrier does not order T3 pushes).
    board.barrier();
    board.next_pass(effort, 0, "main=idle");
    let model = board.model(effort);
    assert_eq!(node(&model, "main")["live"], true);
    assert_eq!(diagnoses(&model), Vec::<(String, String)>::new());
    assert_eq!(model["alarm"], Value::Null);
    assert_eq!(attention(&model), Vec::<String>::new());
    assert_eq!(banners(&model), Vec::<String>::new());
    assert_eq!(
        model["mainLine"]["waiting"],
        Value::Null,
        "{}",
        model["mainLine"]
    );
    let line = shown_main_line(&board, effort).expect("main's line");
    assert!(line.starts_with("main: idle "), "{line}");
    assert!(line.contains(" · nothing waiting · "), "{line}");
}

#[test]
fn each_row_shows_on_its_node_a_rooms_on_its_ticket_and_mains_line_counts_what_waits_on_main() {
    // from test/seam1/41-watch-model.test.ts: "each ticket's row, main's
    // line and the alarm show as written; a room's row is its ticket's"
    let board = Board::running();
    let (effort, main) = ("rows-2026-12-13", "t-rows-main");
    // Main in a turn throughout, so it is never rung and Drill late's ring
    // rule holds nothing.
    board.show(main, TURN);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    let laid = row(&model, "build:01")["since"].as_u64().expect("a since");
    assert_eq!(
        row(&model, "build:01"),
        &json!({
            "subject": "build:01", "diagnosis": "READY-UNREVIEWED", "kind": "lane",
            "since": laid, "askingSince": laid, "rung": null, "reason": "READY at abc1234",
            "queued": null, "stalled": null, "action": "review it and give the verdict",
            "strays": [], "recordedAt": null
        })
    );
    assert_eq!(row(&model, "build:02")["diagnosis"], "BLOCKED");
    assert_eq!(row(&model, "build:03")["kind"], "ticket");
    // The room's row is its ticket's.
    let room = row(&model, "decision:04");
    assert_eq!(room["kind"], "room", "{room}");
    assert_eq!(room["diagnosis"], "AWAITING-MAIN");
    assert_eq!(
        room["action"],
        "do its record step: record its ticket resolved"
    );
    // The effort's own row is main's node's, and asks nothing.
    assert_eq!(row(&model, "main")["kind"], "effort");
    assert_eq!(row(&model, "main")["askingSince"], Value::Null);
    // The four tickets waiting on main, the room's among them.
    assert_eq!(
        model["mainLine"]["waiting"],
        json!({ "count": 4, "oldestSince": laid })
    );
    board.advance(Duration::from_secs(6 * 60));
    let line = shown_main_line(&board, effort).expect("main's line");
    assert!(
        line.contains(" · 4 tickets waiting, oldest 6m · "),
        "{line}"
    );
    // A row alone never Requires attention.
    let model = board.model(effort);
    assert_eq!(model["alarm"], Value::Null);
    assert_eq!(attention(&model), Vec::<String>::new());
    for id in ["build:01", "build:02", "build:03", "decision:04"] {
        assert_eq!(node(&model, id)["attention"], false, "{id}");
    }
    assert_eq!(banners(&model), Vec::<String>::new());
}

#[test]
fn mains_line_composes_its_turn_from_t3s_thread_state() {
    // from test/seam1/41-watch-model.test.ts: "main's line composes each
    // part from the facts", the turn now read from main's T3 thread; the
    // tick's part retired.
    let board = Board::running();
    let (effort, main) = ("turn-2026-12-13", "t-turn-main");
    board.show(main, IDLE);
    board.after(effort, "main=idle", || board.open(effort, main));
    assert_eq!(board.model(effort)["mainLine"]["turn"]["state"], "idle");
    board.after(effort, "main=busy", || board.show(main, TURN));
    let model = board.until(effort, "main in a turn", |m| {
        m["mainLine"]["turn"]["state"] == "in-turn"
    });
    assert_eq!(model["mainLine"]["waiting"], Value::Null);
    let line = shown_main_line(&board, effort).expect("main's line");
    assert!(line.starts_with("main: in a turn "), "{line}");
    assert!(
        line.ends_with(" · nothing waiting · Sub-sessions 0 of 10"),
        "{line}"
    );
}

#[test]
fn drill_late_adds_one_requires_attention_row_and_its_banner_on_home_and_in_the_eta() {
    // from test/seam1/41-watch-model.test.ts: "Drill late adds one
    // Requires-attention row and its Banner", raised by the watchdog's
    // ticket rule (45 min for an action that gets someone moving).
    let board = Board::running();
    let (effort, main) = ("late-2026-12-13", "t-late-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    let asked = row(&model, "build:01")["askingSince"]
        .as_u64()
        .expect("asking");
    late(&board, effort, main, asked);
    board.show(main, IDLE);
    let model = board.until(effort, "Drill late", |m| m["alarm"]["kind"] == "drill-late");
    let alarm = &model["alarm"];
    assert_eq!(alarm["rule"], "ticket", "{alarm}");
    assert_eq!(attention(&model), [format!("{effort}/late")]);
    let item = &model["attention"][0];
    assert_eq!(item["subject"]["kind"], "late", "{item}");
    assert_eq!(&item["subject"]["alarm"], alarm);
    assert_eq!(banners(&model), ["drill-late"]);
    assert_eq!(model["banners"][0]["since"], alarm["since"]);
    assert_eq!(model["banners"][0]["reason"], alarm["reason"]);
    assert_eq!(node(&model, "main")["attention"], true);
    // The one Requires-attention set: home carries it, and the ETA names it.
    let home = board.home();
    assert_eq!(home.get("nextForYou"), None, "{home}");
    let card = home["efforts"]
        .as_array()
        .expect("efforts")
        .iter()
        .find(|c| c["effort"] == effort)
        .expect("the effort's card");
    assert_eq!(card["waiting"].as_array().map(Vec::len), Some(1));
    assert_eq!(card["waiting"][0]["id"], format!("{effort}/late"));
    assert_eq!(card["waiting"], model["attention"]);
    assert_eq!(model["eta"]["yourTime"]["alarm"], "drill-late");
    let text = model["eta"]["text"].as_str().expect("the ETA's text");
    assert!(text.contains("waiting on you now: Drill late"), "{text}");
}

#[test]
fn drill_late_stacks_before_harness_unverified_both_from_the_daemons_own_facts() {
    // from test/seam1/41-watch-model.test.ts: "Drill late adds one
    // Requires-attention row and its Banner, stacked before Harness
    // unverified": the last Harness verification passed on T3 0.1.14, the
    // fake T3 runs 0.1.15 (as `harness.rs` sets it up).
    let mut board = Board::new(1);
    board.fixture.t3().environment(T3_ENVIRONMENT);
    std::fs::write(
        board.fixture.instance().harness_result(),
        json!({ "claude-t3": {
            "at": 5, "harnessVersion": "2.1.5 (Claude Code)", "t3Version": "0.1.14",
            "passed": true, "missing": [],
        } })
        .to_string(),
    )
    .expect("an earlier result");
    board.start();
    board.advance(GRACE);
    let (effort, main) = ("stack-2026-12-13", "t-stack-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    assert_eq!(banners(&model), ["harness-unverified"]);
    let asked = row(&model, "build:01")["askingSince"]
        .as_u64()
        .expect("asking");
    late(&board, effort, main, asked);
    let model = board.until(effort, "Drill late", |m| m["alarm"]["kind"] == "drill-late");
    assert_eq!(banners(&model), ["drill-late", "harness-unverified"]);
    assert_eq!(
        model["banners"][1],
        json!({
            "kind": "harness-unverified", "harness": "claude-t3", "running": "T3 0.1.15",
            "verified": "2.1.5 (Claude Code), T3 0.1.14",
        })
    );
    // Harness unverified blocks nothing and Requires no attention.
    assert_eq!(attention(&model), [format!("{effort}/late")]);
}

#[test]
fn main_down_shows_its_banner_at_once_and_its_row_once_the_alarm_is_raised() {
    // from test/seam1/41-watch-model.test.ts: "without a watch result the
    // Main-down row and Banner show exactly as today" and "under a Main down
    // alarm the Main-down row and Banner carry it"
    let board = Board::running();
    let (effort, main) = ("down-2026-12-13", "t-down-main");
    board.show(main, IDLE);
    board.after(effort, "main=idle", || board.open(effort, main));
    board.after(effort, "main=down", || board.archive(main));
    let down = board.now();
    let model = board.model(effort);
    assert_eq!(node(&model, "main")["live"], false);
    assert_eq!(model["alarm"], Value::Null);
    assert_eq!(attention(&model), Vec::<String>::new());
    assert_eq!(banners(&model), ["main-down"]);
    assert_eq!(model["eta"]["yourTime"]["alarm"], Value::Null);

    board.at(down + 3 * MIN);
    let model = board.until(effort, "Main down", |m| m["alarm"]["kind"] == "main-down");
    let alarm = &model["alarm"];
    assert_eq!(attention(&model), [format!("{effort}/down")]);
    assert_eq!(model["attention"][0]["subject"]["kind"], "down");
    assert_eq!(&model["attention"][0]["subject"]["alarm"], alarm);
    // The Banner counts from when main went down, the alarm from its raise.
    assert_eq!(banners(&model), ["main-down"]);
    assert_eq!(model["banners"][0]["since"], down);
    assert_eq!(alarm["since"], down + 3 * MIN);
    assert_eq!(model["eta"]["yourTime"]["alarm"], "main-down");
    let text = model["eta"]["text"].as_str().expect("the ETA's text");
    assert!(text.contains("waiting on you now: Main down"), "{text}");
}

#[test]
fn while_main_is_down_no_row_no_line_and_a_drill_late_shows_neither_its_row_nor_its_banner() {
    // from test/seam1/41-watch-model.test.ts: "while Main down: no row, no
    // line, and a Drill late alarm shows neither its row nor its Banner"
    let board = Board::running();
    let (effort, main) = ("gone-2026-12-13", "t-gone-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    let model = board.until_laid(effort);
    let asked = row(&model, "build:01")["askingSince"]
        .as_u64()
        .expect("asking");
    late(&board, effort, main, asked);
    board.until(effort, "Drill late", |m| m["alarm"]["kind"] == "drill-late");

    board.after(effort, "main=down", || board.archive(main));
    let model = board.model(effort);
    assert_eq!(diagnoses(&model), Vec::<(String, String)>::new());
    assert_eq!(model["mainLine"], Value::Null);
    assert_eq!(model["alarm"], Value::Null);
    assert_eq!(attention(&model), Vec::<String>::new());
    assert_eq!(banners(&model), ["main-down"]);
    assert_eq!(shown_main_line(&board, effort), None);
}

#[test]
fn several_hard_stops_give_one_row_each_naming_its_ticket_and_closing_one_leaves_the_others() {
    // from test/seam1/41-watch-model.test.ts: "several hard stops give one
    // row each naming its ticket, never its content; each ticket reads needs
    // you; closing one leaves the others". An ask's row carries its Card's
    // title in agent-flow (the Ask subject's `title`), never its body.
    let board = Board::running();
    let (effort, main) = ("stops-2026-12-13", "t-stops-main");
    board.show(main, IDLE);
    board.open(effort, main);
    for n in 1..=3 {
        board.write(effort, "main", build(n, &format!("src/{n}.rs")));
    }
    board.write(effort, "main", state("build:01", "blocked"));
    board.write(effort, "main", ask("hard-stop", Some("build:01")));
    board.advance(Duration::from_secs(1));
    board.write(effort, "main", ask("hard-stop", Some("build:03")));
    board.advance(Duration::from_secs(1));
    board.write(effort, "main", ask("fyi", None));
    let model = board.until(effort, "three asks", |m| {
        m["attention"].as_array().is_some_and(|a| a.len() == 3)
    });
    let asks: Vec<(String, Value, Value)> = model["attention"]
        .as_array()
        .expect("attention")
        .iter()
        .map(|i| {
            let s = &i["subject"];
            (
                s["kind"].as_str().unwrap_or("").to_owned(),
                s["askKind"].clone(),
                s["ticket"].clone(),
            )
        })
        .collect();
    assert_eq!(
        asks,
        [
            ("ask".to_owned(), json!("hard-stop"), json!("build:01")),
            ("ask".to_owned(), json!("hard-stop"), json!("build:03")),
            ("ask".to_owned(), json!("fyi"), Value::Null),
        ]
    );
    // The stopped tickets wait on Bernardo; the blocked one keeps its state.
    assert_eq!(node(&model, "build:01")["attention"], true);
    assert_eq!(node(&model, "build:01")["recorded"]["state"], "blocked");
    assert_eq!(node(&model, "build:03")["attention"], true);
    assert_eq!(node(&model, "build:02")["attention"], false);
    assert_eq!(
        model["eta"]["yourTime"]["asks"],
        json!(["hard-stop", "hard-stop", "fyi"]),
        "{}",
        model["eta"]["yourTime"]
    );
    let text = model["eta"]["text"].as_str().expect("the ETA's text");
    assert!(text.contains("waiting on you now: "), "{text}");
    assert!(text.contains("2 hard stops"), "{text}");

    board.write(effort, "main", ask_closed(1));
    let model = board.until(effort, "two asks", |m| {
        m["attention"].as_array().is_some_and(|a| a.len() == 2)
    });
    assert_eq!(node(&model, "build:01")["attention"], false);
    assert_eq!(node(&model, "build:03")["attention"], true);
    board.write(effort, "main", ask_closed(3));
    let model = board.until(effort, "one ask", |m| {
        m["attention"].as_array().is_some_and(|a| a.len() == 1)
    });
    assert_eq!(model["attention"][0]["subject"]["ticket"], "build:03");
    assert_eq!(node(&model, "main")["attention"], false);
}

#[test]
fn a_hard_stop_on_a_cancelled_ticket_still_reads_needs_you() {
    // from test/seam1/41-watch-model.test.ts: "a hard stop on a ticket whose
    // state is done: its ticket still reads needs you"
    let board = Board::running();
    let (effort, main) = ("done-2026-12-13", "t-done-main");
    board.show(main, IDLE);
    board.open(effort, main);
    board.write(effort, "main", build(2, "src/2.rs"));
    board.write(effort, "main", state("build:02", "cancelled"));
    board.write(effort, "main", ask("hard-stop", Some("build:02")));
    let model = board.until(effort, "the ask", |m| {
        m["attention"].as_array().is_some_and(|a| a.len() == 1)
    });
    assert_eq!(model["attention"][0]["subject"]["ticket"], "build:02");
    assert_eq!(node(&model, "build:02")["recorded"]["state"], "cancelled");
    assert_eq!(node(&model, "build:02")["attention"], true);
}

#[test]
fn under_the_scrubber_a_node_carries_the_latest_drill_records_row_marked_recorded_and_nothing_live()
{
    // from test/seam1/41-watch-model.test.ts: "a ticket carries the latest
    // drill record's row at or before the moment, with no age, marked
    // recorded and when; nothing live"
    let board = Board::running();
    let (effort, main) = ("scrub-2026-12-13", "t-scrub-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    board.advance(Duration::from_secs(1));
    let t1 = board.now();
    board.write(
        effort,
        "main",
        json!({ "verb": "drill", "code": 1, "rows": [
            { "subject": "build:01", "diagnosis": "STALLED", "rung": 1, "reason": "idle 25m",
              "strays": ["web/x.ts"] },
            { "subject": "build:02", "diagnosis": "BLOCKED", "reason": "a question for main" },
            { "subject": "main", "diagnosis": "PARKED", "reason": "nothing is moving" }
        ] }),
    );
    board.advance(Duration::from_secs(1));
    let t2 = board.now();
    board.write(
        effort,
        "main",
        json!({ "verb": "drill", "code": 1, "rows": [
            { "subject": "build:02", "diagnosis": "READY-UNREVIEWED", "reason": "READY" }
        ] }),
    );
    // Live, the watchdog's own rows, and a Drill late.
    let model = board.until_laid(effort);
    let asked = row(&model, "build:01")["askingSince"]
        .as_u64()
        .expect("asking");
    late(&board, effort, main, asked);
    let live = board.until(effort, "Drill late", |m| m["alarm"]["kind"] == "drill-late");
    assert_eq!(row(&live, "build:01")["diagnosis"], "READY-UNREVIEWED");
    assert_eq!(row(&live, "build:01")["recordedAt"], Value::Null);

    // Each drill record is one moment of the Scrubber.
    let moments: Vec<&Value> = live["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .filter(|m| m["at"] == t1 || m["at"] == t2)
        .collect();
    assert_eq!(moments.len(), 2, "{}", live["moments"]);
    assert!(moments.iter().all(|m| m["writer"] == "main"), "{moments:?}");

    let before = board.model_at(effort, t1 - 1);
    assert_eq!(diagnoses(&before), Vec::<(String, String)>::new());

    let at_t1 = board.model_at(effort, t1);
    assert_eq!(
        row(&at_t1, "build:01"),
        &json!({
            "subject": "build:01", "diagnosis": "STALLED", "kind": null, "since": null,
            "askingSince": null, "rung": 1, "reason": "idle 25m", "queued": null,
            "stalled": null, "action": null, "strays": ["web/x.ts"], "recordedAt": t1
        })
    );
    assert_eq!(row(&at_t1, "build:02")["diagnosis"], "BLOCKED");
    assert_eq!(row(&at_t1, "build:02")["recordedAt"], t1);
    assert_eq!(row(&at_t1, "build:03"), &Value::Null);
    assert_eq!(row(&at_t1, "main")["diagnosis"], "PARKED");

    // A subject the later record does not list keeps the row of the latest
    // record that lists it (agent-flow reads per subject).
    let at_t2 = board.model_at(effort, t2 + 500);
    assert_eq!(row(&at_t2, "build:01")["recordedAt"], t1);
    assert_eq!(row(&at_t2, "build:02")["diagnosis"], "READY-UNREVIEWED");
    assert_eq!(row(&at_t2, "build:02")["recordedAt"], t2);
    assert_eq!(row(&at_t2, "main")["recordedAt"], t1);
    for m in [&at_t1, &at_t2] {
        assert_eq!(m["alarm"], Value::Null);
        assert_eq!(m["mainLine"], Value::Null);
        assert_eq!(banners(m), ["history"]);
        assert_eq!(attention(m), Vec::<String>::new());
    }
}
