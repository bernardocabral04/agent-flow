//! Pairing, the device session and expiry (ticket 43; ADR 0034; spec "The
//! device session", "Pairing"): `agent-flow pair` and `pair revoke`, the
//! `pair-info`, `pair-redeem`, `pair-code`, `revoke` and `devices` routes,
//! and the DPoP proof every other route takes, over raw HTTP through the
//! fixture's daemon (API-8). New to agent-flow: matt-board had no pairing,
//! so no case here is ported (RS-12); a case ticket 86 changed or added
//! says so in its comment.

#[cfg(target_os = "linux")]
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use agent_flow_schema::version::BUILD_VERSION;
use agent_flow_store::instance::PAGE_ORIGIN;
#[cfg(target_os = "linux")]
use agent_flow_store::instance::var;
use serde_json::{Value, json};

#[cfg(target_os = "linux")]
use crate::fixture::{ARRIVAL, Outcome};
use crate::fixture::{DPOP, Fixture, Http, HttpAnswer, SERVE_URL, Spawned};
use crate::support::clock::{self, TestClock};
use crate::support::device_key::{DeviceKey, FIXTURE_DEVICE_NAME, new_jti};
use crate::support::whois::{ALLOWED_DEVICE, BERNARDO_LOGIN, FORWARDED_FOR, LOGIN_HEADER};

const HELLO: &str = "/api/hello";
const DEVICES: &str = "/api/devices";
const PAIR_INFO: &str = "/api/pair/info";
const PAIR_REDEEM: &str = "/api/pair/redeem";
const PAIR_CODE: &str = "/api/pair-code";
const REVOKE: &str = "/api/revoke";

/// What every write carries (API-3).
const WRITE: [(&str, &str); 2] = [
    ("origin", PAGE_ORIGIN),
    ("content-type", "application/json"),
];

/// The link's start: the page's pairing screen, then the `#`.
fn link_head() -> String {
    format!("{PAGE_ORIGIN}/environments/add#{SERVE_URL}&")
}

/// A fixture on the test clock, its daemon running.
fn on_the_clock() -> (Fixture, Spawned) {
    let fixture = Fixture::builder().with(clock::install).build();
    let daemon = fixture.daemon();
    (fixture, daemon)
}

/// `agent-flow pair`'s one line, and the code after the link's `#`.
fn pair(fixture: &Fixture) -> String {
    let outcome = fixture.run(&["pair"]);
    assert_eq!(outcome.code, 0, "{outcome:?}");
    assert!(outcome.err.is_empty(), "{outcome:?}");
    assert_eq!(outcome.out.len(), 1, "{outcome:?}");
    let code = outcome.out[0]
        .strip_prefix(&link_head())
        .unwrap_or_else(|| panic!("a Pairing code link: {outcome:?}"));
    assert!(code.len() >= 8, "{outcome:?}");
    code.to_owned()
}

/// `pair-info` with `code`, unsigned: the page has no key yet.
fn pair_info(fixture: &Fixture, code: &str) -> HttpAnswer {
    fixture
        .http()
        .unsigned()
        .post(PAIR_INFO, &WRITE, &json!({ "code": code }).to_string())
}

/// `pair-redeem` of `code` for `key`, unsigned.
fn redeem(fixture: &Fixture, code: &str, key: &DeviceKey, name: &str, pushes: bool) -> HttpAnswer {
    fixture.http().unsigned().post(
        PAIR_REDEEM,
        &WRITE,
        &json!({ "code": code, "key": key.jwk(), "name": name, "pushes": pushes }).to_string(),
    )
}

/// HTTP as the device holding `key`.
fn as_device(fixture: &Fixture, key: &DeviceKey) -> Http {
    fixture.http().signed_by(key.clone(), fixture.instance())
}

/// Pairs a fresh device as `name`; its key.
fn paired(fixture: &Fixture, name: &str) -> DeviceKey {
    let key = DeviceKey::random();
    let code = pair(fixture);
    let answer = redeem(fixture, &code, &key, name, true);
    assert_eq!(answer.status, 200, "{answer:?}");
    key
}

/// The refusal's status, code and line.
fn refusal(answer: &HttpAnswer) -> (u16, Option<&str>, Option<&str>) {
    (answer.status, answer.code(), answer.error())
}

/// The clock now, in seconds: a proof's `iat`.
fn iat(fixture: &Fixture) -> i64 {
    i64::try_from(fixture.get::<TestClock>().now() / 1000).expect("seconds")
}

/// A proof of the fixture's device for GET `hello`, at `iat`, with `jti`.
fn hello_proof(iat: i64, jti: &str) -> String {
    DeviceKey::fixture().proof("GET", &format!("{SERVE_URL}{HELLO}"), iat, jti)
}

/// The device names `devices` lists, as `device` asks.
fn device_names(http: &Http) -> Vec<String> {
    let answer = http.get(DEVICES, &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body["devices"]
        .as_array()
        .expect("a device list")
        .iter()
        .map(|device| device["name"].as_str().expect("a name").to_owned())
        .collect()
}

// --- Pairing codes -------------------------------------------------------------

#[test]
fn pair_prints_one_link_whose_address_and_code_sit_after_the_hash() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();

    let code = pair(&fixture);
    assert!(
        code.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "a base64url code: {code}"
    );
    let other = pair(&fixture);
    assert_ne!(code, other, "each pair mints its own code");
}

