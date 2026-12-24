//! Images of the effort and media tickets (ticket 60; ADR 0012, API-8; spec
//! "The routes", "Cross-origin"). An `<img>` cannot carry the device
//! session's proof, so the page mints a short-lived ticket for one image at
//! `media-ticket` (a signed write) and loads the URL it answers; the `image`
//! route takes that ticket once. It serves a PNG, JPEG, WebP, GIF or SVG file
//! inside the effort's repo or scratch dir, checked by realpath and by its
//! first bytes, under its own sandbox CSP, and copies it lazily into the
//! effort's copies the first time it serves it, so it still loads once the
//! live file is gone.
//!
//! Every assertion is on the daemon's HTTP answers and the bytes in the
//! effort's copies folder. ADR 0012's ETag and `cache-control: no-cache` are
//! not ported: every answer to the page carries `cache-control: no-store`
//! (spec "Cross-origin", API-5).

use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::instance::PAGE_ORIGIN;
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fixture::{Fixture, HTTP_TIMEOUT, HttpAnswer, SERVE_URL, Spawned, T3_ENVIRONMENT};
use crate::support::clock::{self, TestClock};
use crate::support::whois::{
    ALLOWED_DEVICE, BERNARDO_LOGIN, FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE,
};

/// The effort every media case opens.
pub const EFFORT: &str = "media-2026-12-12";

/// The scratch dir, under the fixture repo.
pub const SCRATCH: &str = ".scratch/fx";

/// The image route's own CSP (ADR 0012).
const IMAGE_CSP: &str =
    "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox";

/// The bytes of `fixtures/media/<name>`.
pub fn media(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/media")
        .join(name);
    std::fs::read(path).expect("a media fixture")
}

/// A fixture on the test clock, with a repo holding a scratch dir, the
/// effort opened in it, and the daemon running.
pub struct Opened {
    pub fixture: Fixture,
    /// Held so the daemon runs as long as the effort is used.
    _daemon: Spawned,
    pub effort: EffortId,
    pub repo: PathBuf,
}

impl Opened {
    /// Opens [`EFFORT`] on a repo under the fixture's root, then starts the daemon.
    pub fn new() -> Opened {
        let fixture = Fixture::builder().with(clock::install).build();
        let repo = fixture.root().join("repo");
        std::fs::create_dir_all(repo.join(SCRATCH)).expect("the scratch dir");
        let repo = repo.canonicalize().expect("the repo's realpath");
        let effort = EffortId::try_from(EFFORT).expect("an effort id");
        let open: StatusOp = serde_json::from_value(json!({
            "verb": "open",
            "repoRoot": repo,
            "scratchDir": repo.join(SCRATCH),
            "title": "media",
            "environment": T3_ENVIRONMENT,
            "main": { "harness": "claude-t3", "threadId": "t-main" },
        }))
        .expect("an open op");
        append_status_write(&fixture.instance(), &effort, &Writer::main(), open)
            .expect("the open lands");
        let daemon = fixture.daemon();
        Opened {
            fixture,
            _daemon: daemon,
            effort,
            repo,
        }
    }

    /// The fixture's test clock.
    pub fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// The absolute path of `rel` in the scratch dir.
    pub fn at(&self, rel: &str) -> PathBuf {
        self.repo.join(SCRATCH).join(rel)
    }

