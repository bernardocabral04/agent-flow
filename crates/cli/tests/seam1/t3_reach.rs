//! The T3 reach (ticket 50; RCH-5, RCH-6, RCH-7, RCH-10; EXE-2, EXE-5): the
//! daemon's reach against the fake T3, and the fake's own scripting API.

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use agent_flow_schema::socket::{
    FailureCause, InstanceId, MessageAuthor, ReplyWord, StepKind, ThreadRun,
};
use agent_flow_schema::vocab::{AbsPath, AskNumber, ModelId, Provider, SendNumber, ThreadId};
use agent_flow_t3::{
    CreateThread, Dispatch, ShellSubscription, T3Client, ThreadChange, ThreadState, auth,
    dispatch_text,
};

use crate::fake_t3::{FakeT3, Verify};
use crate::fixture::{Fixture, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::frames::{self, ISSUE_ARGV, TOKEN};
use crate::support::programs::Answer;

/// How long a step the reach takes on its own may take.
const STEP: Duration = Duration::from_secs(15);

/// A fixture whose fake T3 plays `scenes` and whose `t3` fake issues [`TOKEN`].
fn fixture(scenes: &[&str]) -> Fixture {
    Fixture::builder()
        .t3_scenes(scenes)
        .with(frames::reach)
        .build()
}

/// The same, with a `t3` fake that answers the issue with `answer` first.
fn fixture_issuing(scenes: &[&str], answer: Answer) -> Fixture {
    let fixture = fixture(scenes);
    let t3 = fixture.programs().t3();
    let mut script = t3.current();
    script.answers.insert(0, answer);
    t3.script(&script);
    fixture
}

/// The `orchestration.subscribeShell` requests the fake received.
fn shell_requests(t3: &FakeT3) -> Vec<Value> {
    t3.requests_of("orchestration.subscribeShell")
}

/// Waits until the daemon has logged `line`.
fn wait_logged(daemon: &Spawned, line: &str) {
    daemon.wait_for(&format!("the line {line:?}"), STEP, |daemon| {
        daemon.stderr().contains(line)
    });
}

/// Waits until the client has acked every chunk of the recorded shell
/// subscription `round` times (its snapshot, the marker, its second snapshot).
fn wait_synced(t3: &FakeT3, round: usize) {
    t3.wait_for("the shell's chunks acked", STEP, |frames| {
        frames.iter().filter(|frame| frame["_tag"] == "Ack").count() >= 3 * round
    });
}

#[test]
fn the_reach_issues_its_token_and_subscribes_to_the_shell_with_it() {
    let fixture = fixture(&["shell-subscribe"]);
    let daemon = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    wait_logged(&daemon, "t3 reach answers");

    let calls = fixture.programs().t3().calls();
    assert_eq!(calls, vec![ISSUE_ARGV.map(str::to_owned).to_vec()]);
    let handshakes = fixture.t3().handshakes();
    assert_eq!(handshakes.len(), 1);
    assert_eq!(handshakes[0].path, "/ws?orchestrationProtocol=2");
    assert_eq!(
        handshakes[0].authorization.as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let shell = shell_requests(fixture.t3());
    assert_eq!(shell.len(), 1);
    assert_eq!(
        shell[0]["payload"],
        serde_json::json!({ "requestCompletionMarker": true })
    );

    let token_file = fixture.instance().t3_token();
    let mode = std::fs::metadata(&token_file)
        .expect("the token file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the token file is 0600");
    assert!(
        !daemon.stderr().contains(TOKEN) && !daemon.stdout().contains(TOKEN),
        "no line quotes the token"
    );
}

#[test]
fn a_kept_token_is_used_again_and_not_issued_twice() {
    let fixture = fixture(&["shell-subscribe", "shell-subscribe"]);
    let first = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    first.stop(STEP);

    let second = fixture.daemon();
    wait_synced(fixture.t3(), 2);
    wait_logged(&second, "t3 reach answers");
    assert_eq!(fixture.programs().t3().calls().len(), 1, "one issue only");
    assert_eq!(fixture.t3().handshakes().len(), 2);
}

#[test]
fn a_token_with_a_life_is_renewed_at_half_of_it_on_the_test_clock() {
    const HOUR: u64 = 3_600_000;
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .with(clock::install)
        .build();
    let t3 = fixture.programs().t3();
    let mut script = t3.current();
    script.answers.insert(
        0,
        Answer::new(&["auth", "session", "issue", "**"]).stdout(&frames::issued_at(
            "first-token-2h",
            T0,
            2 * HOUR,
        )),
    );
    t3.script(&script);
    let daemon = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    assert_eq!(t3.calls().len(), 1);

    let clock: &TestClock = fixture.get();
    clock.advance_and_wake(&fixture, Duration::from_millis(HOUR - 60_000));
    assert_eq!(t3.calls().len(), 1, "not renewed before half its life");

    let mut script = t3.current();
    script.answers.insert(
        0,
        Answer::new(&["auth", "session", "issue", "**"]).stdout(&frames::issued_at(
            "second-token-2h",
            T0 + HOUR,
            2 * HOUR,
        )),
    );
    t3.script(&script);
    clock.advance_and_wake(&fixture, Duration::from_millis(60_000));
    assert_eq!(t3.calls().len(), 2, "renewed at half its life");
    assert_eq!(t3.calls()[1], ISSUE_ARGV);
    let file: Value = serde_json::from_slice(
        &std::fs::read(fixture.instance().t3_token()).expect("the token file"),
    )
    .expect("JSON");
    assert_eq!(file["token"], "second-token-2h");
    let mode = std::fs::metadata(fixture.instance().t3_token())
        .expect("the token file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    wait_logged(&daemon, "t3 token renewed");
    assert!(
        !daemon.stderr().contains("token-2h"),
        "no line holds a token"
    );
}

#[test]
fn a_failed_renewal_is_logged_once_and_retried_on_the_backoff() {
    const HOUR: u64 = 3_600_000;
    let issue = |token: &str, at: u64| {
        Answer::new(&["auth", "session", "issue", "**"]).stdout(&frames::issued_at(
            token,
            at,
            2 * HOUR,
        ))
    };
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .with(clock::install)
        .build();
    let t3 = fixture.programs().t3();
    let mut script = t3.current();
    script.answers.insert(0, issue("first-token-2h", T0));
    t3.script(&script);
    let daemon = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    let clock: &TestClock = fixture.get();

    // Half its life on, the issue fails twice: one line, two retries armed.
    let mut script = t3.current();
    script.answers.insert(
        0,
        Answer::new(&["auth", "session", "issue", "**"])
            .stderr("no auth control plane on this host")
            .exit(1),
    );
    t3.script(&script);
    clock.advance_and_wake(&fixture, Duration::from_millis(HOUR));
    assert_eq!(t3.calls().len(), 2, "the renewal ran at half its life");
    clock.advance_and_wake(&fixture, Duration::from_millis(999));
    assert_eq!(t3.calls().len(), 2, "no retry before 1 s");
    clock.advance_and_wake(&fixture, Duration::from_millis(1));
    assert_eq!(t3.calls().len(), 3, "retried 1 s on");
    let failed = lines_holding(&daemon, &["t3 token not renewed"]);
    assert_eq!(failed.len(), 1, "logged once: {failed:?}");
    assert!(
        failed[0].contains("t3: exited 1: no auth control plane on this host"),
        "{}",
        failed[0]
    );

    // T3 issues again: the next retry, 2 s on, renews the token.
    let mut script = t3.current();
    script
        .answers
        .insert(0, issue("second-token-2h", T0 + HOUR));
    t3.script(&script);
    clock.advance_and_wake(&fixture, Duration::from_millis(1_999));
    assert_eq!(t3.calls().len(), 3, "no retry before 2 s");
    clock.advance_and_wake(&fixture, Duration::from_millis(1));
    assert_eq!(t3.calls().len(), 4, "retried 2 s on");
    let file: Value = serde_json::from_slice(
        &std::fs::read(fixture.instance().t3_token()).expect("the token file"),
    )
    .expect("JSON");
    assert_eq!(file["token"], "second-token-2h");
    wait_logged(&daemon, "t3 token renewed");
    assert!(
        !daemon.stderr().contains("token-2h"),
        "no line holds a token"
    );
}

#[test]
fn a_failing_token_issue_is_the_reach_not_answering_and_quotes_no_stdout() {
    let secret = "printed-token-must-not-leak-71c3";
    let fixture = fixture_issuing(
        &["shell-subscribe"],
        Answer::new(&["auth", "session", "issue", "**"])
            .stdout(&frames::issued(secret))
            .stderr("no auth control plane on this host")
            .exit(1),
    );
    let daemon = fixture.daemon();
    wait_logged(&daemon, "t3 reach not answering");

    let line = daemon
        .stderr()
        .lines()
        .find(|line| line.contains("t3 reach not answering"))
        .map(str::to_owned)
        .expect("the reach's line");
    assert!(
        line.contains("the T3 token: t3: exited 1: no auth control plane on this host"),
        "{line}"
    );
    assert!(!daemon.stderr().contains(secret), "stdout is never quoted");
    assert!(!daemon.stdout().contains(secret), "stdout is never quoted");
    assert!(fixture.t3().handshakes().is_empty(), "no token, no socket");
    assert!(!fixture.instance().t3_token().exists(), "no token file");
}

#[test]
fn a_token_with_more_than_the_orchestration_scopes_is_refused() {
    let wide = serde_json::json!({
        "sessionId": "s-1",
        "token": "wide-token-9d1e",
        "scopes": ["orchestration:read", "orchestration:operate", "terminal:operate"],
    });
    let fixture = fixture_issuing(
        &["shell-subscribe"],
        Answer::new(&["auth", "session", "issue", "**"]).stdout(&wide.to_string()),
    );
    let daemon = fixture.daemon();
    wait_logged(&daemon, "t3 reach not answering");
    assert!(
        daemon
            .stderr()
            .contains("not only orchestration:read and orchestration:operate"),
        "{}",
        daemon.stderr()
    );
    assert!(!daemon.stderr().contains("wide-token-9d1e"));
    assert!(
        !daemon.stderr().contains("terminal:operate"),
        "quotes stdout"
    );
    assert!(fixture.t3().handshakes().is_empty());
}

/// The named backoff's whole curve, the cap included: the reconnect cases
/// above prove the daemon waits by it, and 30 s steps are too long to wait
/// for in a Seam 1 case.
#[test]
fn the_backoff_starts_at_1_s_doubles_and_caps_at_30_s() {
    let waits: Vec<u64> = (0..8)
        .map(|n| agent_flow_t3::backoff(n).as_secs())
        .collect();
    assert_eq!(waits, vec![1, 2, 4, 8, 16, 30, 30, 30]);
    assert_eq!(agent_flow_t3::backoff(u32::MAX), Duration::from_secs(30));
}

/// A fixture on the test clock whose daemon logs the reach's debug lines
/// (`t3 reconnect armed`, `t3 facts`): the reconnect deadline fires only
/// when the test moves the clock, never on the box's own time.
fn clocked(scenes: &[&str]) -> Fixture {
    Fixture::builder()
        .t3_scenes(scenes)
        .with(frames::reach)
        .with(clock::install)
        .env(
            agent_flow_daemon::LOG_VAR,
            "info,agent_flow_daemon::reach=debug",
        )
        .build()
}

/// The daemon's lines holding every one of `parts`.
fn lines_holding(daemon: &Spawned, parts: &[&str]) -> Vec<String> {
    daemon
        .stderr()
        .lines()
        .filter(|line| parts.iter().all(|part| line.contains(part)))
        .map(str::to_owned)
        .collect()
}

/// Waits until the daemon has logged `n` lines holding every one of `parts`.
fn wait_lines(daemon: &Spawned, parts: &[&str], n: usize) {
    daemon.wait_for(&format!("{n} lines with {parts:?}"), STEP, |daemon| {
        lines_holding(daemon, parts).len() >= n
    });
}

/// How many times the reconnect deadline has fired. A `wake` returns only
/// after each due deadline fired, so this count is exact after one.
fn reconnects_fired(daemon: &Spawned) -> usize {
    lines_holding(daemon, &["deadline fired", "name=t3-reconnect"]).len()
}

/// Waits for the `n`th `t3 reconnect armed` line, asserts its wait is
/// `after_ms`, then moves the test clock to 1 ms short of it (nothing
/// fires) and onto it (the reconnect fires).
fn fire_reconnect(fixture: &Fixture, daemon: &Spawned, n: usize, after_ms: u64) {
    wait_lines(daemon, &["t3 reconnect armed"], n);
    let armed = &lines_holding(daemon, &["t3 reconnect armed"])[n - 1];
    assert!(
        armed.contains(&format!("after_ms={after_ms} ")),
        "attempt {n}: {armed}"
    );
    let fired = reconnects_fired(daemon);
    let clock: &TestClock = fixture.get();
    clock.advance_and_wake(fixture, Duration::from_millis(after_ms - 1));
    assert_eq!(
        reconnects_fired(daemon),
        fired,
        "fired before {after_ms} ms"
    );
    clock.advance_and_wake(fixture, Duration::from_millis(1));
    assert_eq!(
        reconnects_fired(daemon),
        fired + 1,
        "not fired at {after_ms} ms"
    );
}

/// Asserts the `round`th `orchestration.subscribeShell` asks for the whole
/// shell: no `afterSequence`, and the completion marker.
fn whole_shell(t3: &FakeT3, round: usize) {
    let request = &shell_requests(t3)[round - 1];
    let payload = &request["payload"];
    assert!(
        payload.get("afterSequence").is_none_or(Value::is_null),
        "subscription {round} resumes from a sequence: {request}"
    );
    assert_eq!(payload["requestCompletionMarker"], true, "{request}");
}

/// The thread count of each `t3 reach answers` line: the facts after each
/// connection's first synchronized shell.
fn answered_counts(daemon: &Spawned) -> Vec<String> {
    lines_holding(daemon, &["t3 reach answers"])
        .iter()
        .filter_map(|line| line.split("threads=").nth(1))
        .map(|count| count.trim().to_owned())
        .collect()
}

#[test]
fn after_the_fake_drops_the_socket_the_reach_reconnects_after_1_s_and_resyncs_the_shell() {
    let fixture = clocked(&["shell-subscribe", "shell-subscribe"]);
    let daemon = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    wait_logged(&daemon, "t3 reach answers");
    let first = answered_counts(&daemon)[0].clone();
    let shown: usize = first.parse().expect("a thread count");

    // A thread T3 shows only on this connection: the facts gain it.
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("failed-api-error", None),
        &[("id", json!("t-gone-after-resync"))],
    ));
    wait_lines(&daemon, &["t3 facts", &format!("threads={}", shown + 1)], 1);

    fixture.t3().drop_client();
    fire_reconnect(&fixture, &daemon, 1, 1_000);
    fixture
        .t3()
        .wait_for("a new shell subscription", STEP, |_| {
            shell_requests(fixture.t3()).len() == 2
        });
    wait_synced(fixture.t3(), 2);
    wait_lines(&daemon, &["t3 reach answers"], 2);

    whole_shell(fixture.t3(), 1);
    whole_shell(fixture.t3(), 2);
    assert_eq!(
        answered_counts(&daemon),
        [first.clone(), first],
        "the resync rebuilt the facts from the new snapshot alone"
    );
    assert_eq!(fixture.t3().handshakes().len(), 2);
    assert_eq!(
        fixture.programs().t3().calls().len(),
        1,
        "the token is kept"
    );
}

/// The live Instance's shell when ticket 56 measured it: 1 824 threads in
/// one frame of 4.3 MB.
#[cfg(target_os = "linux")]
const LARGE_SHELL_THREADS: usize = 1_824;
#[cfg(target_os = "linux")]
const LARGE_SHELL_BYTES: usize = 4 * 1024 * 1024;

/// The most the daemon may hold (`RssAnon`) at rest over that shell and no
/// effort, in kB. Measured on 2026-12-22: 3.9 to 4.3 MB over thirteen
/// runs; 22 to 26 MB before ticket 56; and with one part of its fix
/// missing, 8.1 MB (the read buffer still held), 14 to 17 MB (the parse's
/// tree still built) or 9.2 MB after a reconnect (the frame's text never
/// handed back).
#[cfg(target_os = "linux")]
const LARGE_SHELL_ANON_KB: u64 = 6 * 1024;

/// How long the daemon's `RssAnon` holds still before it counts as at rest.
#[cfg(target_os = "linux")]
const STILL: Duration = Duration::from_secs(2);

/// The daemon's `RssAnon` in kB, once it has not moved for [`STILL`].
#[cfg(target_os = "linux")]
fn anon_at_rest(daemon: &Spawned) -> u64 {
    let read = || -> u64 {
        std::fs::read_to_string(format!("/proc/{}/status", daemon.pid()))
            .expect("the daemon's status")
            .lines()
            .find_map(|line| line.strip_prefix("RssAnon:"))
            .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
            .expect("the daemon's RssAnon")
    };
    let (started, mut since, mut held) = (Instant::now(), Instant::now(), read());
    while since.elapsed() < STILL {
        assert!(started.elapsed() < STEP, "RssAnon still moves: {held} kB");
        std::thread::sleep(crate::fixture::POLL);
        let now = read();
        if now != held {
            (since, held) = (Instant::now(), now);
        }
    }
    held
}

#[cfg(target_os = "linux")] // /proc: the daemon's own counts
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it asserts RssAnon, a release figure (RS-9); the sweep's release-budget step runs it"
)]
fn a_shell_of_megabytes_leaves_no_memory_behind_at_rest_nor_after_a_reconnect() {
    // Ticket 56: at rest on the box the daemon held 23 MB, of which the
    // socket's read buffer, grown to T3's shell snapshot, was 4.2 MB, and
    // the heap that snapshot's parse left scattered most of the rest.
    use crate::fake_t3::{project_row, whole_snapshot};
    let project = "5a7e2c1d-0000-4000-8000-0000000056c1";
    let row = frames::thread_row("dispatch", None);
    let threads = (0..LARGE_SHELL_THREADS)
        .map(|n| {
            frames::with(
                row.clone(),
                &[
                    ("id", json!(format!("5a7e2c1d-0000-4000-8000-{n:012}"))),
                    ("projectId", json!(project)),
                    (
                        "title",
                        json!(format!("Thread {n}, {}", "titled ".repeat(60))),
                    ),
                ],
            )
        })
        .collect();
    let snapshot = whole_snapshot(vec![project_row(project, "/srv/t3-fixture/large")], threads);
    assert!(snapshot.to_string().len() >= LARGE_SHELL_BYTES);
    let tape = shell_tape(vec![snapshot, json!({ "kind": "synchronized" })]);
    let fixture = clocked(&[]);
    fixture.t3().replay(&tape);
    fixture.t3().replay(&tape);

    let daemon = fixture.daemon();
    wait_lines(&daemon, &["t3 reach answers"], 1);
    let first = anon_at_rest(&daemon);
    fixture.t3().drop_client();
    fire_reconnect(&fixture, &daemon, 1, 1_000);
    wait_lines(&daemon, &["t3 reach answers"], 2);
    let again = anon_at_rest(&daemon);

    eprintln!(
        "a shell of {LARGE_SHELL_THREADS} threads: RssAnon {first} kB at rest, {again} kB after a reconnect"
    );
    assert_eq!(
        answered_counts(&daemon),
        vec![LARGE_SHELL_THREADS.to_string(); 2],
        "every thread was read"
    );
    assert!(first <= LARGE_SHELL_ANON_KB, "{first} kB at rest");
    assert!(again <= LARGE_SHELL_ANON_KB, "{again} kB after a reconnect");
}

