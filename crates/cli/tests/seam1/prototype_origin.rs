//! The Prototype listener (ticket 60; ADR 0005, API-8; spec "Cross-origin",
//! "The routes"). A prototype room names its Prototype in its Record; the
//! Prototype listener, on its own port, serves only the file the Record
//! currently names, at `/p/<effort>/<NN>/<version>`, on a ticket from
//! `media-ticket` (an `<iframe>` cannot carry the proof): the live file
//! while it exists, else the copy store made when it was first served. The
//! path is realpath-resolved and must stay inside the effort's scratch dir.
//! Every answer of the listener, the gate's and the ticket's refusals
//! included, carries ADR 0005's sandbox CSP with `frame-ancestors` for the
//! page's origin, and `nosniff`.
//!
//! Every assertion is on the listener's HTTP answers and the bytes in the
//! effort's copies folder. Whether a browser enforces the sandbox is Seam 2's.

use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_store::instance::PAGE_ORIGIN;
use serde_json::{Value, json};

use crate::fixture::SERVE_URL;
use crate::images::{EFFORT, Got, Opened, media};
use crate::support::whois::{FORWARDED_FOR, UNLISTED_DEVICE};

/// Where the Prototype listener is served: the API's host on 8447 (ADR 0034).
const PROTOTYPE_ORIGIN: &str = "https://agent-flow-seam1.tailnet.test:8447";

/// The room every case names its Prototype in.
const ROOM: &str = "05";

/// ADR 0005's sandbox policy, framed by the page's origin alone.
fn sandbox_csp() -> String {
    format!(
        "sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline'; \
         style-src 'unsafe-inline'; img-src data: blob:; font-src data:; form-action 'none'; \
         base-uri 'none'; frame-ancestors {PAGE_ORIGIN}"
    )
}

/// The room's thread address, on every room write.
fn address() -> Value {
    json!({ "harness": "claude-t3", "threadId": "t-r5" })
}

/// Opens the effort with prototype room 05 naming `send-button.html`, at
/// version 1, in the scratch dir; returns it and the file.
fn with_prototype() -> (Opened, PathBuf) {
    let e = Opened::new();
    let file = e.put(&e.at("proto/send-button.html"), &media("send-button.html"));
    e.put(&e.at("proto/other.html"), &media("other.html"));
    e.put(&e.repo.join("elsewhere/secret.html"), &media("secret.html"));
    e.room_write(
        ROOM,
        json!({ "verb": "create", "address": address(),
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": "decision:05", "name": "Room-05-Send", "kind": "prototype",
            "type": "experience", "resolvedPath": e.at("ROOM-05-RESOLVED.md") }),
    );
    e.clock().advance(Duration::from_secs(60));
    e.room_write(
        ROOM,
        json!({ "verb": "patch", "address": address(), "patch": {
            "status": "waiting",
            "prototype": { "question": "How does the Send button read?", "branch": "UI",
                "file": file, "version": 1, "note": "Three states." } } }),
    );
    (e, file)
}

/// Bumps the Prototype to `version`, naming `file` when given.
fn bump(e: &Opened, version: u32, file: Option<&Path>) {
    e.clock().advance(Duration::from_secs(60));
    let mut prototype = json!({ "version": version, "note": format!("v{version}") });
    if let Some(file) = file {
        prototype["file"] = json!(file);
    }
    e.room_write(
        ROOM,
        json!({ "verb": "patch", "address": address(), "patch": { "prototype": prototype } }),
    );
}

/// A fresh ticket's path and query for room 05's Prototype at `version`.
fn url(e: &Opened, version: u32) -> String {
    e.minted(
        EFFORT,
        json!({ "kind": "prototype", "room": ROOM, "version": version }),
        PROTOTYPE_ORIGIN,
    )
}

/// GET `path` on the Prototype listener.
fn get(e: &Opened, path: &str) -> Got {
    Got::fetch(e.fixture.instance().prototype_port(), "GET", path, &[])
}

