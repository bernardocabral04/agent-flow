//! The gate (ticket 42; ADR 0005, 0007, 0038; spec "Crate: daemon", "The
//! gate"; API-2, API-8, EXE-3, EXE-5): through `tailscale serve`, Bernardo's
//! login, no Funnel header, and a whois naming an Allowed device, on every
//! request of both listeners; the Whois memory; the Funnel check at start.
//!
//! Ported from matt-board's `test/seam1/13-gate.test.ts` and the 403 body of
//! `test/seam2/26-forbidden.spec.ts`. Bernardo is plain HTTP with the headers
//! `tailscale serve` adds (`Fixture::http()`); each probe removes or
//! overrides exactly the header it tests, so every refusal is proven by a
//! request valid in every other respect. Whois is the fixture's stub socket,
//! or, withdrawn, the `tailscale` fake's `whois --json` (ticket 96);
//! the Allowed-device list is the instance's `allowed-devices` and the
//! Allowed login its `allowed-login`; serve status
//! is the `tailscale` fake on the instance's PATH.

use std::cell::Cell;
use std::time::Duration;

use agent_flow_schema::routes::{Listener, Method, ROUTES};
use agent_flow_store::instance::PAGE_ORIGIN;

use crate::fixture::{ARRIVAL, Fixture, Http, HttpAnswer, Spawned};
use crate::support::clock::{self, TestClock};
use crate::support::programs::Answer;
use crate::support::whois::{
    ALLOWED_DEVICE, BERNARDO_LOGIN, Device, FORWARDED_FOR, FUNNEL_HEADER, LOGIN_HEADER,
    UNLISTED_DEVICE, cli_answer, cli_unknown,
};

/// A route every listener's gate guards, answered 200 behind it.
const HELLO: &str = "/api/hello";

/// Asserts a 403 from the gate: code `gate`, one line.
fn assert_refused(answer: &HttpAnswer, why: &str) -> String {
    assert_eq!(answer.status, 403, "{why}: {answer:?}");
    assert_eq!(answer.code(), Some("gate"), "{why}: {answer:?}");
    let error = answer.error().unwrap_or_default().to_owned();
    assert!(!error.contains('\n'), "{why}: one line: {error}");
    assert!(
        (1..=500).contains(&error.chars().count()),
        "{why}: a Line: {error}"
    );
    error
}

#[test]
fn an_allowed_device_through_serve_with_bernardos_login_passes() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let hello = fixture.http().get(HELLO, &[]);
    assert_eq!(hello.status, 200, "{hello:?}");
    assert_eq!(fixture.whois().asked(), [ALLOWED_DEVICE.ip]);
}

#[test]
fn a_request_without_the_serve_headers_is_refused() {
    // from test/seam1/13-gate.test.ts: no loopback read (ADR 0038)
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let bare = fixture
        .http()
        .without_header(LOGIN_HEADER)
        .without_header(FORWARDED_FOR);
    assert_refused(&bare.get(HELLO, &[]), "no serve headers");
    assert!(fixture.whois().asked().is_empty());
}

#[test]
fn the_login_header_alone_fails_missing_or_another_login() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let http = fixture.http();
    let missing = http.clone().without_header(LOGIN_HEADER);
    assert_refused(&missing.get(HELLO, &[]), "no login");
    for login in ["someone@example.com", "bernardo@example.com", ""] {
        let answer = http.get(HELLO, &[(LOGIN_HEADER, login)]);
        let error = assert_refused(&answer, login);
        assert_eq!(
            error,
            "the request's Tailscale login is not the Allowed login"
        );
    }
    assert!(
        fixture.whois().asked().is_empty(),
        "a wrong login is refused before whois runs"
    );
}

/// Asserts the gate refuses a request valid in every other respect, and one
/// with no login, with the one line that names the login's file, whois unasked.
fn assert_no_allowed_login(fixture: &Fixture, wrong: &str) {
    let asked = fixture.whois().asked().len();
    let file = fixture.instance().allowed_login();
    let line = format!(
        "no Allowed login: write the one Tailscale login to let through, alone on a line, in {}: {wrong}",
        file.display()
    );
    let http = fixture.http();
    let bare = http.clone().without_header(LOGIN_HEADER);
    for (answer, why) in [
        (http.get(HELLO, &[]), "Bernardo's own request"),
        (http.get(HELLO, &[(LOGIN_HEADER, "")]), "an empty login"),
        (bare.get(HELLO, &[]), "no login"),
    ] {
        assert_eq!(assert_refused(&answer, why), line, "{why}");
    }
    assert_eq!(fixture.whois().asked().len(), asked, "whois is not asked");
}