#[test]
fn while_t3_does_not_answer_the_backoff_doubles_and_an_answer_resets_it() {
    let fixture = clocked(&["shell-subscribe", "shell-subscribe", "shell-subscribe"]);
    let daemon = fixture.daemon();
    wait_synced(fixture.t3(), 1);
    wait_logged(&daemon, "t3 reach answers");

    // Down: the drop, then attempts armed 1 s, 2 s and 4 s on, each refused.
    fixture.t3().stop_answering();
    for (n, after_ms) in [(1, 1_000), (2, 2_000), (3, 4_000)] {
        let before = fixture.t3().connections().len();
        fire_reconnect(&fixture, &daemon, n, after_ms);
        fixture.t3().wait_for("a refused attempt", STEP, |_| {
            fixture.t3().connections().len() > before
        });
    }
    wait_logged(&daemon, "t3 reach not answering");
    assert_eq!(
        fixture.t3().handshakes().len(),
        1,
        "no handshake while down"
    );

    // Up again: the next attempt, 8 s on, connects and resyncs the whole shell.
    fixture.t3().answer_again();
    fire_reconnect(&fixture, &daemon, 4, 8_000);
    wait_synced(fixture.t3(), 2);
    assert_eq!(shell_requests(fixture.t3()).len(), 2, "the shell resynced");
    whole_shell(fixture.t3(), 2);

    // An answer reset the backoff: the next drop waits 1 s again.
    wait_lines(&daemon, &["t3 reach answers"], 2);
    fixture.t3().drop_client();
    fire_reconnect(&fixture, &daemon, 5, 1_000);
    fixture
        .t3()
        .wait_for("a third shell subscription", STEP, |_| {
            shell_requests(fixture.t3()).len() == 3
        });
    whole_shell(fixture.t3(), 3);
}