/// The headers every answer of the Prototype listener carries.
fn assert_sandboxed(got: &Got) {
    let csp = sandbox_csp();
    assert_eq!(
        got.header("content-security-policy"),
        Some(csp.as_str()),
        "{got:?}"
    );
    assert_eq!(got.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(got.header("set-cookie"), None);
}

/// Served: 200, sandboxed, exactly `bytes`.
fn assert_served(got: &Got, bytes: &[u8]) {
    assert_sandboxed(got);
    assert_eq!(got.status, 200, "{got:?}");
    assert_eq!(got.bytes, bytes);
}

/// Refused by the route: 404, sandboxed, none of `forbidden` in the body.
fn assert_refused(got: &Got, forbidden: &[&[u8]]) {
    assert_sandboxed(got);
    assert_eq!(
        got.refusal(),
        (404, Some("not-found".to_owned())),
        "{got:?}"
    );
    for bytes in forbidden {
        assert!(
            !got.holds(bytes),
            "the refusal leaks {}",
            String::from_utf8_lossy(bytes)
        );
    }
}

/// The file in the copies folder whose bytes are `bytes`.
fn copy_of(e: &Opened, bytes: &[u8]) -> PathBuf {
    fn walk(dir: &Path, bytes: &[u8]) -> Option<PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = walk(&path, bytes) {
                    return Some(found);
                }
            } else if std::fs::read(&path).ok().as_deref() == Some(bytes) {
                return Some(path);
            }
        }
        None
    }
    walk(&e.copies(), bytes).expect("a copy with those bytes")
}

/// Appends a hand-made line to room 05's Record: the last line, one ms
/// later, its patch replaced by `patch`, written as the command never would.
fn append_raw(e: &Opened, patch: Value) {
    let journal = e
        .fixture
        .instance()
        .room_journal(EFFORT, ROOM)
        .expect("room 05's Record");
    let text = std::fs::read_to_string(&journal).expect("the Record");
    let mut line: Value =
        serde_json::from_str(text.lines().last().expect("a line")).expect("a JSON line");
    line["at"] = json!(line["at"].as_u64().expect("an at") + 1);
    line["op"]["patch"] = patch;
    std::fs::write(&journal, format!("{text}{line}\n")).expect("the Record");
}

