//! Legacy efforts through the binary (ticket 49; ADR 0032; spec "The
//! Cutover", "Old Records"; OP-8, DRL-4), read from a real matt-board journal:
//! `fixtures/matt-board-journals/mod-int-2026-10-07`, a finished matt-board
//! effort's folder (main's Status Record, rooms 02 to 05 with their Send
//! logs, and its board file), every free-text field replaced by placeholder
//! text of the same shape. Each test places it under the test home's
//! matt-board state directory, where the Cutover leaves matt-board's efforts.
//!
//! A Legacy effort reads whole through the upgraders, Finished from its merged
//! fact and Abandoned for good without one; it sits only on the Settled shelf,
//! shows no liveness, carries no Mod-era field in any response, and refuses
//! every write, leaving matt-board's bytes as they were; `agent-flow open`
//! never mints its id, taking the next suffix beside it.
//!
//! Ported from matt-board's `test/seam1/31-old-shape.test.ts`, now with
//! Legacy efforts in place of old shapes read as current ones. The drill's
//! retired rows (DRL-4) are the schema's table test
//! (`a_retired_diagnosis_reads_in_a_legacy_record`): this effort predates the
//! drill.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[cfg(target_os = "linux")]
use crate::fixture::{ARRIVAL, Fixture};
use crate::rooms::{MODEL, Rooms, room_thread};
use crate::status_record::{MAIN_THREAD, World, node_id, snapshot, ticket_ids};
#[cfg(target_os = "linux")]
use crate::support::clock::T0;

/// The fixture's effort.
const EFFORT: &str = "mod-int-2026-10-07";
/// The same journal placed under another id, without its board file.
const UNFINISHED: &str = "mod-int-2026-10-08";
/// The fixture's merged fact: its board file's time and URL.
const MERGED_AT: u64 = 1_791_475_707_000;
const PR_URL: &str = "https://github.com/o/repo/pull/12";
/// Main's `open` line's time, on 2026-10-07.
const OPENED_AT: u64 = 1_791_411_133_643;
/// The fixture's rooms.
const ROOMS: [&str; 4] = ["02", "03", "04", "05"];

/// What the Mod era stamped, as the fixture holds it: no response may carry
/// any of it (the profile dir, main's session ids, the Session chain's
/// `main-session` lines, a room's team, pid and procStart, and the resume
/// command).
const MOD_ERA: [&str; 12] = [
    "profileDir",
    "mainSessionId",
    "sessionId",
    "procStart",
    "\"team\"",
    "\"pid\"",
    "main-session",
    "/home/u/.claude-profile",
    "00000001-0000-4000-8000-000000000001",
    "00000002-0000-4000-8000-000000000002",
    "session-00000001",
    "--resume",
];

/// The fixture's folder for `effort`.
fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/matt-board-journals")
        .join(EFFORT)
}

/// Every file of the fixture, by path under its folder, and its text.
fn fixture_files() -> BTreeMap<PathBuf, String> {
    let root = fixture_dir();
    snapshot(&root)
        .into_iter()
        .filter(|(path, _)| path.is_file())
        .map(|(path, bytes)| {
            let rel = path
                .strip_prefix(&root)
                .expect("under the fixture")
                .to_owned();
            (rel, String::from_utf8(bytes).expect("UTF-8"))
        })
        .collect()
}

/// A world holding the fixture as matt-board's effort `EFFORT`.
struct Legacy {
    w: World,
}

impl Legacy {
    fn new() -> Legacy {
        let legacy = Legacy { w: World::new() };
        legacy.place(EFFORT, true);
        legacy
    }

    /// matt-board's efforts directory in the test home.
    fn efforts(&self) -> PathBuf {
        self.w.instance().matt_board_state_dir().join("efforts")
    }

    /// Places the fixture as matt-board's effort `id` (its lines rewritten
    /// to name it), with its board file or without.
    fn place(&self, id: &str, merged: bool) {
        self.place_earlier(id, merged, 0);
    }

    /// [`Legacy::place`], every stamp (each `"at"`, the board file's too)
    /// `by` milliseconds earlier.
    fn place_earlier(&self, id: &str, merged: bool, by: u64) {
        let dir = self.efforts().join(id);
        for (rel, text) in fixture_files() {
            if !merged && rel == Path::new("board.json") {
                continue;
            }
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
            let text = earlier(&text.replace(EFFORT, id), by);
            std::fs::write(&path, text).expect("the file");
        }
    }

    /// GET `path`; asserts a 200 and returns the body.
    fn get(&self, path: &str) -> Value {
        let answer = self.w.fixture.http().get(path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }
}

/// The model's flags.
fn flags(model: &Value) -> Value {
    model["flags"].clone()
}

/// `text` with the number after each `"at":` made `by` smaller.
fn earlier(text: &str, by: u64) -> String {
    const KEY: &str = "\"at\":";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(KEY) {
        let (head, tail) = rest.split_at(i + KEY.len());
        out.push_str(head);
        let digits = tail
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(tail.len());
        let at: u64 = tail[..digits].parse().expect("a stamp");
        out.push_str(&(at - by).to_string());
        rest = &tail[digits..];
    }
    out.push_str(rest);
    out
}

#[test]
fn the_matt_board_journal_reads_whole_as_a_finished_legacy_effort() {
    // from test/seam1/31-old-shape.test.ts ("old open, main-session and room
    // lines read whole: nothing broken, the address only what the Board
    // matches by"), now a Legacy effort (ADR 0032)
    let l = Legacy::new();
    let before = snapshot(&l.efforts());
    let m = l.w.model(EFFORT, None);
    assert_eq!(
        flags(&m),
        json!({ "legacy": true, "finished": { "at": MERGED_AT, "url": PR_URL },
            "abandoned": null, "settled": null })
    );
    assert_eq!(m["phase"], "finished");
    assert_eq!(m["broken"], json!([]), "{}", m["broken"]);
    assert_eq!(m["environment"], Value::Null);
    let mut want: Vec<String> = (1..=5).map(|n| format!("decision:{n:02}")).collect();
    want.extend((1..=14).map(|n| format!("build:{n:02}")));
    assert_eq!(ticket_ids(&m), want);
    // Merged is its only Banner.
    let banners: Vec<&Value> = m["banners"].as_array().expect("banners").iter().collect();
    assert_eq!(banners.len(), 1, "{banners:?}");
    assert_eq!(banners[0]["kind"], "merged");

    // Every room reads whole, read-only as a Legacy room.
    for room in ROOMS {
        let view = l.get(&format!("/api/efforts/{EFFORT}/rooms/{room}"));
        assert_eq!(view["readOnly"], "legacy", "{room}");
        assert_eq!(view["broken"], Value::Null, "{room}: {}", view["broken"]);
        assert!(
            !view["record"]["cards"]
                .as_array()
                .expect("cards")
                .is_empty(),
            "{room}"
        );
    }

    // Scrubbed to before its merge, it is Abandoned: a Legacy effort never
    // comes back.
    let at = l.w.model(EFFORT, Some(MERGED_AT - 1));
    assert_eq!(
        flags(&at),
        json!({ "legacy": true, "finished": null,
            "abandoned": { "at": null, "mainDownSince": null }, "settled": null })
    );

    // Reading never rewrites a byte of matt-board's journals.
    assert_eq!(snapshot(&l.efforts()), before);
}

#[test]
fn a_legacy_effort_without_its_merge_is_abandoned_for_good() {
    let l = Legacy::new();
    l.place(UNFINISHED, false);
    let m = l.w.model(UNFINISHED, None);
    assert_eq!(
        flags(&m),
        json!({ "legacy": true, "finished": null,
            "abandoned": { "at": null, "mainDownSince": null }, "settled": null })
    );
    assert_eq!(m["live"], false);
    assert_eq!(m["broken"], json!([]));
}

#[test]
fn a_legacy_effort_shows_no_liveness() {
    let l = Legacy::new();
    let m = l.w.model(EFFORT, None);
    assert_eq!(m["live"], false);
    for field in ["liveness", "mainLine", "next", "alarm"] {
        assert_eq!(m[field], Value::Null, "{field}");
    }
    assert_eq!(m["attention"], json!([]));
    for node in m["nodes"].as_array().expect("nodes") {
        let id = node_id(node);
        assert_eq!(node["liveness"], Value::Null, "{id}");
        assert_eq!(node["address"], Value::Null, "{id}");
    }
    for room in ROOMS {
        let view = l.get(&format!("/api/efforts/{EFFORT}/rooms/{room}"));
        assert_eq!(view["liveness"], Value::Null, "{room}");
    }
}

#[test]
fn home_lists_a_legacy_effort_only_on_the_settled_shelf() {
    let l = Legacy::new();
    l.place(UNFINISHED, false);
    let ours = l.w.open(&[]);
    let home = l.get("/api/home");
    let efforts: Vec<&str> = home["efforts"]
        .as_array()
        .expect("efforts")
        .iter()
        .map(|e| e["effort"].as_str().expect("an id"))
        .collect();
    assert_eq!(efforts, [ours.as_str()]);
    let settled: Vec<(&str, &Value, bool)> = home["settled"]
        .as_array()
        .expect("settled")
        .iter()
        .map(|e| {
            (
                e["effort"].as_str().expect("an id"),
                &e["environment"],
                e["flags"]["legacy"] == true,
            )
        })
        .collect();
    assert_eq!(
        settled,
        [
            (EFFORT, &Value::Null, true),
            (UNFINISHED, &Value::Null, true)
        ]
    );
    assert_eq!(home["broken"], json!([]));
    assert_eq!(home.get("nextForYou"), None, "{home}");
    for card in home["efforts"].as_array().expect("cards") {
        for item in card["waiting"].as_array().expect("a card's items") {
            assert_eq!(item["effort"].as_str(), Some(ours.as_str()), "{item}");
        }
    }
}

#[test]
fn a_legacy_effort_under_a_claude_worktree_is_named_by_its_repo_name() {
    // Ticket 23 (ADR 0043; user story 8): a Legacy effort has no Project;
    // its name is its Repo name, the worktree folder stripped, then its
    // `open` title, with the folder mark, on the model and the Settled row.
    let l = Legacy { w: World::new() };
    l.place(EFFORT, true);
    let main = l.efforts().join(EFFORT).join("status/main.jsonl");
    let text = std::fs::read_to_string(&main).expect("main's journal");
    std::fs::write(
        &main,
        text.replace(
            "/home/u/repo",
            "/home/u/repo/.claude/worktrees/mod-delivery",
        ),
    )
    .expect("main's journal");
    let project =
        json!({ "id": null, "name": "repo", "mark": { "kind": "folder" }, "monogram": null });
    let model = l.get(&format!("/api/efforts/{EFFORT}"));
    assert_eq!(
        model["repoRoot"],
        "/home/u/repo/.claude/worktrees/mod-delivery"
    );
    assert_eq!(model["name"], "repo · Placehold");
    assert_eq!(model["project"], project);
    let home = l.get("/api/home");
    let row = home["settled"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["effort"] == EFFORT))
        .cloned()
        .unwrap_or_else(|| panic!("{EFFORT} is not on the Settled shelf: {home}"));
    assert_eq!(row["name"], "repo · Placehold");
    assert_eq!(row["project"], project);
}

