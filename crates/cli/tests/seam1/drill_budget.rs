//! The drill's budget and bounds, in real time (ticket 53; the one exception
//! to the test clock): the verb run as main runs it, the built binary
//! against the fake T3 behind the daemon and a git fake per worktree.
//!
//! - An effort with 10 lanes in a turn reads them side by side: each lane's
//!   git takes 1.5 s, and the drill answers inside its bound, every lane
//!   decided (one after another they would take 15 s).
//! - A git that hangs gives that lane an `UNKNOWN` row naming git, inside its
//!   own 2 s bound (`LANE_GIT_BOUND`); the other rows are decided.
//! - A drill past its 10 s bound (`DRILL_BOUND`) exits 2: one stderr line,
//!   nothing on stdout (VRB-5, VRB-14).
//!
//! Ported from matt-board's `test/seam1/48-drill-budget.test.ts`. Not
//! ported: the 28 MB transcript and the `/proc` scan for a step's holder
//! (T3 reports a running step, ADR 0030), and the 100 MB peak (the peak was
//! the Bun bundle's; the binary's memory is the daemon's budget test's).

use std::os::unix::net::UnixListener;
use std::time::{Duration, Instant};

use agent_flow_store::instance::var;

use crate::drill::{EFFORT, World};
use crate::fixture::Outcome;
use crate::support::programs::Answer;

/// The lane git bound, as the reason names it.
const LANE_BOUND: Duration = Duration::from_secs(2);

/// The drill bound.
const DRILL_BOUND: Duration = Duration::from_secs(10);

/// What a loaded box adds to a bound before the drill's process is gone: a
/// bound that holds ends the drill this soon after it, where a bound that
/// failed would leave it on a hanging git for minutes. On a box at a load
/// of 35 to 40 the drill ended 7.6 s past its bound once.
const LOAD_SLACK: Duration = Duration::from_secs(10);

/// `n` working lanes, each in a turn in T3, their worktrees clean.
fn lanes(w: &World, n: u32) {
    for i in 1..=n {
        w.lane(i);
        w.show(&format!("t-lane-{i}"), "launch-thread");
    }
}

/// The drill, timed in real time.
fn timed(w: &World) -> (Outcome, Duration) {
    let started = Instant::now();
    let out = w.fixture.run(&["drill", EFFORT]);
    (out, started.elapsed())
}

#[test]
fn an_effort_with_10_lanes_reads_them_side_by_side_every_lane_decided() {
    // from test/seam1/48-drill-budget.test.ts ("an effort with 10 lanes and
    // a 28 MB transcript answers in under 2 s and peaks under 100 MB"), the
    // transcript and the peak not ported (module doc). Each git call takes
    // half a second, 1.5 s a lane inside its 2 s bound: one lane after
    // another, ten would take 15 s and pass the drill bound; side by side
    // they answer with every lane decided, inside it.
    let w = World::live();
    lanes(&w, 10);
    let git = w.fixture.bin().join("git");
    std::fs::write(&git, "#!/bin/sh\n/bin/sleep 0.5\nexit 0\n").expect("a slow git");
    // Every lane seen in its turn (T3's push reaches the daemon on its own time).
    w.drill_until("every lane seen in its turn", |r| {
        r.rows
            .iter()
            .filter(|row| row.kind == "lane")
            .all(|row| row.diagnosis == "OK")
    });
    let (out, took) = timed(&w);
    let r = crate::drill::Report::of(out);
    let lanes: Vec<_> = r.rows.iter().filter(|row| row.kind == "lane").collect();
    assert_eq!(lanes.len(), 10, "{:?}", r.outcome);
    for row in lanes {
        assert_eq!(row.diagnosis, "OK", "{row:?}");
    }
    assert!(took >= Duration::from_millis(1500), "{took:?}");
    assert!(took < DRILL_BOUND, "the drill took {took:?}");
}

#[test]
fn a_git_that_hangs_gives_that_lane_an_unknown_row_naming_git_inside_its_bound() {
    // from test/seam1/48-drill-budget.test.ts ("a git that hangs gives that
    // lane an UNKNOWN row naming git, inside its bound; the other rows are
    // decided").
    let w = World::live();
    lanes(&w, 2);
    w.drill_until("both lanes seen in their turn", |r| {
        r.find("B2").is_some_and(|b2| b2.diagnosis == "OK")
    });
    w.git_answers(&World::worktree(1), &[], Answer::new(&[]).hang());
    let (out, took) = timed(&w);
    let r = crate::drill::Report::of(out);
    let hung = r.row("B1");
    assert_eq!(
        (hung.tag.as_str(), hung.diagnosis.as_str()),
        ("ASK", "UNKNOWN"),
        "{:?}",
        r.outcome
    );
    assert!(
        hung.reason.contains(&format!(
            "git in {} did not answer within 2 s",
            World::worktree(1)
        )),
        "{hung:?}"
    );
    assert_eq!(r.row("B2").diagnosis, "OK", "{:?}", r.outcome);
    assert!(took >= LANE_BOUND, "{took:?}");
    assert!(took < LANE_BOUND + LOAD_SLACK, "{took:?}");
}

#[test]
fn a_drill_past_its_bound_exits_2_with_one_stderr_line_and_nothing_on_stdout() {
    // from test/seam1/48-drill-budget.test.ts ("a verb past the drill bound
    // exits 2: one stderr line, nothing on stdout"). Lanes are read side by
    // side, so hanging git alone stays inside the bound: a daemon socket
    // that takes the question and never answers holds the drill for its
    // whole answer wait (9 s, a test instance's longest), then a hanging
    // git takes it past 10 s.
    let w = World::quiet_with(&[(var::TEST_ANSWER_WAIT, "9000")]);
    lanes(&w, 2);
    w.git_answers(&World::worktree(1), &[], Answer::new(&[]).hang());
    let socket = w.fixture.instance().local_socket();
    std::fs::create_dir_all(socket.parent().expect("the socket's folder"))
        .expect("the socket's folder");
    let _silent = UnixListener::bind(&socket).expect("a silent daemon socket");
    let (out, took) = timed(&w);
    assert_eq!(out.code, 2, "{out:?}");
    assert_eq!(out.out, Vec::<String>::new());
    assert_eq!(
        out.err,
        [format!(
            "agent-flow drill: the drill of {EFFORT} passed its 10 s bound"
        )]
    );
    assert!(took >= DRILL_BOUND, "{took:?}");
    assert!(took < DRILL_BOUND + LOAD_SLACK, "{took:?}");
}
