//! The PR watch (ticket 61; ADR 0004, 0034; EXE-3, EXE-5, RS-8): the PR
//! check is a named deadline that runs `gh` only while an effort has `pr
//! open` and no merged fact, every PR check interval, once when a browser
//! opens the effort and once at daemon start. A merged answer records the
//! merged fact once, which makes the effort Finished and purges its
//! remaining secrets; a failed check is one `checkFailed` line on the
//! effort's PR until the next success.
//!
//! Every case asserts the `gh` fake's argv log (EXE-6), with time moved by
//! the test clock alone (`clock.advance_and_wake`, whose `pong` comes after
//! every deadline it fired has finished). A check that is no deadline's (at
//! start, on an open) is awaited by its one log line.
//!
//! Ported from matt-board's `test/seam1/10-finished.test.ts` ("PR poller"),
//! without its CLOSED backoff: the spec's PR check runs at its interval.

use std::time::Duration;

use agent_flow_schema::routes::SecretValue;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{AskNumber, EffortId, EpochMs, HttpsUrl, Writer};
use agent_flow_store::journal_write::append_status_write;
use agent_flow_store::pr_fact::{PrFactRefused, record_merged};
use agent_flow_store::secrets::{Placing, store};
use serde_json::{Value, json};

use crate::fixture::{ARRIVAL, Fixture, Spawned};
use crate::support::clock::{self, T0, TestClock};

/// The watched effort.
const EFFORT: &str = "prw-2026-12-12";

/// An effort with no `pr open`.
const PLAIN: &str = "plain-2026-12-12";

/// The effort's PR.
const PR: &str = "https://github.com/bernardo/prw/pull/61";

/// The PR check interval (spec "Constants": 10 min).
const INTERVAL: Duration = Duration::from_secs(10 * 60);

/// When the fixture's last write lands, and so the clock at daemon start.
const OPENED: u64 = T0 + 2000;

/// The Secret Card's value; never printed.
const VALUE: &str = "sk_test_61-purged-on-merge-7c3d";

/// A grace for the daemon to stop and let go of its socket.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// The argv the PR watch's adapter runs (EXE-3), as the fake's script
/// matches it.
fn pr_view_args() -> Vec<&'static str> {
    vec!["pr", "view", PR, "--json", "state,mergedAt"]
}

/// [`pr_view_args`] as the fake's log holds it.
fn pr_view() -> Vec<String> {
    pr_view_args().into_iter().map(str::to_owned).collect()
}

/// `gh`'s answer for a PR in `state`, merged at `merged_at`.
fn answer(state: &str, merged_at: Option<&str>) -> String {
    json!({ "state": state, "mergedAt": merged_at, "url": PR }).to_string()
}

/// Appends one of main's ops to `effort` at the test clock.
fn write_op(fixture: &Fixture, effort: &str, op: Value) {
    let effort = EffortId::try_from(effort).expect("an effort id");
    let op: StatusOp = serde_json::from_value(op).expect("a status op");
    append_status_write(&fixture.instance(), &effort, &Writer::main(), op)
        .expect("the write lands");
}

/// Opens `effort` at [`T0`] with a Secret Card (ask 1), and records its PR
/// when `pr`; the clock is left at [`OPENED`].
fn open_effort(fixture: &Fixture, effort: &str, pr: bool) {
    let clock: &TestClock = fixture.get();
    let environment = fixture
        .instance()
        .environment_id()
        .expect("the Environment id");
    clock.set(T0);
    write_op(
        fixture,
        effort,
        json!({ "verb": "open", "repoRoot": "/home/b/prw", "scratchDir": "/home/b/prw/.scratch/e",
        "title": effort, "environment": environment.to_string(),
        "main": { "harness": "claude-t3", "threadId": "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f" } }),
    );
    clock.set(T0 + 1000);
    write_op(
        fixture,
        effort,
        json!({ "verb": "ask-open", "kind": "secret",
        "card": { "title": "The Stripe test key", "body": "B9 needs it.", "options": [] } }),
    );
    clock.set(OPENED);
    if pr {
        write_op(fixture, effort, json!({ "verb": "pr-open", "url": PR }));
    }
}

/// A fixture on the test clock, logging at debug, with [`EFFORT`] (its PR
/// open) and [`PLAIN`], and `gh` answering as `script` sets it.
fn fixture(script: impl FnOnce(&Fixture)) -> Fixture {
    let fixture = Fixture::builder()
        .with(clock::install)
        .env("AGENT_FLOW_LOG", "debug")
        .build();
    open_effort(&fixture, PLAIN, false);
    open_effort(&fixture, EFFORT, true);
    script(&fixture);
    fixture
}

