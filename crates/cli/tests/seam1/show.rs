//! `agent-flow show <effort>` through the binary (ticket 48; VRB-6, VRB-11,
//! BAN-7): the snapshot as the Board shows it, one fact per line, from the
//! same live model the `effort` route serves; with no facts when the daemon
//! is down, refuses or is silent past the Board answer wait, so liveness
//! reads unknown, never down. Each Banner kind's words are a table test in
//! `crates/compiler/src/snapshot.rs`; the Banners a model carries are
//! asserted where each lands (BAN-9).
//!
//! Ported from matt-board's `test/seam1/34-show.test.ts`. Not ported: the
//! JSON fields for the Claupit block, `--watch` and the loopback reads (the
//! block reads the Board's API now), and main stopped reading down
//! (liveness, ticket 51).

use std::io::{BufRead, BufReader};
use std::time::{Duration, Instant};

use agent_flow_store::instance::BOARD_ANSWER_WAIT;
use serde_json::Value;

use crate::eta::{load, quiet};
use crate::fixture::{ARRIVAL, COMMAND_TIMEOUT, Fixture, Outcome, POLL, SLACK};
use crate::support::clock::{self, T0, TestClock};
use crate::support::frames;

const MIN: u64 = 60_000;

/// A grace for the daemon to stop.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// `glance.jsonl`: decisions 04 and 05, room 04 waiting on one Card, a hard
/// stop on 05 and main's NEXT, written from `T0` to `T0 + 5m`.
const GLANCE: &str = "glance-2025-12-12";

/// What `show` prints for `glance` at `T0 + 10m`, with no T3 facts.
const SHOWN: [&str; 15] = [
    "effort: glance-2025-12-12 · glance · Offline sync",
    "environment: env-af-seam1",
    "phase: decisions",
    "banners: none",
    "ask: 1 · hard stop · 05 · open · Ship it?",
    "attention: Room 04 · Room-04 · Question 04 · Which one? · 1 card open · on the Board · waited 7m",
    "attention: Main asks: ask 1, hard stop for 05 · Ship it? · on the Board · waited 6m",
    "eta: not enough history yet · waiting on you now: 1 room and 1 hard stop · build: no tickets yet",
    "next: main: read this first",
    "main: turn state unknown · nothing waiting · Sub-sessions 0 of 10",
    "liveness: unknown: no T3 facts",
    "main thread: t-main · Claude in T3 · running",
    "sub-sessions: Sub-sessions 0 of 10",
    "ticket: 04 · Question 04 · needs you · room waiting",
    "ticket: 05 · Question 05 · needs you · stopped by ask 1",
];

/// A fixture with `glance` loaded and the clock at `T0 + 10m`, no daemon.
fn glance() -> Fixture {
    let fixture = quiet();
    load(&fixture, "glance.jsonl", GLANCE, 0);
    let clock: &TestClock = fixture.get();
    clock.set(T0 + 10 * MIN);
    fixture
}

/// `agent-flow show <effort>`.
fn show(fixture: &Fixture, effort: &str) -> Outcome {
    fixture.run(&["show", effort])
}

/// `SHOWN`, exit 0, nothing on stderr.
fn shown() -> Outcome {
    Outcome {
        code: 0,
        out: SHOWN.iter().map(|l| (*l).to_owned()).collect(),
        err: vec![],
    }
}

/// The lines of `out` that start with `what: `.
fn lines<'a>(out: &'a Outcome, what: &str) -> Vec<&'a str> {
    let head = format!("{what}: ");
    out.out
        .iter()
        .filter(|l| l.starts_with(&head))
        .map(String::as_str)
        .collect()
}

#[test]
fn show_names_an_effort_after_the_repo_of_its_t3_worktree() {
    let mut world = crate::status_record::World::new();
    world.repo.push(".t3/worktrees/bakery/effort-backend");
    std::fs::create_dir_all(world.scratch()).expect("the worktree scratch directory");
    let effort = world.open(&["--title", "Bakery Backend"]);
    let out = show(&world.fixture, &effort);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {effort} · bakery · Bakery Backend")
    );
    // With the daemon down, no stamp: the Repo name still (ticket 23).
    let crate::status_record::World {
        fixture, daemon, ..
    } = world;
    assert!(daemon.stop(STOP_GRACE).success());
    let out = show(&fixture, &effort);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {effort} · bakery · Bakery Backend")
    );
}

