//! The read routes and the route-wide refusals (ticket 44; API-4, API-8;
//! spec "The routes"): `home`, `effort` live and at a moment, `room`, and
//! `events-ticket`, over raw HTTP to the fixture's daemon, signed with the
//! fixture's device key. Each asserts its 200 body, 403 without the gate,
//! 401 unsigned or with a lapsed session, the cross-origin answer, and each
//! refusal's code.
//!
//! The Project icon route (ticket 25; API-8): behind the gate and the
//! session, its refusal `not-found` for a Project or hash the project cache
//! does not hold. Its 200 answers are `project_identity`'s, where the fake
//! T3 serves the icons.
//!
//! Protocol 2 (ticket 21; API-7, ADR 0044): `hello` serves it, home's list
//! of put-away efforts is `settled`, and Settle and Un-settle are the
//! `settle` and `unsettle` routes; `archive` and `unarchive` are gone.
//!
//! `hello`'s `t3App` (ticket 62): true only when the asking device is the
//! daemon's own machine and the T3 Code desktop app is installed there. A
//! test's machine is loopback, and its app folders sit under the fixture home.
//!
//! The fixture efforts are `fixtures/api/*.jsonl`: one `[writer, offset ms,
//! op]` line per write, appended through the store at the test clock's
//! `T0 + offset` (`main`, `orch:<name>` or `room:<NN>`).

use std::path::PathBuf;
use std::time::Duration;

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::instance::PAGE_ORIGIN;
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::Value;

use crate::fixture::{Fixture, HttpAnswer, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::whois::{ALLOWED_DEVICE, Device, FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};

/// The fixture's effort `acme.jsonl` is loaded as.
pub const ACME: &str = "acme-2026-12-12";

/// What every write carries (API-3).
pub const WRITE: [(&str, &str); 2] = [
    ("origin", PAGE_ORIGIN),
    ("content-type", "application/json"),
];

const HOME: &str = "/api/home";
const HELLO: &str = "/api/hello";
const EVENTS_TICKET: &str = "/api/events-ticket";

/// The path of a fixture effort's file.
fn fixture_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/api")
        .join(name)
}

/// Appends every write of `fixtures/api/<name>` to `effort`, each at the
/// test clock's `T0 + offset`; the clock is left at the last write.
pub fn load_effort(fixture: &Fixture, name: &str, effort: &str) -> EffortId {
    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let id = EffortId::try_from(effort).expect("an effort id");
    let text = std::fs::read_to_string(fixture_file(name)).expect("the fixture effort");
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a fixture line");
        let writer = line[0].as_str().expect("a writer");
        clock.set(T0 + line[1].as_u64().expect("an offset"));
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

/// A fixture on the test clock with `acme` loaded, and its daemon.
fn with_acme() -> (Fixture, Spawned) {
    let fixture = Fixture::builder().with(clock::install).build();
    load_effort(&fixture, "acme.jsonl", ACME);
    let daemon = fixture.daemon();
    (fixture, daemon)
}

/// A refusal's status, code and line.
fn refusal(answer: &HttpAnswer) -> (u16, Option<&str>, Option<&str>) {
    (answer.status, answer.code(), answer.error())
}

/// Every read route of this ticket, with acme's parameters.
fn reads() -> [String; 4] {
    [
        HOME.to_owned(),
        format!("/api/efforts/{ACME}"),
        format!("/api/efforts/{ACME}?at={}", T0 + 1000),
        format!("/api/efforts/{ACME}/rooms/04"),
    ]
}

#[test]
fn home_answers_this_environments_home() {
    let (fixture, _daemon) = with_acme();
    let clock: &TestClock = fixture.get();
    let home = fixture.http().get(HOME, &[]);
    assert_eq!(home.status, 200, "{home:?}");
    assert_eq!(home.body["environment"], crate::fixture::T3_ENVIRONMENT);
    assert_eq!(home.body["now"], clock.now());
    assert_eq!(home.body["sidebarFolded"], true);
    for list in ["efforts", "broken", "settled"] {
        assert!(home.body[list].is_array(), "{list}: {}", home.body);
    }
    assert_eq!(home.body.get("archive"), None, "{}", home.body);
    // Next for you left the API (ticket 22): home serves no cross-effort list.
    assert_eq!(home.body.get("nextForYou"), None, "{}", home.body);
}

#[test]
fn hello_serves_protocol_2() {
    let (fixture, _daemon) = with_acme();
    let hello = fixture.http().get(HELLO, &[]);
    assert_eq!(hello.status, 200, "{hello:?}");
    assert_eq!(hello.body["protocol"], 2, "{}", hello.body);
    assert_eq!(hello.header("cache-control"), Some("no-store"));
}

/// The daemon's own machine asking: an address one of its interfaces holds.
const OWN_MACHINE: Device = Device {
    ip: "127.0.0.1",
    ..ALLOWED_DEVICE
};

/// The same machine at its own network address, as serve forwards its tailnet
/// one: the source its system picks for an address elsewhere (nothing is
/// sent). `None` on a machine with no network.
fn own_network_address() -> Option<Device> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").expect("a socket");
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().expect("its address").ip();
    Some(Device {
        ip: ip.to_string().leak(),
        ..ALLOWED_DEVICE
    })
}