#[test]
fn a_legacy_effort_refuses_every_write() {
    let l = Legacy::new();
    let before = snapshot(&l.efforts());
    let line =
        format!("effort {EFFORT} is a Legacy effort, read-only for good; nothing was written");

    // Main's and an Orch's Status Record writes: each refused, and the
    // efforts directory unchanged (no folder made for it).
    let card = json!({ "title": "T", "body": "B", "options": [] }).to_string();
    let main_writes: [(&[&str], Option<&str>); 5] = [
        (&["next", "pick up the ledger"], None),
        (&["state", "B1", "working"], None),
        (&["pr-open", "https://github.com/o/repo/pull/13"], None),
        (&["main-thread", MAIN_THREAD], None),
        (&["ask-open", "fyi"], Some(card.as_str())),
    ];
    for (args, stdin) in main_writes {
        let refused = l.w.refused_in(EFFORT, "main", args, stdin);
        assert_eq!(refused, format!("agent-flow status: {line}"), "{args:?}");
    }
    let refused =
        l.w.refused(EFFORT, "orch:Orch-G1-Placeholder", &["group", "Ledger"]);
    assert_eq!(refused, format!("agent-flow status: {line}"));

    // A room's writes: a new room, and a patch to one of its rooms.
    let rooms = Rooms {
        w: l.w,
        effort: EFFORT.to_owned(),
    };
    let resolved = rooms.resolved("06");
    let mut create = vec![
        "create",
        "--name",
        "Room-06",
        "--kind",
        "grilling",
        "--resolved",
        &resolved,
    ];
    create.extend_from_slice(&MODEL);
    let refused = rooms.refused(Some(&room_thread("06")), "06", &create, None);
    assert_eq!(refused, format!("agent-flow room create: {line}"));
    let refused = rooms.patch_refused("02", r#"{ "handled": 1 }"#);
    assert_eq!(refused, format!("agent-flow room patch: {line}"));
    let l = Legacy { w: rooms.w };

    // matt-board's journals are as they were, and the effort still reads.
    assert_eq!(snapshot(&l.efforts()), before);
    assert_eq!(l.w.model(EFFORT, None)["flags"]["legacy"], true);
}

#[test]
fn an_open_beside_a_legacy_effort_mints_the_next_suffix() {
    // A same-name repo opened on the Legacy effort's date (ADR 0032: on the
    // Cutover's day Bernardo starts a new effort from the same spec): the
    // Legacy id counts as taken, the new effort is `<id>-2`, and matt-board's
    // journals are left as they were.
    let l = Legacy::new();
    let before = snapshot(&l.efforts());
    let repo = l.w.fixture.root().join("mod-int");
    std::fs::create_dir_all(repo.join(".scratch")).expect("the repo");
    let now = l.w.clock().now();
    l.w.clock().set(OPENED_AT);
    let (root, scratch) = (
        repo.display().to_string(),
        repo.join(".scratch").display().to_string(),
    );
    let out = l.w.run_from(
        Some(MAIN_THREAD),
        &["open", "--repo", &root, "--scratch", &scratch],
        None,
    );
    let minted = format!("{EFFORT}-2");
    assert_eq!(
        (out.code, out.out.as_slice(), out.err.as_slice()),
        (0, &[minted.clone()][..], &[][..]),
        "{out:?}"
    );
    let ours = l.w.instance().effort_dir(EFFORT).expect("a path");
    assert!(!ours.exists(), "{}", ours.display());
    // Back to the device session's time, which a jump of months would lapse.
    l.w.clock().set(now);

    assert_eq!(snapshot(&l.efforts()), before);
    assert_eq!(l.w.model(&minted, None)["flags"]["legacy"], false);
    assert_eq!(l.w.model(EFFORT, None)["flags"]["legacy"], true);
    let home = l.get("/api/home");
    let ids = |list: &str| -> Vec<String> {
        home[list]
            .as_array()
            .expect("a list")
            .iter()
            .map(|e| e["effort"].as_str().expect("an id").to_owned())
            .collect()
    };
    assert_eq!(ids("efforts"), [minted]);
    assert_eq!(ids("settled"), [EFFORT]);
}

#[test]
fn an_orchs_record_reads_with_its_legacy_effort() {
    // from matt-board's master build: an Orch's Status Record at
    // status/orch/<name>.jsonl, its writer `orch:<name>`
    let l = Legacy::new();
    let orch = "Orch-G1-Placeholder";
    let line = |at: u64, op: Value| {
        json!({ "v": 1, "at": at, "effort": EFFORT, "writer": format!("orch:{orch}"), "op": op })
            .to_string()
    };
    let text = [
        line(
            OPENED_AT + 1,
            json!({ "verb": "group", "title": "Placeholder Group" }),
        ),
        line(
            OPENED_AT + 2,
            json!({ "verb": "next", "line": "placeholder next line" }),
        ),
    ]
    .join("\n");
    let path = l
        .efforts()
        .join(EFFORT)
        .join("status/orch")
        .join(format!("{orch}.jsonl"));
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, format!("{text}\n")).expect("the Record");

    let m = l.w.model(EFFORT, None);
    assert_eq!(m["broken"], json!([]), "{}", m["broken"]);
    let groups: Vec<(&Value, &Value)> = m["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .map(|g| (&g["orch"], &g["title"]))
        .collect();
    assert_eq!(groups, [(&json!(orch), &json!("Placeholder Group"))]);
    assert_eq!(flags(&m)["legacy"], true);
}

/// A matt-board folder that cannot open a Legacy effort is a broken effort
/// carrying why, never dropped (ADR 0002), and the others still read.
#[test]
fn a_matt_board_folder_without_a_legacy_open_is_broken_with_why() {
    let l = Legacy::new();
    let put = |id: &str, rel: &str, text: &str| {
        let path = l.efforts().join(id).join(rel);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, text).expect("the file");
    };
    let open = |v: u32, effort: &str| {
        let line = json!({ "v": v, "at": OPENED_AT, "effort": effort, "writer": "main",
            "op": { "verb": "open", "repoRoot": "/home/u/repo", "scratchDir": "/home/u/repo/.scratch/fx" } });
        format!("{line}\n")
    };
    put("rooms-only-2026-10-01", "rooms/02/record.jsonl", "");
    put("garbled-2026-10-01", "status/main.jsonl", "not json\n");
    put(
        "other-2026-10-01",
        "status/main.jsonl",
        &open(1, "else-2026-10-01"),
    );
    put(
        "newer-2026-10-01",
        "status/main.jsonl",
        &open(2, "newer-2026-10-01"),
    );
    // A folder with no Record at all is no effort.
    std::fs::create_dir_all(l.efforts().join("bare-2026-10-01")).expect("the folder");

    let home = l.get("/api/home");
    let broken: Vec<(&str, &str)> = home["broken"]
        .as_array()
        .expect("broken")
        .iter()
        .map(|b| {
            (
                b["effort"].as_str().expect("an id"),
                b["error"].as_str().expect("why"),
            )
        })
        .collect();
    assert_eq!(
        broken,
        [
            (
                "garbled-2026-10-01",
                "a matt-board effort with no Legacy open: main's Status Record, line 1: not JSON: expected ident at line 1 column 2"
            ),
            (
                "newer-2026-10-01",
                "a matt-board effort with no Legacy open: main's Status Record, line 1: its open was not written by matt-board"
            ),
            (
                "other-2026-10-01",
                "a matt-board effort with no Legacy open: main's Status Record, line 1: it opens effort else-2026-10-01, not other-2026-10-01"
            ),
            (
                "rooms-only-2026-10-01",
                "a matt-board effort with no Legacy open: main's Status Record is missing"
            ),
        ]
    );
    let settled: Vec<&str> = home["settled"]
        .as_array()
        .expect("settled")
        .iter()
        .map(|e| e["effort"].as_str().expect("an id"))
        .collect();
    assert_eq!(settled, [EFFORT]);
}