#[test]
fn without_exactly_one_allowed_login_every_request_is_refused_naming_the_file() {
    // ticket 70 (ADR 0005)
    let fixture = Fixture::new();
    let daemon = fixture.daemon();
    let file = fixture.instance().allowed_login();
    std::fs::remove_file(&file).expect("the login's file");
    assert_no_allowed_login(&fixture, "it is missing");

    let two = format!("{BERNARDO_LOGIN}\nsomeone@example.com\n");
    let two_on_a_line = format!("{BERNARDO_LOGIN} someone@example.com\n");
    for (text, wrong) in [
        (&b""[..], "it holds no login"),
        (b"\n# Bernardo@example.com\n  \n", "it holds no login"),
        (two.as_bytes(), "it holds more than one login"),
        (two_on_a_line.as_bytes(), "it holds more than one login"),
        (b"\xff\xfe\n", "it cannot be read"),
    ] {
        std::fs::write(&file, text).expect("the login's file");
        assert_no_allowed_login(&fixture, wrong);
    }
    std::fs::remove_file(&file).expect("the login's file");
    std::fs::create_dir(&file).expect("a directory in its place");
    assert_no_allowed_login(&fixture, "it cannot be read");
    std::fs::remove_dir(&file).expect("the directory");

    // One login, comments and blank lines around it, counts from the next request.
    let text = format!("# the one login\n\n  {BERNARDO_LOGIN}  \n\n# end\n");
    std::fs::write(&file, text).expect("the login's file");
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
    assert!(fixture.running().contains(&daemon.pid()), "no restart");
}

#[test]
fn the_allowed_login_is_the_files_and_no_other() {
    // ticket 70: no login is compiled in
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    std::fs::write(fixture.instance().allowed_login(), "someone@example.com\n")
        .expect("the login's file");
    let http = fixture.http();
    let error = assert_refused(&http.get(HELLO, &[]), "the login of before");
    assert_eq!(
        error,
        "the request's Tailscale login is not the Allowed login"
    );
    let theirs = http.get(HELLO, &[(LOGIN_HEADER, "someone@example.com")]);
    assert_eq!(theirs.status, 200, "{theirs:?}");
}

#[test]
fn a_funnelled_request_is_never_told_the_logins_file() {
    // ticket 70: Funnel is the one way in from outside the tailnet
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    std::fs::remove_file(fixture.instance().allowed_login()).expect("the login's file");
    let answer = fixture.http().get(HELLO, &[(FUNNEL_HEADER, "?1")]);
    let error = assert_refused(&answer, "Funnel");
    assert_eq!(error, "the request was relayed through Tailscale Funnel");
}

#[test]
fn the_funnel_header_alone_fails_whatever_its_value() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    for value in ["?1", ""] {
        let answer = fixture.http().get(HELLO, &[(FUNNEL_HEADER, value)]);
        let error = assert_refused(&answer, value);
        assert_eq!(error, "the request was relayed through Tailscale Funnel");
    }
    assert!(fixture.whois().asked().is_empty());
}

#[test]
fn the_forwarded_address_must_be_exactly_one_ip_as_serve_sets_it() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let missing = fixture.http().without_header(FORWARDED_FOR);
    assert_refused(&missing.get(HELLO, &[]), "no forwarded address");
    let list = format!("9.9.9.9, {}", ALLOWED_DEVICE.ip);
    for value in [list.as_str(), "test-mac", ""] {
        let answer = fixture.http().get(HELLO, &[(FORWARDED_FOR, value)]);
        assert_refused(&answer, value);
    }
    assert!(fixture.whois().asked().is_empty());
}

#[test]
fn a_device_whois_does_not_know_is_refused_naming_no_device() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let nobody = fixture.http().get(HELLO, &[(FORWARDED_FOR, "100.64.0.99")]);
    let error = assert_refused(&nobody, "an unknown IP");
    assert_eq!(error, "whois knows no device at 100.64.0.99");
}