// --- The fake T3's scripting API, through a bare WebSocket client ----------

/// A bare client of the fake T3: frames in, frames out.
struct Raw {
    socket: tungstenite::WebSocket<std::net::TcpStream>,
}

impl Raw {
    fn connect(t3: &FakeT3) -> Raw {
        let request = tungstenite::http::Request::builder()
            .uri(format!("{}?orchestrationProtocol=2", t3.url()))
            .header("Host", t3.addr().to_string())
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header(
                "Sec-WebSocket-Key",
                tungstenite::handshake::client::generate_key(),
            )
            .body(())
            .expect("a request");
        let stream = std::net::TcpStream::connect(t3.addr()).expect("the fake T3 answers");
        let (socket, _) = tungstenite::client(request, stream).expect("a WebSocket");
        socket
            .get_ref()
            .set_read_timeout(Some(STEP))
            .expect("a read timeout");
        Raw { socket }
    }

    fn send(&mut self, frame: Value) {
        self.socket
            .send(tungstenite::Message::text(frame.to_string()))
            .expect("a frame sent");
    }

    fn request(&mut self, id: &str, tag: &str, payload: Value) {
        self.send(
            json!({ "_tag": "Request", "id": id, "tag": tag, "payload": payload, "headers": [] }),
        );
    }

    /// The next frame within [`STEP`], or `None`. Chunks are acked.
    fn next(&mut self) -> Option<Value> {
        loop {
            match self.socket.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    let frame: Value = serde_json::from_str(text.as_str()).expect("JSON");
                    if frame["_tag"] == "Chunk" {
                        self.send(json!({ "_tag": "Ack", "requestId": frame["requestId"] }));
                    }
                    return Some(frame);
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }

    /// The next frame that is an `Exit` of `id`, skipping chunks.
    fn exit_of(&mut self, id: &str) -> Value {
        loop {
            let frame = self.next().unwrap_or_else(|| panic!("no Exit of {id}"));
            if frame["_tag"] == "Exit" && frame["requestId"] == id {
                return frame["exit"].clone();
            }
        }
    }

    /// The next `n` shell items the fake sends on `shell`, waiting up to
    /// [`STEP`] for each frame (never a quiet window: a loaded box only
    /// slows them).
    fn shell_items(&mut self, shell: &str, n: usize) -> Vec<Value> {
        let mut items = Vec::new();
        while items.len() < n {
            let frame = self
                .next()
                .unwrap_or_else(|| panic!("{} of {n} shell items: {items:?}", items.len()));
            if frame["_tag"] == "Chunk" && frame["requestId"] == shell {
                items.extend(frame["values"].as_array().cloned().unwrap_or_default());
            }
        }
        assert_eq!(items.len(), n, "{items:?}");
        items
    }
}

/// A bare client subscribed to the shell as `s1`, its recorded chunks read.
fn subscribed(fixture: &Fixture) -> Raw {
    let mut raw = Raw::connect(fixture.t3());
    raw.request(
        "s1",
        "orchestration.subscribeShell",
        json!({ "requestCompletionMarker": true }),
    );
    let items = raw.shell_items("s1", 3);
    assert_eq!(
        items
            .iter()
            .map(|item| item["kind"].as_str().unwrap_or_default())
            .collect::<Vec<_>>(),
        ["snapshot", "synchronized", "snapshot"],
        "the recorded snapshot, marker and snapshot"
    );
    raw
}

#[test]
fn set_thread_pushes_a_thread_s_state_on_the_client_s_shell_stream() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let mut raw = subscribed(&fixture);
    let failed = frames::thread_row("failed-api-error", None);
    let row = frames::with(failed, &[("id", json!("main-thread-1"))]);

    fixture.t3().set_thread(&row);
    fixture
        .t3()
        .set_archived_thread(&frames::with(row.clone(), &[("id", json!("room-2"))]));
    fixture.t3().remove_thread("lane-3");
    let items = raw.shell_items("s1", 3);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["kind"], "thread.updated");
    assert_eq!(items[0]["location"], "active");
    assert_eq!(items[0]["thread"]["id"], "main-thread-1");
    assert_eq!(items[0]["thread"]["status"], "failed");
    assert_eq!(items[0]["thread"]["lastErrorCode"], "api_error_400");
    assert_eq!(items[1]["location"], "archive");
    assert_eq!(items[1]["thread"]["id"], "room-2");
    assert_eq!(items[2]["kind"], "thread.removed");
    assert_eq!(items[2]["threadId"], "lane-3");
}

#[test]
fn replay_plays_a_frame_file_after_the_tape() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let mut raw = subscribed(&fixture);
    let file = fixture.root().join("replay.jsonl");
    frames::write(&file, &crate::fake_t3::scene("projection"));
    assert_eq!(frames::load(&file), crate::fake_t3::scene("projection"));

    fixture.t3().replay(&frames::load(&file));
    raw.request(
        "r1",
        "orchestration.getThreadProjection",
        json!({ "threadId": "x" }),
    );
    let exit = raw.exit_of("r1");
    assert_eq!(exit["_tag"], "Success");
    assert_eq!(
        exit["value"]["thread"]["id"],
        "4f8ebb7d-fbcf-4d67-ae7a-d3cf195b5298"
    );
}

#[test]
fn script_verify_answers_create_dispatch_read_and_archive_itself() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let mut raw = subscribed(&fixture);
    fixture.t3().script_verify(Verify {
        replies: vec!["pass CAP-1 delegated".to_owned()],
        children: vec!["child-1".to_owned()],
    });

    raw.request(
        "p1",
        "projects.mutate",
        json!({ "type": "project.create", "commandId": "c0", "projectId": "proj-1", "title": "repo", "workspaceRoot": "/r" }),
    );
    let project = raw.exit_of("p1");
    assert_eq!(project["value"]["id"], "proj-1");
    assert_eq!(project["value"]["workspaceRoot"], "/r");

    raw.request(
        "l1",
        "orchestration.launchThread",
        json!({ "threadId": "verify-1", "title": "verify", "initialMessage": { "text": "first", "attachments": [] } }),
    );
    let launched = raw.exit_of("l1");
    assert_eq!(launched["_tag"], "Success");
    assert_eq!(launched["value"]["threadId"], "verify-1");
    let shown = raw.shell_items("s1", 1);
    assert_eq!(
        shown[0]["thread"]["id"], "verify-1",
        "the launch shows on the shell"
    );

    raw.request(
        "d1",
        "orchestration.dispatchCommand",
        json!({ "type": "message.dispatch", "threadId": "verify-1", "text": "VERIFY · prompt" }),
    );
    assert_eq!(raw.exit_of("d1")["_tag"], "Success");
    raw.request(
        "g1",
        "orchestration.getThreadProjection",
        json!({ "threadId": "verify-1" }),
    );
    let read = raw.exit_of("g1");
    let texts: Vec<(&str, &str)> = read["value"]["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .map(|m| {
            (
                m["role"].as_str().unwrap_or("?"),
                m["text"].as_str().unwrap_or("?"),
            )
        })
        .collect();
    assert_eq!(
        texts,
        vec![
            ("user", "first"),
            ("user", "VERIFY · prompt"),
            ("assistant", "pass CAP-1 delegated")
        ]
    );
    assert_eq!(read["value"]["subagents"][0]["childThreadId"], "child-1");

    raw.request(
        "a1",
        "orchestration.dispatchCommand",
        json!({ "type": "thread.archive", "threadId": "verify-1" }),
    );
    assert_eq!(raw.exit_of("a1")["_tag"], "Success");
    raw.request(
        "g2",
        "orchestration.getThreadProjection",
        json!({ "threadId": "never-made" }),
    );
    let unknown = raw.exit_of("g2");
    assert_eq!(unknown["_tag"], "Failure");
    assert_eq!(
        unknown["cause"][0]["error"]["_tag"],
        "OrchestrationV2GetThreadProjectionError"
    );
    assert_eq!(unknown["cause"][0]["error"]["threadId"], "never-made");
}

// --- T3Client in-process against the fake T3 (main's ruling on ticket 50) --
//
// Only this module drives `T3Client` itself, on a current_thread runtime
// built inside each test, against the fake T3 replaying recorded frames
// (RCH-7). There is no unit test of the client.

/// The recorded run's repo, project and main thread (`manifest.json`).
const REPO: &str = "/home/bernardo/.claude/jobs/9f998988/tmp/t3-record/repo";
const PROJECT: &str = "4f0238f7-fe74-47eb-a213-b4e7d26d89ec";
const THREAD: &str = "4f8ebb7d-fbcf-4d67-ae7a-d3cf195b5298";

/// Runs `body` on a current_thread runtime of the test's own.
fn on_runtime<F: std::future::Future>(body: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(body)
}

/// A token the client can connect with, from a token file the test writes
/// (no program runs: the in-process client never issues one).
async fn token(fixture: &Fixture) -> auth::Token {
    let path = fixture.root().join("t3-token");
    let file = json!({ "token": TOKEN, "session": "s-1", "issuedAt": 1, "expiresAt": null });
    std::fs::write(&path, file.to_string()).expect("a token file");
    auth::load(&path)
        .await
        .expect("the token file reads")
        .expect("a token")
}