/// The fixture's daemon, once its check at start has run.
fn started(fixture: &Fixture) -> Spawned {
    let daemon = fixture.daemon();
    daemon.wait_for("the PR watch's start", ARRIVAL, |d| {
        d.stderr().contains("pr watch started")
    });
    daemon
}

/// The daemon's log lines holding every one of `parts`.
fn lines(daemon: &Spawned, parts: &[&str]) -> usize {
    daemon
        .stderr()
        .lines()
        .filter(|line| parts.iter().all(|part| line.contains(part)))
        .count()
}

/// How many PR checks of [`EFFORT`] have ended, a success or a failure.
fn checks(daemon: &Spawned) -> usize {
    lines(daemon, &["pr checked", EFFORT]) + lines(daemon, &["pr check failed", EFFORT])
}

/// Waits until `n` PR checks of [`EFFORT`] have ended.
fn checked(daemon: &Spawned, n: usize) {
    daemon.wait_for(&format!("PR check {n}"), ARRIVAL, |d| checks(d) >= n);
    assert_eq!(checks(daemon), n, "{}", daemon.stderr());
}

/// Every argv the `gh` fake was called with.
fn gh_calls(fixture: &Fixture) -> Vec<Vec<String>> {
    fixture.programs().gh().calls()
}

/// The effort's PR fact file, `null` when there is none.
fn pr_fact(fixture: &Fixture) -> Value {
    let path = fixture
        .instance()
        .pr_fact(EFFORT)
        .expect("the PR fact's path");
    std::fs::read_to_string(path)
        .map(|text| serde_json::from_str(&text).expect("the PR fact is JSON"))
        .unwrap_or(Value::Null)
}

/// The effort's live model: the page's open, so it checks the PR too.
fn open(fixture: &Fixture, effort: &str) -> Value {
    let answer = fixture.http().get(&format!("/api/efforts/{effort}"), &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// The effort's model replayed at `at`: no open.
fn replayed(fixture: &Fixture, at: u64) -> Value {
    let answer = fixture
        .http()
        .get(&format!("/api/efforts/{EFFORT}?at={at}"), &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// Every `checkFailed` the model carries, wherever its PR is drawn.
fn check_failed(model: &Value) -> Vec<Value> {
    fn walk(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    if key == "checkFailed" {
                        found.push(inner.clone());
                    }
                    walk(inner, found);
                }
            }
            Value::Array(list) => list.iter().for_each(|inner| walk(inner, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(model, &mut found);
    found
}

#[test]
fn the_check_runs_at_start_and_at_its_interval_only_until_the_merged_fact() {
    // from test/seam1/10-finished.test.ts ("gh is asked only while `pr open`
    // has no merged fact; once merged, the fact is written once and the
    // effort is Finished")
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);

    // Once at start, for the effort with `pr open` alone.
    checked(&daemon, 1);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    // An open PR with nothing to clear writes no fact.
    assert_eq!(pr_fact(&fixture), Value::Null);

    // At its interval, not before.
    clock.advance_and_wake(&fixture, INTERVAL - Duration::from_secs(1));
    assert_eq!(gh_calls(&fixture).len(), 1);
    clock.advance_and_wake(&fixture, Duration::from_secs(1));
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 2]);
    assert!(open(&fixture, EFFORT)["flags"]["finished"].is_null());
    checked(&daemon, 3);

    // Merged: the fact is written once, at GitHub's merge time, and the
    // effort is Finished.
    fixture.programs().gh().reset();
    fixture.programs().gh().answers(
        &pr_view_args(),
        &answer("MERGED", Some("2025-12-12T00:50:00Z")),
    );
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    let merged_at = T0 + 10 * 60 * 1000;
    let fact = json!({ "merged": { "at": merged_at, "url": PR }, "checkFailed": null });
    assert_eq!(pr_fact(&fixture), fact);
    let model = open(&fixture, EFFORT);
    assert_eq!(
        model["flags"]["finished"]["at"], merged_at,
        "{}",
        model["flags"]
    );
    let path = fixture
        .instance()
        .pr_fact(EFFORT)
        .expect("the PR fact's path");
    let bytes = std::fs::read(&path).expect("the PR fact");

    // Never again: not on an open (the one just above), not at its
    // interval, not at a restart.
    for _ in 0..3 {
        clock.advance_and_wake(&fixture, INTERVAL);
    }
    daemon.wait_for("the open's skipped check", ARRIVAL, |d| {
        lines(d, &["pr check skipped", EFFORT]) >= 1
    });
    assert_eq!(gh_calls(&fixture).len(), 1);
    assert_eq!(std::fs::read(&path).expect("the PR fact"), bytes);
    daemon.stop(STOP_GRACE);
    let daemon = started(&fixture);
    // The new daemon watches nothing at start, so it checks nothing then;
    // its open's check is skipped.
    assert_eq!(
        lines(&daemon, &["pr watch started", "watched=0"]),
        1,
        "{}",
        daemon.stderr()
    );
    open(&fixture, EFFORT);
    daemon.wait_for("the new daemon's skipped check", ARRIVAL, |d| {
        lines(d, &["pr check skipped", EFFORT]) >= 1
    });
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture).len(), 1, "{}", daemon.stderr());
    assert_eq!(std::fs::read(&path).expect("the PR fact"), bytes);
}

