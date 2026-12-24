//! Replay at a moment and collapse (ticket 44; ADR 0002, "nothing moves
//! under the Scrubber"; spec story 63): `effort?at=<epoch ms>` serves every
//! block's collapse default as of the end of the effort, with the device's
//! saved choice on top, while a block's rolled-up state is the moment's. A
//! lane therefore draws at the same height live and replayed.
//!
//! The effort is `fixtures/api/replay.jsonl`: a decision resolved, then a
//! Group's build ticket and a Stage's, each worked by a lane and merged,
//! and the PR opened.

use serde_json::{Value, json};

use crate::api::load_effort;
use crate::fixture::{Fixture, Spawned};
use crate::support::clock::{self, T0};

const EFFORT: &str = "fx-2026-12-12";

/// Before any build ticket exists (the Group and the Stage hold only ghosts).
const EARLY: u64 = T0 + 60_000;

/// While the Group's lane and the Stage's ticket are working.
const MID: u64 = T0 + 180_000;

/// The fixture effort loaded, and its daemon.
fn started() -> (Fixture, Spawned) {
    let fixture = Fixture::builder().with(clock::install).build();
    load_effort(&fixture, "replay.jsonl", EFFORT);
    let daemon = fixture.daemon();
    (fixture, daemon)
}

/// The model, live or at `at`.
fn model(fixture: &Fixture, at: Option<u64>) -> Value {
    let path = match at {
        Some(at) => format!("/api/efforts/{EFFORT}?at={at}"),
        None => format!("/api/efforts/{EFFORT}"),
    };
    let answer = fixture.http().get(&path, &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// Each block's key with its state, collapse default and collapse.
fn blocks(model: &Value) -> Value {
    let mut all = vec![model["decisions"].clone()];
    for list in ["groups", "stages"] {
        all.extend(
            model[list]
                .as_array()
                .expect("a block list")
                .iter()
                .cloned(),
        );
    }
    Value::Object(
        all.iter()
            .map(|block| {
                (
                    block["key"].as_str().expect("a key").to_owned(),
                    json!({
                        "state": block["state"],
                        "collapsedByDefault": block["collapsedByDefault"],
                        "collapsed": block["collapsed"],
                    }),
                )
            })
            .collect(),
    )
}

#[test]
fn replayed_blocks_keep_the_end_of_the_efforts_collapse_and_the_moments_state() {
    // from test/seam1/19-replay-collapse.test.ts ("a Finished effort's done
    // blocks are collapsed live, and replayed earlier they are collapsed the same"),
    // up to the PR's merge, which ticket 61's PR fact records.
    let (fixture, _daemon) = started();
    let done =
        |state: &str| json!({ "state": state, "collapsedByDefault": true, "collapsed": true });
    let ghost = json!({ "state": null, "collapsedByDefault": true, "collapsed": true });
    assert_eq!(
        blocks(&model(&fixture, None)),
        json!({ "decisions": done("done"), "group:alpha": done("done"), "stage:Rollout": done("done") })
    );
    assert_eq!(
        blocks(&model(&fixture, Some(EARLY))),
        json!({ "decisions": done("ready-to-start"), "group:alpha": ghost, "stage:Rollout": ghost })
    );
    assert_eq!(
        blocks(&model(&fixture, Some(MID))),
        json!({ "decisions": done("done"), "group:alpha": done("working"), "stage:Rollout": done("working") })
    );
}

#[test]
fn a_moment_is_replayed_and_the_live_model_is_not() {
    // from test/seam1/19-replay-collapse.test.ts (every moment served from one effort)
    let (fixture, _daemon) = started();
    let live = model(&fixture, None);
    assert_eq!(live["live"], true);
    for at in [EARLY, MID] {
        let then = model(&fixture, Some(at));
        assert_eq!(then["live"], false, "{at}");
        assert_eq!(then["at"], at);
        // Nothing moves under the Scrubber: the same moments, lanes and blocks.
        assert_eq!(then["moments"], live["moments"], "{at}");
        assert_eq!(then["lanes"], live["lanes"], "{at}");
    }
}

#[test]
fn a_finished_efforts_done_blocks_are_collapsed_live_and_at_every_moment() {
    // from test/seam1/19-replay-collapse.test.ts ("a Finished effort's done
    // blocks are collapsed live, and replayed earlier they are collapsed the
    // same"): the PR merges, the PR check records it, and the effort is
    // Finished. Ticket 61 fixes the `gh` fake's answer to its adapter's argv.
    let (fixture, _daemon) = started();
    let clock: &crate::support::clock::TestClock = fixture.get();
    fixture.programs().gh().answers(
        &[
            "pr",
            "view",
            "https://github.com/bernardo/fx/pull/19",
            "--json",
            "state,mergedAt",
        ],
        r#"{"state":"MERGED","mergedAt":"2025-12-12T00:44:00Z"}"#,
    );
    clock.advance_and_wake(&fixture, std::time::Duration::from_secs(10 * 60));
    let live = model(&fixture, None);
    assert!(!live["flags"]["finished"].is_null(), "{}", live["flags"]);
    let done = json!({ "state": "done", "collapsedByDefault": true, "collapsed": true });
    assert_eq!(
        blocks(&live),
        json!({ "decisions": done, "group:alpha": done, "stage:Rollout": done })
    );
    for at in [EARLY, MID] {
        let b = blocks(&model(&fixture, Some(at)));
        for key in ["decisions", "group:alpha", "stage:Rollout"] {
            assert_eq!(b[key]["collapsedByDefault"], true, "{key} at {at}");
            assert_eq!(b[key]["collapsed"], true, "{key} at {at}");
        }
    }
}

#[test]
fn a_saved_choice_is_honoured_at_every_moment() {
    // from test/seam1/19-replay-collapse.test.ts ("a saved choice is honoured
    // at every moment, and clearing it returns every moment to the end's default")
    let (fixture, _daemon) = started();
    let collapse = |key: &str, collapsed: Value| {
        let answer = fixture.http().post(
            "/api/display",
            &crate::api::WRITE,
            &json!({ "kind": "collapse", "effort": EFFORT, "key": key, "collapsed": collapsed })
                .to_string(),
        );
        assert_eq!(answer.status, 200, "{answer:?}");
    };
    collapse("group:alpha", json!(false));
    for at in [None, Some(EARLY), Some(MID)] {
        let b = blocks(&model(&fixture, at));
        assert_eq!(b["group:alpha"]["collapsed"], false, "{at:?}");
        assert_eq!(b["group:alpha"]["collapsedByDefault"], true, "{at:?}");
        assert_eq!(b["stage:Rollout"]["collapsed"], true, "{at:?}");
    }
    collapse("group:alpha", Value::Null);
    for at in [None, Some(EARLY), Some(MID)] {
        let b = blocks(&model(&fixture, at));
        assert_eq!(b["group:alpha"]["collapsed"], true, "{at:?}");
    }
}