/// A client connected to the fixture's fake T3, with its shell synchronized.
async fn connected(fixture: &Fixture) -> (T3Client, ShellSubscription) {
    let client = T3Client::connect(&fixture.t3().url(), &token(fixture).await)
        .await
        .expect("the client connects");
    let mut shell = client.subscribe_shell().await.expect("the shell");
    loop {
        let view = tokio::time::timeout(STEP, shell.next())
            .await
            .expect("the shell answers")
            .expect("the shell is open");
        if view.synchronized {
            return (client, shell);
        }
    }
}

/// The shell view once it shows `thread`, after pushes.
async fn shown(shell: &mut ShellSubscription, thread: &str) -> ThreadState {
    loop {
        let view = tokio::time::timeout(STEP, shell.next())
            .await
            .expect("the shell answers")
            .expect("the shell is open");
        if let Some(state) = view
            .threads
            .into_iter()
            .find(|s| s.thread.as_str() == thread)
        {
            return state;
        }
    }
}

fn thread_id(text: &str) -> ThreadId {
    ThreadId::try_from(text).expect("a thread id")
}

fn create(thread: &str, first: &str) -> CreateThread {
    CreateThread {
        thread: thread_id(thread),
        repo_root: AbsPath::try_from(REPO).expect("a path"),
        instance: InstanceId::try_from("claude-personal".to_owned()).expect("an instance"),
        model: ModelId::try_from("claude-haiku-5-5").expect("a model"),
        title: "agent-flow t3-record: launch-thread".to_owned(),
        first_message: first.to_owned(),
    }
}

/// The client's acks of its shell stream's chunks.
fn acks(t3: &FakeT3) -> usize {
    let Some(shell) = t3
        .requests_of("orchestration.subscribeShell")
        .first()
        .cloned()
    else {
        return 0;
    };
    t3.received()
        .iter()
        .filter(|frame| frame["_tag"] == "Ack" && frame["requestId"] == shell["id"])
        .count()
}

/// No frame the client sent carries a `scheduledTaskId` (the field that
/// makes T3 add a sender note; fixtures README, "Consent").
fn no_scheduled_task(t3: &FakeT3) {
    for frame in t3.received() {
        assert!(!frame.to_string().contains("scheduledTaskId"), "{frame}");
    }
}

#[test]
fn the_client_subscribes_to_the_shell_with_its_token_and_the_completion_marker() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        assert!(!client.is_closed());
        // The connection acks on its own task: let it run until the fake
        // has every ack.
        let started = Instant::now();
        while acks(fixture.t3()) < 3 && started.elapsed() < STEP {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    let handshakes = fixture.t3().handshakes();
    assert_eq!(handshakes[0].path, "/ws?orchestrationProtocol=2");
    assert_eq!(
        handshakes[0].authorization.as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let shell = fixture.t3().requests_of("orchestration.subscribeShell");
    assert_eq!(
        shell[0]["payload"],
        json!({ "requestCompletionMarker": true })
    );
    let acks = fixture
        .t3()
        .received()
        .iter()
        .filter(|frame| frame["_tag"] == "Ack" && frame["requestId"] == shell[0]["id"])
        .count();
    assert_eq!(acks, 3, "every recorded chunk acked");
}

#[test]
fn an_unreadable_shell_snapshot_ends_the_subscription_never_a_synchronized_empty_shell() {
    // The recorded subscription, its snapshot holding a thread whose status
    // the client cannot read: skipped, the marker would show T3 synchronized
    // over no threads (main missing: Main down). The subscription ends
    // instead, so the reach reconnects and resyncs.
    let fixture = Fixture::builder().t3_scenes(&[]).build();
    let mut tape = crate::fake_t3::scene("shell-subscribe");
    let unreadable = frames::with(
        frames::thread_row("dispatch", None),
        &[("status", json!(7))],
    );
    tape[1].1["values"][0]["snapshot"]["threads"] = json!([unreadable]);
    fixture.t3().replay(&tape);
    on_runtime(async {
        let client = T3Client::connect(&fixture.t3().url(), &token(&fixture).await)
            .await
            .expect("the client connects");
        let mut shell = client.subscribe_shell().await.expect("the shell");
        while let Some(view) = tokio::time::timeout(STEP, shell.next())
            .await
            .expect("the shell answers or ends")
        {
            assert!(!view.synchronized, "{view:?}");
        }
    });
}

#[test]
fn an_unreadable_shell_item_is_skipped_and_the_rest_of_its_chunk_is_read() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let row = |id: &str, fields: &[(&str, Value)]| {
        let row = frames::with(frames::thread_row("dispatch", None), &[("id", json!(id))]);
        json!({ "kind": "thread.updated", "sequence": 1, "location": "active",
                "thread": frames::with(row, fields) })
    };
    let (skipped, kept) = (
        "5a7e2c1d-0000-4000-8000-0000000056a1",
        "5a7e2c1d-0000-4000-8000-0000000056a2",
    );
    let stream = crate::fake_t3::scene("shell-subscribe")[0].1["id"].clone();
    on_runtime(async {
        let (client, mut shell) = connected(&fixture).await;
        fixture.t3().replay(&[(
            crate::fake_t3::Dir::In,
            json!({ "_tag": "Chunk", "requestId": stream, "values": [
                { "kind": "a kind T3 adds later" },
                row(skipped, &[("status", json!(7))]),
                row(kept, &[]),
            ] }),
        )]);
        shown(&mut shell, kept).await;
        fixture.t3().set_thread(&frames::with(
            frames::thread_row("dispatch", None),
            &[("id", json!("5a7e2c1d-0000-4000-8000-0000000056a3"))],
        ));
        let view = tokio::time::timeout(STEP, shell.next())
            .await
            .expect("the shell answers")
            .expect("the shell is open");
        assert!(
            view.threads.iter().all(|t| t.thread.as_str() != skipped),
            "{view:?}"
        );
        assert!(!client.is_closed());
    });
}

/// Where the client's socket cuts a frame, and where a WebSocket frame's
/// length, or that of what is left after the cut, changes its form (RFC
/// 6455, 5.2): a frame at, just under and just over each of these reads
/// whole.
const FRAME_EDGES: [usize; 5] = [
    32 * 1024,
    32 * 1024 + 125,
    64 * 1024,
    96 * 1024,
    5 * 1024 * 1024,
];

#[test]
fn a_frame_of_any_size_reaches_the_client_whole_and_the_next_one_after_it() {
    use crate::fake_t3::project_row;
    const ID: &str = "5a7e2c1d-0000-4000-8000-0000000056b1";
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let t3 = fixture.t3();
    let push = |title: &str, padding: &str| {
        t3.set_project(&frames::with(
            project_row(ID, "/srv/t3-fixture/frames"),
            &[("title", json!(title)), ("faviconPath", json!(padding))],
        ));
    };
    // The size of the frame that pushed `title`. The fake notes a frame once
    // it is sent, so the client may show it first.
    let sent_as = |title: &str| {
        let pushed = |frame: &&Value| frame["values"][0]["project"]["title"] == title;
        t3.wait_for_sent("the push", STEP, |sent| sent.iter().any(|f| pushed(&f)));
        let sent = t3.sent();
        let frame = sent.iter().find(pushed).expect("the push");
        frame.to_string().len()
    };
    on_runtime(async {
        let (_client, mut shell) = connected(&fixture).await;
        let mut read = async |title: &str| loop {
            let view = tokio::time::timeout(STEP, shell.next())
                .await
                .expect("the shell answers")
                .expect("the shell is open");
            if view.projects.iter().any(|p| p.title.as_str() == title) {
                return sent_as(title);
            }
        };
        for edge in FRAME_EDGES {
            for size in edge - 2..=edge + 2 {
                let bare = format!("{size}, bare");
                push(&bare, "");
                let room = size - read(&bare).await;
                let title = format!("{size}, full");
                // Two bytes a letter, so some cuts fall inside one.
                let padding = format!("{}{}", "x".repeat(room % 2), "\u{e9}".repeat(room / 2));
                push(&title, &padding);
                assert_eq!(read(&title).await, size);
            }
        }
    });
}

#[test]
fn create_thread_makes_the_project_then_launches_with_the_first_message_in_one_call() {
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe", "project-create", "launch-thread"])
        .build();
    let first = "/agent-flow:init build the reach";
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        let made = client
            .create_thread(create(THREAD, first))
            .await
            .expect("create_thread");
        assert_eq!(made.as_str(), THREAD);
    });

    let tags: Vec<String> = fixture
        .t3()
        .requests()
        .iter()
        .map(|frame| frame["tag"].as_str().unwrap_or("?").to_owned())
        .collect();
    assert_eq!(
        tags,
        [
            "orchestration.subscribeShell",
            "projects.mutate",
            "orchestration.launchThread"
        ]
    );
    let project = &fixture.t3().requests_of("projects.mutate")[0]["payload"];
    assert_eq!(project["type"], "project.create");
    assert_eq!(project["workspaceRoot"], REPO);
    assert_eq!(project["title"], "repo");
    let launch = &fixture.t3().requests_of("orchestration.launchThread")[0]["payload"];
    assert_eq!(launch["threadId"], THREAD, "the caller's id");
    assert_eq!(launch["projectId"], PROJECT, "the project T3 made");
    assert_eq!(
        launch["initialMessage"]["text"], first,
        "the first message, as given"
    );
    assert_eq!(launch["creationSource"], "server");
    assert_eq!(
        launch["modelSelection"],
        json!({ "instanceId": "claude-personal", "model": "claude-haiku-5-5" })
    );
    assert_eq!(launch["workspaceStrategy"], json!({ "type": "root" }));
    no_scheduled_task(fixture.t3());
}

#[test]
fn create_thread_finds_a_project_t3_already_holds() {
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe", "project-create", "launch-thread"])
        .build();
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        client
            .create_thread(create(THREAD, "first"))
            .await
            .expect("the first create");
        // The shell now shows the project rooted at the repo.
        fixture.t3().script_verify(Verify::default());
        let second = "5a7e2c1d-0000-4000-8000-0000000000b2";
        let made = client
            .create_thread(create(second, "second"))
            .await
            .expect("the second create");
        assert_eq!(made.as_str(), second);
    });
    assert_eq!(fixture.t3().requests_of("projects.mutate").len(), 1);
    let launches = fixture.t3().requests_of("orchestration.launchThread");
    assert_eq!(launches.len(), 2);
    assert_eq!(launches[1]["payload"]["projectId"], PROJECT);
}