#[test]
fn show_names_an_effort_by_its_project_live_and_by_its_stamp_with_the_daemon_down() {
    // Ticket 23 (VRB-13; user story 12): the head line is the compiled
    // effort name, T3's current name for the Project while the daemon
    // answers, the name `open` stamped when it does not.
    use crate::project_identity::{LIGHTHOUSE, on_t3, rename_lighthouse, show_main_in};
    let world = on_t3();
    show_main_in(&world, LIGHTHOUSE);
    let effort = world.open(&["--title", "Offline sync"]);
    rename_lighthouse(&world, "Lighthouse Two");
    let out = show(&world.fixture, &effort);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {effort} · Lighthouse Two · Offline sync")
    );
    let crate::status_record::World {
        fixture, daemon, ..
    } = world;
    assert!(daemon.stop(STOP_GRACE).success());
    let out = show(&fixture, &effort);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {effort} · Lighthouse · Offline sync")
    );
}

#[test]
fn show_prints_the_live_models_words_as_the_board_serves_them() {
    // from test/seam1/34-show.test.ts ("prints the live model's words:
    // attention, ETA, NEXT, state words"). The daemon's reach follows the
    // fake T3, where main's thread `t-main` is idle and room 04's thread is
    // absent: main reads live and idle with its T3 model, the room offline
    // (ticket 51).
    const LIVE: [&str; 15] = [
        "effort: glance-2025-12-12 · glance · Offline sync",
        "environment: env-af-seam1",
        "phase: decisions",
        "banners: none",
        "ask: 1 · hard stop · 05 · open · Ship it?",
        "attention: Room 04 · Room-04 · Question 04 · Which one? · 1 card open · offline: your Send will queue · on the Board · waited 7m",
        "attention: Main asks: ask 1, hard stop for 05 · Ship it? · on the Board · waited 6m",
        "eta: not enough history yet · waiting on you now: 1 room and 1 hard stop · build: no tickets yet",
        "next: main: read this first",
        "main: idle 0m · nothing waiting · Sub-sessions 0 of 10",
        "liveness: main live",
        "main thread: t-main · Claude in T3 · Anthropic claude-haiku-5-5 · running",
        "sub-sessions: Sub-sessions 0 of 10",
        "ticket: 04 · Question 04 · needs you · room waiting",
        "ticket: 05 · Question 05 · needs you · stopped by ask 1",
    ];
    let fixture = Fixture::builder()
        .with(clock::install)
        .env("TZ", "UTC")
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .build();
    load(&fixture, "glance.jsonl", GLANCE, 0);
    let clock: &TestClock = fixture.get();
    clock.set(T0 + 10 * MIN);
    let daemon = fixture.daemon();
    daemon.wait_for("the reach's answer", ARRIVAL, |d| {
        d.stderr().contains("t3 reach answers")
    });
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", serde_json::json!("t-main"))],
    ));
    let path = format!("/api/efforts/{GLANCE}");
    let shown_at = Instant::now();
    let model = loop {
        let answer = fixture.http().get(&path, &[]);
        assert_eq!(answer.status, 200, "{answer:?}");
        if answer.body["liveness"]["mainLive"] == true {
            break answer.body;
        }
        assert!(shown_at.elapsed() < ARRIVAL, "main never read live");
        std::thread::sleep(POLL);
    };
    let outcome = show(&fixture, GLANCE);
    let live = Outcome {
        code: 0,
        out: LIVE.iter().map(|l| (*l).to_owned()).collect(),
        err: vec![],
    };
    assert_eq!(outcome, live);
    // The same model the Board serves: its attention set, Banners, ETA and NEXT.
    let count = |key: &str| model[key].as_array().map_or(0, Vec::len);
    assert_eq!(lines(&outcome, "attention").len(), count("attention"));
    let kinds: Vec<&str> = model["attention"]
        .as_array()
        .expect("the attention set")
        .iter()
        .map(|item| item["subject"]["kind"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(kinds, ["room", "ask"]);
    assert_eq!(count("banners"), 0);
    assert_eq!(
        lines(&outcome, "eta"),
        [format!(
            "eta: {}",
            model["eta"]["text"].as_str().unwrap_or_default()
        )]
    );
    assert_eq!(model["next"][0]["line"], Value::from("read this first"));
    for node in model["nodes"].as_array().expect("nodes") {
        if node["type"] == "ticket" {
            let label = node["label"].as_str().unwrap_or_default();
            let state = node["stateText"].as_str().unwrap_or_default();
            assert!(
                outcome
                    .out
                    .iter()
                    .any(|l| l.starts_with(&format!("ticket: {label} · ")) && l.contains(state)),
                "{label} {state}: {outcome:?}"
            );
        }
    }
}

#[test]
fn with_no_daemon_show_answers_at_once_with_no_facts() {
    // VRB-6: no daemon, no facts; liveness unknown, never down.
    let fixture = glance();
    let started = Instant::now();
    let outcome = show(&fixture, GLANCE);
    let took = started.elapsed();
    assert!(took < BOARD_ANSWER_WAIT + SLACK, "{took:?}");
    assert_eq!(outcome, shown());
}

#[test]
fn a_settled_effort_reads_settled_on_its_phase_line() {
    // ticket 20 (user story 50; ADR 0044): the settled fact, written where
    // the store keeps it, reads `settled` on the phase line.
    let fixture = glance();
    let path = fixture
        .instance()
        .settled_fact(GLANCE)
        .expect("the settled fact's path");
    let fact = serde_json::json!({ "settled": { "at": T0 + 6 * MIN }, "abandoned": null });
    std::fs::write(path, fact.to_string()).expect("the settled fact is written");
    let outcome = show(&fixture, GLANCE);
    assert_eq!(outcome.code, 0, "{outcome:?}");
    assert_eq!(lines(&outcome, "phase"), ["phase: decisions · settled"]);
}

#[test]
fn a_silent_daemon_is_waited_for_the_board_answer_wait_then_no_facts() {
    // from test/seam1/34-show.test.ts ("with no Board answering, unknown"):
    // a daemon that holds the socket and never answers.
    let fixture = glance();
    let socket = fixture.instance().local_socket();
    std::fs::create_dir_all(socket.parent().expect("the socket's directory"))
        .expect("the state dir");
    let listener = std::os::unix::net::UnixListener::bind(&socket).expect("the socket binds");
    // Never a hang: a verb that does not connect within the command's
    // timeout fails the test instead.
    listener
        .set_nonblocking(true)
        .expect("a non-blocking listener");
    let silent = std::thread::spawn(move || {
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "the verb never connected");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("accept: {e}"),
            }
        };
        stream.set_nonblocking(false).expect("a blocking stream");
        let mut request = String::new();
        BufReader::new(&stream)
            .read_line(&mut request)
            .expect("one request line");
        // Hold the connection open, silent, past the verb's wait.
        std::thread::sleep(BOARD_ANSWER_WAIT + Duration::from_secs(2));
        request
    });
    let started = Instant::now();
    let outcome = show(&fixture, GLANCE);
    let took = started.elapsed();
    assert!(
        took >= BOARD_ANSWER_WAIT && took < BOARD_ANSWER_WAIT + SLACK,
        "{took:?}"
    );
    assert_eq!(outcome, shown());
    let request: Value =
        serde_json::from_str(&silent.join().expect("the silent daemon")).expect("JSON");
    assert_eq!(
        request,
        serde_json::json!({ "op": "facts", "effort": GLANCE })
    );
}