#[test]
fn no_mod_era_field_reaches_any_response() {
    // from test/seam1/31-old-shape.test.ts ("the schema's readers drop the
    // old fields"), now with the Session chain and the resume command gone too
    let files = fixture_files();
    let all: String = files.values().cloned().collect();
    // The fixture holds each Mod-era field the responses must not carry.
    for field in MOD_ERA.iter().filter(|f| **f != "--resume") {
        assert!(all.contains(field), "the fixture lacks {field}");
    }

    let l = Legacy::new();
    let mut paths = vec![
        format!("/api/efforts/{EFFORT}"),
        format!("/api/efforts/{EFFORT}?at={}", MERGED_AT - 1),
        "/api/home".to_owned(),
    ];
    paths.extend(ROOMS.map(|room| format!("/api/efforts/{EFFORT}/rooms/{room}")));
    for path in paths {
        let body = l.get(&path).to_string();
        for field in MOD_ERA {
            assert!(!body.contains(field), "{path} carries {field}");
        }
    }
}

/// The ticket's checkbox: every free-text field of the fixture is
/// placeholder text of the original's shape, so no original free text is
/// committed. Default-deny: every string sits under a known key, prose only
/// as placeholder words, a path under `/home/u/` with placeholder slugs, an
/// agent's name with a placeholder title, and every other value a token
/// with no space in it.
#[test]
fn the_fixture_holds_only_placeholder_text() {
    const FREE_TEXT: [&str; 9] = [
        "title",
        "line",
        "note",
        "body",
        "text",
        "why",
        "decision",
        "assumptions",
        "terms",
    ];
    const PATHS: [&str; 6] = [
        "path",
        "paths",
        "repoRoot",
        "scratchDir",
        "resolvedPath",
        "profileDir",
    ];
    const URLS: [&str; 2] = ["url", "prUrl"];
    const TOKENS: [&str; 23] = [
        "verb",
        "effort",
        "writer",
        "ticket",
        "id",
        "kind",
        "state",
        "role",
        "size",
        "stage",
        "type",
        "blockers",
        "dependsOn",
        "card",
        "option",
        "letter",
        "status",
        "who",
        "sha",
        "team",
        "procStart",
        "mainSessionId",
        "sessionId",
    ];
    const PLACEHOLDER: &str = "Placeholder text of the same shape as the original";

    /// Whether `text`, one line with its Markdown marker taken off, is a
    /// prefix of the placeholder words repeated.
    fn placeholder_line(line: &str) -> bool {
        let words = line
            .trim_start()
            .trim_start_matches(|c: char| {
                matches!(c, '-' | '*' | '+' | '>' | '#') || c.is_ascii_digit()
            })
            .trim_start_matches('.')
            .trim_start();
        let repeated = format!(
            "{PLACEHOLDER}{}",
            format!(" {}", PLACEHOLDER.to_lowercase()).repeat(80)
        );
        words.is_empty() || repeated.starts_with(words.trim_end_matches('x'))
    }

    fn check(key: &str, text: &str, rel: &Path) {
        let at = format!("{}: {key}: {text}", rel.display());
        if FREE_TEXT.contains(&key) {
            assert!(text.lines().all(placeholder_line), "{at}");
        } else if PATHS.contains(&key) {
            assert!(text.starts_with("/home/u/"), "{at}");
            let base = text.rsplit('/').next().unwrap_or_default();
            if base.starts_with(|c: char| c.is_ascii_digit()) {
                assert!(base.contains("-placeholder"), "{at}");
            }
        } else if URLS.contains(&key) {
            assert!(text.starts_with("https://github.com/o/repo/"), "{at}");
        } else if key == "name" {
            let hex = text.chars().all(|c| c.is_ascii_alphanumeric());
            assert!(hex || text.ends_with("-Placeholder"), "{at}");
        } else {
            assert!(TOKENS.contains(&key), "an unknown key: {at}");
            assert!(
                text.len() <= 64 && !text.contains(char::is_whitespace),
                "{at}"
            );
        }
    }

    fn walk(key: &str, value: &Value, rel: &Path) {
        match value {
            Value::Object(map) => map.iter().for_each(|(k, v)| walk(k, v, rel)),
            Value::Array(items) => items.iter().for_each(|v| walk(key, v, rel)),
            Value::String(text) => check(key, text, rel),
            _ => {}
        }
    }

    let files = fixture_files();
    assert_eq!(
        files
            .keys()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>(),
        [
            "board.json",
            "rooms/02/record.jsonl",
            "rooms/02/sends.jsonl",
            "rooms/03/record.jsonl",
            "rooms/03/sends.jsonl",
            "rooms/04/record.jsonl",
            "rooms/04/sends.jsonl",
            "rooms/05/record.jsonl",
            "rooms/05/sends.jsonl",
            "status/main.jsonl",
        ]
    );
    for (rel, text) in files {
        for line in text.lines() {
            let value: Value = serde_json::from_str(line).expect("a JSON line");
            walk("", &value, &rel);
        }
    }
}