// Ticket 108: on the Mac, a long-running daemon's `harness verify` was
// refused `projects.mutate` (T3's `ProjectConflictError`, 0.1.15 and later: the
// workspace already belonged to a project) until the daemon restarted. The
// cause: T3 sends a project enrichment as a `snapshot` item holding only the
// projects whose repository identity just resolved, and no threads; the
// client read it as the whole shell and dropped every other project.

/// Another repo, whose repository identity T3 resolves mid-run.
const OTHER_REPO: &str = "/home/bernardo/.claude/jobs/9f998988/tmp/t3-record/other";
const OTHER_PROJECT: &str = "5a7e2c1d-0000-4000-8000-00000000a108";

/// The recorded shell subscription, its chunks these items in order.
fn shell_tape(items: Vec<Value>) -> Vec<(crate::fake_t3::Dir, Value)> {
    use crate::fake_t3::Dir;
    let request = json!({
        "_tag": "Request", "id": "1", "tag": "orchestration.subscribeShell",
        "payload": { "requestCompletionMarker": true }, "headers": [],
    });
    std::iter::once((Dir::Out, request))
        .chain(items.into_iter().map(|item| {
            (
                Dir::In,
                json!({ "_tag": "Chunk", "requestId": "1", "values": [item] }),
            )
        }))
        .collect()
}

/// A create in `root` rather than the recorded repo.
fn create_in(thread: &str, root: &str) -> CreateThread {
    CreateThread {
        repo_root: AbsPath::try_from(root).expect("a path"),
        ..create(thread, "first")
    }
}

/// Waits until the client has acked `n` chunks of its shell stream.
async fn acked(fixture: &Fixture, n: usize) {
    let started = Instant::now();
    while acks(fixture.t3()) < n && started.elapsed() < STEP {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(acks(fixture.t3()), n, "every shell item reached the client");
}

/// The `projectId` of each launch, in order.
fn launched_projects(t3: &FakeT3) -> Vec<Value> {
    t3.requests_of("orchestration.launchThread")
        .iter()
        .map(|launch| launch["payload"]["projectId"].clone())
        .collect()
}

#[test]
fn a_project_enrichment_keeps_every_project_and_thread_the_shell_holds() {
    use crate::fake_t3::{enrichment, project_row, whole_snapshot};
    let fixture = Fixture::builder().build();
    let main = frames::with(
        frames::thread_row("launch-thread", None),
        &[("id", json!(THREAD))],
    );
    fixture.t3().replay(&shell_tape(vec![
        whole_snapshot(vec![project_row(PROJECT, REPO)], vec![main]),
        json!({ "kind": "synchronized" }),
        enrichment(vec![project_row(OTHER_PROJECT, OTHER_REPO)]),
    ]));
    let second = "5a7e2c1d-0000-4000-8000-0000000000b2";
    let third = "5a7e2c1d-0000-4000-8000-0000000000b3";
    on_runtime(async {
        let (client, mut shell) = connected(&fixture).await;
        acked(&fixture, 3).await;
        // A push after the enrichment: the view it shows has seen both.
        let pushed = "5a7e2c1d-0000-4000-8000-0000000000c3";
        fixture.t3().set_thread(&frames::with(
            frames::thread_row("launch-thread", None),
            &[("id", json!(pushed))],
        ));
        let threads = threads_once_shown(&mut shell, pushed).await;
        assert!(
            threads.iter().any(|state| state.thread.as_str() == THREAD),
            "the enrichment dropped no thread: {threads:?}"
        );

        fixture.t3().script_verify(Verify::default());
        let made = client
            .create_thread(create(second, "first"))
            .await
            .expect("create_thread in a repo T3 holds a project for");
        assert_eq!(made.as_str(), second);
        // The enrichment's own project joins the ones the shell holds: in
        // 0.1.15's `project-create.jsonl` it is the only item that
        // announces a new project.
        client
            .create_thread(create_in(third, OTHER_REPO))
            .await
            .expect("create_thread in the enriched repo");
    });
    assert!(
        fixture.t3().requests_of("projects.mutate").is_empty(),
        "no second project for a repo the shell showed"
    );
    assert_eq!(
        launched_projects(fixture.t3()),
        [json!(PROJECT), json!(OTHER_PROJECT)]
    );
}

#[test]
fn project_updated_adds_a_project_and_project_removed_drops_one() {
    use crate::fake_t3::{project_removed, project_row, project_updated, whole_snapshot};
    let fixture = Fixture::builder().build();
    fixture.t3().replay(&shell_tape(vec![
        whole_snapshot(vec![project_row(PROJECT, REPO)], Vec::new()),
        json!({ "kind": "synchronized" }),
        project_updated(project_row(OTHER_PROJECT, OTHER_REPO)),
        project_removed(PROJECT),
    ]));
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        acked(&fixture, 4).await;
        fixture.t3().script_verify(Verify::default());
        client
            .create_thread(create_in(THREAD, OTHER_REPO))
            .await
            .expect("create_thread in the updated project's repo");
        client
            .create_thread(create_in("5a7e2c1d-0000-4000-8000-0000000000b2", REPO))
            .await
            .expect("create_thread in the removed project's repo");
    });
    let mutations = fixture.t3().requests_of("projects.mutate");
    assert_eq!(
        mutations.len(),
        1,
        "only the removed project's repo is made"
    );
    assert_eq!(mutations[0]["payload"]["workspaceRoot"], REPO);
    assert_eq!(
        launched_projects(fixture.t3()),
        [
            json!(OTHER_PROJECT),
            mutations[0]["payload"]["projectId"].clone()
        ]
    );
}

/// Every thread of the first shell view that shows `thread`.
async fn threads_once_shown(shell: &mut ShellSubscription, thread: &str) -> Vec<ThreadState> {
    loop {
        let view = tokio::time::timeout(STEP, shell.next())
            .await
            .expect("the shell answers")
            .expect("the shell is open");
        if view.threads.iter().any(|s| s.thread.as_str() == thread) {
            return view.threads;
        }
    }
}

#[test]
fn create_thread_adopts_the_project_t3_holds_when_the_shell_does_not_show_it() {
    const HELD: &str = "1197a944-0000-4000-8000-000000000108";
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        fixture.t3().script_verify(Verify::default());
        fixture.t3().hold_project(HELD, REPO);
        let made = client
            .create_thread(create(THREAD, "first"))
            .await
            .expect("create_thread adopts the project T3 holds");
        assert_eq!(made.as_str(), THREAD);
    });
    let t3 = fixture.t3();
    let mutations = t3.requests_of("projects.mutate");
    assert_eq!(mutations.len(), 1, "one create, refused; never a second");
    let shells = shell_requests(t3);
    assert_eq!(shells.len(), 2, "the projects re-read from a whole shell");
    assert_eq!(
        shells[1]["payload"],
        json!({ "requestCompletionMarker": true })
    );
    let launches = t3.requests_of("orchestration.launchThread");
    assert_eq!(launches.len(), 1);
    assert_eq!(
        launches[0]["payload"]["projectId"], HELD,
        "the project T3 holds"
    );
    t3.wait_for("the re-read closed", STEP, |frames| {
        frames
            .iter()
            .any(|frame| frame["_tag"] == "Interrupt" && frame["requestId"] == shells[1]["id"])
    });
}

#[test]
fn dispatch_read_and_archive_go_out_as_recorded_and_read_back() {
    let fixture = Fixture::builder()
        .t3_scenes(&[
            "shell-subscribe",
            "project-create",
            "launch-thread",
            "thread-subscribe",
            "dispatch-server",
            "projection",
            "rpc-error",
            "archive",
        ])
        .build();
    let text = dispatch_text(Dispatch::Send {
        number: SendNumber::try_from(3).expect("a Send number"),
        body: "2 actions",
    });
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        let thread = client
            .create_thread(create(THREAD, "first"))
            .await
            .expect("create_thread");
        let mut stream = client.subscribe_thread(&thread).await.expect("the thread");
        let first = tokio::time::timeout(STEP, stream.next())
            .await
            .expect("the thread answers");
        assert_eq!(first, Some(ThreadChange::Snapshot));

        client.dispatch(&thread, &text).await.expect("dispatch");

        let read = client.read_thread(&thread).await.expect("read_thread");
        assert_eq!(read.thread.as_str(), THREAD);
        assert_eq!(read.run, ThreadRun::Completed);
        assert_eq!(
            read.instance.as_ref().map(InstanceId::as_str),
            Some("claude-personal")
        );
        assert_eq!(
            read.model.as_ref().map(ModelId::as_str),
            Some("claude-haiku-5-5")
        );
        assert_eq!(read.messages.len(), 8);
        assert_eq!(read.messages[0].author, MessageAuthor::User);
        assert!(read.messages[0].text.starts_with("AF-PROOF-7fdc3d9b"));
        assert_eq!(read.messages[1].author, MessageAuthor::Assistant);
        assert_eq!(read.messages[1].text, "AF-PROOF-7fdc3d9b: READY");

        let unknown = thread_id("9f637dd0-2c29-4a49-8964-fa77dc730aa4");
        let refused = client
            .read_thread(&unknown)
            .await
            .expect_err("no such thread");
        assert!(
            refused.to_string().starts_with(
                "T3 refused orchestration.getThreadProjection: OrchestrationV2GetThreadProjectionError"
            ),
            "{refused}"
        );

        client.archive(&thread).await.expect("archive");
    });

    let thread_streams = fixture.t3().requests_of("orchestration.subscribeThread");
    assert_eq!(thread_streams[0]["payload"], json!({ "threadId": THREAD }));
    let commands = fixture.t3().requests_of("orchestration.dispatchCommand");
    assert_eq!(commands.len(), 2);
    let sent = &commands[0]["payload"];
    assert_eq!(sent["type"], "message.dispatch");
    assert_eq!(sent["threadId"], THREAD);
    assert_eq!(sent["createdBy"], "user");
    assert_eq!(sent["creationSource"], "server");
    assert_eq!(sent["text"], text.as_str());
    assert_eq!(sent["attachments"], json!([]));
    assert_eq!(sent["dispatchMode"], json!({ "type": "start_immediately" }));
    let archived = &commands[1]["payload"];
    assert_eq!(archived["type"], "thread.archive");
    assert_eq!(archived["threadId"], THREAD);
    let reads = fixture
        .t3()
        .requests_of("orchestration.getThreadProjection");
    assert_eq!(reads.len(), 2, "one getThreadProjection per read");
    assert_eq!(reads[0]["payload"], json!({ "threadId": THREAD }));
    no_scheduled_task(fixture.t3());
}