#[test]
fn a_prototype_loads_on_a_fresh_ticket_with_the_sandbox_csp_and_frame_ancestors_for_the_page_origin_only()
 {
    // from test/seam1/14-prototype-origin.test.ts ("the Prototype URL from
    // the room view returns the named file with the exact sandbox CSP and
    // nosniff"); the URL now comes from `media-ticket`.
    let (e, _file) = with_prototype();
    let answer = e.mint(
        EFFORT,
        json!({ "kind": "prototype", "room": ROOM, "version": 1 }),
    );
    assert_eq!(answer.status, 200, "{answer:?}");
    let ticket = answer.body["ticket"].as_str().expect("a ticket");
    assert_eq!(answer.body["expiresAt"], e.clock().now() + 60_000);
    assert_eq!(
        answer.body["url"],
        format!("{PROTOTYPE_ORIGIN}/p/{EFFORT}/{ROOM}/1?ticket={ticket}")
    );

    let got = get(&e, &url(&e, 1));
    assert_served(&got, &media("send-button.html"));
    assert_eq!(got.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(got.header("cache-control"), Some("no-store"));
    // The page's origin alone may frame it: never the API's, never any.
    let csp = got.header("content-security-policy").unwrap_or_default();
    assert!(!csp.contains(SERVE_URL) && !csp.contains('*'), "{csp}");
}

#[test]
fn a_stale_a_reused_and_a_foreign_ticket_are_refused_on_the_prototype_listener() {
    let (e, _file) = with_prototype();
    let fresh = url(&e, 1);
    assert_served(&get(&e, &fresh), &media("send-button.html"));
    let reused = get(&e, &fresh);
    assert_sandboxed(&reused);
    assert_eq!(reused.refusal(), (403, Some("ticket".to_owned())), "reused");
    assert!(!reused.holds(&media("send-button.html")));

    let stale = url(&e, 1);
    e.clock().advance(Duration::from_secs(61));
    let stale = get(&e, &stale);
    assert_sandboxed(&stale);
    assert_eq!(stale.refusal(), (403, Some("ticket".to_owned())), "stale");

    // Minted for version 1, asked for version 2.
    bump(&e, 2, None);
    let for_v1 = url(&e, 1);
    let ticket = for_v1.split_once("?ticket=").expect("a ticket").1;
    let foreign = format!("/p/{EFFORT}/{ROOM}/2?ticket={ticket}");
    assert_eq!(
        get(&e, &foreign).refusal(),
        (403, Some("ticket".to_owned())),
        "version"
    );

    // An image's ticket opens no Prototype.
    let png = e.put(&e.at("a.png"), &media("a.png"));
    let image = e.image_url(&png);
    let ticket = image.split_once("?ticket=").expect("a ticket").1;
    let foreign = format!("/p/{EFFORT}/{ROOM}/2?ticket={ticket}");
    assert_eq!(
        get(&e, &foreign).refusal(),
        (403, Some("ticket".to_owned())),
        "image"
    );

    // A Prototype's ticket asked on the API's port finds no route there.
    let on_api = e.get(&url(&e, 2));
    assert_eq!(on_api.refusal(), (404, Some("not-found".to_owned())));
    assert!(!on_api.holds(&media("send-button.html")));

    // The gate still decides who sees a Prototype.
    let gated = Got::fetch(
        e.fixture.instance().prototype_port(),
        "GET",
        &url(&e, 2),
        &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)],
    );
    assert_sandboxed(&gated);
    assert_eq!(gated.refusal(), (403, Some("gate".to_owned())));
    assert!(!gated.holds(&media("send-button.html")));
}

#[test]
fn the_live_file_is_served_while_it_lives_then_the_copy_made_when_first_served() {
    // from test/seam1/14-prototype-origin.test.ts ("the live file is served
    // while it exists"; "after the live file is deleted, the same URL serves
    // the copy"), the copy now made lazily, when first served (C11).
    let (e, file) = with_prototype();
    assert!(
        e.copied().is_empty(),
        "nothing is copied before it is served"
    );
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
    assert_eq!(e.copied(), vec![media("send-button.html")]);

    let edited = b"<!doctype html><p>v1, edited in place</p>".to_vec();
    std::fs::write(&file, &edited).expect("an edit");
    assert_served(&get(&e, &url(&e, 1)), &edited);
    std::fs::remove_file(&file).expect("the live file goes");
    assert_served(&get(&e, &url(&e, 1)), &edited);

    // A version never served was never copied: gone is gone.
    let v2 = e.put(
        &e.at("proto/send-button-v2.html"),
        b"<!doctype html><p>v2</p>",
    );
    bump(&e, 2, Some(&v2));
    std::fs::remove_file(&v2).expect("the live file goes");
    assert_refused(&get(&e, &url(&e, 2)), &[b"<p>v2</p>"]);
}