#[test]
fn a_merge_time_past_the_daemons_clock_is_recorded_at_the_daemons_time() {
    // from test/seam1/10-finished.test.ts ("GitHub's merge time is past the
    // Board's clock (skew): the fact is clamped to the Board's time")
    let fixture = fixture(|f| {
        f.programs().gh().answers(
            &pr_view_args(),
            &answer("MERGED", Some("2030-01-01T00:00:00Z")),
        );
    });
    let daemon = started(&fixture);
    checked(&daemon, 1);
    assert_eq!(
        pr_fact(&fixture),
        json!({ "merged": { "at": OPENED, "url": PR }, "checkFailed": null })
    );
    // Replayed before the merge it is not Finished; at it, it is.
    assert!(replayed(&fixture, OPENED - 1)["flags"]["finished"].is_null());
    assert_eq!(
        replayed(&fixture, OPENED)["flags"]["finished"]["at"],
        OPENED
    );
}

#[test]
fn a_merge_finishes_the_effort_and_purges_its_remaining_secrets() {
    // New in agent-flow: matt-board had no Secret Card.
    let fixture = fixture(|f| {
        let effort = EffortId::try_from(EFFORT).expect("an effort id");
        let value = SecretValue::try_from(VALUE.to_owned()).expect("a value");
        store(
            &f.instance(),
            &effort,
            AskNumber::try_from(1).expect("an ask"),
            &value,
            Placing::First,
        )
        .expect("the secret is stored");
        f.programs().gh().answers(
            &pr_view_args(),
            &answer("MERGED", Some("2025-12-12T00:40:01Z")),
        );
    });
    let secret = fixture
        .instance()
        .secret_file(EFFORT, "1")
        .expect("the secret's path");
    assert!(secret.exists(), "the secret is held before the merge");

    let daemon = started(&fixture);
    checked(&daemon, 1);
    assert_eq!(
        lines(&daemon, &["pr merged", EFFORT]),
        1,
        "{}",
        daemon.stderr()
    );
    assert!(!secret.exists(), "the merge purged the secret");
    let log = std::fs::read_to_string(
        fixture
            .instance()
            .ask_log(EFFORT)
            .expect("the ask log's path"),
    )
    .expect("the ask log");
    assert!(!log.contains(VALUE), "the ask log holds no value");
    let last: Value =
        serde_json::from_str(log.lines().last().expect("a line")).expect("an ask log line");
    assert_eq!(last["type"], "deleted");
    assert_eq!(last["ask"], 1);
    assert!(!open(&fixture, EFFORT)["flags"]["finished"].is_null());
    assert!(
        !daemon.stderr().contains(VALUE),
        "the daemon's log holds no value"
    );
}