#[test]
fn pair_info_answers_on_a_valid_code_without_using_it_up() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let code = pair(&fixture);

    for _ in 0..2 {
        let info = pair_info(&fixture, &code);
        assert_eq!(info.status, 200, "{info:?}");
        assert_eq!(
            info.body,
            json!({
                "hostname": hostname(),
                "environment": "env-af-seam1",
                "version": BUILD_VERSION,
                "protocol": 2,
            })
        );
    }
    let redeemed = redeem(&fixture, &code, &DeviceKey::random(), "phone", true);
    assert_eq!(
        redeemed.status, 200,
        "pair-info left the code unused: {redeemed:?}"
    );
}

#[test]
fn pair_redeem_pairs_a_device_whose_signed_requests_then_pass() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let phone = DeviceKey::random();

    let unpaired = as_device(&fixture, &phone).get(HELLO, &[]);
    assert_eq!(refusal(&unpaired).0, 401, "{unpaired:?}");
    assert_eq!(unpaired.code(), Some("session"));

    let code = pair(&fixture);
    let redeemed = redeem(&fixture, &code, &phone, "phone", true);
    assert_eq!(redeemed.status, 200, "{redeemed:?}");
    assert_eq!(
        redeemed.body,
        json!({
            "device": phone.id(),
            "hostname": hostname(),
            "environment": "env-af-seam1",
            "version": BUILD_VERSION,
            "protocol": 2,
        })
    );

    let hello = as_device(&fixture, &phone).get(HELLO, &[]);
    assert_eq!(hello.status, 200, "{hello:?}");
    assert_eq!(hello.body["environment"], "env-af-seam1");
}

#[test]
fn a_used_pairing_code_is_refused_with_its_code() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let code = pair(&fixture);
    assert_eq!(
        redeem(&fixture, &code, &DeviceKey::random(), "phone", false).status,
        200
    );

    let again = redeem(&fixture, &code, &DeviceKey::random(), "tablet", false);
    assert_eq!(
        refusal(&again),
        (
            403,
            Some("pairing-code"),
            Some("the Pairing code was already used")
        )
    );
    let info = pair_info(&fixture, &code);
    assert_eq!(
        refusal(&info),
        (
            403,
            Some("pairing-code"),
            Some("the Pairing code was already used")
        )
    );
}

#[test]
fn an_expired_pairing_code_is_refused_with_its_code() {
    let (fixture, _daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();
    let code = pair(&fixture);

    clock.advance(Duration::from_secs(10 * 60 - 1));
    assert_eq!(pair_info(&fixture, &code).status, 200, "alive at 9:59");

    clock.advance(Duration::from_secs(1));
    let info = pair_info(&fixture, &code);
    assert_eq!(
        refusal(&info),
        (403, Some("pairing-code"), Some("the Pairing code expired"))
    );
    let redeemed = redeem(&fixture, &code, &DeviceKey::random(), "phone", false);
    assert_eq!(
        refusal(&redeemed),
        (403, Some("pairing-code"), Some("the Pairing code expired"))
    );
}

#[test]
fn a_code_this_daemon_never_made_is_refused_with_its_code() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();

    let info = pair_info(&fixture, "AAAAAAAAAAAAAAAAAAAAAA");
    assert_eq!(
        refusal(&info),
        (
            403,
            Some("pairing-code"),
            Some("the Pairing code is not one this daemon made")
        )
    );
    let redeemed = redeem(
        &fixture,
        "AAAAAAAAAAAAAAAAAAAAAA",
        &DeviceKey::random(),
        "x",
        false,
    );
    assert_eq!(redeemed.code(), Some("pairing-code"), "{redeemed:?}");
}

#[test]
fn pair_redeem_refuses_a_key_that_is_not_a_p256_point() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let code = pair(&fixture);

    let not_a_point = json!({
        "kty": "EC", "crv": "P-256",
        "x": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "y": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
    });
    let answer = fixture.http().unsigned().post(
        PAIR_REDEEM,
        &WRITE,
        &json!({ "code": code, "key": not_a_point, "name": "x", "pushes": false }).to_string(),
    );
    assert_eq!(
        refusal(&answer),
        (
            400,
            Some("invalid"),
            Some("the key is not a P-256 public key")
        )
    );
    // The code is not used up by a refused redeem.
    assert_eq!(pair_info(&fixture, &code).status, 200);
}

#[test]
fn pair_code_mints_a_link_for_a_signed_device_only() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();

    let minted = fixture.http().post(PAIR_CODE, &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    let code = minted.body["code"].as_str().expect("a code").to_owned();
    assert_eq!(minted.body["link"], format!("{}{code}", link_head()));
    assert!(minted.body["expiresAt"].is_u64(), "{minted:?}");
    assert_eq!(pair_info(&fixture, &code).status, 200);

    let unsigned = fixture.http().unsigned().post(PAIR_CODE, &WRITE, "{}");
    assert_eq!(unsigned.status, 401, "{unsigned:?}");
    assert_eq!(unsigned.code(), Some("session"));
}

#[test]
fn the_pairing_writes_need_the_pages_origin() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let code = pair(&fixture);
    let foreign = [
        ("origin", "https://evil.example"),
        ("content-type", "application/json"),
    ];
    for (path, body) in [
        (PAIR_INFO, json!({ "code": code })),
        (
            PAIR_REDEEM,
            json!({ "code": code, "key": DeviceKey::random().jwk(), "name": "x", "pushes": false }),
        ),
        (PAIR_CODE, json!({})),
        (REVOKE, json!({ "device": DeviceKey::fixture().id() })),
    ] {
        let answer = fixture.http().post(path, &foreign, &body.to_string());
        assert_eq!(answer.status, 403, "{path}: {answer:?}");
        assert_eq!(answer.code(), Some("origin"), "{path}");
    }
    assert_eq!(pair_info(&fixture, &code).status, 200, "the code is unused");
    assert_eq!(
        fixture.http().get(HELLO, &[]).status,
        200,
        "nothing revoked"
    );
}