#[test]
fn a_version_other_than_the_records_current_one_is_refused() {
    // from test/seam1/14-prototype-origin.test.ts ("a version other than the
    // Record's current one is refused"; "only the Record's current file")
    let (e, _file) = with_prototype();
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
    let v2 = e.put(
        &e.at("proto/send-button-v2.html"),
        b"<!doctype html><p>v2</p>",
    );
    bump(&e, 2, Some(&v2));
    assert_served(&get(&e, &url(&e, 2)), b"<!doctype html><p>v2</p>");
    for version in [1, 3] {
        assert_refused(
            &get(&e, &url(&e, version)),
            &[b"<p>v2</p>", &media("send-button.html")],
        );
    }
    // A room with no Prototype, and a room the effort lacks.
    let missing = e.minted(
        EFFORT,
        json!({ "kind": "prototype", "room": "06", "version": 1 }),
        PROTOTYPE_ORIGIN,
    );
    assert_refused(&get(&e, &missing), &[]);
    let no_effort = e.minted(
        "none-2026-12-12",
        json!({ "kind": "prototype", "room": ROOM, "version": 2 }),
        PROTOTYPE_ORIGIN,
    );
    assert_refused(&get(&e, &no_effort), &[]);
}

#[test]
fn a_path_outside_the_records_named_file_is_refused() {
    // from test/seam1/14-prototype-origin.test.ts ("another file in the
    // scratch dir is refused"; "a '..' path is refused, in the URL and in a
    // Record"; "the prototype origin serves no Board page or data"; "a
    // persisted Record naming a path outside the allowed roots is refused")
    let (e, file) = with_prototype();
    let other = media("other.html");
    let secret = media("secret.html");
    let scratch = e.at("");
    for path in [
        format!("/p/{EFFORT}/{ROOM}/1/other.html"),
        format!("/p/{EFFORT}/{ROOM}/other.html"),
        format!("/p/{EFFORT}/other.html"),
        "/p/other.html".to_owned(),
        format!(
            "/p/{EFFORT}/{ROOM}/1/{}",
            e.at("proto/other.html").display()
        ),
        format!("{}/proto/other.html", scratch.display()),
        format!("/p/{EFFORT}/{ROOM}/1/../../../../../../etc/passwd"),
        format!("/p/{EFFORT}/{ROOM}/%2e%2e/1"),
        format!("/p/{EFFORT}/{ROOM}/..%2f..%2f..%2felsewhere%2fsecret.html"),
        "/p/%2e%2e/05/1".to_owned(),
        "/".to_owned(),
        "/api/home".to_owned(),
        format!("/api/efforts/{EFFORT}"),
        format!("/api/efforts/{EFFORT}/rooms/{ROOM}"),
        "/api/events".to_owned(),
        format!("/p/{EFFORT}/{ROOM}"),
        format!("/p/{EFFORT}"),
        "/p".to_owned(),
        format!("/p/{EFFORT}/005/1"),
        format!("/p/{EFFORT}/5/1"),
    ] {
        let got = get(&e, &path);
        assert_sandboxed(&got);
        assert!(
            matches!(got.status, 400..=404),
            "{path}: {} {:?}",
            got.status,
            String::from_utf8_lossy(&got.bytes)
        );
        for bytes in [&other[..], &secret[..], b"root:"] {
            assert!(!got.holds(bytes), "{path} leaks");
        }
    }

    // A Record naming a file in the repo outside the scratch dir, or a '..'
    // path that climbs out of it, as the command would never write it.
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
    let outside = e.repo.join("elsewhere/secret.html");
    append_raw(
        &e,
        json!({ "prototype": { "file": outside, "version": 2 } }),
    );
    assert_refused(&get(&e, &url(&e, 2)), &[&secret]);
    let climbing = format!("{}/../../elsewhere/secret.html", e.at("proto").display());
    append_raw(
        &e,
        json!({ "prototype": { "file": climbing, "version": 3 } }),
    );
    assert_refused(&get(&e, &url(&e, 3)), &[&secret]);
    assert!(file.exists());
}