#[test]
fn a_failing_gh_is_one_check_failed_line_until_the_next_success() {
    // New in agent-flow (EXE-5): matt-board's poller logged and retried.
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .fail("HTTP 502: Bad Gateway (https://api.github.com/graphql)");
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    let line = "gh: exited 1: HTTP 502: Bad Gateway (https://api.github.com/graphql)";

    checked(&daemon, 1);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    assert_eq!(
        pr_fact(&fixture),
        json!({ "merged": null, "checkFailed": line })
    );
    // Logged once, at warn, with its one line.
    assert_eq!(
        lines(&daemon, &["WARN", "pr check failed", EFFORT, line]),
        1
    );
    // The page's PR carries it, on main's node and the PR node (and the
    // open checks again, failing again).
    assert_eq!(check_failed(&open(&fixture, EFFORT)), vec![json!(line); 2]);
    checked(&daemon, 2);
    // A replayed moment carries no live failure.
    assert!(
        check_failed(&replayed(&fixture, OPENED))
            .iter()
            .all(Value::is_null)
    );

    // Still failing at its interval: the line stands, logged once more.
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture).len(), 3, "start, the open, the interval");
    assert_eq!(pr_fact(&fixture)["checkFailed"], line);
    assert_eq!(lines(&daemon, &["WARN", "pr check failed", EFFORT]), 3);

    // The next success clears it.
    fixture.programs().gh().reset();
    fixture
        .programs()
        .gh()
        .answers(&pr_view_args(), &answer("OPEN", None));
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    assert_eq!(
        pr_fact(&fixture),
        json!({ "merged": null, "checkFailed": null })
    );
    assert!(
        check_failed(&open(&fixture, EFFORT))
            .iter()
            .all(Value::is_null)
    );
}

#[test]
fn a_browser_opening_the_effort_checks_its_pr_once() {
    // New in agent-flow (spec "The PR watch"): matt-board polled on its tick alone.
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
    });
    let daemon = started(&fixture);
    checked(&daemon, 1);

    // A replayed moment is no open.
    replayed(&fixture, OPENED);
    // The open checks once.
    open(&fixture, EFFORT);
    checked(&daemon, 2);
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 2]);

    // An effort with no `pr open` has nothing to check.
    open(&fixture, PLAIN);
    daemon.wait_for("the plain effort's skipped check", ARRIVAL, |d| {
        lines(d, &["pr check skipped", PLAIN]) >= 1
    });
    assert_eq!(gh_calls(&fixture).len(), 2);
}

#[test]
fn reopening_the_effort_within_the_interval_asks_gh_no_more() {
    // review S1.7: a page reads its effort again on each change; only an
    // open a PR check interval after the last open's check asks `gh`
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    checked(&daemon, 1);
    open(&fixture, EFFORT);
    checked(&daemon, 2);
    for _ in 0..2 {
        open(&fixture, EFFORT);
    }
    daemon.wait_for("the reopens' skipped checks", ARRIVAL, |d| {
        lines(d, &["pr check on open skipped", EFFORT]) >= 2
    });
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 2]);

    // The interval's own check, then an open past the interval asks again.
    clock.advance_and_wake(&fixture, INTERVAL);
    checked(&daemon, 3);
    open(&fixture, EFFORT);
    checked(&daemon, 4);
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 4]);
}

#[test]
fn a_pr_opened_while_the_daemon_runs_is_checked_at_its_interval() {
    // from test/seam1/10-finished.test.ts ("No `pr open` yet: nothing to ask",
    // then `pr open`, asked at the next interval)
    let fixture = Fixture::builder()
        .with(clock::install)
        .env("AGENT_FLOW_LOG", "debug")
        .build();
    open_effort(&fixture, EFFORT, false);
    fixture
        .programs()
        .gh()
        .answers(&pr_view_args(), &answer("OPEN", None));
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);

    // No `pr open` yet: nothing is asked, at any interval.
    clock.advance_and_wake(&fixture, INTERVAL);
    assert!(gh_calls(&fixture).is_empty());

    write_op(&fixture, EFFORT, json!({ "verb": "pr-open", "url": PR }));
    daemon.wait_for("the PR check armed", ARRIVAL, |d| {
        lines(d, &["pr check armed", EFFORT]) >= 1
    });
    assert!(gh_calls(&fixture).is_empty());
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
}

#[test]
fn a_restart_checks_an_open_pr_once_at_start_and_at_its_interval_after() {
    // from test/seam1/10-finished.test.ts ("A restart checks once at start,
    // before the clock moves: the open PR is asked about")
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    checked(&daemon, 1);
    daemon.stop(STOP_GRACE);

    let daemon = started(&fixture);
    checked(&daemon, 1);
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 2]);
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture), vec![pr_view(); 3]);
}