#[test]
fn every_pairing_route_is_behind_the_gate() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let code = pair(&fixture);
    let ungated = fixture
        .http()
        .without_header(LOGIN_HEADER)
        .without_header(FORWARDED_FOR);
    for path in [DEVICES, EVENTS_TICKET] {
        let answer = if path == DEVICES {
            ungated.get(path, &[])
        } else {
            ungated.post(path, &WRITE, "{}")
        };
        assert_eq!(
            (answer.status, answer.code()),
            (403, Some("gate")),
            "{path}"
        );
    }
    for (path, body) in [
        (PAIR_INFO, json!({ "code": code })),
        (
            PAIR_REDEEM,
            json!({ "code": code, "key": DeviceKey::random().jwk(), "name": "x", "pushes": false }),
        ),
        (PAIR_CODE, json!({})),
        (REVOKE, json!({ "device": DeviceKey::fixture().id() })),
    ] {
        let answer = ungated.post(path, &WRITE, &body.to_string());
        assert_eq!(
            (answer.status, answer.code()),
            (403, Some("gate")),
            "{path}"
        );
    }
    assert_eq!(pair_info(&fixture, &code).status, 200, "the code is unused");
}

#[test]
fn without_serve_url_pairing_and_signed_requests_are_unavailable() {
    let fixture = Fixture::builder().config("serve_url", Value::Null).build();
    let _daemon = fixture.daemon();
    let config = fixture.config_file().display().to_string();

    let outcome = fixture.run(&["pair"]);
    assert_eq!(outcome.code, 1, "{outcome:?}");
    assert_eq!(
        outcome.err,
        [format!(
            "agent-flow pair: the daemon refused: no serve_url in {config}"
        )]
    );
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs(),
    )
    .expect("seconds");
    let proof = hello_proof(now, &new_jti());
    let answer = fixture.http().unsigned().get(HELLO, &[(DPOP, &proof)]);
    let line = format!("no serve_url in {config}");
    assert_eq!(
        refusal(&answer),
        (503, Some("unavailable"), Some(line.as_str()))
    );
}

#[test]
fn pair_fails_with_one_line_when_no_daemon_answers() {
    let fixture = Fixture::new();
    let outcome = fixture.run(&["pair"]);
    assert_eq!(outcome.code, 1, "{outcome:?}");
    assert!(outcome.out.is_empty(), "{outcome:?}");
    assert_eq!(
        outcome.err,
        ["agent-flow pair: no answer from the daemon within 5 s"]
    );
}

#[test]
fn pair_revoke_with_no_daemon_to_ask_says_it_revoked_nothing() {
    // Ticket 66: nothing was sent, so nothing may have taken effect. With no
    // socket, then with one a dead daemon left behind.
    let fixture = Fixture::new();
    let socket = fixture.instance().local_socket();
    for left_behind in [false, true] {
        if left_behind {
            std::fs::create_dir_all(socket.parent().expect("its folder")).expect("its folder");
            drop(std::os::unix::net::UnixListener::bind(&socket).expect("the socket binds"));
        }
        let outcome = fixture.run(&["pair", "revoke", "phone"]);
        assert_eq!(outcome.code, 1, "{outcome:?}");
        assert!(outcome.out.is_empty(), "{outcome:?}");
        assert_eq!(
            outcome.err,
            ["agent-flow pair revoke: no daemon took the request, so this run revoked nothing"]
        );
    }
}

/// The daemon's writes stalled: every thread of its blocking pool reads the
/// push settings, a pipe the test holds open and writes nothing to.
#[cfg(target_os = "linux")]
struct Stalled {
    pipe: std::fs::File,
    reads: Vec<std::thread::JoinHandle<HttpAnswer>>,
}

#[cfg(target_os = "linux")]
impl Stalled {
    fn new(fixture: &Fixture, daemon: &Spawned) -> Stalled {
        let path = fixture.instance().push_settings();
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.expect("mkfifo runs").success());
        // Open for both ends, so neither the test nor a reader waits for the
        // other to open it.
        let pipe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .expect("the pipe opens");
        let reads = (0..agent_flow_daemon::MAX_BLOCKING_THREADS)
            .map(|_| {
                let http = fixture.http();
                std::thread::spawn(move || http.get(DEVICES, &[]))
            })
            .collect();
        let held = || {
            std::fs::read_dir(format!("/proc/{}/fd", daemon.pid()))
                .expect("the daemon's files")
                .filter_map(Result::ok)
                .filter(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to == path))
                .count()
        };
        daemon.wait_for("every blocking thread in the pipe", ARRIVAL, |_| {
            held() == agent_flow_daemon::MAX_BLOCKING_THREADS
        });
        // Whoever reads the settings from now on finds none.
        std::fs::remove_file(&path).expect("the pipe's name goes");
        Stalled { pipe, reads }
    }

    /// The stall ends: each read ends too, on an empty file. What it answers
    /// is no part of a case, nor whether its client still waited for it.
    fn end(self) {
        drop(self.pipe);
        for read in self.reads {
            let _ = read.join();
        }
    }
}