/// Ticket 89's snapshot of ticket 49's output, taken from ticket 49's code
/// before ticket 89 changed how a Legacy effort is read for home: home's
/// Settled rows over the fixture Finished (`EFFORT`) and Abandoned
/// (`UNFINISHED`). JSON; its line breaks fall between tokens. Ticket 23 put
/// each row's `name` and `project` in place of its `title`, nothing else.
const SETTLED_ROWS: &str = r#"
[{"effort":"mod-int-2026-10-07","environment":null,"flags":{"abandoned":null,
"settled":null,"finished":{"at":1791475707000,"url":"https://github.com/o/repo/pull/12"},
"legacy":true},"preview":{"edges":[{"from":"main","to":"decision:01"},{"from":"main",
"to":"decision:02"},{"from":"decision:01","to":"decision:03"},{"from":"decision:02",
"to":"decision:03"},{"from":"decision:01","to":"decision:04"},{"from":"decision:02",
"to":"decision:04"},{"from":"decision:01","to":"decision:05"},{"from":"build:01",
"to":"build:04"},{"from":"build:02","to":"build:04"},{"from":"build:03","to":"build:04"},
{"from":"build:04","to":"build:05"},{"from":"build:05","to":"build:06"},{"from":"build:04",
"to":"build:07"},{"from":"build:05","to":"build:08"},{"from":"build:04","to":"build:09"},
{"from":"build:06","to":"build:09"},{"from":"build:08","to":"build:10"},{"from":"build:01",
"to":"build:11"},{"from":"build:01","to":"build:14"},{"from":"build:02","to":"build:14"},
{"from":"build:03","to":"build:14"},{"from":"build:04","to":"build:14"},{"from":"build:05",
"to":"build:14"},{"from":"build:06","to":"build:14"},{"from":"build:07","to":"build:14"},
{"from":"build:08","to":"build:14"},{"from":"build:09","to":"build:14"},{"from":"build:10",
"to":"build:14"},{"from":"build:11","to":"build:14"},{"from":"build:12","to":"build:14"},
{"from":"build:13","to":"build:14"},{"from":"decision:03","to":"spec"},
{"from":"decision:04","to":"spec"},{"from":"decision:05","to":"spec"},{"from":"spec",
"to":"build:01"},{"from":"spec","to":"build:02"},{"from":"spec","to":"build:03"},
{"from":"spec","to":"build:12"},{"from":"spec","to":"build:13"},{"from":"build:14",
"to":"pr"}],"lanes":["main","research","decisions","spec","stage:1","stage:2","stage:3",
"stage:4","stage:5","stage:6","ship"],"nodes":[{"depth":0,"id":"main","lane":"main",
"phase":"done"},{"depth":1,"id":"decision:01","lane":"research","phase":"done"},{"depth":1,
"id":"decision:02","lane":"decisions","phase":"done"},{"depth":2,"id":"decision:03",
"lane":"decisions","phase":"done"},{"depth":2,"id":"decision:04","lane":"decisions",
"phase":"done"},{"depth":2,"id":"decision:05","lane":"decisions","phase":"done"},{"depth":3,
"id":"spec","lane":"spec","phase":"done"},{"depth":4,"id":"build:01","lane":"stage:1",
"phase":"done"},{"depth":4,"id":"build:02","lane":"stage:1","phase":"done"},{"depth":4,
"id":"build:03","lane":"stage:1","phase":"done"},{"depth":5,"id":"build:04",
"lane":"stage:2","phase":"done"},{"depth":6,"id":"build:05","lane":"stage:3",
"phase":"done"},{"depth":7,"id":"build:06","lane":"stage:4","phase":"done"},{"depth":6,
"id":"build:07","lane":"stage:3","phase":"done"},{"depth":7,"id":"build:08",
"lane":"stage:4","phase":"done"},{"depth":8,"id":"build:09","lane":"stage:5",
"phase":"done"},{"depth":8,"id":"build:10","lane":"stage:5","phase":"done"},{"depth":5,
"id":"build:11","lane":"stage:2","phase":"done"},{"depth":4,"id":"build:12",
"lane":"stage:1","phase":"done"},{"depth":4,"id":"build:13","lane":"stage:1",
"phase":"done"},{"depth":9,"id":"build:14","lane":"stage:6","phase":"done"},{"depth":10,
"id":"pr","lane":"ship","phase":"done"}]},"subtitle":"Placehold","name":"repo · Placehold",
"project":{"id":null,"mark":{"kind":"folder"},"monogram":null,"name":"repo"}},
{"effort":"mod-int-2026-10-08","environment":null,"flags":{"abandoned":{"at":null,
"mainDownSince":null},"settled":null,"finished":null,"legacy":true},
"preview":{"edges":[{"from":"main","to":"decision:01"},{"from":"main","to":"decision:02"},
{"from":"decision:01","to":"decision:03"},{"from":"decision:02","to":"decision:03"},
{"from":"decision:01","to":"decision:04"},{"from":"decision:02","to":"decision:04"},
{"from":"decision:01","to":"decision:05"},{"from":"build:01","to":"build:04"},
{"from":"build:02","to":"build:04"},{"from":"build:03","to":"build:04"},{"from":"build:04",
"to":"build:05"},{"from":"build:05","to":"build:06"},{"from":"build:04","to":"build:07"},
{"from":"build:05","to":"build:08"},{"from":"build:04","to":"build:09"},{"from":"build:06",
"to":"build:09"},{"from":"build:08","to":"build:10"},{"from":"build:01","to":"build:11"},
{"from":"build:01","to":"build:14"},{"from":"build:02","to":"build:14"},{"from":"build:03",
"to":"build:14"},{"from":"build:04","to":"build:14"},{"from":"build:05","to":"build:14"},
{"from":"build:06","to":"build:14"},{"from":"build:07","to":"build:14"},{"from":"build:08",
"to":"build:14"},{"from":"build:09","to":"build:14"},{"from":"build:10","to":"build:14"},
{"from":"build:11","to":"build:14"},{"from":"build:12","to":"build:14"},{"from":"build:13",
"to":"build:14"},{"from":"decision:03","to":"spec"},{"from":"decision:04","to":"spec"},
{"from":"decision:05","to":"spec"},{"from":"spec","to":"build:01"},{"from":"spec",
"to":"build:02"},{"from":"spec","to":"build:03"},{"from":"spec","to":"build:12"},
{"from":"spec","to":"build:13"},{"from":"build:14","to":"pr"}],"lanes":["main","research",
"decisions","spec","stage:1","stage:2","stage:3","stage:4","stage:5","stage:6","ship"],
"nodes":[{"depth":0,"id":"main","lane":"main","phase":"working"},{"depth":1,
"id":"decision:01","lane":"research","phase":"done"},{"depth":1,"id":"decision:02",
"lane":"decisions","phase":"done"},{"depth":2,"id":"decision:03","lane":"decisions",
"phase":"done"},{"depth":2,"id":"decision:04","lane":"decisions","phase":"done"},{"depth":2,
"id":"decision:05","lane":"decisions","phase":"done"},{"depth":3,"id":"spec","lane":"spec",
"phase":"done"},{"depth":4,"id":"build:01","lane":"stage:1","phase":"done"},{"depth":4,
"id":"build:02","lane":"stage:1","phase":"done"},{"depth":4,"id":"build:03",
"lane":"stage:1","phase":"done"},{"depth":5,"id":"build:04","lane":"stage:2",
"phase":"done"},{"depth":6,"id":"build:05","lane":"stage:3","phase":"done"},{"depth":7,
"id":"build:06","lane":"stage:4","phase":"done"},{"depth":6,"id":"build:07",
"lane":"stage:3","phase":"done"},{"depth":7,"id":"build:08","lane":"stage:4",
"phase":"done"},{"depth":8,"id":"build:09","lane":"stage:5","phase":"done"},{"depth":8,
"id":"build:10","lane":"stage:5","phase":"done"},{"depth":5,"id":"build:11",
"lane":"stage:2","phase":"done"},{"depth":4,"id":"build:12","lane":"stage:1",
"phase":"done"},{"depth":4,"id":"build:13","lane":"stage:1","phase":"done"},{"depth":9,
"id":"build:14","lane":"stage:6","phase":"done"},{"depth":10,"id":"pr","lane":"ship",
"phase":"working"}]},"subtitle":"Placehold","name":"repo · Placehold",
"project":{"id":null,"mark":{"kind":"folder"},"monogram":null,"name":"repo"}}]
"#;