    /// Writes `bytes` at `path`, making its folder.
    pub fn put(&self, path: &Path, bytes: &[u8]) -> PathBuf {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, bytes).expect("the file");
        path.to_owned()
    }

    /// Appends one room write to room `room`, from its JSON.
    pub fn room_write(&self, room: &str, op: Value) {
        let room = RoomNumber::try_from(room).expect("a room");
        let op: RoomOp = serde_json::from_value(op).expect("a room op");
        append_room_write(&self.fixture.instance(), &self.effort, &room, op)
            .expect("the room write lands");
    }

    /// The effort's copies folder.
    pub fn copies(&self) -> PathBuf {
        self.fixture
            .instance()
            .copies_dir(self.effort.as_str())
            .expect("the copies folder")
    }

    /// Every file under the copies folder, with its bytes.
    pub fn copied(&self) -> Vec<Vec<u8>> {
        fn walk(dir: &Path, out: &mut Vec<Vec<u8>>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if let Ok(bytes) = std::fs::read(&path) {
                    out.push(bytes);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.copies(), &mut out);
        out
    }

    /// `media-ticket` for `media`, signed by the fixture's device.
    pub fn mint(&self, effort: &str, media: Value) -> HttpAnswer {
        self.fixture.http().post(
            &format!("/api/efforts/{effort}/media-ticket"),
            &WRITE,
            &json!({ "media": media }).to_string(),
        )
    }

    /// The path and query of a minted ticket's URL, after `origin`.
    pub fn minted(&self, effort: &str, media: Value, origin: &str) -> String {
        let answer = self.mint(effort, media);
        assert_eq!(answer.status, 200, "{answer:?}");
        let url = answer.body["url"].as_str().expect("a URL");
        url.strip_prefix(origin)
            .unwrap_or_else(|| panic!("{url} is not on {origin}"))
            .to_owned()
    }

    /// A fresh ticket's path for the image at `path`, on the API.
    pub fn image_url(&self, path: &Path) -> String {
        self.minted(
            self.effort.as_str(),
            json!({ "kind": "image", "image": image_id(path) }),
            SERVE_URL,
        )
    }

    /// GET `path` on the API port, as `tailscale serve` forwards it from
    /// the Allowed device, with no proof.
    pub fn get(&self, path: &str) -> Got {
        Got::fetch(self.fixture.instance().api_port(), "GET", path, &[])
    }
}

/// An image's id: the base64url of its absolute path (ADR 0012).
pub fn image_id(path: &Path) -> String {
    URL_SAFE_NO_PAD.encode(path.as_os_str().as_encoded_bytes())
}

/// One raw answer: its status, headers and body bytes.
#[derive(Debug)]
pub struct Got {
    pub status: u16,
    pub headers: ureq::http::HeaderMap,
    pub bytes: Vec<u8>,
}

impl Got {
    /// `method` on `path` at the loopback `port`, carrying what `tailscale
    /// serve` adds for the Allowed device, then `headers`.
    pub fn fetch(port: u16, method: &str, path: &str, headers: &[(&str, &str)]) -> Got {
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .proxy(None)
                .timeout_global(Some(HTTP_TIMEOUT))
                .build(),
        );
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("http://127.0.0.1:{port}{path}"))
            .header(LOGIN_HEADER, BERNARDO_LOGIN)
            .header(FORWARDED_FOR, ALLOWED_DEVICE.ip);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Vec::new()).expect("a request");
        let mut response = agent.run(request).expect("the daemon answers");
        Got {
            status: response.status().as_u16(),
            headers: response.headers().clone(),
            bytes: response.body_mut().read_to_vec().unwrap_or_default(),
        }
    }

    /// The header `name`, when it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// A refusal's status and `code`.
    pub fn refusal(&self) -> (u16, Option<String>) {
        let body: Value = serde_json::from_slice(&self.bytes).unwrap_or(Value::Null);
        (
            self.status,
            body.get("code").and_then(Value::as_str).map(str::to_owned),
        )
    }

    /// Whether the body holds `needle`.
    pub fn holds(&self, needle: &[u8]) -> bool {
        self.bytes.windows(needle.len()).any(|w| w == needle)
    }
}

/// A refusal's status and code, as [`Got::refusal`] gives them.
fn refused(status: u16, code: &str) -> (u16, Option<String>) {
    (status, Some(code.to_owned()))
}