#[cfg(target_os = "linux")] // /proc: whether the daemon's threads are held
#[test]
fn a_second_pair_revoke_waits_for_the_firsts_write_and_tells_what_stands_after_it() {
    // Ticket 66: a revoke whose write stalls past the verb's wait may have
    // taken effect, and the verb says so. A second run is how Bernardo
    // checks: it waits for that write, and says the phone is out only when
    // the write landed.
    let revoke = ["pair", "revoke", "phone"];
    for lands in [true, false] {
        let fixture = Fixture::builder()
            .env(
                agent_flow_daemon::LOG_VAR,
                "info,agent_flow_daemon::session=debug",
            )
            .build();
        let daemon = fixture.daemon();
        let phone = paired(&fixture, "phone");
        let asked = |n: usize| {
            daemon.wait_for("the revoke asked", ARRIVAL, |d| {
                d.stderr().matches("a revoke was asked").count() >= n
            });
        };
        let stalled = Stalled::new(&fixture, &daemon);

        // The first run alone waits less, by the test instance's answer wait.
        let first = fixture
            .command(&revoke)
            .env(var::TEST_ANSWER_WAIT, "300")
            .output()
            .expect("the binary runs");
        let first = Outcome::of(&first);
        assert_eq!(first.code, 1, "{first:?}");
        assert!(first.out.is_empty(), "{first:?}");
        assert_eq!(
            first.err,
            [
                "agent-flow pair revoke: the daemon gave no answer; the revoke may have taken effect: run it again to check"
            ]
        );
        asked(1);

        let mut again = fixture.command(&revoke);
        let again = std::thread::spawn(move || again.output().expect("the binary runs"));
        asked(2);
        let mode = |mode: u32| {
            let state = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(fixture.instance().state_dir(), state).expect("the mode");
        };
        if !lands {
            mode(0o500);
        }
        stalled.end();
        let again = Outcome::of(&again.join().expect("the second run"));
        mode(0o700);
        assert_eq!(again.code, 1, "{again:?}");
        assert!(again.out.is_empty(), "{again:?}");
        let (says, status) = if lands {
            ("no paired device is named phone", 401)
        } else {
            ("the pairing sessions could not be written", 200)
        };
        assert_eq!(
            again.err,
            [format!(
                "agent-flow pair revoke: the daemon refused: {says}"
            )]
        );
        let hello = as_device(&fixture, &phone).get(HELLO, &[]);
        assert_eq!(hello.status, status, "lands {lands}: {hello:?}");
        if !lands {
            let out = fixture.run(&revoke);
            assert_eq!(out.out, [format!("revoked phone ({})", phone.id())]);
            assert_eq!(as_device(&fixture, &phone).get(HELLO, &[]).status, 401);
        }
    }
}

// --- The device session ------------------------------------------------------

#[test]
fn an_unsigned_request_or_a_bad_signature_gets_401() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs(),
    )
    .expect("seconds");

    let unsigned = fixture.http().unsigned().get(HELLO, &[]);
    assert_eq!(
        refusal(&unsigned),
        (
            401,
            Some("session"),
            Some("the request carries no single DPoP proof")
        )
    );

    // The fixture's header and claims, signed by another key.
    let good = hello_proof(now, &new_jti());
    let (input, _) = good.rsplit_once('.').expect("a JWS");
    let forged = format!("{input}.{}", DeviceKey::random().sign(input));
    let answer = fixture.http().get(HELLO, &[(DPOP, &forged)]);
    assert_eq!(
        refusal(&answer),
        (
            401,
            Some("session"),
            Some("the DPoP proof's signature does not verify")
        )
    );

    for garbage in ["", "x", "a.b", "a.b.c", "a.b.c.d"] {
        let answer = fixture.http().get(HELLO, &[(DPOP, garbage)]);
        assert_eq!(answer.status, 401, "{garbage:?}: {answer:?}");
        assert_eq!(answer.code(), Some("session"), "{garbage:?}");
    }

    let wrong_alg = DeviceKey::fixture().proof_with(
        json!({ "typ": "dpop+jwt", "alg": "HS256", "jwk": DeviceKey::fixture().jwk() }),
        json!({ "htm": "GET", "htu": format!("{SERVE_URL}{HELLO}"), "iat": now, "jti": new_jti() }),
    );
    let answer = fixture.http().get(HELLO, &[(DPOP, &wrong_alg)]);
    assert_eq!(answer.status, 401, "{answer:?}");

    let never_paired = as_device(&fixture, &DeviceKey::random()).get(HELLO, &[]);
    assert_eq!(
        refusal(&never_paired),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        )
    );

    // Still served: the fixture's own device signs.
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
}

/// The device session stands behind the gate: a request sent straight to the
/// listener with serve's headers but no signature is refused 401 `session`.
#[test]
fn an_unsigned_request_with_serves_headers_is_refused_by_the_session() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let unsigned = Http::new(fixture.instance().api_port())
        .with_header(LOGIN_HEADER, BERNARDO_LOGIN)
        .with_header(FORWARDED_FOR, ALLOWED_DEVICE.ip);

    for path in [HELLO, DEVICES] {
        let answer = unsigned.get(path, &[]);
        assert_eq!(
            refusal(&answer),
            (
                401,
                Some("session"),
                Some("the request carries no single DPoP proof")
            ),
            "{path}"
        );
    }
    let revoke = unsigned.post(
        REVOKE,
        &WRITE,
        &json!({ "device": DeviceKey::fixture().id() }).to_string(),
    );
    assert_eq!(revoke.status, 401, "{revoke:?}");
    assert_eq!(
        fixture.http().get(HELLO, &[]).status,
        200,
        "nothing was revoked"
    );
}

/// That the fixture's device still passes. A proof fault of a live session
/// (the cases below) is the device's clock or a retried request, never a
/// lapsed pairing: 400 `invalid`, so the page, which forgets an Environment
/// only on a 401, keeps it (BST-6).
fn assert_still_paired(fixture: &Fixture) {
    let answer = fixture.http().get(HELLO, &[]);
    assert_eq!(answer.status, 200, "the device stays paired: {answer:?}");
}

