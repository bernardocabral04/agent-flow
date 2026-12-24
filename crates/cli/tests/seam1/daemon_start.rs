//! The daemon's skeleton (ticket 41): `agent-flow daemon` as a child of the
//! fixture, over raw HTTP and its local socket. `hello`, the router built
//! from `ROUTES`, API-3's write checks and CORS, `no-store` (API-5), a
//! panicking handler (RS-6), the socket's arms (O8), the deadlines on the
//! test clock (C4), and a clean stop.
//!
//! HTTP goes through `Fixture::http()`, which ticket 43 makes sign. Each
//! assertion on a route's refusal reads its `code`, so the gate (42) and the
//! device session (43) landing in front of the stubs change no case here
//! but the socket stubs', each its own `stub_<name>` case.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use agent_flow_schema::routes::{Method, ROUTES};
use agent_flow_schema::version::BUILD_VERSION;
use agent_flow_store::instance::{PAGE_ORIGIN, var};
use serde_json::Value;

use crate::fixture::{Builder, Fixture, HttpAnswer, Setup, Spawned};
use crate::support::clock::{self, TestClock};

/// How long a stop may take after SIGTERM.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// How long a log line may take to show.
const LOG_WAIT: Duration = Duration::from_secs(10);

/// The test-only header (`crates/daemon/src/api/mod.rs`).
const TEST_HEADER: &str = "x-agent-flow-test";

/// A dev origin a test instance may name (`AGENT_FLOW_TEST_DEV_ORIGINS`).
const DEV_ORIGIN: &str = "http://localhost:5173";

/// T3's Environment id the fixture home holds (ADR 0031).
const ENVIRONMENT: &str = "env-af-seam1";

/// Writes T3's Environment id into the fixture home, as T3 would.
fn t3_environment(setup: &mut Setup<'_>) {
    let file = setup.home().join(".t3/userdata/environment-id");
    std::fs::create_dir_all(file.parent().expect("its folder")).expect("T3's userdata");
    std::fs::write(&file, format!("{ENVIRONMENT}\n")).expect("T3's Environment id");
}

/// A fixture whose home holds T3's Environment id.
fn builder() -> Builder {
    Fixture::builder().with(t3_environment)
}

fn get(fixture: &Fixture, path: &str, headers: &[(&str, &str)]) -> HttpAnswer {
    fixture.http().get(path, headers)
}

fn post(fixture: &Fixture, path: &str, headers: &[(&str, &str)], body: &str) -> HttpAnswer {
    fixture.http().post(path, headers, body)
}

fn options(fixture: &Fixture, path: &str, headers: &[(&str, &str)]) -> HttpAnswer {
    fixture.http().options(path, headers)
}

/// Sends one request line on the daemon's local socket; its one answer.
fn ask_socket(fixture: &Fixture, request: &str) -> Value {
    let mut stream =
        UnixStream::connect(fixture.instance().local_socket()).expect("the local socket");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .expect("the request is sent");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .expect("one answer line");
    serde_json::from_str(&line).expect("the answer is JSON")
}

/// The machine's hostname, as the kernel names it.
fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .expect("the kernel's hostname")
        .trim()
        .to_owned()
}

/// The lines of the daemon's stderr holding `text`.
fn lines_with(daemon: &Spawned, text: &str) -> Vec<String> {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains(text))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_daemon_answers_hello_and_stops_cleanly() {
    let fixture = builder().build();
    let daemon = fixture.daemon();

    let hello = get(&fixture, "/api/hello", &[]);
    assert_eq!(hello.status, 200, "{hello:?}");
    assert_eq!(hello.body["protocol"], 2);
    assert_eq!(hello.body["version"], BUILD_VERSION);
    assert_eq!(hello.body["hostname"], hostname());
    assert_eq!(hello.body["environment"], ENVIRONMENT);
    assert_eq!(hello.header("cache-control"), Some("no-store"));
    assert!(
        daemon.stdout().is_empty(),
        "the daemon prints nothing on stdout"
    );

    let socket = fixture.instance().local_socket();
    let status = daemon.stop(STOP_GRACE);
    assert_eq!(
        status.code(),
        Some(0),
        "a signal stops the daemon with exit 0"
    );
    assert!(!socket.exists(), "the stop removes the local socket");
    fixture.assert_nothing_runs(Duration::from_secs(5));
}