#[test]
fn a_device_not_allowed_gets_the_403_content_naming_it_and_the_line_to_copy() {
    // from test/seam1/13-gate.test.ts and test/seam2/26-forbidden.spec.ts (ADR 0007's 403)
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let answer = fixture
        .http()
        .get(HELLO, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
    let error = assert_refused(&answer, "the box");
    let list = fixture.instance().allowed_devices();
    assert_eq!(
        error,
        format!(
            "test-box (nTESTBOX0CNTRL) is not an Allowed device; to allow it, add the line `nTESTBOX0CNTRL test-box` to {}",
            list.display()
        )
    );
    assert!(error.contains(&format!("`{}`", UNLISTED_DEVICE.line())));
}

/// Every route of `ROUTES`, its parameters filled, and its listener's port.
fn every_route(fixture: &Fixture) -> Vec<(String, Method, u16)> {
    let instance = fixture.instance();
    ROUTES
        .iter()
        .map(|route| {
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
                Listener::Api => instance.api_port(),
                Listener::Prototype => instance.prototype_port(),
            };
            (path, route.method, port)
        })
        .collect()
}

#[test]
fn no_route_skips_the_gate_on_either_listener() {
    // from test/seam1/13-gate.test.ts (API-2, API-8: 403 without the gate)
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let unlisted = (FORWARDED_FOR, UNLISTED_DEVICE.ip);
    let write = [
        ("origin", PAGE_ORIGIN),
        ("content-type", "application/json"),
    ];
    for (path, method, port) in every_route(&fixture) {
        let http = fixture.http().at_port(port);
        let bare = http.clone().without_header(LOGIN_HEADER);
        let (refused, unserved) = match method {
            Method::Get => (http.get(&path, &[unlisted]), bare.get(&path, &[])),
            Method::Post => (
                http.post(&path, &[write[0], write[1], unlisted], "{}"),
                bare.post(&path, &write, "{}"),
            ),
        };
        assert_refused(&refused, &format!("{method:?} {path} from the box"));
        assert_refused(&unserved, &format!("{method:?} {path} without serve"));
    }
    // A path no route holds, and a preflight, meet the gate first too.
    let instance = fixture.instance();
    for port in [instance.api_port(), instance.prototype_port()] {
        let http = fixture.http().at_port(port);
        assert_refused(&http.get("/api/nothing-here", &[unlisted]), "no route");
        let preflight = http.options(HELLO, &[("origin", PAGE_ORIGIN), unlisted]);
        assert_refused(&preflight, "a preflight");
    }
}

#[test]
fn adding_the_403_line_admits_the_device_with_no_restart_and_removing_it_refuses_again() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let daemon = fixture.daemon();
    let file = fixture.instance().allowed_devices();
    let before = std::fs::read_to_string(&file).expect("the list");
    let from_box = [(FORWARDED_FOR, UNLISTED_DEVICE.ip)];
    assert_refused(&fixture.http().get(HELLO, &from_box), "not yet listed");

    std::fs::write(&file, format!("{before}{}\n", UNLISTED_DEVICE.line())).expect("the list");
    assert_eq!(fixture.http().get(HELLO, &from_box).status, 200);

    std::fs::write(&file, &before).expect("the list");
    assert_refused(&fixture.http().get(HELLO, &from_box), "listed no more");
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
    assert!(fixture.running().contains(&daemon.pid()), "no restart");
}

#[test]
fn blank_lines_and_comments_are_ignored_and_a_line_needs_the_full_stable_id() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let file = fixture.instance().allowed_devices();
    let short = &UNLISTED_DEVICE.stable_id[..UNLISTED_DEVICE.stable_id.len() - 1];
    std::fs::write(
        &file,
        format!(
            "\n# {} commented out\n\n{short} short\n",
            UNLISTED_DEVICE.stable_id
        ),
    )
    .expect("the list");
    let from_box = [(FORWARDED_FOR, UNLISTED_DEVICE.ip)];
    assert_refused(&fixture.http().get(HELLO, &from_box), "commented or short");
    assert_refused(&fixture.http().get(HELLO, &[]), "the Mac, not listed");

    std::fs::write(
        &file,
        format!("  {}   test-mac (the Mac)  \n", ALLOWED_DEVICE.stable_id),
    )
    .expect("the list");
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
}

#[test]
fn an_empty_or_missing_list_refuses_every_device_and_writing_it_back_admits_again() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let file = fixture.instance().allowed_devices();
    let before = std::fs::read_to_string(&file).expect("the list");
    std::fs::write(&file, "").expect("the list");
    assert_refused(&fixture.http().get(HELLO, &[]), "an empty list");
    std::fs::remove_file(&file).expect("the list");
    assert_refused(&fixture.http().get(HELLO, &[]), "no list");
    std::fs::write(&file, before).expect("the list");
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
}

// --- The Whois memory --------------------------------------------------------