#[test]
fn dispatch_text_builds_the_four_headers_and_names_its_maker() {
    let send = dispatch_text(Dispatch::Send {
        number: SendNumber::try_from(4).expect("a Send number"),
        body: "1 action · 12:04",
    });
    let answer = dispatch_text(Dispatch::Answer {
        ask: AskNumber::try_from(7).expect("an ask number"),
        words: "Option B, keep the cap",
    });
    let ring = dispatch_text(Dispatch::Ring);
    let verify = dispatch_text(Dispatch::Verify {
        prompt: "call delegate_task, then t3_thread_send",
    });
    assert_eq!(
        send.as_str(),
        "SEND 4 · from Bernardo on the Board · created by agent-flow · 1 action · 12:04"
    );
    assert_eq!(
        answer.as_str(),
        "ANSWER 7 · from Bernardo on the Board · created by agent-flow · Option B, keep the cap"
    );
    assert_eq!(
        ring.as_str(),
        "RING · from the Board · created by agent-flow · run the drill"
    );
    assert_eq!(
        verify.as_str(),
        "VERIFY · from agent-flow harness verify · created by agent-flow · call delegate_task, then t3_thread_send"
    );
}

#[test]
fn no_module_but_dispatch_rs_builds_a_dispatched_header() {
    // The head's words are written once, in words.rs (CHIP-10); only
    // dispatch_text builds a dispatched head from them, and `room pending`
    // prints the same Send head (ADR 0009: one formatter).
    assert_eq!(
        sources_naming(&["created by agent-flow"]),
        ["schema/src/words.rs"]
    );
    assert_eq!(
        sources_naming(&["DISPATCH_MAKER", "send_head("]),
        [
            "cli/src/verbs/room.rs",
            "schema/src/words.rs",
            "t3/src/dispatch.rs"
        ]
    );
}

#[test]
fn no_crate_but_t3_names_a_t3_method_or_wire_type() {
    let named = sources_naming(&[
        "orchestration.",
        "projects.mutate",
        "OrchestrationV2",
        "subscribeShell",
        "launchThread",
        "dispatchCommand",
        "getThreadProjection",
        "assets.createUrl",
        "subscribeServerConfig",
    ]);
    assert!(named.contains(&"t3/src/client.rs".to_owned()), "{named:?}");
    assert!(
        named.iter().all(|path| path.starts_with("t3/src/")),
        "{named:?}"
    );
}

/// The crate source files (`crates/*/src`, relative to `crates`, sorted)
/// with a line outside a comment that holds one of `needles`.
fn sources_naming(needles: &[&str]) -> Vec<String> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the crates folder");
    let mut stack: Vec<std::path::PathBuf> = std::fs::read_dir(&crates)
        .expect("the crates folder")
        .flatten()
        .map(|entry| entry.path().join("src"))
        .filter(|src| src.is_dir())
        .collect();
    let mut named = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a source folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && std::fs::read_to_string(&path)
                    .unwrap_or_default()
                    .lines()
                    .any(|line| {
                        !line.trim_start().starts_with("//")
                            && needles.iter().any(|needle| line.contains(needle))
                    })
            {
                named.push(
                    path.strip_prefix(&crates)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                );
            }
        }
    }
    named.sort();
    named
}

#[test]
fn the_shell_reads_each_recorded_thread_state_in_the_schema_s_words() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    let row =
        |scene: &str, id: &str| frames::with(frames::thread_row(scene, None), &[("id", json!(id))]);
    on_runtime(async {
        let (_client, mut shell) = connected(&fixture).await;
        let t3 = fixture.t3();

        t3.set_thread(&row("failed-api-error", "t-api"));
        let api = shown(&mut shell, "t-api").await;
        assert_eq!(
            (api.run, api.failure),
            (ThreadRun::Failed, Some(FailureCause::ApiError))
        );

        t3.set_thread(&row("synthetic-failed-usage-limit", "t-limit"));
        let limit = shown(&mut shell, "t-limit").await;
        assert_eq!(limit.failure, Some(FailureCause::ApiError));

        t3.set_thread(&row("failed-workspace-missing", "t-ws"));
        assert_eq!(
            shown(&mut shell, "t-ws").await.failure,
            Some(FailureCause::Other)
        );

        t3.set_thread(&row("synthetic-failed-unknown", "t-unknown"));
        assert_eq!(
            shown(&mut shell, "t-unknown").await.failure,
            Some(FailureCause::Unreadable)
        );

        t3.set_thread(&row("permission-prompt", "t-prompt"));
        let prompt = shown(&mut shell, "t-prompt").await;
        assert_eq!(prompt.run, ThreadRun::Running);
        assert!(prompt.pending_runtime_request);
        assert!(prompt.pending_since.is_some());

        t3.set_thread(&row("waiting-background", "t-bg"));
        let waiting = shown(&mut shell, "t-bg").await;
        assert_eq!(
            waiting.run,
            ThreadRun::Waiting,
            "completed with awaited work"
        );
        assert_eq!(waiting.steps, vec![StepKind::Command]);

        t3.set_thread(&row("synthetic-waiting-status", "t-wait"));
        assert_eq!(shown(&mut shell, "t-wait").await.run, ThreadRun::Waiting);

        t3.set_thread(&row("cancelled-queued", "t-cancel"));
        assert_eq!(
            shown(&mut shell, "t-cancel").await.run,
            ThreadRun::Cancelled
        );

        t3.set_thread(&row("interrupted-stop", "t-stop"));
        assert_eq!(
            shown(&mut shell, "t-stop").await.run,
            ThreadRun::Interrupted
        );

        let reply = frames::with(
            row("launch-thread", "t-reply"),
            &[(
                "latestVisibleMessage",
                json!({ "id": "m-1", "role": "assistant", "text": "READY B50 at abc123", "updatedAt": "2026-12-12T00:56:11.249Z" }),
            )],
        );
        t3.set_thread(&reply);
        let replied = shown(&mut shell, "t-reply").await;
        assert_eq!(replied.last_reply, Some(ReplyWord::Ready));
        assert!(replied.last_assistant_at.is_some());
        assert_eq!(
            replied
                .agent
                .as_ref()
                .map(|agent| (agent.provider, agent.model.as_str())),
            Some((Provider::Anthropic, "claude-haiku-5-5"))
        );

        t3.set_archived_thread(&row("launch-thread", "t-archived"));
        assert!(shown(&mut shell, "t-archived").await.archived);

        t3.remove_thread("t-api");
        loop {
            let view = tokio::time::timeout(STEP, shell.next())
                .await
                .expect("the shell answers")
                .expect("open");
            if view.threads.iter().all(|s| s.thread.as_str() != "t-api") {
                break;
            }
        }
    });
}

#[test]
fn a_verify_run_reads_back_its_replies_and_children_through_the_client() {
    let fixture = Fixture::builder().t3_scenes(&["shell-subscribe"]).build();
    fixture.t3().script_verify(Verify {
        replies: vec!["pass CAP-1 delegated".to_owned()],
        children: vec!["0c1d2e3f-0000-4000-8000-00000000c001".to_owned()],
    });
    on_runtime(async {
        let (client, _shell) = connected(&fixture).await;
        let thread = "7b6a5c4d-0000-4000-8000-0000000000a1";
        client
            .create_thread(create(thread, "first"))
            .await
            .expect("create_thread");
        let prompt = dispatch_text(Dispatch::Verify {
            prompt: "run CAP-1",
        });
        client
            .dispatch(&thread_id(thread), &prompt)
            .await
            .expect("dispatch");
        let read = client.read_thread(&thread_id(thread)).await.expect("read");
        let texts: Vec<(MessageAuthor, &str)> = read
            .messages
            .iter()
            .map(|message| (message.author, message.text.as_str()))
            .collect();
        assert_eq!(
            texts,
            vec![
                (MessageAuthor::User, "first"),
                (MessageAuthor::User, prompt.as_str()),
                (MessageAuthor::Assistant, "pass CAP-1 delegated"),
            ]
        );
        assert_eq!(
            read.children
                .iter()
                .map(ThreadId::as_str)
                .collect::<Vec<_>>(),
            ["0c1d2e3f-0000-4000-8000-00000000c001"]
        );
        client.archive(&thread_id(thread)).await.expect("archive");
    });
}

// --- The build probe (ADR 0034; spec "Foundation" probes table) ------------

/// Waits until the shell shows `thread` settled (completed or idle) after a turn.
async fn settled(shell: &mut ShellSubscription, thread: &ThreadId, limit: Duration) {
    let started = Instant::now();
    loop {
        let left = limit.saturating_sub(started.elapsed());
        let view = tokio::time::timeout(left, shell.next())
            .await
            .expect("the turn settles in time")
            .expect("the shell is open");
        if view.threads.iter().any(|state| {
            state.thread == *thread && matches!(state.run, ThreadRun::Completed | ThreadRun::Idle)
        }) {
            return;
        }
    }
}

/// `t3 <args>` on the test's own PATH: the real T3 CLI.
fn real_t3(args: &[&str]) -> std::process::Output {
    std::process::Command::new("t3")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the real t3 runs")
}

/// The probe's cleanup when it fails part way: the throwaway project goes
/// with its threads and the issued session is revoked, best effort, so a
/// failing probe leaves nothing behind either. The passing path checks each
/// step itself and then disarms it.
struct ProbeCleanup {
    repo_root: String,
    token_file: std::path::PathBuf,
    armed: bool,
}

impl Drop for ProbeCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = real_t3(&["project", "remove", "--force", &self.repo_root]);
        let session = std::fs::read(&self.token_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|file| file["session"].as_str().map(str::to_owned));
        if let Some(session) = session {
            let _ = real_t3(&["auth", "session", "revoke", &session]);
        }
    }
}