#[test]
fn the_daemon_refuses_to_start_without_t3s_environment_id() {
    let fixture = Fixture::builder().without_t3_environment().build();
    let refused = fixture.run(&["daemon"]);
    assert_eq!(refused.code, 1, "{refused:?}");
    let file = fixture.home().join(".t3/userdata/environment-id");
    assert_eq!(
        refused.err,
        [format!(
            "agent-flow daemon: identity: T3's Environment id {}: is missing; start T3 once in this Environment",
            file.display()
        )]
    );
    assert!(refused.out.is_empty());
}

#[test]
fn a_second_daemon_refuses_to_start_with_one_line() {
    let fixture = builder().build();
    let _daemon = fixture.daemon();
    let second = fixture.run(&["daemon"]);
    assert_eq!(second.code, 1, "{second:?}");
    assert_eq!(second.err.len(), 1, "{second:?}");
    assert_eq!(
        second.err[0],
        format!(
            "agent-flow daemon: the local socket {}: another daemon answers on it",
            fixture.instance().local_socket().display()
        )
    );
}

#[test]
fn a_write_needs_the_page_origin_and_a_json_body() {
    let fixture = builder().build();
    let _daemon = fixture.daemon();
    let json = ("content-type", "application/json");
    let origin_line = "a write needs the page's Origin";
    let json_line = "a write needs Content-Type: application/json";

    for (headers, why, line) in [
        (vec![json], "no Origin", origin_line),
        (
            vec![("origin", "https://evil.example"), json],
            "a foreign Origin",
            origin_line,
        ),
        (vec![("origin", PAGE_ORIGIN)], "no Content-Type", json_line),
        (
            vec![("origin", PAGE_ORIGIN), ("content-type", "text/plain")],
            "a text body",
            json_line,
        ),
    ] {
        let refused = post(&fixture, "/api/display", &headers, "{}");
        assert_eq!(refused.status, 403, "{why}: {refused:?}");
        assert_eq!(refused.code(), Some("origin"), "{why}: {refused:?}");
        assert_eq!(refused.error(), Some(line), "{why}: {refused:?}");
        assert_eq!(refused.header("cache-control"), Some("no-store"), "{why}");
    }

    let passed = post(
        &fixture,
        "/api/display",
        &[("origin", PAGE_ORIGIN), json],
        "{}",
    );
    // Past the write checks, what answers changes as tickets 43 and 58 land.
    assert_ne!(passed.code(), Some("origin"), "{passed:?}");
    let charset = post(
        &fixture,
        "/api/display",
        &[
            ("origin", PAGE_ORIGIN),
            ("content-type", "application/json; charset=utf-8"),
        ],
        "{}",
    );
    assert_ne!(charset.code(), Some("origin"), "{charset:?}");
}