#[test]
fn an_unknown_or_unreadable_effort_is_one_line_exit_1_and_a_bad_argument_exit_2() {
    // from test/seam1/34-show.test.ts ("an unknown effort is one line on
    // stderr, exit 1; a bad argument exit 2")
    let fixture = quiet();
    assert_eq!(
        show(&fixture, "nope-2025-12-12"),
        Outcome {
            code: 1,
            out: vec![],
            err: vec!["agent-flow show: no effort nope-2025-12-12".to_owned()],
        }
    );
    let journal = fixture
        .instance()
        .status_journal("unreadable-2025-12-12")
        .expect("a journal path");
    std::fs::create_dir_all(journal.parent().expect("its folder")).expect("the folder");
    std::fs::write(&journal, "{ not json\n").expect("the journal");
    let broken = show(&fixture, "unreadable-2025-12-12");
    assert_eq!(
        (broken.code, broken.out.len(), broken.err.len()),
        (1, 0, 1),
        "{broken:?}"
    );
    assert!(
        broken.err[0].starts_with(
            "agent-flow show: effort unreadable-2025-12-12 is broken: main's Status Record, line 1: "
        ),
        "{broken:?}"
    );
    let bad = fixture.run(&["show", GLANCE, "--frob"]);
    assert_eq!(
        bad,
        Outcome {
            code: 2,
            out: vec![],
            err: vec!["agent-flow show: unknown argument --frob".to_owned()],
        }
    );
    let refused = Outcome::of(
        &fixture
            .command(&["show", GLANCE])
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
        refused.err[0].starts_with("agent-flow show: "),
        "{refused:?}"
    );
}