// Ticket 43's case, changed by ticket 86: 401 `session` became 400 `invalid`.
#[test]
fn a_proof_for_another_method_or_url_gets_400_and_the_device_stays_paired() {
    let (fixture, _daemon) = on_the_clock();
    let now = iat(&fixture);
    let key = DeviceKey::fixture();

    let post_proof = key.proof("POST", &format!("{SERVE_URL}{HELLO}"), now, &new_jti());
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &post_proof)])),
        (
            400,
            Some("invalid"),
            Some("the proof's htm is not this request's method")
        )
    );
    assert_still_paired(&fixture);

    for htu in [
        format!("{SERVE_URL}{DEVICES}"),
        format!("https://elsewhere.tailnet.test{HELLO}"),
        format!("http://127.0.0.1:{}{HELLO}", fixture.instance().api_port()),
        HELLO.to_owned(),
    ] {
        let proof = key.proof("GET", &htu, now, &new_jti());
        assert_eq!(
            refusal(&fixture.http().get(HELLO, &[(DPOP, &proof)])),
            (
                400,
                Some("invalid"),
                Some("the proof's htu is not this request's URL")
            ),
            "{htu}"
        );
        assert_still_paired(&fixture);
    }

    // RFC 9449: the htu leaves out the query and the fragment, and is
    // compared once normalised (case of scheme and host, the default port).
    for htu in [
        format!("{SERVE_URL}{HELLO}?a=1#b"),
        format!("HTTPS://AGENT-FLOW-SEAM1.tailnet.test:443{HELLO}"),
    ] {
        let proof = key.proof("GET", &htu, now, &new_jti());
        let answer = fixture.http().get(HELLO, &[(DPOP, &proof)]);
        assert_eq!(answer.status, 200, "{htu}: {answer:?}");
    }
}

// Ticket 43's case, changed by ticket 86: 401 `session` became 400
// `invalid`, and the line names both clocks so the page can say which is off.
#[test]
fn a_proof_whose_iat_lies_outside_60_seconds_gets_400_naming_both_clocks() {
    let (fixture, _daemon) = on_the_clock();
    let now = iat(&fixture);

    for (offset, status) in [(-61, 400), (-60, 200), (60, 200), (61, 400)] {
        let proof = hello_proof(now + offset, &new_jti());
        let answer = fixture.http().get(HELLO, &[(DPOP, &proof)]);
        assert_eq!(answer.status, status, "iat {offset:+} s: {answer:?}");
        if status == 400 {
            let line = format!(
                "the proof's iat {} is more than 60 s from the daemon's clock {now}",
                now + offset
            );
            assert_eq!(
                refusal(&answer),
                (400, Some("invalid"), Some(line.as_str())),
                "iat {offset:+} s"
            );
            assert_still_paired(&fixture);
        }
    }
    for far in [i64::MIN, 0, i64::MAX] {
        let answer = fixture
            .http()
            .get(HELLO, &[(DPOP, &hello_proof(far, &new_jti()))]);
        assert_eq!(answer.status, 400, "iat {far}: {answer:?}");
        assert_eq!(answer.code(), Some("invalid"), "iat {far}");
    }
    assert_still_paired(&fixture);
}

// Ticket 43's case, changed by ticket 86: 401 `session` became 400 `invalid`.
#[test]
fn a_jti_that_repeats_within_120_seconds_gets_400_and_the_device_stays_paired() {
    let (fixture, _daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();
    let jti = new_jti();

    let proof = hello_proof(iat(&fixture), &jti);
    assert_eq!(fixture.http().get(HELLO, &[(DPOP, &proof)]).status, 200);
    let replayed = fixture.http().get(HELLO, &[(DPOP, &proof)]);
    assert_eq!(
        refusal(&replayed),
        (
            400,
            Some("invalid"),
            Some("the proof's jti was already used")
        )
    );
    assert_still_paired(&fixture);

    clock.advance(Duration::from_secs(119));
    let fresh_iat = hello_proof(iat(&fixture), &jti);
    assert_eq!(
        fixture.http().get(HELLO, &[(DPOP, &fresh_iat)]).code(),
        Some("invalid"),
        "the jti is still remembered at 119 s"
    );

    clock.advance(Duration::from_secs(2));
    let later = hello_proof(iat(&fixture), &jti);
    assert_eq!(fixture.http().get(HELLO, &[(DPOP, &later)]).status, 200);
}

/// A proof dated 60 s ahead (a device clock that runs fast) still passes
/// the iat check 120 s later: its jti is remembered until then.
// Ticket 43's case, changed by ticket 86: 401 `session` became 400 `invalid`.
#[test]
fn a_proof_dated_ahead_cannot_be_replayed_once_its_jti_would_be_forgotten() {
    let (fixture, _daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();
    let ahead = hello_proof(iat(&fixture) + 60, &new_jti());
    assert_eq!(fixture.http().get(HELLO, &[(DPOP, &ahead)]).status, 200);

    clock.advance(Duration::from_secs(120));
    let replayed = fixture.http().get(HELLO, &[(DPOP, &ahead)]);
    assert_eq!(
        refusal(&replayed),
        (
            400,
            Some("invalid"),
            Some("the proof's jti was already used")
        )
    );
    assert_still_paired(&fixture);
}

// New in ticket 86: the rest of what a live session's signed proof can get
// wrong is a fault of the proof too, never a lapsed pairing.
#[test]
fn a_signed_proof_with_unreadable_claims_or_a_bad_jti_gets_400() {
    let (fixture, _daemon) = on_the_clock();
    let now = iat(&fixture);
    let key = DeviceKey::fixture();
    let header = json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": key.jwk() });
    let htu = format!("{SERVE_URL}{HELLO}");

    let no_jti = key.proof_with(
        header.clone(),
        json!({ "htm": "GET", "htu": htu, "iat": now }),
    );
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &no_jti)])),
        (
            400,
            Some("invalid"),
            Some("the DPoP proof's claims are unreadable")
        )
    );
    for jti in [String::new(), "j".repeat(257)] {
        let proof = key.proof("GET", &htu, now, &jti);
        assert_eq!(
            refusal(&fixture.http().get(HELLO, &[(DPOP, &proof)])),
            (
                400,
                Some("invalid"),
                Some("the proof's jti is empty or too long")
            ),
            "a jti of {} bytes",
            jti.len()
        );
    }
    assert_still_paired(&fixture);
}