#[test]
fn cors_answers_only_the_allowed_origins() {
    let fixture = builder().env(var::TEST_DEV_ORIGINS, DEV_ORIGIN).build();
    let _daemon = fixture.daemon();

    for origin in [PAGE_ORIGIN, DEV_ORIGIN] {
        let hello = get(&fixture, "/api/hello", &[("origin", origin)]);
        assert_eq!(hello.header("access-control-allow-origin"), Some(origin));
        let preflight = options(
            &fixture,
            "/api/display",
            &[
                ("origin", origin),
                ("access-control-request-method", "POST"),
            ],
        );
        assert_eq!(preflight.status, 204, "{preflight:?}");
        assert_eq!(
            preflight.header("access-control-allow-origin"),
            Some(origin)
        );
        assert_eq!(
            preflight.header("access-control-allow-methods"),
            Some("POST")
        );
        assert_eq!(
            preflight.header("access-control-allow-headers"),
            Some("content-type, dpop")
        );
        assert_eq!(preflight.header("access-control-max-age"), Some("600"));
        assert_eq!(preflight.header("cache-control"), Some("no-store"));
    }

    let foreign = "https://evil.example";
    let hello = get(&fixture, "/api/hello", &[("origin", foreign)]);
    assert_eq!(hello.header("access-control-allow-origin"), None);
    let preflight = options(
        &fixture,
        "/api/display",
        &[
            ("origin", foreign),
            ("access-control-request-method", "POST"),
        ],
    );
    assert_eq!(preflight.status, 403, "{preflight:?}");
    assert_eq!(preflight.code(), Some("origin"));
    assert_eq!(preflight.header("access-control-allow-origin"), None);
}