#[test]
fn an_abandoned_efforts_pr_is_not_checked() {
    // New in agent-flow (ADR 0028): an effort put away is read only when
    // it is opened (RS-8), and its open finds nothing to check.
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
        let path = f
            .instance()
            .settled_fact(EFFORT)
            .expect("the settled fact's path");
        let fact = json!({ "settled": null,
            "abandoned": { "at": OPENED, "mainDownSince": T0 + 1500 } });
        std::fs::write(path, fact.to_string()).expect("the settled fact");
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    assert_eq!(lines(&daemon, &["pr watch started", "watched=0"]), 1);
    clock.advance_and_wake(&fixture, INTERVAL);
    open(&fixture, EFFORT);
    daemon.wait_for("the open's skipped check", ARRIVAL, |d| {
        lines(d, &["pr check skipped", EFFORT]) >= 1
    });
    assert!(gh_calls(&fixture).is_empty());
}

/// Stores the Secret Card's value (ask 1) on [`EFFORT`].
fn store_secret(fixture: &Fixture) {
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let value = SecretValue::try_from(VALUE.to_owned()).expect("a value");
    store(
        &fixture.instance(),
        &effort,
        AskNumber::try_from(1).expect("an ask"),
        &value,
        Placing::First,
    )
    .expect("the secret is stored");
}

/// The secret's file on [`EFFORT`].
fn secret_file(fixture: &Fixture) -> std::path::PathBuf {
    fixture
        .instance()
        .secret_file(EFFORT, "1")
        .expect("the secret's path")
}

/// Makes the effort's secrets folder unwritable (`locked`) or writable
/// again, so a purge fails or holds.
fn lock_secrets(fixture: &Fixture, locked: bool) {
    use std::os::unix::fs::PermissionsExt;
    let file = secret_file(fixture);
    let folder = file.parent().expect("the effort's secrets folder");
    let mode = if locked { 0o500 } else { 0o700 };
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode))
        .expect("the folder's mode");
}

#[test]
fn a_merge_of_a_pr_main_has_replaced_is_dropped_and_purges_nothing() {
    // review S1.2: `gh` answered merged for the PR main replaced while it ran
    let fixture = fixture(store_secret);
    let other = "https://github.com/bernardo/prw/pull/62";
    write_op(&fixture, EFFORT, json!({ "verb": "pr-open", "url": other }));
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let merge = |url: &str| {
        record_merged(
            &fixture.instance(),
            &effort,
            &HttpsUrl::try_from(url).expect("a URL"),
            EpochMs(OPENED),
        )
    };
    let refused = merge(PR).expect_err("a stale merge is refused");
    assert!(
        matches!(refused, PrFactRefused::Superseded { .. }),
        "{refused:?}"
    );
    assert_eq!(pr_fact(&fixture), Value::Null);
    assert!(secret_file(&fixture).exists(), "nothing was purged");

    assert_eq!(merge(other), Ok(true));
    assert_eq!(pr_fact(&fixture)["merged"]["url"], other);
    assert!(
        !secret_file(&fixture).exists(),
        "the merge purged the secret"
    );
}