#[test]
fn a_symlink_escaping_the_scratch_dir_is_refused_live_file_or_copy() {
    // from test/seam1/14-prototype-origin.test.ts ("a symlink escaping the
    // allowed roots is refused, live file or copy"; "a room's copies dir that
    // is a symlink out of the effort folder is refused")
    let (e, file) = with_prototype();
    let secret = e.repo.join("elsewhere/secret.html");
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));

    // The live path, now a symlink out of the scratch dir: refused, not the copy.
    std::fs::remove_file(&file).expect("the live file goes");
    std::os::unix::fs::symlink(&secret, &file).expect("a symlink");
    assert_refused(
        &get(&e, &url(&e, 1)),
        &[&media("secret.html"), &media("send-button.html")],
    );
    std::fs::remove_file(&file).expect("the symlink goes");
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));

    // The copy, now a symlink out of the effort folder: refused.
    let copy = copy_of(&e, &media("send-button.html"));
    std::fs::remove_file(&copy).expect("the copy goes");
    std::os::unix::fs::symlink(&secret, &copy).expect("a symlink");
    assert_refused(&get(&e, &url(&e, 1)), &[&media("secret.html")]);
    std::fs::remove_file(&copy).expect("the symlink goes");
    std::fs::write(&copy, media("send-button.html")).expect("the copy");
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));

    // The copies folder, now a symlink out of the effort folder: refused.
    let copies = e.copies();
    let aside = copies.with_extension("aside");
    let elsewhere = e.repo.join("elsewhere/copies");
    std::fs::rename(&copies, &aside).expect("the copies move aside");
    copy_tree(&aside, &elsewhere);
    std::os::unix::fs::symlink(&elsewhere, &copies).expect("a symlink");
    assert_refused(&get(&e, &url(&e, 1)), &[&media("send-button.html")]);
    std::fs::remove_file(&copies).expect("the symlink goes");
    std::fs::rename(&aside, &copies).expect("the copies come back");
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
}

/// Copies the folder `from` to `to`, files and folders.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("a folder").flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("a file");
        }
    }
}

#[test]
fn a_live_path_that_is_not_a_regular_file_is_refused_without_blocking() {
    // from test/seam1/14-prototype-origin.test.ts ("a live path that is not a
    // regular file is refused, without blocking the Board")
    let (e, file) = with_prototype();
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
    std::fs::remove_file(&file).expect("the live file goes");
    let made = std::process::Command::new("mkfifo")
        .arg(&file)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    assert_refused(&get(&e, &url(&e, 1)), &[&media("send-button.html")]);
    let room = e
        .fixture
        .http()
        .get(&format!("/api/efforts/{EFFORT}/rooms/{ROOM}"), &[]);
    assert_eq!(room.status, 200, "{room:?}");
    std::fs::remove_file(&file).expect("the fifo goes");
    std::fs::create_dir(&file).expect("a folder in its place");
    assert_refused(&get(&e, &url(&e, 1)), &[&media("send-button.html")]);
    std::fs::remove_dir(&file).expect("the folder goes");
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
}

#[test]
fn anything_but_a_read_is_refused_and_the_listener_writes_nothing() {
    // from test/seam1/14-prototype-origin.test.ts ("anything but a read is
    // refused, and the origin writes nothing")
    let (e, _file) = with_prototype();
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
    let copied = e.copied();
    for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
        let got = Got::fetch(
            e.fixture.instance().prototype_port(),
            method,
            &url(&e, 1),
            &[
                ("origin", PAGE_ORIGIN),
                ("content-type", "application/json"),
            ],
        );
        assert_sandboxed(&got);
        // A preflight from the page is answered 204, empty; the rest refused.
        assert!(matches!(got.status, 204 | 400..=405), "{method}: {got:?}");
        assert!(!got.holds(&media("send-button.html")), "{method}");
    }
    assert_eq!(e.copied(), copied);
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
}