/// An app bundle's Info.plist, laid out as electron-builder writes T3 Code's,
/// declaring `schemes`.
fn info_plist(schemes: &[&str]) -> String {
    let schemes: String = schemes
        .iter()
        .map(|scheme| format!("          <string>{scheme}</string>\n"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n  <dict>\n    \
         <key>CFBundleName</key>\n    <string>t3code</string>\n    <key>CFBundleURLTypes</key>\n    \
         <array>\n      <dict>\n        <key>CFBundleURLSchemes</key>\n        <array>\n{schemes}        \
         </array>\n      </dict>\n    </array>\n  </dict>\n</plist>\n"
    )
}

/// The same declaration as macOS's binary property list (Python's `plistlib`).
const BINARY_PLIST: &[u8] = b"bplist00\xd2\x01\x02\x03\x04\\CFBundleName_\x10\x10CFBundleURLTypes\
    WT3 Code\xa1\x05\xd1\x06\x07_\x10\x12CFBundleURLSchemes\xa1\x08Vt3code\
    \x08\r\x1a-57:OQ\x00\x00\x00\x00\x00\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\t\
    \x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00X";

/// Writes `text` at `path` under the fixture home, its folders made.
fn write_home(fixture: &Fixture, path: &str, text: impl AsRef<[u8]>) {
    let file = fixture.home().join(path);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the app's folder");
    std::fs::write(file, text).expect("the app's file");
}

/// Installs `name` in the fixture home's `~/Applications` with this Info.plist.
fn install_app(fixture: &Fixture, name: &str, plist: impl AsRef<[u8]>) {
    write_home(
        fixture,
        &format!("Applications/{name}.app/Contents/Info.plist"),
        plist,
    );
}

/// `hello`'s `t3App`, as `device` is answered.
fn t3_app(fixture: &Fixture, device: Device) -> Value {
    fixture.whois().set(device);
    let hello = fixture.http().get(HELLO, &[(FORWARDED_FOR, device.ip)]);
    assert_eq!(hello.status, 200, "{hello:?}");
    hello.body["t3App"].clone()
}

#[test]
fn hello_says_the_t3_app_is_here_only_to_its_own_machine() {
    let (fixture, _daemon) = with_acme();
    // No app folder at all, then apps that declare other schemes: not here.
    assert_eq!(t3_app(&fixture, OWN_MACHINE), false);
    install_app(&fixture, "Notes", info_plist(&["notes", "t3code-dev"]));
    install_app(&fixture, "t3code", info_plist(&[]));
    assert_eq!(t3_app(&fixture, OWN_MACHINE), false);
    // Installed under the daemon, whatever the bundle's name: seen at the next `hello`.
    install_app(
        &fixture,
        "T3 Code (Beta)",
        info_plist(&["t3code", "t3code-dev"]),
    );
    assert_eq!(t3_app(&fixture, OWN_MACHINE), true);
    if let Some(device) = own_network_address() {
        assert_eq!(t3_app(&fixture, device), true, "{device:?}");
    }
    // Another device of the tailnet, the app still installed on this machine.
    assert_eq!(t3_app(&fixture, ALLOWED_DEVICE), false);
}

#[test]
fn an_unreadable_bundle_reads_as_no_t3_app_and_hides_no_other() {
    let (fixture, _daemon) = with_acme();
    // A folder where the Info.plist goes, one that is no property list, and
    // a bundle with none.
    write_home(&fixture, "Applications/A.app/Contents/Info.plist/x", "");
    install_app(&fixture, "B", [0xff, 0x00, 0xfe]);
    write_home(&fixture, "Applications/C.app/Contents/PkgInfo", "APPL");
    // Past the 1 MiB an Info.plist may hold: not read as one.
    let mut endless = info_plist(&["t3code"]).into_bytes();
    endless.resize(1024 * 1024 + 1, b'\n');
    install_app(&fixture, "Endless", endless);
    assert_eq!(t3_app(&fixture, OWN_MACHINE), false);
    install_app(&fixture, "D", BINARY_PLIST);
    assert_eq!(t3_app(&fixture, OWN_MACHINE), true);
}

#[test]
fn a_fifo_for_an_info_plist_holds_up_no_hello() {
    let (fixture, _daemon) = with_acme();
    write_home(&fixture, "Applications/A.app/Contents/PkgInfo", "APPL");
    let fifo = fixture
        .home()
        .join("Applications/A.app/Contents/Info.plist");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(made.expect("mkfifo runs").success());
    // More asks than the daemon has blocking threads (4).
    for ask in 0..6 {
        assert_eq!(t3_app(&fixture, OWN_MACHINE), false, "ask {ask}");
    }
    // Another device is served, on the routes that need those threads too.
    assert_eq!(t3_app(&fixture, ALLOWED_DEVICE), false);
    assert_eq!(fixture.http().get(HOME, &[]).status, 200);
    // It hides no other app.
    install_app(&fixture, "B", info_plist(&["t3code"]));
    assert_eq!(t3_app(&fixture, OWN_MACHINE), true);
}

#[test]
fn a_linux_desktop_entry_that_handles_the_scheme_is_the_t3_app() {
    let (fixture, _daemon) = with_acme();
    let entry = |mime: &str| format!("[Desktop Entry]\nType=Application\nMimeType={mime}\n");
    let folder = ".local/share/applications";
    write_home(
        &fixture,
        &format!("{folder}/other.desktop"),
        entry("text/html;x-scheme-handler/t3code-dev;"),
    );
    // One its user deleted (`Hidden`).
    write_home(
        &fixture,
        &format!("{folder}/deleted.desktop"),
        entry("x-scheme-handler/t3code;") + "Hidden=true\n",
    );
    assert_eq!(t3_app(&fixture, OWN_MACHINE), false);
    write_home(
        &fixture,
        &format!("{folder}/t3code-url-handler.desktop"),
        entry("text/html;x-scheme-handler/t3code;"),
    );
    assert_eq!(t3_app(&fixture, OWN_MACHINE), true);
}

/// `settle` or `unsettle` on `effort` by `http`'s device, empty-bodied.
fn settled_write(http: &crate::fixture::Http, effort: &str, route: &str) -> HttpAnswer {
    http.post(&format!("/api/efforts/{effort}/{route}"), &WRITE, "{}")
}

#[test]
fn settle_and_unsettle_answer_their_bodies_and_refuse_a_live_effort() {
    // API-8 on the renamed routes: acme is live, not Finished.
    let (fixture, _daemon) = with_acme();
    let http = fixture.http();
    let settle = settled_write(&http, ACME, "settle");
    assert_eq!(
        refusal(&settle),
        (
            409,
            Some("not-finished"),
            Some("effort acme-2026-12-12 is not Finished: only a Finished effort is settled")
        )
    );
    let unsettle = settled_write(&http, ACME, "unsettle");
    assert_eq!(unsettle.status, 200, "{unsettle:?}");
    assert_eq!(unsettle.body, serde_json::json!({ "ok": true }));
    assert_eq!(unsettle.header("cache-control"), Some("no-store"));
    let home = http.get(HOME, &[]);
    assert_eq!(home.body["settled"], serde_json::json!([]), "{}", home.body);
    for route in ["settle", "unsettle"] {
        let missing = settled_write(&http, "none-2026-12-12", route);
        assert_eq!(
            (missing.status, missing.code()),
            (404, Some("not-found")),
            "{route}"
        );
    }
}

#[test]
fn settle_and_unsettle_are_behind_the_gate_the_session_and_the_origin() {
    let (fixture, _daemon) = with_acme();
    for route in ["settle", "unsettle"] {
        let path = format!("/api/efforts/{ACME}/{route}");
        let unlisted = fixture.http().post(
            &path,
            &[WRITE[0], WRITE[1], (FORWARDED_FOR, UNLISTED_DEVICE.ip)],
            "{}",
        );
        assert_eq!(
            (unlisted.status, unlisted.code()),
            (403, Some("gate")),
            "{route}"
        );
        let unserved = fixture
            .http()
            .without_header(LOGIN_HEADER)
            .post(&path, &WRITE, "{}");
        assert_eq!(
            (unserved.status, unserved.code()),
            (403, Some("gate")),
            "{route}"
        );
        let unsigned = fixture.http().unsigned().post(&path, &WRITE, "{}");
        assert_eq!(
            (unsigned.status, unsigned.code()),
            (401, Some("session")),
            "{route}"
        );
        let evil =
            fixture
                .http()
                .post(&path, &[("origin", "https://evil.example"), WRITE[1]], "{}");
        assert_eq!(
            refusal(&evil),
            (403, Some("origin"), Some("a write needs the page's Origin")),
            "{route}"
        );
    }
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    for route in ["settle", "unsettle"] {
        assert_eq!(
            refusal(&settled_write(&fixture.http(), ACME, route)),
            (
                401,
                Some("session"),
                Some("the session lapsed after 30 days unused")
            ),
            "{route}"
        );
    }
}

#[test]
fn archive_and_unarchive_are_gone() {
    let (fixture, _daemon) = with_acme();
    for route in ["archive", "unarchive"] {
        let gone = settled_write(&fixture.http(), ACME, route);
        assert_eq!(
            refusal(&gone),
            (
                404,
                Some("not-found"),
                Some(format!("no route POST /api/efforts/{ACME}/{route}").as_str())
            ),
            "{route}"
        );
    }
}

#[test]
fn effort_answers_the_live_model_and_the_model_at_a_moment() {
    // from test/seam1/19-replay-collapse.test.ts (the `?at=` read)
    let (fixture, _daemon) = with_acme();
    let clock: &TestClock = fixture.get();
    let live = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(live.status, 200, "{live:?}");
    assert_eq!(live.body["effort"], ACME);
    assert_eq!(live.body["name"], "acme");
    assert_eq!(live.body["live"], true);
    assert_eq!(live.body["at"], clock.now());
    assert_eq!(live.body["rooms"][0]["room"], "04");

    let then = fixture
        .http()
        .get(&format!("/api/efforts/{ACME}?at={}", T0 + 500), &[]);
    assert_eq!(then.status, 200, "{then:?}");
    assert_eq!(then.body["live"], false);
    assert_eq!(then.body["at"], T0 + 500);
    // Room 04's Record, created at T0 + 2000, is not there yet at T0 + 500.
    assert_eq!(live.body["rooms"][0]["name"], "room-4");
    assert_eq!(then.body["rooms"][0]["name"], Value::Null);
    assert_eq!(then.body["moments"], live.body["moments"]);
}

#[test]
fn effort_refuses_an_unknown_effort_a_bad_id_and_a_bad_moment() {
    let (fixture, _daemon) = with_acme();
    let http = fixture.http();
    assert_eq!(
        refusal(&http.get("/api/efforts/none-2026-12-12", &[])),
        (404, Some("not-found"), Some("no effort none-2026-12-12"))
    );
    let bad = http.get("/api/efforts/NOT%20AN%20ID", &[]);
    assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{bad:?}");
    let early = http.get(&format!("/api/efforts/{ACME}?at={}", T0 - 1), &[]);
    assert_eq!(
        (early.status, early.code()),
        (400, Some("invalid")),
        "{early:?}"
    );
    for query in ["at=soon", "since=1"] {
        assert_eq!(
            refusal(&http.get(&format!("/api/efforts/{ACME}?{query}"), &[])),
            (400, Some("invalid"), Some("the query is not this route's")),
            "{query}"
        );
    }
}

#[test]
fn room_answers_its_view_and_refuses_a_room_the_effort_lacks() {
    let (fixture, _daemon) = with_acme();
    let http = fixture.http();
    let room = http.get(&format!("/api/efforts/{ACME}/rooms/04"), &[]);
    assert_eq!(room.status, 200, "{room:?}");
    assert_eq!(room.body["effort"], ACME);
    assert_eq!(room.body["room"], "04");
    assert_eq!(room.body["ticket"], "decision:04");
    assert_eq!(room.body["title"], "Which one?");

    let missing = http.get(&format!("/api/efforts/{ACME}/rooms/05"), &[]);
    assert_eq!(
        (missing.status, missing.code()),
        (404, Some("not-found")),
        "{missing:?}"
    );
    assert_eq!(
        refusal(&http.get("/api/efforts/none-2026-12-12/rooms/04", &[])),
        (404, Some("not-found"), Some("no effort none-2026-12-12"))
    );
    let bad = http.get(&format!("/api/efforts/{ACME}/rooms/x"), &[]);
    assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{bad:?}");
}

#[test]
fn every_read_is_behind_the_gate_and_the_session() {
    // from test/seam1/13-gate.test.ts (API-8: 403 without the gate, 401 unsigned)
    let (fixture, _daemon) = with_acme();
    for path in reads() {
        let unlisted = fixture
            .http()
            .get(&path, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
        assert_eq!(
            (unlisted.status, unlisted.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unserved = fixture.http().without_header(LOGIN_HEADER).get(&path, &[]);
        assert_eq!(
            (unserved.status, unserved.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unsigned = fixture.http().unsigned().get(&path, &[]);
        assert_eq!(
            refusal(&unsigned),
            (
                401,
                Some("session"),
                Some("the request carries no single DPoP proof")
            ),
            "{path}"
        );
    }
}

#[test]
fn the_events_routes_are_behind_the_gate() {
    // from test/seam1/11-events.test.ts (the request gate applies to the stream)
    let (fixture, _daemon) = with_acme();
    let unlisted = (FORWARDED_FOR, UNLISTED_DEVICE.ip);
    let minted = fixture
        .http()
        .post(EVENTS_TICKET, &[WRITE[0], WRITE[1], unlisted], "{}");
    assert_eq!(
        (minted.status, minted.code()),
        (403, Some("gate")),
        "{minted:?}"
    );
    let minted = fixture.http().post(EVENTS_TICKET, &WRITE, "{}");
    let ticket = minted.body["ticket"].as_str().expect("a ticket").to_owned();
    let path = format!("/api/events?ticket={ticket}");
    let stream = fixture.http().unsigned().get(&path, &[unlisted]);
    assert_eq!(
        (stream.status, stream.code()),
        (403, Some("gate")),
        "{stream:?}"
    );
    let unserved = fixture
        .http()
        .unsigned()
        .without_header(LOGIN_HEADER)
        .get(&path, &[]);
    assert_eq!(
        (unserved.status, unserved.code()),
        (403, Some("gate")),
        "{unserved:?}"
    );
}

#[test]
fn a_broken_effort_is_refused_internal_with_why() {
    let fixture = Fixture::builder().with(clock::install).build();
    let instance = fixture.instance();
    let journal = instance.status_journal("bad-2026-12-12").expect("a path");
    std::fs::create_dir_all(journal.parent().expect("a folder")).expect("the folder");
    std::fs::write(&journal, "not json\n").expect("a broken Record");
    let _daemon = fixture.daemon();
    let broken = fixture.http().get("/api/efforts/bad-2026-12-12", &[]);
    assert_eq!(
        (broken.status, broken.code()),
        (500, Some("internal")),
        "{broken:?}"
    );
    assert!(
        broken
            .error()
            .is_some_and(|line| line.starts_with("effort bad-2026-12-12 is broken: ")),
        "{broken:?}"
    );
}

#[test]
fn a_lapsed_session_gets_401_on_every_read() {
    let (fixture, _daemon) = with_acme();
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    for path in reads() {
        let path = path.replace(&format!("at={}", T0 + 1000), &format!("at={T0}"));
        assert_eq!(
            refusal(&fixture.http().get(&path, &[])),
            (
                401,
                Some("session"),
                Some("the session lapsed after 30 days unused")
            ),
            "{path}"
        );
    }
    let minted = fixture.http().post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!(
        refusal(&minted),
        (
            401,
            Some("session"),
            Some("the session lapsed after 30 days unused")
        )
    );
}

#[test]
fn a_read_answers_cors_only_for_the_pages_origin() {
    // API-3: CORS answers only the page's origin; only a write checks Origin.
    let (fixture, _daemon) = with_acme();
    for path in reads() {
        let page = fixture.http().get(&path, &[("origin", PAGE_ORIGIN)]);
        assert_eq!(page.status, 200, "{path}: {page:?}");
        assert_eq!(
            page.header("access-control-allow-origin"),
            Some(PAGE_ORIGIN)
        );
        assert_eq!(page.header("cache-control"), Some("no-store"));
        let evil = fixture
            .http()
            .get(&path, &[("origin", "https://evil.example")]);
        assert_eq!(evil.status, 200, "{path}: {evil:?}");
        assert_eq!(evil.header("access-control-allow-origin"), None, "{path}");
    }
}

#[test]
fn events_ticket_mints_for_a_signed_write_from_the_pages_origin() {
    let (fixture, _daemon) = with_acme();
    let minted = fixture.http().post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    assert!(minted.body["ticket"].is_string(), "{minted:?}");
    assert_eq!(minted.body["expiresAt"], T0 + 2000 + 60_000);

    let evil = fixture.http().post(
        EVENTS_TICKET,
        &[("origin", "https://evil.example"), WRITE[1]],
        "{}",
    );
    assert_eq!(
        refusal(&evil),
        (403, Some("origin"), Some("a write needs the page's Origin"))
    );
    let unsigned = fixture.http().unsigned().post(EVENTS_TICKET, &WRITE, "{}");
    assert_eq!((unsigned.status, unsigned.code()), (401, Some("session")));
    let fields = fixture
        .http()
        .post(EVENTS_TICKET, &WRITE, r#"{"effort":"x"}"#);
    assert_eq!((fields.status, fields.code()), (400, Some("invalid")));
}

#[test]
fn the_project_icon_route_refuses_what_the_cache_lacks_and_is_behind_the_gate_and_the_session() {
    let (fixture, _daemon) = with_acme();
    let path = format!(
        "/api/projects/5a7e2c1d-0000-4000-8000-0000000015a1/icon/{}",
        "0".repeat(64)
    );
    let unknown = fixture.http().get(&path, &[]);
    assert_eq!(
        refusal(&unknown),
        (
            404,
            Some("not-found"),
            Some("the project cache holds no such icon")
        )
    );
    assert_eq!(unknown.header("x-content-type-options"), Some("nosniff"));
    let unlisted = fixture
        .http()
        .get(&path, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
    assert_eq!((unlisted.status, unlisted.code()), (403, Some("gate")));
    let unserved = fixture.http().without_header(LOGIN_HEADER).get(&path, &[]);
    assert_eq!((unserved.status, unserved.code()), (403, Some("gate")));
    let unsigned = fixture.http().unsigned().get(&path, &[]);
    assert_eq!((unsigned.status, unsigned.code()), (401, Some("session")));
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    assert_eq!(
        refusal(&fixture.http().get(&path, &[])),
        (
            401,
            Some("session"),
            Some("the session lapsed after 30 days unused")
        )
    );
}