#[test]
fn an_image_loads_on_a_fresh_ticket_with_its_type_and_the_image_headers() {
    // from test/seam1/37-images.test.ts ("serves each image type with its
    // Content-Type, its bytes and the image headers")
    let e = Opened::new();
    let cases = [
        ("a.png", "image/png"),
        ("c.jpg", "image/jpeg"),
        ("d.gif", "image/gif"),
        ("b.webp", "image/webp"),
        ("logo.svg", "image/svg+xml"),
    ];
    for (name, media_type) in cases {
        let path = e.put(&e.at(&format!("images/{name}")), &media(name));
        let got = e.get(&e.image_url(&path));
        assert_eq!(got.status, 200, "{name}: {got:?}");
        assert_eq!(got.bytes, media(name), "{name}");
        assert_eq!(got.header("content-type"), Some(media_type), "{name}");
        assert_eq!(got.header("content-security-policy"), Some(IMAGE_CSP));
        assert_eq!(got.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(got.header("cache-control"), Some("no-store"));
    }
    // An image in the repo outside the scratch dir is the effort's too.
    let mark = e.put(&e.repo.join("docs/brand/mark.png"), &media("a.png"));
    let got = e.get(&e.image_url(&mark));
    assert_eq!((got.status, got.bytes), (200, media("a.png")));
}

#[test]
fn media_ticket_answers_a_ticket_its_expiry_and_the_url_that_uses_it() {
    let e = Opened::new();
    let path = e.put(&e.at("images/a.png"), &media("a.png"));
    let id = image_id(&path);
    let answer = e.mint(EFFORT, json!({ "kind": "image", "image": id }));
    assert_eq!(answer.status, 200, "{answer:?}");
    let ticket = answer.body["ticket"].as_str().expect("a ticket");
    assert_eq!(answer.body["expiresAt"], e.clock().now() + 60_000);
    assert_eq!(
        answer.body["url"],
        format!("{SERVE_URL}/api/efforts/{EFFORT}/images/{id}?ticket={ticket}")
    );
}

#[test]
fn a_stale_a_reused_and_a_foreign_ticket_are_refused() {
    // The ticket rules of ADR 0034 on the image route: a ticket opens one
    // request, within 60 s, to the one image it was minted for.
    let e = Opened::new();
    let a = e.put(&e.at("images/a.png"), &media("a.png"));
    let b = e.put(&e.at("images/b.webp"), &media("b.webp"));

    let fresh = e.image_url(&a);
    assert_eq!(e.get(&fresh).status, 200);
    let reused = e.get(&fresh);
    assert_eq!(reused.refusal(), refused(403, "ticket"), "reused");
    assert!(!reused.holds(&media("a.png")));

    let stale = e.image_url(&a);
    e.clock().advance(Duration::from_secs(61));
    assert_eq!(e.get(&stale).refusal(), refused(403, "ticket"), "stale");

    // Minted for image a, used on image b.
    let for_a = e.image_url(&a);
    let ticket = for_a.split_once("?ticket=").expect("a ticket").1;
    let foreign = format!(
        "/api/efforts/{EFFORT}/images/{}?ticket={ticket}",
        image_id(&b)
    );
    assert_eq!(e.get(&foreign).refusal(), refused(403, "ticket"), "foreign");

    // An events ticket opens no image.
    let events = e.fixture.http().post("/api/events-ticket", &WRITE, "{}");
    let ticket = events.body["ticket"].as_str().expect("a ticket");
    let path = format!(
        "/api/efforts/{EFFORT}/images/{}?ticket={ticket}",
        image_id(&a)
    );
    assert_eq!(e.get(&path).refusal(), refused(403, "ticket"), "events");

    // No ticket at all.
    let bare = format!("/api/efforts/{EFFORT}/images/{}", image_id(&a));
    assert_eq!(e.get(&bare).refusal(), refused(403, "ticket"), "bare");
}

#[test]
fn media_ticket_is_behind_the_gate_the_session_and_the_origin() {
    // API-8: 403 without the gate, 401 unsigned, 403 for a wrong Origin,
    // and each refusal's code.
    let e = Opened::new();
    let path = format!("/api/efforts/{EFFORT}/media-ticket");
    let body = json!({ "media": { "kind": "image", "image": "L2E" } }).to_string();
    let http = e.fixture.http();

    let unlisted = http.post(
        &path,
        &[WRITE[0], WRITE[1], (FORWARDED_FOR, UNLISTED_DEVICE.ip)],
        &body,
    );
    assert_eq!((unlisted.status, unlisted.code()), (403, Some("gate")));
    let unsigned = http.clone().unsigned().post(&path, &WRITE, &body);
    assert_eq!((unsigned.status, unsigned.code()), (401, Some("session")));
    let foreign = http.post(
        &path,
        &[("origin", "https://elsewhere.example"), WRITE[1]],
        &body,
    );
    assert_eq!((foreign.status, foreign.code()), (403, Some("origin")));
    let bad = http.post(&path, &WRITE, r#"{"media":{"kind":"video"}}"#);
    assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{bad:?}");
    let bad_effort = http.post("/api/efforts/NOT%20AN%20ID/media-ticket", &WRITE, &body);
    assert_eq!(
        (bad_effort.status, bad_effort.code()),
        (400, Some("invalid"))
    );
    assert_eq!(PAGE_ORIGIN, WRITE[0].1);

    // The image route is behind the gate too, a fresh ticket or not.
    let image = e.image_url(&e.put(&e.at("images/a.png"), &media("a.png")));
    let gated = Got::fetch(
        e.fixture.instance().api_port(),
        "GET",
        &image,
        &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)],
    );
    assert_eq!(gated.refusal(), refused(403, "gate"));
    assert!(!gated.holds(&media("a.png")));

    // A session unused 30 days mints nothing.
    e.clock().advance(Duration::from_secs(31 * 24 * 60 * 60));
    let lapsed = http.post(&path, &WRITE, &body);
    assert_eq!(
        (lapsed.status, lapsed.code(), lapsed.error()),
        (
            401,
            Some("session"),
            Some("the session lapsed after 30 days unused")
        )
    );
}