// New in ticket 86: with no live session, a faulty proof still answers 401
// `session`, so the page forgets an Environment that is truly gone.
#[test]
fn a_faulty_proof_without_a_live_session_still_gets_401() {
    let (fixture, _daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();
    let skewed = |key: &DeviceKey| {
        key.proof(
            "GET",
            &format!("{SERVE_URL}{HELLO}"),
            iat(&fixture) - 61,
            &new_jti(),
        )
    };

    let stranger = DeviceKey::random();
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &skewed(&stranger))])),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        ),
        "an unknown key"
    );

    // Revoked over HTTP, whose answer comes once the session is gone.
    let phone = paired(&fixture, "phone");
    let revoked = fixture
        .http()
        .post(REVOKE, &WRITE, &json!({ "device": phone.id() }).to_string());
    assert_eq!(revoked.status, 200, "{revoked:?}");
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &skewed(&phone))])),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        ),
        "a revoked device"
    );

    clock.advance(Duration::from_secs(30 * 24 * 60 * 60 + 1));
    assert_eq!(
        refusal(
            &fixture
                .http()
                .get(HELLO, &[(DPOP, &skewed(&DeviceKey::fixture()))])
        ),
        (
            401,
            Some("session"),
            Some("the session lapsed after 30 days unused")
        ),
        "a lapsed session"
    );
}

#[test]
fn a_proof_whose_jwk_thumbprint_is_not_the_signers_session_gets_401() {
    let (fixture, _daemon) = on_the_clock();
    let now = iat(&fixture);
    let stranger = DeviceKey::random();
    let claims =
        json!({ "htm": "GET", "htu": format!("{SERVE_URL}{HELLO}"), "iat": now, "jti": new_jti() });

    // Signed by the paired fixture key, naming a key no session holds.
    let foreign_jwk = DeviceKey::fixture().proof_with(
        json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": stranger.jwk() }),
        claims.clone(),
    );
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &foreign_jwk)])),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        )
    );

    // Signed by a stranger, naming the paired fixture key.
    let borrowed_jwk = stranger.proof_with(
        json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": DeviceKey::fixture().jwk() }),
        claims,
    );
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &borrowed_jwk)])),
        (
            401,
            Some("session"),
            Some("the DPoP proof's signature does not verify")
        )
    );

    // A private key in the header is refused before anything else.
    let mut leaked = DeviceKey::fixture().jwk();
    leaked["d"] = Value::String("AAAA".into());
    let with_private = DeviceKey::fixture().proof_with(
        json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": leaked }),
        json!({ "htm": "GET", "htu": format!("{SERVE_URL}{HELLO}"), "iat": now, "jti": new_jti() }),
    );
    assert_eq!(
        refusal(&fixture.http().get(HELLO, &[(DPOP, &with_private)])),
        (
            401,
            Some("session"),
            Some("the DPoP proof's jwk holds a private key")
        )
    );
}

#[test]
fn a_session_unused_30_days_lapses_and_a_used_one_does_not() {
    let (fixture, daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();
    let day = Duration::from_secs(24 * 60 * 60);

    clock.advance(day * 29);
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200, "used on day 29");
    clock.advance(day * 29);
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200, "used on day 58");

    clock.advance(day * 30 + Duration::from_secs(1));
    let lapsed = fixture.http().get(HELLO, &[]);
    assert_eq!(
        refusal(&lapsed),
        (
            401,
            Some("session"),
            Some("the session lapsed after 30 days unused")
        )
    );

    // The session-expiry deadline drops it: revoke no longer finds it.
    clock::wake(&fixture);
    daemon.wait_for("the lapse's line", Duration::from_secs(10), |d| {
        d.stderr().contains("a pairing lapsed unused")
    });
    let revoke = fixture.run(&["pair", "revoke", FIXTURE_DEVICE_NAME]);
    assert_eq!(
        revoke.err,
        [format!(
            "agent-flow pair revoke: the daemon refused: no paired device is named {FIXTURE_DEVICE_NAME}"
        )]
    );
}

// --- Devices and revoke -----------------------------------------------------