#[test]
fn every_route_is_routed_and_every_answer_is_no_store() {
    let fixture = builder().build();
    let _daemon = fixture.daemon();
    let instance = fixture.instance();
    for route in &ROUTES {
        let path = route
            .path
            .split('/')
            .map(|segment| {
                if segment.starts_with(':') {
                    "x"
                } else {
                    segment
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        let port = match route.listener {
            agent_flow_schema::routes::Listener::Api => instance.api_port(),
            agent_flow_schema::routes::Listener::Prototype => instance.prototype_port(),
        };
        let http = fixture.http().at_port(port);
        let id: &str = route.id.into();
        let answer = match route.method {
            Method::Get => http.get(&path, &[]),
            Method::Post => http.post(
                &path,
                &[
                    ("origin", PAGE_ORIGIN),
                    ("content-type", "application/json"),
                ],
                "{}",
            ),
        };
        let no_route = answer
            .error()
            .is_some_and(|error| error.starts_with("no route"));
        assert!(!no_route, "{id} is not routed: {answer:?}");
        assert_eq!(answer.header("cache-control"), Some("no-store"), "{id}");
    }

    let nothing = get(&fixture, "/api/nothing-here", &[]);
    assert_eq!(nothing.status, 404, "{nothing:?}");
    assert_eq!(nothing.code(), Some("not-found"));
    assert_eq!(nothing.error(), Some("no route GET /api/nothing-here"));
    assert_eq!(nothing.header("cache-control"), Some("no-store"));
    let wrong = post(
        &fixture,
        "/api/hello",
        &[
            ("origin", PAGE_ORIGIN),
            ("content-type", "application/json"),
        ],
        "{}",
    );
    assert_eq!(wrong.status, 400, "{wrong:?}");
    assert_eq!(wrong.code(), Some("invalid"), "{wrong:?}");
    assert_eq!(wrong.error(), Some("/api/hello takes GET"));
}

#[test]
fn a_panicking_handler_logs_one_line_and_the_daemon_keeps_serving() {
    let fixture = builder().build();
    let daemon = fixture.daemon();

    let panicked = get(&fixture, "/api/hello", &[(TEST_HEADER, "panic")]);
    assert_eq!(panicked.status, 500, "{panicked:?}");
    assert_eq!(panicked.code(), Some("internal"));
    daemon.wait_for("the panic's line", LOG_WAIT, |d| {
        !lines_with(d, "a test panic").is_empty()
    });
    let lines = lines_with(&daemon, "panic");
    assert_eq!(
        lines.len(),
        1,
        "one line for the panic: {}",
        daemon.stderr()
    );
    assert_eq!(lines[0], "agent-flow daemon: internal error: a test panic");

    // It keeps serving: the next request gets hello's answer.
    let next = get(&fixture, "/api/hello", &[]);
    assert_eq!(next.status, 200, "{next:?}");
    assert_eq!(next.body["version"], BUILD_VERSION, "{next:?}");
    let pong = ask_socket(&fixture, r#"{"op":"ping"}"#);
    assert_eq!(pong["kind"], "pong");
}

#[test]
fn the_local_socket_answers_a_ping_and_refuses_an_unreadable_request() {
    let fixture = builder().build();
    let _daemon = fixture.daemon();

    let pong = ask_socket(&fixture, r#"{"op":"ping"}"#);
    assert_eq!(
        pong,
        serde_json::json!({ "kind": "pong", "version": BUILD_VERSION })
    );

    let unreadable = ask_socket(&fixture, r#"{"op":"dance"}"#);
    assert_eq!(unreadable["kind"], "refused", "{unreadable}");
    assert_eq!(unreadable["refusal"], "invalid", "{unreadable}");
    let error = unreadable["error"].as_str().unwrap_or_default();
    assert!(error.starts_with("unreadable request: "), "{unreadable}");
}

// --- The socket's stubs ------------------------------------------------------
//
// Every stub is filled: 43's `pair` and `pair revoke` (`seam1/pairing.rs`),
// 51's `facts` (below) and 65's `check` (`seam1/check_start.rs`).

/// The verbs' `daemon_client` reaches the daemon: `ask_facts`, through the
/// hidden probe, gets the daemon's T3 facts (ticket 51): here the reach has
/// no token, so T3 does not answer and no thread is seen.
#[test]
fn facts_answer_through_the_verbs_client() {
    let fixture = builder().build();
    let _daemon = fixture.daemon();
    let facts = fixture.run(&["test-probe", "facts"]);
    assert_eq!(
        (facts.code, facts.err.as_slice()),
        (0, &[][..]),
        "{facts:?}"
    );
    let facts: Value = serde_json::from_str(&facts.out[0]).expect("the facts");
    assert_eq!(
        (&facts["answers"], &facts["threads"]),
        (&Value::Bool(false), &Value::Array(Vec::new())),
        "{facts}"
    );
    assert!(facts["silentSince"].is_u64(), "{facts}");
}

/// The `deadline fired` lines of this test's own deadlines, `alpha` and
/// `beta`: a subsystem's deadline on the same clock (the reach's
/// `t3-reconnect`, the session's `session-expiry`) is not this test's.
fn test_deadlines_fired(daemon: &Spawned) -> Vec<String> {
    lines_with(daemon, "deadline fired")
        .into_iter()
        .filter(|line| {
            let line = line.trim_end();
            line.ends_with("name=alpha") || line.ends_with("name=beta")
        })
        .collect()
}

#[test]
fn a_named_deadline_fires_on_the_test_clock_and_a_cancelled_one_does_not() {
    let fixture = builder().with(clock::install).build();
    let daemon = fixture.daemon();
    let clock: &TestClock = fixture.get();

    // The hook runs before the device session, so a request it answers
    // with any refusal still arms (and cancels).
    for header in ["deadline=alpha,60000", "deadline=beta,60000", "cancel=beta"] {
        let hello = get(&fixture, "/api/hello", &[(TEST_HEADER, header)]);
        assert!(hello.status < 500, "{header}: {hello:?}");
    }

    clock.advance_and_wake(&fixture, Duration::from_secs(59));
    assert!(
        test_deadlines_fired(&daemon).is_empty(),
        "nothing is due at 59 s: {}",
        daemon.stderr()
    );

    clock.advance_and_wake(&fixture, Duration::from_secs(2));
    let fired = test_deadlines_fired(&daemon);
    assert_eq!(fired.len(), 1, "{}", daemon.stderr());
    assert_eq!(fired[0].trim(), "INFO deadline fired name=alpha");

    clock.advance_and_wake(&fixture, Duration::from_secs(600));
    assert_eq!(
        test_deadlines_fired(&daemon).len(),
        1,
        "a deadline fires once: {}",
        daemon.stderr()
    );
}