#[test]
fn a_record_that_cannot_be_read_fails_with_the_sandbox_headers_still_on() {
    // from test/seam1/14-prototype-origin.test.ts ("a Record that cannot be
    // read fails with the sandbox headers still on")
    use std::os::unix::fs::PermissionsExt;
    let (e, _file) = with_prototype();
    let journal = e
        .fixture
        .instance()
        .room_journal(EFFORT, ROOM)
        .expect("room 05's Record");
    let kept = std::fs::metadata(&journal)
        .expect("the Record")
        .permissions();
    std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o000))
        .expect("the Record is made unreadable");
    let got = get(&e, &url(&e, 1));
    std::fs::set_permissions(&journal, kept).expect("the Record is readable again");
    assert_sandboxed(&got);
    assert_eq!(got.refusal(), (500, Some("internal".to_owned())), "{got:?}");
    assert!(!got.holds(&media("send-button.html")));
    assert_served(&get(&e, &url(&e, 1)), &media("send-button.html"));
}

#[test]
fn a_pipeline_refusal_on_the_prototype_listener_carries_the_sandbox_headers() {
    // ADR 0005: every answer of the Prototype origin carries the sandbox
    // policy, the refusals the pipeline answers before the route included.
    let (e, _file) = with_prototype();
    let port = e.fixture.instance().prototype_port();
    let path = format!("/p/{EFFORT}/{ROOM}/1");
    let cases = [
        (
            "the gate",
            Got::fetch(
                port,
                "GET",
                &url(&e, 1),
                &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)],
            ),
            (403, "gate"),
        ),
        (
            "no ticket",
            Got::fetch(port, "GET", &path, &[]),
            (403, "ticket"),
        ),
        (
            "no route",
            Got::fetch(port, "GET", "/nothing-here", &[]),
            (404, "not-found"),
        ),
        (
            "a wrong method",
            Got::fetch(port, "PUT", &path, &[]),
            (400, "invalid"),
        ),
    ];
    for (what, got, (status, code)) in cases {
        assert_sandboxed(&got);
        assert_eq!(
            got.refusal(),
            (status, Some(code.to_owned())),
            "{what}: {got:?}"
        );
    }
}

#[test]
fn a_named_path_that_cannot_name_a_file_is_refused_not_found() {
    // A Record naming a path that runs through a file (ENOTDIR) or through a
    // symlink loop (ELOOP): 404 like a gone file, never 500.
    let (e, _file) = with_prototype();
    e.put(&e.at("README.md"), b"# readme\n");
    bump(&e, 2, Some(&e.at("README.md/p.html")));
    assert_refused(&get(&e, &url(&e, 2)), &[]);
    std::os::unix::fs::symlink(e.at("loop"), e.at("loop")).expect("a symlink loop");
    bump(&e, 3, Some(&e.at("loop/p.html")));
    assert_refused(&get(&e, &url(&e, 3)), &[]);
}

#[test]
fn a_prototype_over_25_mb_is_refused_invalid() {
    let (e, _file) = with_prototype();
    let large = e.put(&e.at("proto/large.html"), b"<!doctype html>");
    std::fs::File::options()
        .write(true)
        .open(&large)
        .and_then(|file| file.set_len(25 * 1024 * 1024 + 1))
        .expect("a sparse large file");
    bump(&e, 2, Some(&large));
    let got = get(&e, &url(&e, 2));
    assert_sandboxed(&got);
    assert_eq!(got.refusal(), (400, Some("invalid".to_owned())), "{got:?}");
}

#[test]
fn a_ticket_whose_device_was_revoked_opens_no_prototype() {
    // A ticket carries the session that minted it: revoked, 401 `session`.
    use crate::support::device_key::FIXTURE_DEVICE_NAME;
    let (e, _file) = with_prototype();
    let path = url(&e, 1);
    let revoked = e.fixture.run(&["pair", "revoke", FIXTURE_DEVICE_NAME]);
    assert_eq!(revoked.code, 0, "{revoked:?}");
    let got = get(&e, &path);
    assert_sandboxed(&got);
    assert_eq!(got.refusal(), (401, Some("session".to_owned())), "{got:?}");
    assert!(!got.holds(&media("send-button.html")));
}