#[test]
fn refusals_outside_the_effort_not_that_type_gone_another_extension_a_bad_segment_no_effort() {
    // from test/seam1/37-images.test.ts ("refusals: outside the effort, not
    // that type, gone, another extension, a bad segment, no effort"). There
    // is no 415 and no 403 code for a file: outside the effort is the same
    // 404 as gone, and not that type is 400.
    let e = Opened::new();
    let outside = e.put(&e.fixture.root().join("outside.png"), &media("a.png"));
    let outside_url = e.image_url(&outside);
    let got = e.get(&outside_url);
    assert_eq!(got.refusal(), refused(404, "not-found"));
    assert_eq!(
        got.header("content-security-policy"),
        Some(IMAGE_CSP),
        "a refusal too"
    );
    assert_eq!(got.header("x-content-type-options"), Some("nosniff"));
    let outside_text = outside.display().to_string();
    assert!(
        !got.holds(outside_text.as_bytes()),
        "the refusal echoes no path"
    );
    assert!(!got.holds(&media("a.png")));

    let fake = e.put(
        &e.at("images/fake.png"),
        b"<html><script>alert(1)</script></html>",
    );
    assert_eq!(
        e.get(&e.image_url(&fake)).refusal(),
        refused(400, "invalid")
    );
    let missing = e.at("images/missing.png");
    assert_eq!(
        e.get(&e.image_url(&missing)).refusal(),
        refused(404, "not-found")
    );
    let notes = e.put(&e.at("notes.md"), b"# notes\n");
    assert_eq!(
        e.get(&e.image_url(&notes)).refusal(),
        refused(404, "not-found")
    );
    let relative = e.minted(
        EFFORT,
        json!({ "kind": "image", "image": URL_SAFE_NO_PAD.encode("relative/a.png") }),
        SERVE_URL,
    );
    assert_eq!(e.get(&relative).refusal(), refused(404, "not-found"));
    // Base64url, but not a UTF-8 path.
    let garbled = e.minted(
        EFFORT,
        json!({ "kind": "image", "image": "__4" }),
        SERVE_URL,
    );
    let got = e.get(&garbled);
    assert_eq!(got.refusal(), refused(404, "not-found"));
    assert!(!got.holds(b"__4"), "the refusal echoes no segment");
    let a = e.put(&e.at("images/a.png"), &media("a.png"));
    let no_effort = e.minted(
        "none-2026-12-12",
        json!({ "kind": "image", "image": image_id(&a) }),
        SERVE_URL,
    );
    assert_eq!(e.get(&no_effort).refusal(), refused(404, "not-found"));

    // Over 25 MB, whatever its first bytes.
    let large = e.put(&e.at("images/large.png"), &media("a.png"));
    std::fs::File::options()
        .write(true)
        .open(&large)
        .and_then(|file| file.set_len(25 * 1024 * 1024 + 1))
        .expect("a sparse large file");
    assert_eq!(
        e.get(&e.image_url(&large)).refusal(),
        refused(400, "invalid")
    );
}