#[test]
fn devices_lists_the_pairings_and_marks_the_one_asking() {
    let (fixture, _daemon) = on_the_clock();
    fixture.get::<TestClock>().advance(Duration::from_secs(1));
    let phone = paired(&fixture, "phone");

    let answer = as_device(&fixture, &phone).get(DEVICES, &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    let t0 = clock::T0;
    let t1 = t0 + 1000;
    assert_eq!(
        answer.body,
        json!({ "devices": [
            {
                "device": DeviceKey::fixture().id(), "name": FIXTURE_DEVICE_NAME,
                "pairedAt": t0, "lastUsed": t0, "pushes": "off", "current": false,
            },
            {
                "device": phone.id(), "name": "phone",
                "pairedAt": t1, "lastUsed": t1, "pushes": "on", "current": true,
            },
        ]})
    );
}

#[test]
fn a_revoked_device_gets_401() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let phone = paired(&fixture, "phone");
    let tablet = paired(&fixture, "tablet");

    // From the Sidebar: the fixture's device revokes the phone.
    let revoked = fixture
        .http()
        .post(REVOKE, &WRITE, &json!({ "device": phone.id() }).to_string());
    assert_eq!(revoked.status, 200, "{revoked:?}");
    assert_eq!(revoked.body, json!({ "ok": true }));
    let answer = as_device(&fixture, &phone).get(HELLO, &[]);
    assert_eq!(
        refusal(&answer),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        )
    );
    let again = fixture
        .http()
        .post(REVOKE, &WRITE, &json!({ "device": phone.id() }).to_string());
    assert_eq!(
        refusal(&again),
        (
            404,
            Some("not-found"),
            Some("no device with this id is paired")
        )
    );

    // From the terminal, by name and by id.
    let by_name = fixture.run(&["pair", "revoke", "tablet"]);
    assert_eq!(by_name.code, 0, "{by_name:?}");
    assert_eq!(by_name.out, [format!("revoked tablet ({})", tablet.id())]);
    assert!(by_name.err.is_empty(), "{by_name:?}");
    assert_eq!(as_device(&fixture, &tablet).get(HELLO, &[]).status, 401);

    let by_id = fixture.run(&["pair", "revoke", &DeviceKey::fixture().id()]);
    assert_eq!(
        by_id.out,
        [format!(
            "revoked {FIXTURE_DEVICE_NAME} ({})",
            DeviceKey::fixture().id()
        )]
    );
    assert_eq!(fixture.http().get(HELLO, &[]).status, 401);

    let nobody = fixture.run(&["pair", "revoke", "phone"]);
    assert_eq!(nobody.code, 1, "{nobody:?}");
    assert!(nobody.out.is_empty(), "{nobody:?}");
    assert_eq!(
        nobody.err,
        ["agent-flow pair revoke: the daemon refused: no paired device is named phone"]
    );
}

#[test]
fn pair_revoke_refuses_a_name_two_devices_share() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let first = paired(&fixture, "phone");
    let second = paired(&fixture, "phone");

    let shared = fixture.run(&["pair", "revoke", "phone"]);
    assert_eq!(shared.code, 1, "{shared:?}");
    assert_eq!(
        shared.err,
        [
            "agent-flow pair revoke: the daemon refused: more than one paired device is named phone: revoke it by its id"
        ]
    );
    assert_eq!(as_device(&fixture, &first).get(HELLO, &[]).status, 200);
    assert_eq!(as_device(&fixture, &second).get(HELLO, &[]).status, 200);
}

#[test]
fn a_pairing_outlives_a_daemon_restart() {
    let fixture = Fixture::new();
    let daemon = fixture.daemon();
    let phone = paired(&fixture, "phone");
    let code = pair(&fixture);
    daemon.stop(Duration::from_secs(10));

    let _daemon = fixture.daemon();
    assert_eq!(as_device(&fixture, &phone).get(HELLO, &[]).status, 200);
    assert_eq!(
        device_names(&fixture.http()),
        [FIXTURE_DEVICE_NAME, "phone"]
    );
    // A Pairing code lives in the daemon's memory alone.
    assert_eq!(pair_info(&fixture, &code).code(), Some("pairing-code"));
}

// --- Tickets -------------------------------------------------------------------

const EVENTS_TICKET: &str = "/api/events-ticket";
const EVENTS: &str = "/api/events";

/// A ticket for the event stream, minted by `http`'s signed request.
fn events_ticket(http: &Http) -> String {
    let minted = http.post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    minted.body["ticket"].as_str().expect("a ticket").to_owned()
}

/// `events` opened with `ticket`, unsigned as an `EventSource` is: its
/// status, headers and a refusal's body. An open stream's head is read, and
/// the stream closed (`crate::events::open_with`).
fn open_events(fixture: &Fixture, ticket: &str) -> HttpAnswer {
    let stream = crate::events::open_with(fixture, ticket);
    let mut headers = ureq::http::HeaderMap::new();
    for (name, value) in &stream.headers {
        if let (Ok(name), Ok(value)) = (
            ureq::http::HeaderName::from_bytes(name.as_bytes()),
            ureq::http::HeaderValue::from_str(value),
        ) {
            headers.append(name, value);
        }
    }
    let answer = HttpAnswer {
        status: stream.status,
        headers,
        body: serde_json::from_str(&stream.body).unwrap_or(Value::Null),
    };
    stream.close();
    answer
}

/// Past the session, `events` reaches its handler: ticket 44's stub today.
fn passed_the_session(answer: &HttpAnswer) -> bool {
    answer.code() != Some("ticket") && answer.code() != Some("session")
}

#[test]
fn a_ticket_opens_one_events_request_within_60_seconds() {
    let (fixture, _daemon) = on_the_clock();
    let clock: &TestClock = fixture.get();

    let minted = fixture.http().post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    assert_eq!(minted.body["expiresAt"], clock::T0 + 60_000);
    let ticket = minted.body["ticket"].as_str().expect("a ticket").to_owned();

    let first = open_events(&fixture, &ticket);
    assert!(passed_the_session(&first), "{first:?}");
    let again = open_events(&fixture, &ticket);
    assert_eq!(
        refusal(&again),
        (
            403,
            Some("ticket"),
            Some("the ticket is unknown or already used")
        )
    );

    let ticket = events_ticket(&fixture.http());
    clock.advance(Duration::from_secs(59));
    assert!(
        passed_the_session(&open_events(&fixture, &ticket)),
        "alive at 59 s"
    );

    let ticket = events_ticket(&fixture.http());
    clock.advance(Duration::from_secs(60));
    assert_eq!(
        refusal(&open_events(&fixture, &ticket)),
        (403, Some("ticket"), Some("the ticket expired"))
    );
}

