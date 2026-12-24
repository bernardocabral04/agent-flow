//! `agent-flow eta <effort>` through the binary (ticket 48; ADR 0004; VRB-6,
//! VRB-11): it prints exactly the ETA text the live model serves, learns
//! only from this Environment's finished efforts, and answers with no
//! facts when no daemon does. Fixture efforts (`fixtures/eta/`) are written
//! with exact stamps on the test clock, through store's append, as
//! `crate::api::load_effort` does.
//!
//! Ported from matt-board's `test/seam1/15-eta.test.ts`. Not ported here: the
//! cases that need a finished effort (the earlier efforts' rate, the calendar
//! and range they teach, the assumed build, "no agent work left"), since only
//! ticket 61's PR watch records the merged fact, and Main down (liveness,
//! ticket 51). Each is a table test in `crates/compiler/src/eta.rs`.

use std::path::PathBuf;
use std::time::Instant;

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::instance::BOARD_ANSWER_WAIT;
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::Value;

use crate::fixture::{Fixture, Outcome, SLACK};
use crate::support::clock::{self, T0, TestClock};

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;

/// The path of a ticket-48 fixture effort, `fixtures/eta/<name>`.
fn fixture_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/eta")
        .join(name)
}

/// Appends every write of `fixtures/eta/<name>` to `effort`, each at the
/// test clock's `T0 + base + offset`; the clock is left at the last write.
pub fn load(fixture: &Fixture, name: &str, effort: &str, base: u64) -> EffortId {
    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let id = EffortId::try_from(effort).expect("an effort id");
    let text = std::fs::read_to_string(fixture_file(name)).expect("the fixture effort");
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a fixture line");
        let writer = line[0].as_str().expect("a writer");
        clock.set(T0 + base + line[1].as_u64().expect("an offset"));
        let op = line[2].clone();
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
    id
}

/// A fixture on the test clock, with no daemon, in UTC.
pub fn quiet() -> Fixture {
    in_zone("UTC")
}

/// A fixture on the test clock, with no daemon, its `TZ` the zone `tz`.
fn in_zone(tz: &str) -> Fixture {
    Fixture::builder()
        .with(clock::install)
        .env("TZ", tz)
        .build()
}

/// `agent-flow eta <effort>`.
fn eta(fixture: &Fixture, effort: &str) -> Outcome {
    fixture.run(&["eta", effort])
}

/// A line the verb printed alone, exit 0.
fn printed(text: &str) -> Outcome {
    Outcome {
        code: 0,
        out: vec![text.to_owned()],
        err: vec![],
    }
}

/// `rate.jsonl`: four decisions, three of them claimed and resolved 10m each
/// from `T0 + 2m` (6 an hour), the fourth open.
const RATE: &str = "rate-2025-12-12";

#[test]
fn its_own_rate_laid_on_its_own_calendar() {
    // from test/seam1/15-eta.test.ts ("with the third, its own rate"; "the
    // forecast: what is left at the measured throughput, laid on the calendar")
    let fixture = quiet();
    load(&fixture, "rate.jsonl", RATE, 0);
    let clock: &TestClock = fixture.get();
    clock.set(T0 + HOUR);
    // One decision left at 6 an hour is 10m of work. T0 is 00:40 UTC, worked
    // to 01:12: the 00:00 hour is worked whole, 01:00 for 12m of the 40m it
    // was open, the rest never (the calendar's floor, 2%). From 01:40: 6m by
    // 02:00, then 4m at the floor, so 05:20; on the default band, 03:00
    // and 11:30, each to the half hour. In UTC each clock time says so.
    assert_eq!(
        eta(&fixture, RATE),
        printed(
            "likely done today 05:30 UTC (between today 03:00 UTC and today 11:30 UTC) · ~10m of active work · build: no tickets yet"
        )
    );
}

#[test]
fn the_calendar_and_the_clock_are_the_systems_zone() {
    // from server/src/compiler/eta.ts (whenText, the server's own hours):
    // in Sao Paulo T0 is Thursday 21:40, so the same forecast is its 02:30,
    // past its midnight: tomorrow.
    let fixture = in_zone("America/Sao_Paulo");
    load(&fixture, "rate.jsonl", RATE, 0);
    let clock: &TestClock = fixture.get();
    clock.set(T0 + HOUR);
    assert_eq!(
        eta(&fixture, RATE),
        printed(
            "likely done tomorrow 02:30 (between tomorrow 00:00 and tomorrow 08:30) · ~10m of active work · build: no tickets yet"
        )
    );
    // The Board serves the same words.
    let _daemon = fixture.daemon();
    let answer = fixture.http().get(&format!("/api/efforts/{RATE}"), &[]);
    assert_eq!(
        answer.body["eta"]["text"].as_str(),
        Some(eta(&fixture, RATE).out[0].as_str()),
        "{answer:?}"
    );
}