/// The client against the real T3 0.1.15 on this box, beyond ticket 24's
/// proof: the token from the auth adapter (0600, never printed), the shell,
/// a thread created with its first message in one call, a thread
/// subscription, a `VERIFY` dispatch, one read, archive; then the throwaway
/// project goes (`t3 project remove --force`, its threads with it), T3
/// itself shows the thread gone (a fresh shell lacks it, reading it is
/// refused) and the session is revoked, so nothing is left behind. Every
/// `t3` run's exit status is checked. Run once by hand, with T3's address in
/// AF_T3_PROBE_URL (there is no default):
/// `AF_T3_PROBE_URL=ws://<host>:3773/ws cargo nextest run -p agent-flow-cli --test seam1 --run-ignored only -E 'test(probe)' --no-capture`.
#[test]
#[ignore = "the build probe: reaches the real T3 on this box; run by hand"]
fn probe_the_client_against_the_real_t3() {
    let address = std::env::var("AF_T3_PROBE_URL")
        .expect("AF_T3_PROBE_URL: T3's address, ws://<host>:3773/ws");
    let work = tempfile::Builder::new()
        .prefix("af-t3-probe-")
        .tempdir()
        .expect("a work folder");
    let repo = work.path().join("repo");
    std::fs::create_dir_all(&repo).expect("the throwaway repo");
    let repo_root = repo.display().to_string();
    let token_file = work.path().join("t3-token");
    let mut cleanup = ProbeCleanup {
        repo_root: repo_root.clone(),
        token_file: token_file.clone(),
        armed: true,
    };
    let version = real_t3(&["--version"]);
    assert!(version.status.success(), "t3 --version failed");
    println!("T3: {}", String::from_utf8_lossy(&version.stdout).trim());

    let thread = thread_id(&uuid::Uuid::new_v4().to_string());
    on_runtime(async {
        let now = agent_flow_schema::vocab::EpochMs(
            u64::try_from(jiff::Timestamp::now().as_millisecond()).expect("after the epoch"),
        );
        let token = auth::current(&token_file, now).await.expect("the token");
        let mode = std::fs::metadata(&token_file)
            .expect("the token file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let life = token
            .expires_at()
            .map(|at| (at.0 - token.issued_at().0) / 86_400_000);
        println!("token: file 0600, life {life:?} days, renewed at half");

        let client = T3Client::connect(&address, &token).await.expect("connect");
        let mut shell = client.subscribe_shell().await.expect("the shell");
        loop {
            let view = tokio::time::timeout(STEP, shell.next())
                .await
                .expect("the shell answers")
                .expect("open");
            if view.synchronized {
                println!("shell: synchronized, {} threads", view.threads.len());
                break;
            }
        }

        let made = client
            .create_thread(CreateThread {
                thread: thread.clone(),
                repo_root: AbsPath::try_from(repo_root.as_str()).expect("a path"),
                instance: InstanceId::try_from("claude-personal".to_owned()).expect("an instance"),
                model: ModelId::try_from("claude-haiku-5-5").expect("a model"),
                title: "agent-flow build probe 50".to_owned(),
                first_message:
                    "AF-PROBE-50 · reply with exactly READY and nothing else. Use no tool."
                        .to_owned(),
            })
            .await
            .expect("create_thread");
        assert_eq!(made, thread);
        println!("created: {thread} in a new project at {repo_root}");
        let mut stream = client.subscribe_thread(&thread).await.expect("the thread");
        let first = tokio::time::timeout(STEP, stream.next())
            .await
            .expect("the thread answers");
        println!("thread subscription: {first:?}");
        settled(&mut shell, &thread, Duration::from_secs(120)).await;

        let prompt = dispatch_text(Dispatch::Verify {
            prompt: "AF-PROBE-50 · reply with exactly DONE and nothing else. Use no tool.",
        });
        client.dispatch(&thread, &prompt).await.expect("dispatch");
        loop {
            let view = tokio::time::timeout(Duration::from_secs(60), shell.next())
                .await
                .expect("the dispatch starts a turn")
                .expect("open");
            if view
                .threads
                .iter()
                .any(|s| s.thread == thread && s.run.in_turn())
            {
                break;
            }
        }
        settled(&mut shell, &thread, Duration::from_secs(120)).await;

        let read = client.read_thread(&thread).await.expect("read_thread");
        for message in &read.messages {
            println!("read: {:?}: {}", message.author, message.text);
        }
        assert_eq!(read.messages.len(), 4);
        assert_eq!(
            read.messages[2].text,
            prompt.as_str(),
            "the header reached T3 verbatim"
        );
        assert_eq!(read.messages[3].author, MessageAuthor::Assistant);

        // T3 holds the thread in the throwaway project (the control for the
        // check after the removal).
        let listed = real_t3(&["thread", "list", "--project", &repo_root, "--json"]);
        assert!(listed.status.success(), "t3 thread list failed");
        assert!(
            String::from_utf8_lossy(&listed.stdout).contains(thread.as_str()),
            "t3 thread list does not show {thread}"
        );

        drop(stream);
        client.archive(&thread).await.expect("archive");
        loop {
            let view = tokio::time::timeout(STEP, shell.next())
                .await
                .expect("the archive shows")
                .expect("open");
            if view
                .threads
                .iter()
                .all(|s| s.thread != thread || s.archived)
            {
                println!("archived: {thread} left the active threads");
                break;
            }
        }
        drop(shell);

        let removed = real_t3(&["project", "remove", "--force", &repo_root]);
        println!(
            "project removed with its threads: exit {:?}",
            removed.status.code()
        );
        assert!(removed.status.success(), "t3 project remove failed");

        // T3 itself says the thread is gone: a fresh whole shell does not
        // show it, archived or not, and reading it is refused.
        let mut fresh = client.subscribe_shell().await.expect("a fresh shell");
        let view = loop {
            let view = tokio::time::timeout(STEP, fresh.next())
                .await
                .expect("the shell answers")
                .expect("open");
            if view.synchronized {
                break view;
            }
        };
        let shown = view.threads.iter().any(|s| s.thread == thread);
        println!(
            "fresh shell: {} threads, {thread} shown: {shown}",
            view.threads.len()
        );
        assert!(!shown, "{thread} left behind in the shell");
        let read = client.read_thread(&thread).await;
        println!("read after removal: {read:?}");
        assert!(
            matches!(read, Err(agent_flow_t3::T3Error::Refused { .. })),
            "{thread} still readable"
        );
    });

    let file: Value =
        serde_json::from_slice(&std::fs::read(&token_file).expect("the token file")).expect("JSON");
    let session = file["session"].as_str().expect("a session id").to_owned();
    assert!(
        real_t3(&["auth", "session", "revoke", &session])
            .status
            .success()
    );
    let sessions = real_t3(&["auth", "session", "list", "--json"]);
    assert!(sessions.status.success(), "t3 auth session list failed");
    let kept = String::from_utf8_lossy(&sessions.stdout).contains(&session);
    println!("session {session} revoked, still listed: {kept}");
    assert!(!kept);
    cleanup.armed = false;
}

// ---------------------------------------------------------------------------
// The Projects kept whole (ticket 15; RCH-10, RCH-6, RCH-7; ADR 0043): the
// shell's projects reach the daemon's facts as T3 holds them, each thread
// with its project, and follow T3's pushes.

/// The five projects `synthetic-projects.jsonl` puts on the fake's shell.
const ATLAS: &str = "5a7e2c1d-0000-4000-8000-0000000015a1";
const LIGHTHOUSE: &str = "5a7e2c1d-0000-4000-8000-0000000015a2";
const GREENHOUSE: &str = "5a7e2c1d-0000-4000-8000-0000000015a3";
const MILL_WORKS: &str = "5a7e2c1d-0000-4000-8000-0000000015a4";
const PLAIN: &str = "5a7e2c1d-0000-4000-8000-0000000015a5";

/// The daemon's facts, asked on its local socket as a verb asks them.
fn daemon_facts(fixture: &Fixture) -> Value {
    let answer = crate::operate::ask(fixture, &json!({ "op": "facts", "effort": null }));
    assert_eq!(answer["kind"], "facts", "{answer}");
    answer["facts"].clone()
}

/// The facts once `done` holds of them.
fn facts_once(fixture: &Fixture, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    loop {
        let facts = daemon_facts(fixture);
        if done(&facts) {
            return facts;
        }
        assert!(
            started.elapsed() < STEP,
            "the facts never showed {what}: {facts}"
        );
        std::thread::sleep(crate::fixture::POLL);
    }
}

/// The facts' projects; none when the list is left out.
fn projects_of(facts: &Value) -> Vec<Value> {
    facts["projects"].as_array().cloned().unwrap_or_default()
}

/// The project `id` of the facts.
fn project_of(facts: &Value, id: &str) -> Option<Value> {
    projects_of(facts)
        .into_iter()
        .find(|project| project["id"] == id)
}

#[test]
fn the_facts_hold_each_thread_s_project_and_the_shell_s_projects_whole() {
    use crate::fake_t3::{Dir, project_row, whole_snapshot};
    let fixture = clocked(&["shell-subscribe", "synthetic-projects"]);
    let daemon = fixture.daemon();
    facts_once(&fixture, "the five projects", |facts| {
        projects_of(facts).len() == 5
    });
    // Pushed once the shell is whole: a push before its snapshot is replaced.
    let thread = "5a7e2c1d-0000-4000-8000-0000000015b1";
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("launch-thread", None),
        &[("id", json!(thread)), ("projectId", json!(LIGHTHOUSE))],
    ));

    let facts = facts_once(&fixture, "the thread", |facts| {
        facts["threads"]
            .as_array()
            .is_some_and(|threads| threads.iter().any(|t| t["thread"] == thread))
    });
    assert_eq!(
        projects_of(&facts),
        [
            json!({ "id": ATLAS, "title": "Atlas", "icon": null }),
            json!({ "id": LIGHTHOUSE, "title": "Lighthouse",
                    "icon": { "kind": "lucide", "name": "rocket", "color": "violet" } }),
            json!({ "id": GREENHOUSE, "title": "Greenhouse",
                    "icon": { "kind": "emoji", "emoji": "🌱" } }),
            json!({ "id": MILL_WORKS, "title": "Mill Works",
                    "icon": { "kind": "monogram", "text": "MW", "color": "teal" } }),
            json!({ "id": PLAIN, "title": "Plain", "icon": null }),
        ]
    );
    let shown = facts["threads"]
        .as_array()
        .and_then(|threads| threads.iter().find(|t| t["thread"] == thread))
        .cloned()
        .expect("the thread");
    assert_eq!(shown["project"], LIGHTHOUSE, "{shown}");

    // `project.updated` renames a project and changes its explicit icon.
    fixture.t3().set_project(&frames::with(
        crate::fake_t3::project_row(LIGHTHOUSE, "/srv/t3-fixture/lighthouse"),
        &[
            ("title", json!("Lighthouse Two")),
            ("projectIcon", json!({ "kind": "emoji", "emoji": "🗼" })),
        ],
    ));
    let facts = facts_once(&fixture, "the renamed project", |facts| {
        project_of(facts, LIGHTHOUSE).is_some_and(|p| p["title"] == "Lighthouse Two")
    });
    assert_eq!(
        project_of(&facts, LIGHTHOUSE),
        Some(json!({ "id": LIGHTHOUSE, "title": "Lighthouse Two",
                     "icon": { "kind": "emoji", "emoji": "🗼" } }))
    );
    assert_eq!(projects_of(&facts).len(), 5, "the others stay");

    // A Lucide icon carrying T3's legacy monogram text reads as T3 reads
    // it: a monogram (`ReceivedProjectIcon`).
    fixture.t3().set_project(&frames::with(
        crate::fake_t3::project_row(ATLAS, "/srv/t3-fixture/atlas"),
        &[
            ("title", json!("Atlas")),
            (
                "projectIcon",
                json!({ "kind": "lucide", "name": "map", "color": "sky", "monogramText": "AT" }),
            ),
        ],
    ));
    let facts = facts_once(&fixture, "the legacy monogram", |facts| {
        project_of(facts, ATLAS).is_some_and(|p| !p["icon"].is_null())
    });
    assert_eq!(
        project_of(&facts, ATLAS).map(|p| p["icon"].clone()),
        Some(json!({ "kind": "monogram", "text": "AT", "color": "sky" }))
    );

    // `project.removed` drops one.
    fixture.t3().remove_project(PLAIN);
    let facts = facts_once(&fixture, "the project dropped", |facts| {
        project_of(facts, PLAIN).is_none()
    });
    assert_eq!(projects_of(&facts).len(), 4, "{facts}");

    // A whole snapshot replaces them, on the same connection: a project it
    // holds comes as it says (Greenhouse loses its emoji), one it lacks is
    // dropped, and so is the pushed thread.
    let other = "5a7e2c1d-0000-4000-8000-0000000015a6";
    let snapshot = whole_snapshot(
        vec![
            project_row(GREENHOUSE, "/srv/t3-fixture/greenhouse"),
            project_row(other, "/srv/t3-fixture/other"),
        ],
        Vec::new(),
    );
    fixture.t3().replay(&[(
        Dir::In,
        json!({ "_tag": "Chunk", "requestId": "1", "values": [snapshot] }),
    )]);
    let facts = facts_once(&fixture, "the snapshot's projects", |facts| {
        project_of(facts, other).is_some()
    });
    assert_eq!(
        projects_of(&facts),
        [
            json!({ "id": GREENHOUSE, "title": "greenhouse", "icon": null }),
            json!({ "id": other, "title": "other", "icon": null }),
        ]
    );
    assert!(
        facts["threads"]
            .as_array()
            .is_none_or(|threads| threads.iter().all(|t| t["thread"] != thread)),
        "the snapshot dropped the pushed thread too: {facts}"
    );

    // A reconnect resyncs the whole shell: its snapshot replaces them again.
    fixture.t3().replay(&shell_tape(vec![
        whole_snapshot(
            vec![project_row(MILL_WORKS, "/srv/t3-fixture/mill-works")],
            Vec::new(),
        ),
        json!({ "kind": "synchronized" }),
    ]));
    fixture.t3().drop_client();
    fire_reconnect(&fixture, &daemon, 1, 1_000);
    wait_lines(&daemon, &["t3 reach answers"], 2);
    let facts = facts_once(&fixture, "the resync's projects", |facts| {
        project_of(facts, other).is_none()
    });
    assert_eq!(
        projects_of(&facts),
        [json!({ "id": MILL_WORKS, "title": "mill-works", "icon": null })]
    );
}