#[test]
fn a_symlink_leading_out_of_the_effort_is_refused_dangling_or_not() {
    // from test/seam1/37-images.test.ts ("a symlink in the repo leading out
    // of it is refused, dangling or not"; "a symlink to a file of another
    // type is refused, whatever its name says")
    let e = Opened::new();
    let outside = e.put(&e.fixture.root().join("outside.png"), &media("a.png"));
    std::fs::create_dir_all(e.at("images")).expect("the folder");
    let leak = e.at("images/leak.png");
    std::os::unix::fs::symlink(&outside, &leak).expect("a symlink");
    let got = e.get(&e.image_url(&leak));
    assert_eq!(got.refusal(), refused(404, "not-found"));
    assert!(!got.holds(&media("a.png")));
    let dangling = e.at("images/dangling.png");
    std::os::unix::fs::symlink(e.fixture.root().join("not-there.png"), &dangling)
        .expect("a symlink");
    assert_eq!(
        e.get(&e.image_url(&dangling)).refusal(),
        refused(404, "not-found")
    );

    let html = e.put(&e.at("notes.html"), b"<svg onload=alert(1)></svg>");
    let pretend = e.at("images/pretend.png");
    std::os::unix::fs::symlink(&html, &pretend).expect("a symlink");
    assert_eq!(
        e.get(&e.image_url(&pretend)).refusal(),
        refused(400, "invalid")
    );
}

#[test]
fn a_climbing_path_is_refused_and_a_unicode_path_round_trips() {
    // from test/seam1/37-images.test.ts ("a path with .. that climbs out of
    // the effort is refused; a Unicode path round-trips")
    let e = Opened::new();
    e.put(&e.fixture.root().join("outside.png"), &media("a.png"));
    std::fs::create_dir_all(e.at("images")).expect("the folder");
    let climbing = PathBuf::from(format!(
        "{}/../../../../outside.png",
        e.at("images").display()
    ));
    let got = e.get(&e.image_url(&climbing));
    assert_eq!(got.refusal(), refused(404, "not-found"));
    assert!(!got.holds(b"outside.png"));
    assert!(!got.holds(&media("a.png")));

    let unicode = e.put(&e.at("images/marca-ção 👍.png"), &media("a.png"));
    let got = e.get(&e.image_url(&unicode));
    assert_eq!((got.status, got.bytes), (200, media("a.png")));
}

#[test]
fn an_image_is_copied_lazily_when_first_served_and_served_from_the_copy_once_gone() {
    // from test/seam1/37-images.test.ts ("a named image is copied, and
    // served from the copy once its live file is gone"), the copy now made
    // when the image is first served (ownership decision C11).
    let e = Opened::new();
    let a = e.put(&e.at("images/a.png"), &media("a.png"));
    let never = e.put(&e.at("images/never.gif"), &media("d.gif"));
    assert!(
        e.copied().is_empty(),
        "nothing is copied before it is served"
    );

    assert_eq!(e.get(&e.image_url(&a)).status, 200);
    assert_eq!(e.copied(), vec![media("a.png")]);

    // The copy follows the live file while it lives.
    let edited = [media("a.png"), b"edited in place".to_vec()].concat();
    e.put(&a, &edited);
    let got = e.get(&e.image_url(&a));
    assert_eq!((got.status, &got.bytes), (200, &edited));
    assert_eq!(e.copied(), vec![edited.clone()]);
    // Even an edit of the same size, with an older modification time.
    let same_size = [media("a.png"), b"EDITED in place".to_vec()].concat();
    e.put(&a, &same_size);
    std::fs::File::options()
        .write(true)
        .open(&a)
        .and_then(|file| file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1)))
        .expect("an older modification time");
    let got = e.get(&e.image_url(&a));
    assert_eq!((got.status, &got.bytes), (200, &same_size));
    assert_eq!(e.copied(), vec![same_size.clone()]);
    std::fs::remove_file(&a).expect("the live file goes");
    let got = e.get(&e.image_url(&a));
    assert_eq!((got.status, &got.bytes), (200, &same_size));
    assert_eq!(got.header("content-security-policy"), Some(IMAGE_CSP));

    // An image never served was never copied: gone is gone.
    std::fs::remove_file(&never).expect("the live file goes");
    assert_eq!(
        e.get(&e.image_url(&never)).refusal(),
        refused(404, "not-found")
    );
}