#[test]
fn nothing_written_for_3h_with_nothing_waiting_is_a_stall() {
    // from test/seam1/15-eta.test.ts ("nothing written for 3h with nothing
    // waiting on Bernardo: stalled, quiet since the last write")
    let fixture = quiet();
    load(&fixture, "rate.jsonl", RATE, 0);
    let clock: &TestClock = fixture.get();
    clock.set(T0 + 32 * MIN + 3 * HOUR - 1);
    assert!(
        eta(&fixture, RATE).out[0].starts_with("likely done "),
        "not yet 3h"
    );
    clock.set(T0 + 32 * MIN + 3 * HOUR);
    assert_eq!(
        eta(&fixture, RATE),
        printed(
            "parked: nothing written for 3h · then ~10m of active work · build: no tickets yet"
        )
    );
}

#[test]
fn an_open_effort_of_this_environment_teaches_nothing() {
    // from test/seam1/15-eta.test.ts ("not enough history yet, until a rate is
    // known"); spec: the ETA learns only from this Environment's finished
    // efforts, so the Mac starts at "not enough history yet".
    let fixture = quiet();
    // An effort worked at 6 an hour, never merged; then one with a decision open.
    load(&fixture, "rate.jsonl", RATE, 0);
    load(&fixture, "fresh.jsonl", "fresh-2025-12-12", HOUR);
    assert_eq!(
        eta(&fixture, "fresh-2025-12-12"),
        printed("not enough history yet · build: no tickets yet")
    );
}

#[test]
fn waiting_on_you_now_names_the_room_and_the_hard_stop() {
    // from test/seam1/15-eta.test.ts ("waiting on you now: 2 rooms and 1 hard
    // stop" names exactly the rooms and asks in the attention set)
    let fixture = quiet();
    load(&fixture, "glance.jsonl", "glance-2025-12-12", 0);
    assert_eq!(
        eta(&fixture, "glance-2025-12-12"),
        printed(
            "not enough history yet · waiting on you now: 1 room and 1 hard stop · build: no tickets yet"
        )
    );
}

#[test]
fn eta_prints_exactly_the_text_the_live_model_serves() {
    // from test/seam1/15-eta.test.ts ("`matt-board eta <effort>` prints
    // exactly the text the live model serves")
    let fixture = quiet();
    load(&fixture, "glance.jsonl", "glance-2025-12-12", 0);
    let _daemon = fixture.daemon();
    let answer = fixture.http().get("/api/efforts/glance-2025-12-12", &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    let served = answer.body["eta"]["text"]
        .as_str()
        .expect("the live model's ETA")
        .to_owned();
    assert_eq!(eta(&fixture, "glance-2025-12-12"), printed(&served));
    // The scrubbed model carries none.
    let at = format!("/api/efforts/glance-2025-12-12?at={}", T0 + MIN);
    assert_eq!(fixture.http().get(&at, &[]).body["eta"], Value::Null);
}

#[test]
fn with_no_daemon_it_answers_at_once_with_no_facts() {
    // VRB-6: no daemon listens, so no facts, at once; never a down main.
    let fixture = quiet();
    load(&fixture, "glance.jsonl", "glance-2025-12-12", 0);
    let started = Instant::now();
    let outcome = eta(&fixture, "glance-2025-12-12");
    let took = started.elapsed();
    assert!(took < BOARD_ANSWER_WAIT + SLACK, "{took:?}");
    assert_eq!(outcome.code, 0, "{outcome:?}");
    assert!(!outcome.out[0].contains("main down"), "{outcome:?}");
}

#[test]
fn an_unknown_or_unreadable_effort_is_one_line_exit_1() {
    // from test/seam1/15-eta.test.ts ("an unknown effort prints one line and exits non-zero")
    let fixture = quiet();
    assert_eq!(
        eta(&fixture, "nope-2025-12-12"),
        Outcome {
            code: 1,
            out: vec![],
            err: vec!["agent-flow eta: no effort nope-2025-12-12".to_owned()],
        }
    );
    let journal = fixture
        .instance()
        .status_journal("bad-2025-12-12")
        .expect("a journal path");
    std::fs::create_dir_all(journal.parent().expect("its folder")).expect("the folder");
    std::fs::write(&journal, "not json\n").expect("the journal");
    assert_eq!(
        eta(&fixture, "bad-2025-12-12"),
        Outcome {
            code: 1,
            out: vec![],
            err: vec![
                "agent-flow eta: effort bad-2025-12-12 is broken: main's Status Record, line 1: not JSON: expected ident at line 1 column 2"
                    .to_owned()
            ],
        }
    );
}

#[test]
fn a_usage_error_or_an_instance_refused_is_exit_2() {
    // VRB-4, VRB-5.
    let fixture = quiet();
    let usage = eta(&fixture, "not an id");
    assert_eq!(
        (usage.code, usage.out.len(), usage.err.len()),
        (2, 0, 1),
        "{usage:?}"
    );
    assert!(usage.err[0].starts_with("agent-flow eta: "), "{usage:?}");
    let refused = Outcome::of(
        &fixture
            .command(&["eta", RATE])
            .env("AGENT_FLOW_MODE", "nonsense")
            .output()
            .expect("the binary runs"),
    );
    assert_eq!(
        (refused.code, refused.out.len(), refused.err.len()),
        (2, 0, 1),
        "{refused:?}"
    );
    assert!(
        refused.err[0].starts_with("agent-flow eta: "),
        "{refused:?}"
    );
}