// ---------------------------------------------------------------------------
// The Machine kind (ticket 27; ADR 0050; RCH-10)

/// How long a daemon's stop may take.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// The Machine kind the daemon's `hello` serves now.
fn hello_machine(fixture: &Fixture) -> Value {
    let hello = fixture.http().get("/api/hello", &[]);
    assert_eq!(hello.status, 200, "{hello:?}");
    hello.body["machineKind"].clone()
}

/// Waits until `hello` serves `kind`, or fails naming what it served.
fn hello_serves(fixture: &Fixture, kind: &str) {
    let started = Instant::now();
    loop {
        let served = hello_machine(fixture);
        if served == kind {
            return;
        }
        assert!(
            started.elapsed() < STEP,
            "hello never served {kind}: it serves {served}"
        );
        std::thread::sleep(crate::fixture::POLL);
    }
}

/// The `subscribeServerConfig` requests the fake received.
fn config_requests(t3: &FakeT3) -> Vec<Value> {
    t3.requests_of("subscribeServerConfig")
}

#[test]
fn hello_serves_server_while_no_machine_kind_was_ever_seen() {
    let fixture = fixture(&["shell-subscribe"]);
    fixture.t3().set_platform_machine(Some("laptop"));
    fixture.t3().stop_answering();
    let daemon = fixture.daemon();
    wait_logged(&daemon, "t3 reach not answering");
    assert_eq!(hello_machine(&fixture), "server");
    assert!(config_requests(fixture.t3()).is_empty());
}

#[test]
fn hello_serves_the_machine_kind_t3_resolves_follows_it_live_and_keeps_it_while_t3_is_away() {
    let fixture = fixture(&["shell-subscribe"]);
    fixture.t3().set_platform_machine(Some("laptop"));
    let daemon = fixture.daemon();

    // No Icon in T3's Settings: the machine T3 detected.
    hello_serves(&fixture, "laptop");
    let request = &config_requests(fixture.t3())[0];
    assert_eq!(request["payload"], json!({}), "{request}");

    // The Icon set in T3's Settings wins, pushed live on the config stream.
    fixture.t3().set_environment_icon(Some("mac-studio"));
    hello_serves(&fixture, "mac-studio");
    fixture.t3().set_environment_icon(Some("linux"));
    hello_serves(&fixture, "linux");
    // Cleared, the platform's machine again; one T3 does not know reads
    // as none, as T3 reads it (`ForwardCompatibleNullable`).
    fixture.t3().set_environment_icon(None);
    hello_serves(&fixture, "laptop");
    fixture.t3().set_environment_icon(Some("mac-mini"));
    hello_serves(&fixture, "mac-mini");
    fixture.t3().set_environment_icon(Some("a-toaster"));
    hello_serves(&fixture, "laptop");
    fixture.t3().set_environment_icon(Some("cloud"));
    hello_serves(&fixture, "cloud");
    assert_eq!(
        config_requests(fixture.t3()).len(),
        1,
        "followed on T3's pushes, never asked again"
    );

    // T3 goes away: the last kind seen holds, across a daemon restart.
    fixture.t3().stop_answering();
    wait_logged(&daemon, "t3 reach not answering");
    assert_eq!(hello_machine(&fixture), "cloud");
    assert!(daemon.stop(STOP_GRACE).success());
    let daemon = fixture.daemon();
    wait_logged(&daemon, "t3 reach not answering");
    assert_eq!(hello_machine(&fixture), "cloud");

    // Back, T3 is read again at the connect: its Settings icon gone, its
    // platform's machine none, so `server`.
    fixture.t3().set_platform_machine(None);
    fixture.t3().set_environment_icon(None);
    fixture.t3().answer_again();
    hello_serves(&fixture, "server");
    assert_eq!(config_requests(fixture.t3()).len(), 2);
}

/// The Machine kind the project cache's index holds, as the daemon last
/// wrote it: what a restart with T3 away starts from.
fn kept_machine(fixture: &Fixture) -> Option<String> {
    let path = fixture.instance().project_cache_index();
    let index: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    index["machineKind"].as_str().map(str::to_owned)
}

// Ticket 34, finding D2: a kind whose write failed is written again when T3
// sends the same kind at the next connect.
#[test]
fn a_machine_kind_whose_write_failed_is_kept_at_the_next_connect_though_the_kind_is_the_same() {
    let fixture = fixture(&["shell-subscribe"]);
    fixture.t3().set_platform_machine(Some("laptop"));
    let daemon = fixture.daemon();
    hello_serves(&fixture, "laptop");
    let started = Instant::now();
    while kept_machine(&fixture).as_deref() != Some("laptop") {
        assert!(started.elapsed() < STEP, "laptop was never kept");
        std::thread::sleep(crate::fixture::POLL);
    }

    // The cache's folder read-only: the new kind is served, never kept.
    let index = fixture.instance().project_cache_index();
    let folder = index.parent().expect("the cache's folder").to_owned();
    let mode = |bits: u32| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(bits))
            .expect("the folder's mode");
    };
    mode(0o555);
    fixture.t3().set_environment_icon(Some("cloud"));
    hello_serves(&fixture, "cloud");
    wait_logged(&daemon, "the machine kind was not kept");
    mode(0o755);
    assert_eq!(kept_machine(&fixture).as_deref(), Some("laptop"));

    // T3 reconnects and resolves the same kind: it is written now.
    fixture.t3().stop_answering();
    wait_logged(&daemon, "t3 reach not answering");
    fixture.t3().answer_again();
    let started = Instant::now();
    while kept_machine(&fixture).as_deref() != Some("cloud") {
        assert!(
            started.elapsed() < STEP,
            "cloud was never kept: {:?}, {} config requests\n{}",
            kept_machine(&fixture),
            config_requests(fixture.t3()).len(),
            daemon.stderr()
        );
        std::thread::sleep(crate::fixture::POLL);
    }

    // A restart with T3 away serves it.
    fixture.t3().stop_answering();
    assert!(daemon.stop(STOP_GRACE).success());
    let daemon = fixture.daemon();
    wait_logged(&daemon, "t3 reach not answering");
    assert_eq!(hello_machine(&fixture), "cloud");
}