/// Asserts whois is asked once a minute for [`ALLOWED_DEVICE`], on the
/// path `ask` counts.
fn asked_once_a_minute(fixture: &Fixture, ask: &Ask<'_>) {
    let clock: &TestClock = fixture.get();
    for _ in 0..3 {
        assert_eq!(ask.get(&[]).status, 200);
    }
    assert_eq!(ask.asked(ALLOWED_DEVICE.ip), 1, "one whois for a page load");

    clock.advance(Duration::from_secs(59));
    assert_eq!(ask.get(&[]).status, 200);
    assert_eq!(ask.asked(ALLOWED_DEVICE.ip), 1, "remembered at 59 s");

    clock.advance(Duration::from_secs(2));
    assert_eq!(ask.get(&[]).status, 200);
    assert_eq!(
        ask.asked(ALLOWED_DEVICE.ip),
        2,
        "asked again after the minute"
    );
    assert_eq!(ask.get(&[]).status, 200);
    assert_eq!(ask.asked(ALLOWED_DEVICE.ip), 2, "and remembered again");
}

#[test]
fn whois_is_asked_once_a_minute_for_a_device_and_again_after() {
    // from test/seam1/13-gate.test.ts (ADR 0005)
    let fixture = Fixture::builder().with(clock::install).build();
    let _daemon = fixture.daemon();
    asked_once_a_minute(&fixture, &Ask::socket(&fixture));
}

#[test]
fn through_the_tailscale_cli_whois_is_asked_once_a_minute_too() {
    // ticket 96: the same Whois memory on the CLI path
    let fixture = Fixture::builder().with(clock::install).build();
    without_socket(&fixture);
    let _daemon = fixture.daemon();
    asked_once_a_minute(&fixture, &Ask::cli(&fixture));
}

#[test]
fn a_failed_whois_is_never_kept_and_requests_at_once_share_one_whois() {
    // from test/seam1/13-gate.test.ts
    let fixture = Fixture::new();
    let _daemon = fixture.daemon();
    let phone = Device {
        ip: "100.100.100.42",
        stable_id: "nTESTPHONECNTRL",
        name: "test-phone",
    };
    let from_phone = [(FORWARDED_FOR, phone.ip)];
    // Unknown to whois: refused, and asked again each time.
    assert_refused(&fixture.http().get(HELLO, &from_phone), "unknown");
    assert_refused(&fixture.http().get(HELLO, &from_phone), "unknown");
    assert_eq!(fixture.whois().times_asked(phone.ip), 2);

    // Whois knows it now (it just joined the tailnet): the next request names it.
    fixture.whois().set(phone);
    let named = assert_refused(&fixture.http().get(HELLO, &from_phone), "named");
    assert!(named.contains(&phone.line()), "{named}");
    assert_eq!(fixture.whois().times_asked(phone.ip), 3);

    // A page load's requests, all at once, from a device not asked about yet.
    let tablet = Device {
        ip: "100.100.100.43",
        stable_id: "nTESTTABLETCNTRL",
        name: "test-tablet",
    };
    fixture
        .whois()
        .set(tablet)
        .delay(Duration::from_millis(300));
    let http = fixture.http();
    std::thread::scope(|scope| {
        let requests: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| http.get(HELLO, &[(FORWARDED_FOR, tablet.ip)])))
            .collect();
        for request in requests {
            assert_refused(&request.join().expect("a request"), "the tablet");
        }
    });
    assert_eq!(fixture.whois().times_asked(tablet.ip), 1);
    assert_eq!(fixture.whois().times_asked(phone.ip), 3);
}

// --- Whois through the `tailscale` CLI (ticket 96) ---------------------------

/// What a whois through the CLI refuses with when the `tailscale` fake (a
/// bun script) did not answer within the gate's 3 s: on a box at a load of
/// 40 to 60 the fake's own start can outrun it.
const CLI_UNANSWERED: &str = "through `tailscale whois` gave no answer within 3 s";

/// How many times [`Ask::get`] sends a request whose whois the fake's start
/// outran, when that timeout is not the case under test.
const CLI_ATTEMPTS: u32 = 3;

/// Takes the stub whois socket away, as on the Mac's GUI Tailscale, and
/// scripts the `tailscale` fake's `whois --json` for both fixture devices.
fn without_socket(fixture: &Fixture) {
    fixture.whois().withdraw();
    assert!(!fixture.instance().whois_socket().exists());
    fixture
        .programs()
        .tailscale()
        .answer(cli_answer(ALLOWED_DEVICE))
        .answer(cli_answer(UNLISTED_DEVICE));
}

