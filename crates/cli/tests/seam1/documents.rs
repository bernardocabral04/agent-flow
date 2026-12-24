//! The `document` route and the safe Markdown tree (ticket 59; ADR 0002,
//! 0012; API-4, API-8; spec "The page", Documents), over raw HTTP to the
//! fixture's daemon, signed with the fixture's device key. Ported from
//! matt-board's `test/seam1/12-markdown-documents.test.ts`.
//!
//! The fixture effort is `fixtures/documents/effort.jsonl`, appended through
//! the store with `{repo}` and `{home}` replaced, and its repo holds
//! `fixtures/documents/scratch/` as `<repo>/.scratch/e/`. Assertions look
//! only at the HTTP answers and at which files exist under the effort's
//! copies dir.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::instance::PAGE_ORIGIN;
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::{Value, json};

use crate::fixture::{Fixture, HttpAnswer, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::whois::{FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};

/// The fixture effort's id.
const EFFORT: &str = "docs-2026-12-12";

/// One loaded effort: its fixture, daemon, repo and home.
struct Docs {
    fixture: Fixture,
    _daemon: Spawned,
    /// `<repo>/.scratch/e/docs`.
    docs: PathBuf,
    /// The fixture's home, outside the repo.
    home: PathBuf,
}

impl Docs {
    /// Appends main's Status Record write `op`, a second after the last.
    fn status(&self, op: Value) {
        let clock: &TestClock = self.fixture.get();
        clock.advance(Duration::from_secs(1));
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        let effort = EffortId::try_from(EFFORT).expect("an effort id");
        append_status_write(&self.fixture.instance(), &effort, &Writer::main(), op)
            .expect("the status write lands");
    }

    /// `GET /api/efforts/<EFFORT>/documents/<path>`.
    fn get(&self, path: &str) -> HttpAnswer {
        self.fixture
            .http()
            .get(&format!("/api/efforts/{EFFORT}/documents/{path}"), &[])
    }

    /// A 200 answer's body.
    fn view(&self, path: &str) -> Value {
        let answer = self.get(path);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }

    /// Every file under the effort's copies dir.
    fn copies(&self) -> Vec<PathBuf> {
        let dir = self
            .fixture
            .instance()
            .copies_dir(EFFORT)
            .expect("a copies dir");
        let mut out = Vec::new();
        let mut todo = vec![dir];
        while let Some(dir) = todo.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    todo.push(path);
                } else {
                    out.push(path);
                }
            }
        }
        out
    }

    /// The one copy whose name is `name`.
    fn copy_of(&self, name: &str) -> PathBuf {
        let copies: Vec<PathBuf> = self
            .copies()
            .into_iter()
            .filter(|p| p.file_name().is_some_and(|n| n == name))
            .collect();
        assert_eq!(copies.len(), 1, "{name}: {copies:?}");
        copies.into_iter().next().expect("one copy")
    }
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/seam1/fixtures/documents")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from)
        .expect("the fixture folder")
        .flatten()
    {
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("a fixture file");
        }
    }
}

/// A fixture on the test clock with the effort loaded and its repo placed.
fn docs() -> Docs {
    let fixture = Fixture::builder().with(clock::install).build();
    let repo = fixture.root().join("repo");
    let home = fixture.home().to_path_buf();
    copy_tree(&fixture_dir().join("scratch"), &repo.join(".scratch/e"));
    let docs = repo.join(".scratch/e/docs");
    std::fs::write(
        docs.join("kept.md"),
        "# Kept\n\nCopied while it was in the repo.\n",
    )
    .expect("kept.md");
    std::fs::write(
        docs.join("bad.md"),
        [0x23, 0x20, 0xff, 0xfe, 0x0a, 0x68, 0x69],
    )
    .expect("bad");
    std::fs::write(docs.join("nul.md"), "# a\0b\n").expect("nul");
    std::fs::write(docs.join("huge.md"), "a".repeat(1024 * 1024 + 1)).expect("huge");
    std::fs::write(home.join("secret-notes.md"), "# TOP SECRET\n").expect("secret");
    std::fs::write(home.join("secret-leak.md"), "# LEAKED SECRET\n").expect("leak");
    symlink(home.join("secret-leak.md"), docs.join("leak.md")).expect("a symlink out");

    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let id = EffortId::try_from(EFFORT).expect("an effort id");
    let text = std::fs::read_to_string(fixture_dir().join("effort.jsonl"))
        .expect("the fixture effort")
        .replace("{repo}", repo.to_str().expect("a UTF-8 path"))
        .replace("{home}", home.to_str().expect("a UTF-8 path"));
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
    let daemon = fixture.daemon();
    Docs {
        fixture,
        _daemon: daemon,
        docs,
        home,
    }
}