#[test]
fn a_failed_purge_is_tried_again_at_the_next_deadline_without_asking_gh() {
    // New in agent-flow (story 36: nothing is left behind).
    let fixture = fixture(|f| {
        store_secret(f);
        lock_secrets(f, true);
        f.programs().gh().answers(
            &pr_view_args(),
            &answer("MERGED", Some("2025-12-12T00:40:01Z")),
        );
    });
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    checked(&daemon, 1);
    // The merged fact stands; the secret does too, and the failure is logged.
    assert!(!pr_fact(&fixture)["merged"].is_null());
    assert!(secret_file(&fixture).exists());
    daemon.wait_for("the failed purge", ARRIVAL, |d| {
        lines(d, &["WARN", "pr merged", EFFORT]) >= 1
    });

    // Still failing at its interval: kept, and `gh` is not asked again.
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(
        lines(
            &daemon,
            &["secrets not purged", EFFORT, r#"why="interval""#]
        ),
        1,
        "{}",
        daemon.stderr()
    );
    assert!(secret_file(&fixture).exists());

    // Once it can, the next deadline purges it.
    lock_secrets(&fixture, false);
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(
        lines(&daemon, &["secrets purged", EFFORT, r#"why="interval""#]),
        1,
        "{}",
        daemon.stderr()
    );
    assert!(!secret_file(&fixture).exists());
    assert!(!secret_file(&fixture).parent().expect("a folder").exists());
    // Nothing is left to watch.
    clock.advance_and_wake(&fixture, INTERVAL);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    assert_eq!(lines(&daemon, &["secrets purged", EFFORT]), 1);
    // Its deadline was cancelled with the purge: none fired after it.
    assert_eq!(
        lines(&daemon, &["pr check skipped", EFFORT]),
        0,
        "{}",
        daemon.stderr()
    );
}

#[test]
fn a_restart_purges_a_merged_efforts_secret_left_on_disk() {
    // New in agent-flow (story 36): a purge that failed before a restart is
    // tried again at start, read off the disk.
    let fixture = fixture(|f| {
        store_secret(f);
        let path = f.instance().pr_fact(EFFORT).expect("the PR fact's path");
        let fact = json!({ "merged": { "at": OPENED, "url": PR }, "checkFailed": null });
        std::fs::write(path, fact.to_string()).expect("the PR fact");
    });
    assert!(secret_file(&fixture).exists());
    let daemon = started(&fixture);
    assert_eq!(lines(&daemon, &["pr watch started", "watched=1"]), 1);
    daemon.wait_for("the purge at start", ARRIVAL, |d| {
        lines(d, &["secrets purged", EFFORT, r#"why="start""#]) >= 1
    });
    assert!(!secret_file(&fixture).exists());
    let log = std::fs::read_to_string(
        fixture
            .instance()
            .ask_log(EFFORT)
            .expect("the ask log's path"),
    )
    .expect("the ask log");
    let last: Value =
        serde_json::from_str(log.lines().last().expect("a line")).expect("an ask log line");
    assert_eq!(last["type"], "deleted");
    // Merged: `gh` is never asked.
    assert!(gh_calls(&fixture).is_empty());
}

#[test]
fn an_abandoned_effort_that_comes_back_is_watched_to_finished() {
    // New in agent-flow (ADR 0028, ticket 90's rule): a `main-thread` write
    // after the abandon undoes it, so its PR is watched again.
    let fixture = fixture(|f| {
        f.programs().gh().answers(
            &pr_view_args(),
            &answer("MERGED", Some("2025-12-12T00:40:01Z")),
        );
        let path = f
            .instance()
            .settled_fact(EFFORT)
            .expect("the settled fact's path");
        let fact = json!({ "settled": null,
            "abandoned": { "at": OPENED, "mainDownSince": T0 + 1500 } });
        std::fs::write(path, fact.to_string()).expect("the settled fact");
        let clock: &TestClock = f.get();
        clock.set(OPENED + 1000);
        write_op(
            f,
            EFFORT,
            json!({ "verb": "main-thread",
            "main": { "harness": "claude-t3", "threadId": "2c9f6e1a-3b4d-4e5f-8a6b-7c8d9e0f1a2b" } }),
        );
    });
    let daemon = started(&fixture);
    assert_eq!(
        lines(&daemon, &["pr watch started", "watched=1"]),
        1,
        "{}",
        daemon.stderr()
    );
    checked(&daemon, 1);
    assert_eq!(gh_calls(&fixture), vec![pr_view()]);
    let flags = &open(&fixture, EFFORT)["flags"];
    assert!(flags["abandoned"].is_null(), "{flags}");
    assert!(!flags["finished"].is_null(), "{flags}");
}

#[test]
fn a_legacy_efforts_pr_is_not_checked_and_its_record_not_folded() {
    // New in agent-flow (ADR 0032, RS-8): an effort whose `open` line is
    // matt-board's is Legacy, decided before its Record is folded.
    let fixture = fixture(|f| {
        f.programs()
            .gh()
            .answers(&pr_view_args(), &answer("OPEN", None));
    });
    let path = fixture
        .instance()
        .status_journal(EFFORT)
        .expect("main's Record's path");
    let open = json!({ "v": 1, "at": T0, "effort": EFFORT, "writer": "main",
        "op": { "verb": "open", "repoRoot": "/home/b/prw", "scratchDir": "/home/b/prw/.scratch/e",
        "title": EFFORT } });
    let pr = json!({ "v": 2, "at": OPENED, "effort": EFFORT, "writer": "main",
        "op": { "verb": "pr-open", "url": PR } });
    std::fs::write(&path, format!("{open}\n{pr}\n")).expect("main's Record");
    let clock: &TestClock = fixture.get();
    let daemon = started(&fixture);
    assert_eq!(
        lines(&daemon, &["pr watch started", "watched=0"]),
        1,
        "{}",
        daemon.stderr()
    );
    clock.advance_and_wake(&fixture, INTERVAL);
    let _ = fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    daemon.wait_for("the Legacy effort's skipped check", ARRIVAL, |d| {
        lines(d, &["pr check skipped", EFFORT, r#"idle="legacy""#]) >= 1
    });
    assert!(gh_calls(&fixture).is_empty());
}