/// The `tailscale whois --json` calls the fake logged, by IP asked.
fn cli_whois_calls(fixture: &Fixture, ip: &str) -> usize {
    fixture
        .programs()
        .tailscale()
        .calls()
        .iter()
        .filter(|argv| *argv == &["whois", "--json", ip])
        .count()
}

/// Requests through one whois path, counting the whois asked on it. On the
/// CLI path a request whose whois the fake's start outran is sent again, up
/// to [`CLI_ATTEMPTS`] times, and the outrun calls are not counted: a
/// failure is never kept, so the next request asks again.
struct Ask<'a> {
    fixture: &'a Fixture,
    http: Http,
    cli: bool,
    outrun: Cell<usize>,
}

impl<'a> Ask<'a> {
    fn socket(fixture: &'a Fixture) -> Ask<'a> {
        Ask {
            fixture,
            http: fixture.http(),
            cli: false,
            outrun: Cell::new(0),
        }
    }

    fn cli(fixture: &'a Fixture) -> Ask<'a> {
        Ask {
            cli: true,
            ..Ask::socket(fixture)
        }
    }

    fn get(&self, headers: &[(&str, &str)]) -> HttpAnswer {
        let mut answer = self.http.get(HELLO, headers);
        for _ in 1..CLI_ATTEMPTS {
            let outran = self.cli && answer.error().is_some_and(|e| e.contains(CLI_UNANSWERED));
            if !outran {
                break;
            }
            self.outrun.set(self.outrun.get() + 1);
            answer = self.http.get(HELLO, headers);
        }
        answer
    }

    /// The whois asked about `ip` on this path, outrun calls aside.
    fn asked(&self, ip: &str) -> usize {
        if self.cli {
            cli_whois_calls(self.fixture, ip).saturating_sub(self.outrun.get())
        } else {
            self.fixture.whois().times_asked(ip)
        }
    }
}

#[test]
fn without_a_whois_socket_the_tailscale_cli_names_the_device_and_the_gate_rules_hold() {
    // ticket 96 (ADR 0034, 0040: the whois fallback)
    let fixture = Fixture::new();
    without_socket(&fixture);
    fixture
        .programs()
        .tailscale()
        .answer(cli_unknown("100.64.0.99"));
    let _daemon = fixture.daemon();
    let ask = Ask::cli(&fixture);

    assert_eq!(ask.get(&[]).status, 200, "the Allowed device passes");

    let answer = ask.get(&[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
    let error = assert_refused(&answer, "the box");
    let list = fixture.instance().allowed_devices();
    assert_eq!(
        error,
        format!(
            "test-box (nTESTBOX0CNTRL) is not an Allowed device; to allow it, add the line `nTESTBOX0CNTRL test-box` to {}",
            list.display()
        )
    );

    let nobody = ask.get(&[(FORWARDED_FOR, "100.64.0.99")]);
    let error = assert_refused(&nobody, "an unknown IP");
    assert_eq!(error, "whois knows no device at 100.64.0.99");

    for ip in [ALLOWED_DEVICE.ip, UNLISTED_DEVICE.ip, "100.64.0.99"] {
        assert_eq!(ask.asked(ip), 1, "{ip}");
    }
    assert!(fixture.whois().asked().is_empty());
}

#[test]
fn a_tailscale_whois_that_fails_or_prints_no_device_refuses_naming_the_cli_and_is_never_kept() {
    // ticket 96 (EXE-2, EXE-5): one line naming the CLI path, never stdout
    let ip = ALLOWED_DEVICE.ip;
    let argv = ["whois", "--json", ip];
    let cases = [
        (
            Answer::new(&argv)
                .stdout("SECRET-STDOUT-TOKEN")
                .stderr("tailscaled not running")
                .exit(1),
            format!(
                "whois for {ip} through `tailscale whois` failed: tailscale: exited 1: tailscaled not running"
            ),
        ),
        (
            Answer::new(&argv).stdout("SECRET not json"),
            format!(
                "whois for {ip} through `tailscale whois` failed: tailscale: unreadable output (not whois JSON)"
            ),
        ),
        (
            Answer::new(&argv).stdout(r#"{"Node":{"Name":"SECRET.tail-test.ts.net."}}"#),
            format!(
                "whois for {ip} through `tailscale whois` named no device: no Node with a StableID"
            ),
        ),
    ];
    for (failing, expected) in cases {
        let fixture = Fixture::new();
        fixture.whois().withdraw();
        let tailscale = fixture.programs().tailscale();
        tailscale.answer(failing);
        let daemon = fixture.daemon();
        let ask = Ask::cli(&fixture);

        let error = assert_refused(&ask.get(&[]), &expected);
        assert_eq!(error, expected);
        let warned = format!("WARN the gate: {expected}");
        daemon.wait_for("the warn line", ARRIVAL, |d| {
            !lines_with(d, &warned).is_empty()
        });
        assert!(!daemon.stderr().contains("SECRET"), "{}", daemon.stderr());

        // Nothing was kept: once `tailscale whois` names the device, it passes.
        tailscale.reset();
        tailscale.answer(cli_answer(ALLOWED_DEVICE));
        assert_eq!(ask.get(&[]).status, 200, "{expected}");
    }
}

#[test]
fn a_tailscale_whois_that_hangs_refuses_at_the_whois_timeout_and_is_never_kept() {
    // ticket 96 (EXE-1): the call's group is killed when the whois gives up
    let fixture = Fixture::new();
    fixture.whois().withdraw();
    let tailscale = fixture.programs().tailscale();
    tailscale.answer(Answer::new(&["whois", "--json", ALLOWED_DEVICE.ip]).hang());
    let daemon = fixture.daemon();

    let error = assert_refused(&fixture.http().get(HELLO, &[]), "a hanging CLI");
    assert_eq!(
        error,
        format!("whois for {} {CLI_UNANSWERED}", ALLOWED_DEVICE.ip)
    );
    let warned = format!("WARN the gate: {error}");
    daemon.wait_for("the warn line", ARRIVAL, |d| {
        lines_with(d, &warned).len() == 1
    });

    tailscale.reset();
    tailscale.answer(cli_answer(ALLOWED_DEVICE));
    assert_eq!(Ask::cli(&fixture).get(&[]).status, 200);

    // The hanging fake's group went with the whois: with the daemon gone,
    // nothing of this fixture runs.
    drop(daemon);
    fixture.assert_nothing_runs(ARRIVAL);
}

#[test]
fn with_the_whois_socket_present_the_tailscale_cli_is_never_run() {
    // ticket 96: the CLI is the fallback only
    let fixture = Fixture::new();
    fixture
        .programs()
        .tailscale()
        .answer(cli_answer(ALLOWED_DEVICE))
        .answer(cli_answer(UNLISTED_DEVICE));
    let _daemon = fixture.daemon();
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
    assert_refused(
        &fixture
            .http()
            .get(HELLO, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]),
        "the box",
    );
    assert_refused(
        &fixture.http().get(HELLO, &[(FORWARDED_FOR, "100.64.0.99")]),
        "unknown",
    );
    let whois_calls = fixture
        .programs()
        .tailscale()
        .calls()
        .into_iter()
        .filter(|argv| argv.first().map(String::as_str) == Some("whois"))
        .count();
    assert_eq!(whois_calls, 0);
}

#[test]
fn a_whois_socket_that_exists_but_fails_refuses_naming_the_socket_and_never_runs_the_cli() {
    // ticket 96: only a socket that does not exist falls back
    let fixture = Fixture::new();
    fixture.whois().withdraw();
    let socket = fixture.instance().whois_socket().to_path_buf();
    std::fs::write(&socket, "").expect("a file where the socket was");
    fixture
        .programs()
        .tailscale()
        .answer(cli_answer(ALLOWED_DEVICE));
    let _daemon = fixture.daemon();
    let error = assert_refused(&fixture.http().get(HELLO, &[]), "a dead socket");
    assert!(
        error.starts_with(&format!(
            "whois for {} through tailscaled's socket failed: ",
            ALLOWED_DEVICE.ip
        )),
        "{error}"
    );
    assert_eq!(cli_whois_calls(&fixture, ALLOWED_DEVICE.ip), 0);
}

// --- The Funnel check --------------------------------------------------------

/// The serve URL the Funnel check reads in these cases.
const SERVE_URL: &str = "https://agent-flow.tail-test.ts.net";

/// Its `host:port`, the key serve status uses.
const SERVE_KEY: &str = "agent-flow.tail-test.ts.net:443";

/// The live start's line when the `tailscale` fake (a bun script) did not
/// answer within the daemon's 5 s serve status timeout. On a box at a load
/// of 40 to 60, the fake's own start can outrun it (seen in B87's merge gate).
const SERVE_STATUS_UNANSWERED: &str =
    "the Funnel check could not read serve status: tailscale: no answer within 5 s";

/// How many times [`assert_live_refuses`] starts the live daemon while the
/// `tailscale` fake's start outruns the daemon's timeout, when that timeout
/// is not the case under test. The stalls that outrun it are seconds long and
/// come and go: three starts in a row each meeting one is a daemon that
/// never answers in time, and fails the case.
const LIVE_START_ATTEMPTS: u32 = 3;

/// A fixture whose Instance config names [`SERVE_URL`].
fn served() -> Fixture {
    Fixture::builder().config("serve_url", SERVE_URL).build()
}

/// Scripts the `tailscale` fake's serve status.
fn serve_status(fixture: &Fixture, status: &serde_json::Value) {
    let tailscale = fixture.programs().tailscale();
    tailscale.reset();
    tailscale.answers(&["serve", "status", "--json"], &status.to_string());
}

/// `agent-flow daemon` on this fixture as a live instance: the test-only
/// variables gone. It must refuse before it listens on the live ports.
fn live_daemon(fixture: &Fixture) -> crate::fixture::Outcome {
    let mut command = fixture.command(&["daemon"]);
    command
        .env("AGENT_FLOW_MODE", "live")
        .env_remove("AGENT_FLOW_TEST_API_PORT")
        .env_remove("AGENT_FLOW_TEST_PROTOTYPE_PORT");
    crate::fixture::Outcome::of(&command.output().expect("the binary runs"))
}

/// The daemon's stderr lines holding `text`.
fn lines_with(daemon: &Spawned, text: &str) -> Vec<String> {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains(text))
        .map(str::to_owned)
        .collect()
}

/// Asserts a live start refused with one line holding each of `parts`. A
/// start whose line says the `tailscale` fake never answered, in a case that
/// expects it to answer, says only that the box outran the daemon's timeout:
/// the fake's log is cleared and the start runs again, up to
/// [`LIVE_START_ATTEMPTS`] times. The last start's outcome is asserted.
fn assert_live_refuses(fixture: &Fixture, parts: &[&str]) -> String {
    let expects_unanswered = parts
        .iter()
        .any(|part| part.contains(SERVE_STATUS_UNANSWERED));
    let mut outcome = live_daemon(fixture);
    for _ in 1..LIVE_START_ATTEMPTS {
        let outran = outcome
            .err
            .iter()
            .any(|line| line.contains(SERVE_STATUS_UNANSWERED));
        if expects_unanswered || !outran {
            break;
        }
        let tailscale = fixture.programs().tailscale();
        let script = tailscale.current();
        tailscale.reset();
        tailscale.script(&script);
        outcome = live_daemon(fixture);
    }
    assert_eq!(outcome.code, 1, "{outcome:?}");
    assert!(outcome.out.is_empty(), "{outcome:?}");
    assert_eq!(outcome.err.len(), 1, "one line: {outcome:?}");
    let line = outcome.err[0].clone();
    assert!(line.starts_with("agent-flow daemon: gate: "), "{line}");
    for part in parts {
        assert!(line.contains(part), "{part:?} in {line}");
    }
    line
}

#[test]
fn a_live_instance_with_funnel_on_its_serve_port_refuses_to_start_with_one_line() {
    // from test/seam1/13-gate.test.ts (EXE-5)
    let fixture = served();
    serve_status(
        &fixture,
        &serde_json::json!({ "AllowFunnel": { SERVE_KEY: true } }),
    );
    let line = assert_live_refuses(&fixture, &["Funnel", SERVE_KEY]);
    assert_eq!(
        line,
        format!(
            "agent-flow daemon: gate: Tailscale Funnel is on for {SERVE_KEY}, which serves this daemon; turn it off with `tailscale funnel --https=443 off`"
        )
    );
    assert_eq!(
        fixture.programs().tailscale().calls(),
        [["serve", "status", "--json"]]
    );
}

#[test]
fn funnel_on_in_a_foreground_or_a_service_serve_config_refuses_too() {
    // from test/seam1/13-gate.test.ts
    for nested in ["Foreground", "Services"] {
        let fixture = served();
        serve_status(
            &fixture,
            &serde_json::json!({ nested: { "one": { "AllowFunnel": { SERVE_KEY: true } } } }),
        );
        assert_live_refuses(&fixture, &["Funnel", SERVE_KEY]);
    }
}

#[test]
fn funnel_on_a_port_that_proxies_to_this_daemon_counts_without_a_serve_url() {
    let fixture = Fixture::new();
    let port = fixture.instance().prototype_port();
    let key = "box.tail-test.ts.net:8447";
    serve_status(
        &fixture,
        &serde_json::json!({
            "Web": { key: { "Handlers": { "/": { "Proxy": format!("http://127.0.0.1:{port}") } } } },
            "AllowFunnel": { key: true },
        }),
    );
    let daemon = fixture.daemon();
    daemon.wait_for("the Funnel warning", ARRIVAL, |d| {
        !lines_with(d, "Funnel").is_empty()
    });
    let lines = lines_with(&daemon, "Funnel");
    assert_eq!(lines.len(), 1, "{}", daemon.stderr());
    assert!(lines[0].contains(key), "{}", lines[0]);
}

#[test]
fn a_test_instance_with_funnel_on_warns_once_and_starts() {
    // from test/seam1/13-gate.test.ts (EXE-5)
    let fixture = served();
    serve_status(
        &fixture,
        &serde_json::json!({ "AllowFunnel": { SERVE_KEY: true } }),
    );
    let daemon = fixture.daemon();
    assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
    let lines = lines_with(&daemon, "Funnel");
    assert_eq!(lines.len(), 1, "{}", daemon.stderr());
    assert_eq!(
        lines[0].trim(),
        format!(
            "WARN the Funnel check: Tailscale Funnel is on for {SERVE_KEY}, which serves this daemon; turn it off with `tailscale funnel --https=443 off`; a test instance starts anyway"
        )
    );
}

#[test]
fn funnel_on_another_port_or_off_leaves_no_line() {
    // from test/seam1/13-gate.test.ts
    for status in [
        serde_json::json!({ "AllowFunnel": { "agent-flow.tail-test.ts.net:8443": true } }),
        serde_json::json!({ "AllowFunnel": { SERVE_KEY: false } }),
        serde_json::Value::Null,
    ] {
        let fixture = served();
        serve_status(&fixture, &status);
        let daemon = fixture.daemon();
        assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
        assert!(
            lines_with(&daemon, "Funnel").is_empty(),
            "{status}: {}",
            daemon.stderr()
        );
        assert_eq!(
            fixture.programs().tailscale().calls(),
            [["serve", "status", "--json"]]
        );
    }
}

#[test]
fn a_failing_tailscale_stops_a_live_instance_and_warns_on_a_test_one_never_quoting_stdout() {
    // from test/seam1/13-gate.test.ts (EXE-2, EXE-5)
    let script = |fixture: &Fixture| {
        let tailscale = fixture.programs().tailscale();
        tailscale.reset();
        tailscale.answer(
            Answer::new(&["serve", "status", "--json"])
                .stdout("SECRET-STDOUT-TOKEN")
                .stderr("tailscaled not running")
                .exit(1),
        );
    };
    let expected =
        "the Funnel check could not read serve status: tailscale: exited 1: tailscaled not running";

    let live = Fixture::new();
    script(&live);
    let line = assert_live_refuses(&live, &[expected]);
    assert!(!line.contains("SECRET"), "{line}");

    let test = Fixture::new();
    script(&test);
    let daemon = test.daemon();
    assert_eq!(test.http().get(HELLO, &[]).status, 200);
    let lines = lines_with(&daemon, "tailscale");
    assert_eq!(lines.len(), 1, "{}", daemon.stderr());
    assert!(lines[0].contains(expected), "{}", lines[0]);
    assert!(!daemon.stderr().contains("SECRET"), "{}", daemon.stderr());
}

#[test]
fn serve_status_that_is_not_json_or_past_1_mb_is_unreadable_output() {
    // EXE-2 through the daemon's async runner: the 1 MB cap, never the bytes.
    let big = "x".repeat(1024 * 1024 + 16);
    for (stdout, what) in [
        ("SECRET not json", "not serve status JSON"),
        (big.as_str(), "more than 1 MB"),
    ] {
        let fixture = Fixture::new();
        let tailscale = fixture.programs().tailscale();
        tailscale.reset();
        tailscale.answers(&["serve", "status", "--json"], stdout);
        let line = assert_live_refuses(
            &fixture,
            &[&format!("tailscale: unreadable output ({what})")],
        );
        assert!(!line.contains("SECRET") && !line.contains("xxxx"), "{line}");
    }
}

#[test]
fn a_hanging_tailscale_is_killed_at_its_timeout_and_a_live_instance_refuses() {
    // EXE-1 through the daemon's async runner: the timeout kills the call's
    // process group, so nothing it started outlives it.
    let fixture = Fixture::new();
    fixture.programs().tailscale().hang();
    let line = assert_live_refuses(&fixture, &[SERVE_STATUS_UNANSWERED]);
    assert!(!line.contains("SECRET"), "{line}");
    fixture.assert_nothing_runs(ARRIVAL);
}