#[test]
fn a_path_that_cannot_name_a_file_is_refused_not_found() {
    // A path that runs through a file (ENOTDIR) or through a symlink loop
    // (ELOOP) names no image: 404 like a gone one, never 500.
    let e = Opened::new();
    e.put(&e.at("README.md"), b"# readme\n");
    let through_a_file = e.at("README.md/x.png");
    let got = e.get(&e.image_url(&through_a_file));
    assert_eq!(got.refusal(), refused(404, "not-found"), "{got:?}");
    std::os::unix::fs::symlink(e.at("loop"), e.at("loop")).expect("a symlink loop");
    let through_a_loop = e.at("loop/x.png");
    let got = e.get(&e.image_url(&through_a_loop));
    assert_eq!(got.refusal(), refused(404, "not-found"), "{got:?}");
}

#[test]
fn an_image_the_daemon_cannot_read_is_an_internal_refusal() {
    use std::os::unix::fs::PermissionsExt;
    let e = Opened::new();
    let a = e.put(&e.at("images/a.png"), &media("a.png"));
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o000))
        .expect("the image is made unreadable");
    let got = e.get(&e.image_url(&a));
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o644))
        .expect("the image is readable again");
    assert_eq!(got.refusal(), refused(500, "internal"), "{got:?}");
    assert_eq!(got.header("content-security-policy"), Some(IMAGE_CSP));
    assert!(!got.holds(&media("a.png")));
}

#[test]
fn media_ticket_refuses_a_url_longer_than_a_link() {
    // An image id the schema takes (up to 4096 characters) whose URL would
    // pass a link's 2048: 400 `invalid`, before any ticket is minted.
    let e = Opened::new();
    let long = "A".repeat(2100);
    let answer = e.mint(EFFORT, json!({ "kind": "image", "image": long }));
    assert_eq!(
        (answer.status, answer.code(), answer.error()),
        (
            400,
            Some("invalid"),
            Some("the media's URL is longer than a link may be")
        ),
        "{answer:?}"
    );
}

#[test]
fn media_ticket_without_a_serve_url_is_unavailable() {
    // No serve_url in the Instance config: no URL can be handed out. The
    // device session reads serve_url first (a proof's `htu`), so it is the
    // one that answers 503 `unavailable` here; media-ticket's own check
    // (prototype.rs) answers the same code behind it.
    use crate::support::device_key::{DeviceKey, new_jti, now_ms};
    let fixture = Fixture::builder()
        .with(clock::install)
        .config("serve_url", Value::Null)
        .build();
    let _daemon = fixture.daemon();
    let instance = fixture.instance();
    assert!(instance.serve_url().is_err());
    let path = format!("/api/efforts/{EFFORT}/media-ticket");
    let iat = i64::try_from(now_ms(&instance) / 1000).expect("seconds");
    let proof = DeviceKey::fixture().proof(
        "POST",
        &format!("https://agent-flow-seam1.tailnet.test{path}"),
        iat,
        &new_jti(),
    );
    let answer = fixture.http().unsigned().post(
        &path,
        &[WRITE[0], WRITE[1], ("dpop", proof.as_str())],
        &json!({ "media": { "kind": "image", "image": "L2E" } }).to_string(),
    );
    assert_eq!(
        (answer.status, answer.code()),
        (503, Some("unavailable")),
        "{answer:?}"
    );
}

#[test]
fn a_ticket_whose_device_was_revoked_opens_no_image() {
    // A ticket carries the session that minted it: revoked, 401 `session`.
    use crate::support::device_key::FIXTURE_DEVICE_NAME;
    let e = Opened::new();
    let a = e.put(&e.at("images/a.png"), &media("a.png"));
    let url = e.image_url(&a);
    let revoked = e.fixture.run(&["pair", "revoke", FIXTURE_DEVICE_NAME]);
    assert_eq!(revoked.code, 0, "{revoked:?}");
    let got = e.get(&url);
    assert_eq!(got.refusal(), refused(401, "session"), "{got:?}");
    assert!(!got.holds(&media("a.png")));
}