#[test]
fn a_ticket_is_refused_unsigned_unknown_elsewhere_or_after_a_revoke() {
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();

    let unsigned = fixture.http().unsigned().post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!(unsigned.status, 401, "{unsigned:?}");
    assert_eq!(unsigned.code(), Some("session"));

    assert_eq!(
        refusal(&fixture.http().unsigned().get(EVENTS, &[])),
        (403, Some("ticket"), Some("no ticket in the query"))
    );
    assert_eq!(
        refusal(&open_events(&fixture, "AAAAAAAAAAAAAAAAAAAAAAAA")),
        (
            403,
            Some("ticket"),
            Some("the ticket is unknown or already used")
        )
    );

    // An events ticket opens no image.
    let ticket = events_ticket(&fixture.http());
    let image = fixture
        .http()
        .unsigned()
        .get(&format!("/api/efforts/e/images/i?ticket={ticket}"), &[]);
    assert_eq!(
        refusal(&image),
        (
            403,
            Some("ticket"),
            Some("the ticket is for another request")
        )
    );

    // A ticket carries its session: revoked, the session refuses it.
    let phone = paired(&fixture, "phone");
    let ticket = events_ticket(&as_device(&fixture, &phone));
    assert_eq!(fixture.run(&["pair", "revoke", "phone"]).code, 0);
    assert_eq!(
        refusal(&open_events(&fixture, &ticket)),
        (
            401,
            Some("session"),
            Some("no paired device holds this key")
        )
    );
}

// --- Logs ----------------------------------------------------------------------

#[test]
fn no_log_line_holds_a_pairing_code_a_key_or_a_signature() {
    let fixture = Fixture::builder().env("AGENT_FLOW_LOG", "trace").build();
    let daemon = fixture.daemon();
    let phone = DeviceKey::random();

    let code = pair(&fixture);
    assert_eq!(pair_info(&fixture, &code).status, 200);
    assert_eq!(redeem(&fixture, &code, &phone, "phone", true).status, 200);
    let minted = fixture.http().post(PAIR_CODE, &WRITE, "{}");
    let other_code = minted.body["code"].as_str().expect("a code").to_owned();
    assert_eq!(redeem(&fixture, &code, &phone, "phone", true).status, 403);
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs(),
    )
    .expect("seconds");
    let proof = phone.proof("GET", &format!("{SERVE_URL}{HELLO}"), now, &new_jti());
    assert_eq!(fixture.http().get(HELLO, &[(DPOP, &proof)]).status, 200);
    // Changed by ticket 86: a replayed proof answers 400, not 401.
    assert_eq!(fixture.http().get(HELLO, &[(DPOP, &proof)]).status, 400);
    let fixture_proof = hello_proof(now, &new_jti());
    assert_eq!(
        fixture.http().get(HELLO, &[(DPOP, &fixture_proof)]).status,
        200
    );
    let ticket = events_ticket(&fixture.http());
    assert!(passed_the_session(&open_events(&fixture, &ticket)));
    assert_eq!(open_events(&fixture, &ticket).code(), Some("ticket"));
    // `pair revoke` given a live code, then its link, by mistake for a device.
    // A code may start with `-`, which only `--` keeps from reading as a flag.
    let live = fixture.run(&["pair"]).out.remove(0);
    let live_code = live.strip_prefix(&link_head()).expect("a link").to_owned();
    for given in [&live_code, &live] {
        let refused = fixture.run(&["pair", "revoke", "--", given]);
        assert_eq!(refused.code, 1, "{refused:?}");
        assert_eq!(
            refused.err,
            [format!(
                "agent-flow pair revoke: the daemon refused: no paired device is named {given}"
            )]
        );
    }
    assert_eq!(pair_info(&fixture, &live_code).status, 200, "still live");
    assert_eq!(fixture.run(&["pair", "revoke", "phone"]).code, 0);

    daemon.wait_for("the revoke's line", Duration::from_secs(10), |d| {
        d.stderr().contains("a pairing was revoked")
    });
    let stderr = daemon.stderr();
    let signature = |proof: &str| proof.rsplit_once('.').expect("a JWS").1.to_owned();
    for (what, secret) in [
        ("the code", code),
        ("the other code", other_code),
        ("the code given to `pair revoke`", live_code),
        ("the link given to `pair revoke`", live),
        ("the phone's x", phone.x()),
        ("the phone's y", phone.y()),
        ("the fixture's x", DeviceKey::fixture().x()),
        ("the fixture's y", DeviceKey::fixture().y()),
        ("the phone's proof", proof.clone()),
        ("the phone's signature", signature(&proof)),
        ("the fixture's signature", signature(&fixture_proof)),
        ("the ticket", ticket),
    ] {
        assert!(
            !stderr.contains(&secret),
            "a log line holds {what}: {stderr}"
        );
    }
    assert!(
        !stderr.contains(proof.split('.').next().expect("a JWS header")),
        "a log line holds the proof's header: {stderr}"
    );
}

/// The machine's hostname, as the kernel names it.
fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .expect("the kernel's hostname")
        .trim()
        .to_owned()
}