/// Every node of a tree, depth first.
fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree.get("children").and_then(Value::as_array) {
        out.extend(children.iter().flat_map(nodes));
    }
    out
}

fn of_type<'a>(tree: &'a Value, kind: &str) -> Vec<&'a Value> {
    nodes(tree)
        .into_iter()
        .filter(|n| n["type"] == kind)
        .collect()
}

/// Every text value, joined with spaces.
fn words(tree: &Value) -> String {
    nodes(tree)
        .iter()
        .filter_map(|n| n.get("value").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Each link as its href and its words.
fn links(tree: &Value) -> Vec<(Value, String)> {
    of_type(tree, "link")
        .into_iter()
        .map(|l| (l["href"].clone(), words(l)))
        .collect()
}

fn document(ticket: &str, name: &str) -> Value {
    json!({ "kind": "document", "ticket": ticket, "document": name })
}

#[test]
fn a_listed_document_is_served_live_as_a_safe_tree() {
    // from test/seam1/12-markdown-documents.test.ts ("a listed Document is
    // served from the live file, marked live, with its links rewritten")
    let d = docs();
    let view = d.view("main/CONTEXT.md");
    assert_eq!(view["effort"], EFFORT);
    assert_eq!(view["ticket"], "main");
    assert_eq!(view["document"], "CONTEXT.md");
    assert_eq!(view["kind"], "context");
    assert_eq!(view["source"], "live");
    assert_eq!(view["error"], Value::Null);
    let tree = &view["tree"];
    // Relative links resolve against the Document's own directory.
    assert_eq!(
        links(tree),
        [
            (document("main", "spec.md"), "the spec".to_owned()),
            (document("04", "04-layout.md"), "ticket 04".to_owned()),
            (
                json!({ "kind": "external", "url": "https://example.com/" }),
                "the site".to_owned()
            ),
        ]
    );
    // Raw HTML is text; a javascript: link is its words.
    let text = words(tree);
    assert!(
        text.contains("<details><summary>raw</summary>hidden</details>"),
        "{text}"
    );
    assert!(text.contains("a script"), "{text}");
    assert!(!tree.to_string().contains("javascript:"), "{tree}");
    for kind in nodes(tree).iter().filter_map(|n| n["type"].as_str()) {
        assert_ne!(kind, "html");
    }
    // A Mermaid block reaches the page as code for it to draw.
    assert_eq!(
        of_type(tree, "code"),
        [&json!({ "type": "code", "lang": "mermaid", "value": "graph LR\n  a --> b" })]
    );
    // An image of the effort names its path; it is never fetched here.
    let flow = d.docs.join("flow.png");
    let image = of_type(tree, "image");
    assert_eq!(image.len(), 1, "{tree}");
    assert_eq!(image[0]["alt"], "the flow");
    assert_eq!(
        image[0]["image"],
        base64url(flow.to_str().expect("a UTF-8 path"))
    );

    // A ticket's own file hangs off its node, with its segment.
    let ticket = d.view("04/04-layout.md");
    assert_eq!(
        (&ticket["kind"], &ticket["source"]),
        (&json!("ticket"), &json!("live"))
    );
    assert_eq!(
        links(&ticket["tree"]),
        [(document("main", "CONTEXT.md"), "the context".to_owned())]
    );
    assert_eq!(d.view("main/spec.md")["kind"], "spec");
}

#[test]
fn a_document_is_copied_when_first_served_and_served_from_its_copy_once_gone() {
    // from test/seam1/12-markdown-documents.test.ts ("the live file is read as
    // it is now; once deleted, the newest copy is served and marked a copy"),
    // with the copy made lazily by the route (ownership decision C10)
    let d = docs();
    // The writes copied nothing.
    assert_eq!(d.copies(), Vec::<PathBuf>::new());
    // A Document never served has no copy: once gone, it is not found.
    std::fs::remove_file(d.docs.join("escape.md")).expect("rm escape.md");
    let gone = d.get("main/escape.md");
    assert_eq!(
        (gone.status, gone.code()),
        (404, Some("not-found")),
        "{gone:?}"
    );

    let notes = d.docs.join("notes.md");
    assert_eq!(
        words(&d.view("main/notes.md")["tree"]),
        "Notes first second"
    );
    assert_eq!(
        std::fs::read_to_string(d.copy_of("notes.md")).expect("the copy"),
        "# Notes\n\nfirst second\n"
    );
    std::fs::write(&notes, "# Notes\n\nEdited after the last write.\n").expect("edit");
    let live = d.view("main/notes.md");
    assert_eq!(live["source"], "live");
    assert_eq!(words(&live["tree"]), "Notes Edited after the last write.");
    std::fs::remove_file(&notes).expect("rm notes.md");
    let copy = d.view("main/notes.md");
    assert_eq!(
        (&copy["kind"], &copy["source"], &copy["error"]),
        (&json!("other"), &json!("copy"), &Value::Null)
    );
    assert_eq!(words(&copy["tree"]), "Notes Edited after the last write.");

    // A live path that is no longer a file falls back to its copy.
    assert_eq!(d.view("main/spec.md")["source"], "live");
    let spec = d.docs.join("spec.md");
    std::fs::remove_file(&spec).expect("rm spec.md");
    std::fs::create_dir(&spec).expect("a folder in its place");
    let copy = d.view("main/spec.md");
    assert_eq!(copy["source"], "copy");
    assert_eq!(words(&copy["tree"]), "Spec Build it.");
}

#[test]
fn a_rooms_resolved_file_is_served_live_then_from_its_copy() {
    // from test/seam1/12-markdown-documents.test.ts ("a room's RESOLVED file
    // is served live, then from the room Record's copy")
    let d = docs();
    let resolved = d.docs.join("../RESOLVED-04.md");
    std::fs::write(&resolved, "# Resolved\n\nTerms only.\n").expect("RESOLVED");
    let live = d.view("04/RESOLVED-04.md");
    assert_eq!(
        (&live["kind"], &live["source"]),
        (&json!("resolved"), &json!("live"))
    );
    std::fs::remove_file(&resolved).expect("rm RESOLVED");
    let copy = d.view("04/RESOLVED-04.md");
    assert_eq!(copy["source"], "copy");
    assert_eq!(words(&copy["tree"]), "Resolved Terms only.");
}

#[test]
fn a_document_outside_the_listed_set_is_refused_not_found() {
    // from test/seam1/12-markdown-documents.test.ts ("an unlisted file is refused")
    let d = docs();
    for (path, line) in [
        (
            "main/unlisted.md",
            "effort docs-2026-12-12 lists no Document main/unlisted.md",
        ),
        (
            "04/CONTEXT.md",
            "effort docs-2026-12-12 lists no Document 04/CONTEXT.md",
        ),
        (
            "B1/notes.md",
            "effort docs-2026-12-12 lists no Document B1/notes.md",
        ),
        (
            "main/04-layout.md",
            "effort docs-2026-12-12 lists no Document main/04-layout.md",
        ),
    ] {
        let answer = d.get(path);
        assert_eq!(
            (answer.status, answer.code(), answer.error()),
            (404, Some("not-found"), Some(line)),
            "{path}"
        );
    }
    let other = d.fixture.http().get(
        "/api/efforts/none-2026-12-12/documents/main/CONTEXT.md",
        &[],
    );
    assert_eq!(
        (other.status, other.code(), other.error()),
        (404, Some("not-found"), Some("no effort none-2026-12-12"))
    );
}

#[test]
fn a_segment_that_is_not_a_ticket_or_a_name_is_refused_invalid() {
    // from test/seam1/12-markdown-documents.test.ts ("a '..' path is refused")
    let d = docs();
    for path in [
        "main/..%2FCONTEXT.md",
        "main/..%2F..%2F..%2F..%2Fhome%2Fsecret-notes.md",
        "B01/notes.md",
        "x/CONTEXT.md",
        "..%2Fmain/CONTEXT.md",
    ] {
        let answer = d.get(path);
        assert_eq!(
            (answer.status, answer.code()),
            (400, Some("invalid")),
            "{path}: {answer:?}"
        );
        assert!(!answer.body.to_string().contains("SECRET"), "{path}");
    }
    // A dot segment the client normalises away never reaches a Document.
    for path in ["main/..", "main/%2E%2E", "main/."] {
        let answer = d.get(path);
        assert!((400..500).contains(&answer.status), "{path}: {answer:?}");
        assert_eq!(answer.body.get("tree"), None, "{path}");
    }
}

#[test]
fn a_document_no_longer_listed_is_refused_though_its_copy_stays() {
    // from test/seam1/12-markdown-documents.test.ts ("the copy comes only
    // from a Record that lists the Document, never a stray copy")
    let d = docs();
    assert_eq!(d.view("main/notes.md")["source"], "live");
    let notes = d.copy_of("notes.md");
    let context = d.docs.join("CONTEXT.md");
    d.status(json!({ "verb": "documents", "paths": [context] }));
    let answer = d.get("main/notes.md");
    assert_eq!(
        (answer.status, answer.code(), answer.error()),
        (
            404,
            Some("not-found"),
            Some("effort docs-2026-12-12 lists no Document main/notes.md")
        ),
        "{answer:?}"
    );
    assert!(notes.exists(), "{notes:?}");
}

#[test]
fn a_status_record_string_is_parsed_too_next_links_to_the_spec() {
    // from test/seam1/12-markdown-documents.test.ts ("a Status Record string
    // is parsed too: NEXT links to the spec"); Record text resolves against
    // the repo root
    let d = docs();
    d.status(json!({
        "verb": "next",
        "line": "read [the spec](.scratch/e/docs/spec.md) then <b>go</b>",
    }));
    let model = d.fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(model.status, 200, "{model:?}");
    let next = &model.body["next"][0];
    assert_eq!(next["writer"], "main");
    assert_eq!(
        links(&next["md"]),
        [(document("main", "spec.md"), "the spec".to_owned())]
    );
    assert!(words(&next["md"]).contains("<b>go</b>"), "{next}");
}

#[test]
fn a_document_leading_out_of_the_repo_is_refused_live_and_once_gone() {
    // from test/seam1/12-markdown-documents.test.ts ("a listed file outside
    // the effort's repo is refused, live and after its live file is gone" and
    // "a listed file swapped for a symlink out of the repo is refused, and
    // still once it dangles"). matt-board answered 403 `forbidden`; here it
    // is 404 `not-found` (no `forbidden` code; `gate` means the device).
    let d = docs();
    let refused = |path: &str, secret: &str| {
        let answer = d.get(path);
        assert_eq!(
            (answer.status, answer.code()),
            (404, Some("not-found")),
            "{path}: {answer:?}"
        );
        assert!(
            answer
                .error()
                .is_some_and(|e| e.contains("leads outside the effort's repo")),
            "{answer:?}"
        );
        assert!(!answer.body.to_string().contains(secret), "{answer:?}");
    };
    refused("main/secret-notes.md", "TOP SECRET");
    refused("main/leak.md", "LEAKED");
    std::fs::remove_file(d.home.join("secret-notes.md")).expect("rm secret");
    std::fs::remove_file(d.home.join("secret-leak.md")).expect("rm leak");
    refused("main/secret-notes.md", "TOP SECRET");
    refused("main/leak.md", "LEAKED");
    // Nothing from outside was copied.
    for copy in d.copies() {
        let text = std::fs::read_to_string(&copy).unwrap_or_default();
        assert!(!text.contains("SECRET"), "{copy:?}");
    }
}

#[test]
fn a_copy_swapped_for_a_symlink_out_of_the_effort_is_refused() {
    // from test/seam1/12-markdown-documents.test.ts ("a copy that is a
    // symlink escaping the effort folder is refused"). matt-board answered
    // 403 `forbidden`; here it is 404 `not-found`, as above.
    let d = docs();
    assert_eq!(d.view("main/kept.md")["source"], "live");
    std::fs::remove_file(d.docs.join("kept.md")).expect("rm kept.md");
    assert_eq!(d.view("main/kept.md")["source"], "copy");
    let copy = d.copy_of("kept.md");
    std::fs::write(d.home.join("outside-copy.md"), "# OUTSIDE COPY\n").expect("outside");
    std::fs::remove_file(&copy).expect("rm the copy");
    symlink(d.home.join("outside-copy.md"), &copy).expect("a symlinked copy");
    let answer = d.get("main/kept.md");
    assert_eq!(
        (answer.status, answer.code()),
        (404, Some("not-found")),
        "{answer:?}"
    );
    assert!(!answer.body.to_string().contains("OUTSIDE"), "{answer:?}");
}

/// Sets `path`'s permission bits.
fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

#[test]
fn a_document_that_cannot_be_read_is_refused_unavailable() {
    // The disk gives no answer (a file of mode 000): 503 `unavailable`, with
    // the Document's name and none of its bytes, live with no copy and for
    // a copy that cannot be read once the live file is gone.
    let d = docs();
    let notes = d.docs.join("notes.md");
    chmod(&notes, 0o000);
    let live = d.get("main/notes.md");
    chmod(&notes, 0o644);
    assert_eq!(
        (live.status, live.code(), live.error()),
        (
            503,
            Some("unavailable"),
            Some("cannot read Document notes.md of effort docs-2026-12-12")
        ),
        "{live:?}"
    );
    assert_eq!(d.copies(), Vec::<PathBuf>::new());

    assert_eq!(d.view("main/notes.md")["source"], "live");
    std::fs::remove_file(&notes).expect("rm notes.md");
    let copy = d.copy_of("notes.md");
    chmod(&copy, 0o000);
    let gone = d.get("main/notes.md");
    chmod(&copy, 0o644);
    assert_eq!(
        (gone.status, gone.code(), gone.error()),
        (
            503,
            Some("unavailable"),
            Some("cannot read Document notes.md of effort docs-2026-12-12")
        ),
        "{gone:?}"
    );
    assert!(!gone.body.to_string().contains("first second"), "{gone:?}");
}

#[test]
fn a_document_that_is_not_text_is_served_with_its_error_and_no_tree() {
    // from test/seam1/12-markdown-documents.test.ts ("an unparseable Document
    // is served with its error and its node is unchanged")
    let d = docs();
    let before = d.fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(before.status, 200, "{before:?}");
    for (path, error) in [
        (
            "main/bad.md",
            "bad.md (the live file) is not valid UTF-8 text",
        ),
        (
            "main/nul.md",
            "nul.md (the live file) is not text (it holds a NUL byte)",
        ),
        (
            "main/huge.md",
            "huge.md (the live file) is larger than 1048576 bytes",
        ),
    ] {
        let view = d.view(path);
        assert_eq!(
            (&view["source"], &view["tree"], &view["error"]),
            (&json!("live"), &Value::Null, &json!(error)),
            "{path}"
        );
    }
    // An oversized Document is never copied.
    assert!(
        d.copies().iter().all(|p| !p.ends_with("huge.md")),
        "{:?}",
        d.copies()
    );
    let after = d.fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(after.body, before.body);
    let main = &after.body["nodes"][0];
    assert_eq!(main["broken"], Value::Null);
    // Its copy is no better: served as a copy, with the same error.
    std::fs::remove_file(d.docs.join("bad.md")).expect("rm bad.md");
    let copy = d.view("main/bad.md");
    assert_eq!(
        (&copy["source"], &copy["tree"], &copy["error"]),
        (
            &json!("copy"),
            &Value::Null,
            &json!("bad.md (its copy) is not valid UTF-8 text")
        )
    );
}

#[test]
fn the_document_route_is_behind_the_gate_and_the_session() {
    // from test/seam1/13-gate.test.ts (API-8: 403 without the gate, 401
    // unsigned or lapsed; CORS only for the page's origin)
    let d = docs();
    let path = format!("/api/efforts/{EFFORT}/documents/main/CONTEXT.md");
    let unlisted = d
        .fixture
        .http()
        .get(&path, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
    assert_eq!((unlisted.status, unlisted.code()), (403, Some("gate")));
    let unserved = d
        .fixture
        .http()
        .without_header(LOGIN_HEADER)
        .get(&path, &[]);
    assert_eq!((unserved.status, unserved.code()), (403, Some("gate")));
    let unsigned = d.fixture.http().unsigned().get(&path, &[]);
    assert_eq!((unsigned.status, unsigned.code()), (401, Some("session")));

    let page = d.fixture.http().get(&path, &[("origin", PAGE_ORIGIN)]);
    assert_eq!(page.status, 200, "{page:?}");
    assert_eq!(
        page.header("access-control-allow-origin"),
        Some(PAGE_ORIGIN)
    );
    assert_eq!(page.header("cache-control"), Some("no-store"));
    let evil = d
        .fixture
        .http()
        .get(&path, &[("origin", "https://evil.example")]);
    assert_eq!(evil.status, 200, "{evil:?}");
    assert_eq!(evil.header("access-control-allow-origin"), None);

    let clock: &TestClock = d.fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    let lapsed = d.fixture.http().get(&path, &[]);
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
fn a_broken_effort_is_refused_internal_with_why() {
    let fixture = Fixture::builder().with(clock::install).build();
    let journal = fixture
        .instance()
        .status_journal("bad-2026-12-12")
        .expect("a path");
    std::fs::create_dir_all(journal.parent().expect("a folder")).expect("the folder");
    std::fs::write(&journal, "not json\n").expect("a broken Record");
    let _daemon = fixture.daemon();
    let broken = fixture
        .http()
        .get("/api/efforts/bad-2026-12-12/documents/main/spec.md", &[]);
    assert_eq!(
        (broken.status, broken.code()),
        (500, Some("internal")),
        "{broken:?}"
    );
}

/// `text`'s bytes as base64url with no padding: an image id.
fn base64url(text: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text)
}