/// The same snapshot of each Legacy effort's own view, live and at each
/// moment of [`SCRUBBED`]: the SHA-256 of its JSON (keys sorted), by effort
/// and moment. Each digest moved only by the additive fields and the renames
/// its comment names (tickets 30 and 21 checked the old and new bodies, field
/// by field; ticket 23 checked each new body, `title` put back in place of
/// `name` and `project`, against its old digest).
const VIEW_DIGESTS: [(&str, Option<u64>, &str); 12] = [
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        EFFORT,
        None,
        "492185301ade4283f2fdc7792ff666e1fee24b959b950d6f25a918ea1ed1e240",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    // B34's C1 (ADR 0049) moved this one too: before a room's first write,
    // its ticket's `roomKind` is read from the header's Type line.
    (
        EFFORT,
        Some(OPENED_AT),
        "b30380e0c2ae255ce2167818d5610aa1515e89a3907f4c268c5355a94f5050c8",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    // B34's C1 (ADR 0049) moved this one too: before a room's first write,
    // its ticket's `roomKind` is read from the header's Type line.
    (
        EFFORT,
        Some(OPENED_AT + 3_600_000),
        "be278bf358c8195d14d4bf95d55587c9cced7f4a005320be2363a21fc2f79a0a",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        EFFORT,
        Some(OPENED_AT + 20_000_000),
        "5b84e613bbd0dff0314f9df3366a203b4e3272d0a99b1c9df5b190baae9d0507",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        EFFORT,
        Some(MERGED_AT - 1),
        "292cad3007ffecbbd2422aa9033404bebdeea4fbc6d566e7b1ec997c3bcb869d",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        EFFORT,
        Some(MERGED_AT),
        "14a4dec9517559b59265cdf6ad43b393774b7acc9db10ea930386324f16096bb",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        UNFINISHED,
        None,
        "466e46a3accdcb55f23a1b13b0af97fab25ab8e49b06b2ab9fd6f0603b5e066d",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    // B34's C1 (ADR 0049) moved this one too: before a room's first write,
    // its ticket's `roomKind` is read from the header's Type line.
    (
        UNFINISHED,
        Some(OPENED_AT),
        "19607db7774076eb0204b4d94f77beba9b1d3763d208cfd8e61dadd6b3583f08",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    // B34's C1 (ADR 0049) moved this one too: before a room's first write,
    // its ticket's `roomKind` is read from the header's Type line.
    (
        UNFINISHED,
        Some(OPENED_AT + 3_600_000),
        "6d8cd2b3e20a9c7bac0a62c04f095f9fe1543ce0e393883948f1366b676d4b9e",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        UNFINISHED,
        Some(OPENED_AT + 20_000_000),
        "e8e696d1c8566c8f0e9546b5fc662172361882cfa7b536644732ca811eb9ae7d",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        UNFINISHED,
        Some(MERGED_AT - 1),
        "dc99a6dcef0fc46d5c69da1095f898f48a08166f8ef71fa915b19f21342c4f3e",
    ),
    // B18's `typeBadge`, `roomKind`, `lastWorker`, `lead`, B19's `outstanding`,
    // B21's renames (`archived` to `settled`, `archiveOffered` to
    // `settleOffered`) and B23's `title` given way to `name` and `project`
    // moved this one.
    (
        UNFINISHED,
        Some(MERGED_AT),
        "8139e15885146f293d5ebb8fc3bbf0e1c5dcf8769ac49e5cbf30cd6d88f07ab0",
    ),
];

/// The moments the snapshot scrubs each Legacy effort to: its open, an hour
/// in, mid-build, just before its merge and at it.
const SCRUBBED: [Option<u64>; 6] = [
    None,
    Some(OPENED_AT),
    Some(OPENED_AT + 3_600_000),
    Some(OPENED_AT + 20_000_000),
    Some(MERGED_AT - 1),
    Some(MERGED_AT),
];

/// The SHA-256 of a response's JSON, keys sorted, in hex.
fn digest(body: &Value) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(body.to_string().as_bytes());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_legacy_row_and_view_is_unchanged_from_ticket_49() {
    // Ticket 89: a Legacy effort's Settled row is read without replaying its
    // journals, and the responses do not change.
    let l = Legacy::new();
    l.place(UNFINISHED, false);
    l.w.open(&[]);
    let want: Value = serde_json::from_str(SETTLED_ROWS).expect("the snapshot");
    let home = l.get("/api/home");
    assert_eq!(home["settled"], want, "{}", home["settled"]);
    // Asked again, from what the first answer kept, it is the same.
    assert_eq!(l.get("/api/home")["settled"], want);

    let mut got = Vec::new();
    for effort in [EFFORT, UNFINISHED] {
        for at in SCRUBBED {
            got.push((effort, at, digest(&l.w.model(effort, at))));
        }
    }
    let want: Vec<(&str, Option<u64>, String)> = VIEW_DIGESTS
        .iter()
        .map(|(effort, at, hash)| (*effort, *at, (*hash).to_owned()))
        .collect();
    assert_eq!(got, want);
}

/// Home needs the last write for the Settled shelf's order. Replaying all the earlier
/// ticket headers for the Scrubber made a single cold row quadratic.
#[test]
fn home_handles_thousands_of_ticket_writes_in_one_legacy_effort() {
    use agent_flow_schema::model::ModelNode;
    use agent_flow_schema::vocab::{EffortId, EpochMs};

    let l = Legacy { w: World::new() };
    let dir = l.efforts().join(EFFORT).join("status");
    std::fs::create_dir_all(&dir).expect("the Legacy status folder");
    let line = |at, op| {
        let write = json!({"v": 1, "at": at, "effort": EFFORT, "writer": "main", "op": op});
        format!("{write}\n")
    };
    let mut journal = line(
        1,
        json!({"verb": "open", "repoRoot": "/r", "scratchDir": "/r/s"}),
    );
    for at in 2..=7000 {
        journal.push_str(&line(
            at,
            json!({
                "verb": "ticket", "path": "/r/t.md", "id": "build:01",
                "title": format!("Update {at}"), "type": null, "blockers": []
            }),
        ));
    }
    std::fs::write(dir.join("main.jsonl"), journal).expect("the Legacy journal");

    let started = Instant::now();
    let home = l.get("/api/home");
    let took = started.elapsed();
    eprintln!("cold home with 7000 writes took {took:?}");
    assert!(took < Duration::from_secs(5), "home took {took:?}");
    let row = &home["settled"][0];
    assert_eq!(row["effort"], EFFORT);
    assert_eq!(row["flags"]["legacy"], true);
    assert!(
        row["preview"]["nodes"]
            .as_array()
            .expect("preview nodes")
            .iter()
            .any(|node| node["id"] == "build:01")
    );

    // The HTTP preview omits titles and moments. Check the public Settled
    // row for this same journal without opening the full Scrubber.
    let id = EffortId::try_from(EFFORT).expect("effort id");
    let model = agent_flow_store::legacy::settled_row(&l.w.instance(), &id)
        .expect("a Settled row")
        .expect("a readable effort");
    assert!(
        model
            .nodes
            .iter()
            .any(|n| matches!(n, ModelNode::Ticket(t) if t.title.as_str() == "Update 7000"))
    );
    assert_eq!(model.moments.last().expect("last moment").at, EpochMs(7000));
}

/// How many Legacy efforts the home test lists: matt-board kept 62.
#[cfg(target_os = "linux")]
const MANY: usize = 60;

/// The budget for home's first answer over [`MANY`] Legacy efforts, each
/// read once: generous, since the box may run at a load of 40 to 60 (before
/// ticket 89 matt-board's 62 efforts took home past 30 s). The proof that
/// no journal is read again is counted, not timed ([`bytes_read`]).
#[cfg(target_os = "linux")]
const HOME_BUDGET: Duration = Duration::from_secs(20);

/// Every byte the daemon has read so far, from any file or socket
/// (`rchar` in `/proc/<pid>/io`): a request reads about the same count
/// each time (its own files, a socket's frames), so a journal read again
/// shows as its length over that.
#[cfg(target_os = "linux")]
fn bytes_read(l: &Legacy) -> u64 {
    let io = std::fs::read_to_string(format!("/proc/{}/io", l.w.daemon.pid()))
        .expect("the daemon's I/O counts");
    io.lines()
        .find_map(|line| line.strip_prefix("rchar:"))
        .and_then(|count| count.trim().parse().ok())
        .expect("its rchar")
}

/// What `request` made the daemon read, in bytes, and its answer.
#[cfg(target_os = "linux")]
fn reading<T>(l: &Legacy, request: impl FnOnce(&Legacy) -> T) -> (u64, T) {
    let before = bytes_read(l);
    let answer = request(l);
    (bytes_read(l) - before, answer)
}

/// The length of the file at `path`.
#[cfg(target_os = "linux")]
fn len(path: &Path) -> u64 {
    std::fs::metadata(path).expect("the file").len()
}

#[cfg(target_os = "linux")] // /proc: the daemon's own counts
#[test]
fn home_reads_each_legacy_journal_once_in_the_daemons_life() {
    // Ticket 89 (RS-8): a Settled or Legacy effort is read only when it is
    // opened; its Settled row is kept from its first read, by its files'
    // stamps.
    let l = Legacy::new();
    for n in 1..MANY {
        l.place(&format!("legacy-{n:02}-2026-10-07"), n % 2 == 0);
    }
    l.w.open(&[]);
    let started = Instant::now();
    let (first_read, first) = reading(&l, |l| l.get("/api/home"));
    let took = started.elapsed();
    assert!(took < HOME_BUDGET, "home took {took:?}");
    assert_eq!(first["settled"].as_array().map(Vec::len), Some(MANY));
    assert_eq!(first["broken"], json!([]));
    let journal = len(&l.efforts().join(EFFORT).join("status/main.jsonl"));
    assert!(first_read > journal * MANY as u64, "{first_read}");

    // Home again answers the same, and reads less than one Legacy journal.
    let (again_read, again) = reading(&l, |l| l.get("/api/home"));
    for list in ["settled", "broken", "efforts"] {
        assert_eq!(again[list], first[list], "{list}");
    }
    assert!(
        again_read < journal,
        "{again_read} bytes read, a journal is {journal}"
    );
    let (third_read, _) = reading(&l, |l| l.get("/api/home"));
    assert!(third_read < journal, "{third_read}");

    // Opened, a Legacy effort reads whole.
    let (opened_read, model) = reading(&l, |l| l.w.model(EFFORT, None));
    assert_eq!(ticket_ids(&model).len(), 19);
    assert!(opened_read > journal, "{opened_read}");

    // A file changed is read again: without its board file, it is Abandoned.
    std::fs::remove_file(l.efforts().join(EFFORT).join("board.json")).expect("removed");
    let changed = l.get("/api/home");
    let row = changed["settled"]
        .as_array()
        .expect("settled")
        .iter()
        .find(|row| row["effort"] == EFFORT)
        .expect("its row");
    assert_eq!(row["flags"]["finished"], Value::Null);
    assert_eq!(row["flags"]["legacy"], true);
}

/// A year, in milliseconds: the ETA test's Legacy efforts are placed this
/// much earlier, so that they finished before the test clock's `T0`.
#[cfg(target_os = "linux")]
const YEAR: u64 = 365 * 24 * 3_600_000;

#[cfg(target_os = "linux")] // /proc: the daemon's own counts
#[test]
fn a_live_etas_history_reads_each_finished_journal_once() {
    // Ticket 89: the ETA's history of finished Legacy efforts comes from
    // what the daemon kept of them, until their files change.
    let l = Legacy { w: World::new() };
    for n in 1..=3 {
        l.place_earlier(&format!("eta-{n}-2025-10-07"), true, YEAR);
    }
    let files = l.w.place("32-agent-marks");
    let ours = l.w.open(&[]);
    l.w.record(&ours, "main", &["ticket", &files["issues/01-storage.md"]]);
    let eta = |l: &Legacy| l.w.model(&ours, None)["eta"]["text"].clone();
    let (first_read, learned) = reading(&l, eta);
    let text = learned.as_str().expect("an ETA");
    assert!(!text.contains("not enough history yet"), "{text}");

    // Again: the same ETA, and none of the three journals read.
    let journal = len(&l.efforts().join("eta-1-2025-10-07/status/main.jsonl"));
    let (again_read, again) = reading(&l, eta);
    assert_eq!(again, learned);
    assert!(
        again_read + 3 * journal <= first_read,
        "{again_read} vs {first_read}"
    );
    let (third_read, _) = reading(&l, eta);
    assert!(
        third_read + 3 * journal <= first_read,
        "{third_read} vs {first_read}"
    );

    // Their board files gone, no Legacy effort finished: none teaches.
    for n in 1..=3 {
        let board = l.efforts().join(format!("eta-{n}-2025-10-07/board.json"));
        std::fs::remove_file(board).expect("removed");
    }
    let unlearned = eta(&l);
    let text = unlearned.as_str().expect("an ETA");
    assert!(text.contains("not enough history yet"), "{text}");
}

#[cfg(target_os = "linux")] // /proc: the daemon's own counts
#[test]
fn a_live_etas_history_reads_each_finished_effort_of_ours_once() {
    // Ticket 89: the ETA's history of this agent-flow's finished efforts is
    // kept from their first read, until their files change; only the PR
    // fact, which says whether one finished, is read on each compile.
    const MIN: u64 = 60_000;
    let l = Legacy { w: World::new() };
    let rate = crate::eta::load(&l.w.fixture, "rate.jsonl", "rate-2025-12-12", 0);
    let instance = l.w.fixture.instance();
    let pr = instance.pr_fact(rate.as_str()).expect("the PR fact's path");
    let merged =
        json!({"merged": {"at": T0 + 40 * MIN, "url": "https://github.com/b/rate/pull/1"}});
    std::fs::write(&pr, merged.to_string()).expect("the merged fact");
    let fresh = crate::eta::load(&l.w.fixture, "fresh.jsonl", "fresh-2025-12-12", 60 * MIN);
    let eta = |l: &Legacy| l.w.model(fresh.as_str(), None)["eta"]["text"].clone();
    let (first_read, learned) = reading(&l, eta);
    let text = learned.as_str().expect("an ETA");
    assert!(!text.contains("not enough history yet"), "{text}");

    // Again: the same ETA, and its Record not read.
    let journal_path = instance.status_journal(rate.as_str()).expect("its Record");
    let journal = len(&journal_path);
    let (again_read, again) = reading(&l, eta);
    assert_eq!(again, learned);
    assert!(
        again_read + journal <= first_read,
        "{again_read} vs {first_read}"
    );

    // Its Record touched (its bytes unchanged): read again, once.
    let touched = std::process::Command::new("touch")
        .arg(&journal_path)
        .status()
        .expect("touch runs");
    assert!(touched.success(), "touch {}", journal_path.display());
    let (touched_read, after) = reading(&l, eta);
    assert_eq!(after, learned);
    assert!(
        touched_read > again_read + journal / 2,
        "{touched_read} vs {again_read}"
    );
    let (third_read, _) = reading(&l, eta);
    assert!(
        third_read + journal / 2 < touched_read,
        "{third_read} vs {touched_read}"
    );

    // Its PR fact gone, it never finished: it teaches nothing.
    std::fs::remove_file(&pr).expect("removed");
    let unlearned = eta(&l);
    let text = unlearned.as_str().expect("an ETA");
    assert!(text.contains("not enough history yet"), "{text}");
}

/// A matt-board folder no read may open: its main Record is a pipe no one
/// writes, so a read of it would wait forever. Its board file says it
/// merged, so the ETA's history would read it too.
fn place_pipe(l: &Legacy, id: &str) {
    let path = l.efforts().join(id).join("status/main.jsonl");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::copy(
        l.efforts().join(EFFORT).join("board.json"),
        l.efforts().join(id).join("board.json"),
    )
    .expect("the board file");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "mkfifo {}", path.display());
}

#[test]
fn whoami_and_ask_open_no_legacy_journal() {
    // Ticket 89: a Legacy effort has no live thread, so `whoami` and `ask`
    // never read one; one broken matt-board folder leaves every other
    // thread's answer as it was.
    let l = Legacy::new();
    place_pipe(&l, "piped-2026-10-02");
    let garbled = l.efforts().join("garbled-2026-10-01/status/main.jsonl");
    std::fs::create_dir_all(garbled.parent().expect("a folder")).expect("the folder");
    std::fs::write(&garbled, "not json\n").expect("the Record");
    let ours = l.w.open(&[]);

    let who = l.w.run_from(Some(MAIN_THREAD), &["whoami"], None);
    assert_eq!((who.code, who.err.as_slice()), (0, &[][..]), "{who:?}");
    assert_eq!(
        who.out[..2],
        ["role: main".to_owned(), format!("effort: {ours}")]
    );

    let nobody = l.w.run_from(Some("t-nobody"), &["whoami"], None);
    assert_eq!(
        (nobody.code, nobody.err.as_slice()),
        (
            1,
            &["agent-flow whoami: thread t-nobody is no effort's main, room, Orch, lane or Reviewer".to_owned()][..]
        ),
        "{nobody:?}"
    );

    let pending = l.w.run_from(Some(MAIN_THREAD), &["ask", "pending"], None);
    assert_eq!(
        (pending.code, pending.out.as_slice(), pending.err.as_slice()),
        (0, &["nothing pending".to_owned()][..], &[][..]),
        "{pending:?}"
    );
}

#[test]
fn a_pipe_in_a_legacy_folder_breaks_it_and_holds_up_no_read() {
    // Ticket 89 (RS-7, RS-8): a read that would never return is never made:
    // a Legacy folder whose Record, Send log or board file is a pipe is
    // broken, and home, the ETA and whoami answer, again and again.
    let l = Legacy::new();
    let pipes = [
        ("piped-main-2026-10-02", "status/main.jsonl"),
        ("piped-board-2026-10-02", "board.json"),
        ("piped-record-2026-10-02", "rooms/02/record.jsonl"),
        ("piped-sends-2026-10-02", "rooms/02/sends.jsonl"),
    ];
    for (id, rel) in pipes {
        l.place(id, true);
        let path = l.efforts().join(id).join(rel);
        std::fs::remove_file(&path).ok();
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .expect("mkfifo runs");
        assert!(made.success(), "mkfifo {}", path.display());
    }
    let files = l.w.place("32-agent-marks");
    let ours = l.w.open(&[]);
    l.w.record(&ours, "main", &["ticket", &files["issues/01-storage.md"]]);
    for _ in 0..2 {
        let home = l.get("/api/home");
        let broken = home["broken"].as_array().expect("broken");
        for (id, rel) in pipes {
            let row = broken
                .iter()
                .find(|row| row["effort"] == id)
                .unwrap_or_else(|| panic!("{id} is not broken: {home}"));
            let error = row["error"].as_str().expect("why");
            assert!(
                error.ends_with(&format!("{rel} is not a regular file")),
                "{error}"
            );
        }
        let settled = home["settled"].as_array().expect("settled");
        assert!(settled.iter().any(|row| row["effort"] == EFFORT), "{home}");
        assert!(l.w.model(&ours, None)["eta"]["text"].is_string());
        let who = l.w.run_from(Some(MAIN_THREAD), &["whoami"], None);
        assert_eq!((who.code, who.err.as_slice()), (0, &[][..]), "{who:?}");
    }
}

#[test]
fn a_board_file_replaced_with_its_length_and_time_is_read_again() {
    // Ticket 89: a kept read is keyed on each file's inode and change time
    // too, so a replace that keeps the length and the modification time
    // (`cp -p`, `rsync -t`, `mv`) is seen.
    let l = Legacy::new();
    let row = |l: &Legacy| {
        let home = l.get("/api/home");
        home["settled"]
            .as_array()
            .expect("settled")
            .iter()
            .find(|row| row["effort"] == EFFORT)
            .cloned()
            .unwrap_or_else(|| panic!("no row: {home}"))
    };
    assert_ne!(row(&l)["flags"]["finished"], Value::Null);

    let board = l.efforts().join(EFFORT).join("board.json");
    let text = std::fs::read_to_string(&board).expect("the board file");
    let unmerged = text.replacen("\"merged\"", "\"mergeX\"", 1);
    assert_eq!(unmerged.len(), text.len());
    let modified = std::fs::metadata(&board)
        .and_then(|meta| meta.modified())
        .expect("its time");
    let staged = board.with_extension("json.new");
    std::fs::write(&staged, unmerged).expect("the new board file");
    std::fs::File::options()
        .write(true)
        .open(&staged)
        .and_then(|file| file.set_modified(modified))
        .expect("its time kept");
    std::fs::rename(&staged, &board).expect("replaced");
    assert_eq!(
        std::fs::metadata(&board)
            .and_then(|meta| meta.modified())
            .ok(),
        Some(modified)
    );

    let again = row(&l);
    assert_eq!(again["flags"]["finished"], Value::Null, "{again}");
    assert_eq!(again["flags"]["legacy"], true);
}

/// How many Legacy efforts the memory test lists: matt-board kept 62.
#[cfg(target_os = "linux")]
const MATT_BOARDS: usize = 62;

/// RS-9's budget for the memory the daemon allocates (`RssAnon`; ADR 0034's
/// amendment of 2026-12-18).
#[cfg(target_os = "linux")]
const RS9_BUDGET_KB: u64 = 20 * 1024;

/// What 62 Legacy efforts may add to the memory the daemon allocates, home
/// and a live ETA read: RS-9's 20 MB less what the release daemon allocates
/// at rest, about 1 MB. Measured on 2026-12-18 in a release build: 1.2 MB
/// at rest, 1.0 MB added by the first fill (`VmRSS`, which this case
/// asserted before, read 10.5 MB of growth on 2026-12-13, most of it the
/// binary's pages that home and the ETA read in).
#[cfg(target_os = "linux")]
const LEGACY_GROWTH_KB: u64 = 19 * 1024;

/// What [`REPEATS`] more rounds of home and the ETA may add to what the
/// daemon keeps ([`kept_kb`]), after one warm-up round: nothing is read or
/// kept again.
#[cfg(target_os = "linux")]
const REPEAT_GROWTH_KB: u64 = 512;

/// The rounds the repeat check runs after the warm-up round.
#[cfg(target_os = "linux")]
const REPEATS: usize = 12;

/// How many passes of `effort` the daemon's watchdog has finished: its
/// `watchdog: passed` debug line (ticket 62).
#[cfg(target_os = "linux")]
fn watchdog_passes(l: &Legacy, effort: &str) -> usize {
    let effort = format!("effort={effort} ");
    l.w.daemon
        .stderr()
        .lines()
        .filter(|line| line.contains("watchdog: passed") && line.contains(&effort))
        .count()
}

/// One of the daemon's memory counts now, in kB: the `field` of its
/// `/proc/<pid>/status` (`RssAnon:`, the memory it allocates; `VmRSS:`, its
/// resident set, the binary's pages included).
#[cfg(target_os = "linux")]
fn status_kb(l: &Legacy, field: &str) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", l.w.daemon.pid()))
        .expect("the daemon's status");
    status
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or_else(|| panic!("its {field}"))
}

/// The memory the daemon allocates now, in kB (`RssAnon`): what RS-9 holds.
#[cfg(target_os = "linux")]
fn anon_kb(l: &Legacy) -> u64 {
    status_kb(l, "RssAnon:")
}

/// What the daemon keeps now, in kB: the memory it allocates, its threads'
/// stacks left out. Each of its threads grows its stack once, by about 250 kB
/// in a debug build, at the first request it serves, and nothing says which
/// round that is: two in one run of rounds read as 0.5 MB kept (ticket 66).
/// Linux maps a thread's stack with no huge pages (`nh`, since 6.7), as
/// nothing else the daemon maps; an older one counts the stacks here.
#[cfg(target_os = "linux")]
fn kept_kb(l: &Legacy) -> u64 {
    let maps = std::fs::read_to_string(format!("/proc/{}/smaps", l.w.daemon.pid()))
        .expect("the daemon's mappings");
    let mut kept = 0;
    let mut anonymous = 0;
    // A mapping's `VmFlags` come last, after its counts.
    for line in maps.lines() {
        if let Some(count) = line.strip_prefix("Anonymous:") {
            let count = count.trim().trim_end_matches("kB").trim();
            anonymous = count.parse::<u64>().expect("a count in kB");
        } else if let Some(flags) = line.strip_prefix("VmFlags:")
            && !flags.split_whitespace().any(|flag| flag == "nh")
        {
            kept += anonymous;
        }
    }
    kept
}

/// How many threads the daemon runs now.
#[cfg(target_os = "linux")]
fn threads(l: &Legacy) -> usize {
    std::fs::read_dir(format!("/proc/{}/task", l.w.daemon.pid()))
        .expect("the daemon's threads")
        .count()
}

/// The most threads the daemon may run: the one that runs it, the state
/// watcher's, and its blocking pool's. [`kept_kb`] leaves the stacks out, so
/// a thread that never ends shows only here (ticket 66).
#[cfg(target_os = "linux")]
const MAX_THREADS: usize = 2 + agent_flow_daemon::MAX_BLOCKING_THREADS;

/// The variable that caps glibc's malloc arenas (ticket 94; the daemon verb,
/// `src/verbs/daemon.rs`, names it too).
#[cfg(target_os = "linux")]
const ARENA_VAR: &str = "MALLOC_ARENA_MAX";

/// The cap the daemon runs with: one arena.
#[cfg(target_os = "linux")]
const ARENA_MAX: &str = "1";

#[cfg(target_os = "linux")] // /proc: the daemon's own environment
#[test]
fn the_daemon_runs_with_one_malloc_arena() {
    // Ticket 94 (RS-9): started without the cap, the daemon runs itself again
    // with it, so its blocking threads share one arena and the memory case
    // below stays flat over its repeat rounds.
    let l = Legacy {
        w: World::with(Fixture::builder()),
    };
    assert!(
        !l.w.fixture.env().contains_key(ARENA_VAR),
        "the fixture starts the daemon without {ARENA_VAR}"
    );
    let environ = std::fs::read(format!("/proc/{}/environ", l.w.daemon.pid()))
        .expect("the daemon's environment");
    let named: Vec<String> = environ
        .split(|byte| *byte == 0)
        .map(|entry| String::from_utf8_lossy(entry).into_owned())
        .filter(|entry| entry.starts_with(&format!("{ARENA_VAR}=")))
        .collect();
    assert_eq!(named, [format!("{ARENA_VAR}={ARENA_MAX}")]);
}

#[cfg(target_os = "linux")] // /proc: the daemon's own counts
#[test]
fn sixty_two_legacy_efforts_fit_the_daemons_memory_budget() {
    // Ticket 89 (RS-9): what the daemon keeps of a Legacy effort is its
    // Settled row and what the ETA learns from it, never its Records. In a
    // release build the memory the whole daemon allocates stays under RS-9's
    // 20 MB.
    let l = Legacy {
        w: World::with(Fixture::builder().env(
            agent_flow_daemon::LOG_VAR,
            "info,agent_flow_daemon::watchdog=debug",
        )),
    };
    let at_rest = anon_kb(&l);
    for n in 0..MATT_BOARDS {
        l.place_earlier(&format!("legacy-{n:02}-2025-10-07"), true, YEAR);
    }
    let files = l.w.place("32-agent-marks");
    let ours = l.w.open(&[]);
    l.w.record(&ours, "main", &["ticket", &files["issues/01-storage.md"]]);
    // Settled: the watchdog's passes of `ours` have finished, so its compile
    // of it (ticket 62) is no part of the rounds measured below. The passes
    // go in the order they were asked, so they are behind once an effort
    // opened after the last write is passed.
    let last = l.w.open(&[]);
    l.w.daemon
        .wait_for("the watchdog's last pass", ARRIVAL, |_| {
            watchdog_passes(&l, &last) > 0
        });
    let settled = anon_kb(&l);
    let home = l.get("/api/home");
    assert_eq!(home["settled"].as_array().map(Vec::len), Some(MATT_BOARDS));
    let text = l.w.model(&ours, None)["eta"]["text"].clone();
    assert!(
        !text
            .as_str()
            .expect("an ETA")
            .contains("not enough history yet"),
        "{text}"
    );
    let read = anon_kb(&l);
    assert!(
        read.saturating_sub(at_rest) < LEGACY_GROWTH_KB,
        "{at_rest} kB at rest, {read} kB after home and the ETA"
    );
    let round = |l: &Legacy| {
        l.get("/api/home");
        l.w.model(&ours, None);
    };
    // One warm-up round: a second request's one-time allocator cost (since
    // ticket 52's facts serve, about 3.4 MB in a debug build) is counted
    // against the budget below, never as growth.
    round(&l);
    let warm = anon_kb(&l);
    if !cfg!(debug_assertions) {
        assert!(warm < RS9_BUDGET_KB, "{warm} kB after the warm-up round");
    }
    let warm_kept = kept_kb(&l);
    for _ in 0..REPEATS {
        round(&l);
    }
    let again = anon_kb(&l);
    let kept = kept_kb(&l);
    assert!(
        kept < warm_kept + REPEAT_GROWTH_KB,
        "{warm_kept} kB kept after the warm-up round, {kept} kB after {REPEATS} more \
         ({warm} kB and {again} kB with the threads' stacks)"
    );
    let threads = threads(&l);
    assert!(
        threads <= MAX_THREADS,
        "{threads} threads after {REPEATS} more rounds, not {MAX_THREADS} at most"
    );
    if !cfg!(debug_assertions) {
        assert!(again < RS9_BUDGET_KB, "{again} kB");
    }
    eprintln!(
        "RssAnon kB: at rest {at_rest}, settled {settled}, first fill {read}, after the \
         warm-up {warm}, after {REPEATS} more {again}; VmRSS kB now {}",
        status_kb(&l, "VmRSS:")
    );
}
