//! Re-validation on read (ticket 45; OP-8, ADR 0002), through the binary
//! and the `effort` and `room` routes: agent-flow re-validates every journal
//! line it reads. A malformed line, a recorded ticket header that fails
//! re-validation, or a write at a schema version newer than this agent-flow
//! becomes a broken node, Card or room carrying its error, and everything
//! else is served. A matt-board line (at `MATT_BOARD_VERSION`) is served
//! upgraded through `UPGRADERS`. agent-flow never rewrites a journal.
//!
//! The bad lines are persisted-source fixtures: the command would refuse
//! every one of them, so they are written straight into the journals the
//! command wrote. Room Records cannot be written through the binary yet (the
//! `room` verb is ticket 46's), so every room line, good or bad, is written
//! straight into `Instance::room_journal`. The fixture tickets are
//! `fixtures/records/06-revalidate/`.
//!
//! Ported from matt-board's `test/seam1/06-revalidate.test.ts`. Its
//! describe "the synthetic prior version's upgrader is test-only" is not
//! ported: agent-flow has no synthetic prior version and no test-only
//! upgrader (`UPGRADERS` holds only matt-board's 1 → 2), so the prior version
//! here is matt-board's own, read through that upgrader in every mode.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_schema::version::{CURRENT_VERSION, MATT_BOARD_VERSION};
use serde_json::{Value, json};

use crate::status_record::{World, edges, lines, node};
use crate::support::clock::T0;

/// The persisted lines' stamps: after every command write.
const P: u64 = T0 + 100_000;

/// A version newer than this agent-flow reads (as after a rollback).
const FUTURE: u32 = CURRENT_VERSION + 1;

/// Room 01's thread: every room line carries the address `create` stamped.
const ROOM_THREAD: &str = "t-room-01";

/// The line a future-version write breaks with.
fn newer() -> String {
    format!(
        "written by a newer agent-flow: schema version {FUTURE}, and this one reads up to version {CURRENT_VERSION}"
    )
}

/// One write at the current version.
fn write(effort: &str, at: u64, writer: &str, op: Value) -> Value {
    json!({ "v": CURRENT_VERSION, "at": at, "effort": effort, "writer": writer, "op": op })
}

/// `line` at another schema version.
fn at_version(mut line: Value, v: u32) -> Value {
    line["v"] = json!(v);
    line
}

/// Appends each line, then a newline, to the journal at `path`, making its
/// folders.
fn append(path: &Path, lines: &[String]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("the journal");
    for line in lines {
        writeln!(file, "{line}").expect("the line");
    }
}

/// A room's journal in `effort`.
fn room_journal(w: &World, effort: &str, room: &str) -> PathBuf {
    w.instance()
        .room_journal(effort, room)
        .expect("a journal path")
}

/// The address every room 01 line carries.
fn room_address() -> Value {
    json!({ "harness": "claude-t3", "threadId": ROOM_THREAD })
}

/// A room's `create`, as the room verb would write it.
fn room_create(w: &World, room: &str, name: &str) -> Value {
    json!({
        "verb": "create",
        "address": room_address(),
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "ticket": format!("decision:{room}"),
        "name": name,
        "kind": "grilling",
        "resolvedPath": w.repo.join(format!("ROOM-{room}-RESOLVED.md")).display().to_string(),
    })
}

/// A room's `patch`, from room 01's thread.
fn room_patch(patch: Value) -> Value {
    json!({ "verb": "patch", "address": room_address(), "patch": patch })
}

/// The `room` route's view; asserts a 200.
fn room_view(w: &World, effort: &str, room: &str) -> Value {
    let path = format!("/api/efforts/{effort}/rooms/{room}");
    let answer = w.fixture.http().get(&path, &[]);
    assert_eq!(answer.status, 200, "{path}: {answer:?}");
    answer.body
}

/// A Card view's id: a Card's own, or a broken Card's.
fn card_id(view: &Value) -> String {
    let id = match view["kind"].as_str() {
        Some("card") => &view["card"]["id"],
        _ => &view["id"],
    };
    id.as_str().unwrap_or_default().to_owned()
}

/// The room view's Card `id`.
fn card<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["record"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|c| card_id(c) == id)
        .unwrap_or_else(|| panic!("no Card {id} in {}", view["record"]))
}

/// The model's room `room`, when it has one.
fn room_of<'a>(model: &'a Value, room: &str) -> Option<&'a Value> {
    model["rooms"]
        .as_array()
        .expect("rooms")
        .iter()
        .find(|r| r["room"] == room)
}

/// A broken mark's error, or "" when there is none.
fn error(broken: &Value) -> &str {
    broken["error"].as_str().unwrap_or_default()
}

/// Whether the model's broken list holds a line saying `part`.
fn listed(model: &Value, part: &str) -> bool {
    model["broken"]
        .as_array()
        .expect("broken")
        .iter()
        .any(|b| error(b).contains(part))
}

/// Whether the model's moments hold one at `at` by `writer`.
fn has_moment(model: &Value, at: u64, writer: &str) -> bool {
    model["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .any(|m| m["at"] == at && m["writer"] == writer)
}

/// The daemon stopped and started again on the same fixture.
fn restart(w: World) -> World {
    let World {
        fixture,
        daemon,
        repo,
    } = w;
    daemon.stop(Duration::from_secs(5));
    let daemon = fixture.daemon();
    World {
        fixture,
        daemon,
        repo,
    }
}

/// Whether every file of `before` is unchanged or only appended to in
/// `after`, and no file was removed.
fn only_appended(before: &BTreeMap<PathBuf, Vec<u8>>, after: &BTreeMap<PathBuf, Vec<u8>>) -> bool {
    before
        .iter()
        .all(|(path, bytes)| after.get(path).is_some_and(|now| now.starts_with(bytes)))
}

// ---------------------------------------------------------------------------
// The persisted effort

/// An effort the command wrote, with bad lines persisted after it.
struct Persisted {
    w: World,
    effort: String,
    /// Every file under the efforts directory right after the bad lines
    /// were persisted.
    persisted: BTreeMap<PathBuf, Vec<u8>>,
}

/// The effort of matt-board's `beforeAll`: four decision tickets, B1 in
/// alpha's Group and delegated, room 01 waiting with two Cards; then the
/// bad lines, each commented with its line number.
fn persisted() -> Persisted {
    let w = World::new();
    let files = w.place("06-revalidate");
    let effort = w.open(&[]);
    let file = |name: &str| files[name].clone();
    let writes: Vec<(&str, Vec<String>)> = vec![
        ("main", vec!["ticket".into(), file("issues/01-storage.md")]),
        ("main", vec!["ticket".into(), file("issues/02-api.md")]),
        ("main", vec!["ticket".into(), file("issues/03-rollout.md")]),
        ("main", vec!["ticket".into(), file("issues/05-naming.md")]),
        ("orch:alpha", vec!["group".into(), "Ledger".into()]),
        (
            "main",
            vec![
                "ticket".into(),
                file("build-issues/01-ledger-store.md"),
                "--group".into(),
                "alpha".into(),
            ],
        ),
        ("main", vec!["delegate".into(), "B1".into(), "alpha".into()]),
    ];
    for (k, (writer, args)) in writes.iter().enumerate() {
        w.clock().set(T0 + 1000 * (k as u64 + 1));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        w.record(&effort, writer, &args);
    }
    // Room 01, written as its room would: create, then waiting with two Cards.
    let room01 = room_journal(&w, &effort, "01");
    append(
        &room01,
        &[
            write(&effort, T0 + 10_000, "room:01", room_create(&w, "01", "Room-01-Storage")).to_string(),
            write(
                &effort,
                T0 + 11_000,
                "room:01",
                room_patch(json!({
                    "status": "waiting",
                    "cards": [
                        { "id": "1.1", "round": 1, "title": "Where does it live?", "body": "Pick one." },
                        { "id": "1.2", "round": 1, "title": "How big does it get?" },
                    ],
                })),
            )
            .to_string(),
        ],
    );
    // A matt-board line: v 1, and the Mod-era address its room patches carried.
    let matt_board = |line: Value| at_version(line, MATT_BOARD_VERSION);

    // main's Status Record holds 7 lines so far (open, four tickets, B1, its delegation).
    append(
        &w.journal(&effort),
        &[
            // line 8: belongs to no ticket
            "{ not json".to_owned(),
            // line 9
            write(
                &effort,
                P + 1,
                "main",
                json!({ "verb": "state", "ticket": "decision:02", "state": "bogus" }),
            )
            .to_string(),
            // line 10: a header for a ticket no valid line records (its path is relative)
            write(
                &effort,
                P + 2,
                "main",
                json!({ "verb": "ticket", "id": "decision:04", "path": "issues/04-migration.md",
                        "title": "Migration", "type": "grilling", "blockers": [] }),
            )
            .to_string(),
            // line 11: a re-recorded header that fails (a ticket never blocks itself)
            write(
                &effort,
                P + 3,
                "main",
                json!({ "verb": "ticket", "id": "decision:03", "path": file("issues/03-rollout.md"),
                        "title": "Rollout", "type": "grilling", "blockers": ["decision:03"] }),
            )
            .to_string(),
            // line 12: matt-board's version, served upgraded
            matt_board(write(
                &effort,
                P + 4,
                "main",
                json!({ "verb": "next", "line": "pick up the ledger" }),
            ))
            .to_string(),
            // line 13: a newer agent-flow's
            at_version(
                write(
                    &effort,
                    P + 5,
                    "main",
                    json!({ "verb": "state", "ticket": "decision:05", "state": "working" }),
                ),
                FUTURE,
            )
            .to_string(),
        ],
    );
    // alpha's holds 1 line (its group).
    append(
        &w.orch_journal(&effort, "alpha"),
        &[
            // line 2
            matt_board(write(
                &effort,
                P + 6,
                "orch:alpha",
                json!({ "verb": "next", "line": "store first" }),
            ))
            .to_string(),
            // line 3
            write(
                &effort,
                P + 7,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:01", "state": "bogus" }),
            )
            .to_string(),
            // line 4: heals B1
            write(
                &effort,
                P + 14,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
            )
            .to_string(),
        ],
    );
    // room 01's holds 2 lines (create, patch).
    let mod_era_address = json!({
        "profileDir": "/home/someone/.claude", "mainSessionId": "11111111-2222-3333-4444-555555555555",
        "team": "ledger", "pid": 4242, "procStart": 99,
    });
    append(
        &room01,
        &[
            // line 3
            write(&effort, P + 8, "room:01", room_patch(json!({ "cards": [{ "id": "1.2", "status": "bogus" }] }))).to_string(),
            // line 4: matt-board's version, with its Mod-era address
            matt_board(write(
                &effort,
                P + 9,
                "room:01",
                json!({ "verb": "patch", "address": mod_era_address, "patch": { "cards": [{ "id": "1.1", "durable": false }] } }),
            ))
            .to_string(),
            // line 5: names no Card
            "{ not json".to_owned(),
            // line 6
            write(&effort, P + 11, "room:01", room_patch(json!({ "cards": [{ "id": "1.9", "round": 1, "title": "" }] }))).to_string(),
            // line 7
            write(&effort, P + 12, "room:01", room_patch(json!({ "cards": [{ "id": "1.3", "round": 1, "title": "" }] }))).to_string(),
            // line 8: the room writes Card 1.3 anew, and it folds
            write(&effort, P + 13, "room:01", room_patch(json!({ "cards": [{ "id": "1.3", "round": 1, "title": "Third" }] }))).to_string(),
        ],
    );
    // room 05 has only a create written by a newer agent-flow.
    append(
        &room_journal(&w, &effort, "05"),
        &[at_version(
            write(
                &effort,
                P + 10,
                "room:05",
                room_create(&w, "05", "Room-05-Naming"),
            ),
            FUTURE,
        )
        .to_string()],
    );
    let persisted = w.snapshot();
    Persisted {
        w,
        effort,
        persisted,
    }
}

#[test]
fn a_malformed_status_record_line_gives_a_broken_node_carrying_its_error_and_the_others_are_served()
{
    // from test/seam1/06-revalidate.test.ts ("a malformed Status Record line
    // gives a broken node carrying its error; the other nodes are served")
    let Persisted { w, effort, .. } = persisted();
    let m = w.model(&effort, None);
    let d02 = node(&m, "decision:02");
    assert!(
        error(&d02["broken"]).contains("main's Status Record, line 9"),
        "{d02}"
    );
    assert!(error(&d02["broken"]).contains("unknown variant"), "{d02}");
    assert_eq!(d02["broken"]["since"], P + 1);
    assert_eq!(d02["title"], "API shape");

    // Each Record's latest write stands: B1's bad state is followed by a good
    // one from the same Record, so B1 is broken only between the two, and the
    // bad line stays in the model's list.
    let b1 = node(&m, "build:01");
    assert_eq!(b1["broken"], Value::Null, "{b1}");
    assert_eq!(b1["recorded"]["state"], "working");
    let between = w.model(&effort, Some(P + 13));
    let b1_between = node(&between, "build:01");
    assert!(
        error(&b1_between["broken"]).contains("orch:alpha's Status Record, line 3"),
        "{b1_between}"
    );
    assert_eq!(b1_between["broken"]["since"], P + 7);
    assert!(
        listed(&m, "orch:alpha's Status Record, line 3"),
        "{}",
        m["broken"]
    );

    // A line naming no ticket breaks the node of the Record it is in, from the
    // open (it has no stamp), until a later line naming no ticket folds (line 12).
    let before_next = w.model(&effort, Some(P + 3));
    let main_before = node(&before_next, "main");
    assert!(
        error(&main_before["broken"]).contains("main's Status Record, line 8"),
        "{main_before}"
    );
    assert_eq!(main_before["broken"]["since"], T0);
    assert_eq!(node(&m, "main")["broken"], Value::Null);

    let d01 = node(&m, "decision:01");
    assert_eq!(d01["broken"], Value::Null, "{d01}");
    assert_eq!(d01["title"], "Where the data lives");
    assert!(
        edges(&m, true).contains(&"decision:01>decision:02".to_owned()),
        "{}",
        m["edges"]
    );

    // Every broken line is still in the model's list.
    for line in [8, 9, 10, 11, 13] {
        let part = format!("main's Status Record, line {line}");
        assert!(listed(&m, &part), "{part}: {}", m["broken"]);
    }

    // Scrubbed to before the bad line, the node is not broken.
    assert_eq!(
        node(&w.model(&effort, Some(P)), "decision:02")["broken"],
        Value::Null
    );
}

#[test]
fn a_recorded_ticket_header_that_fails_re_validation_gives_a_broken_node_never_a_missing_one() {
    // from test/seam1/06-revalidate.test.ts ("a recorded ticket header that
    // fails re-validation gives a broken node, never a missing one")
    let Persisted { w, effort, .. } = persisted();
    let m = w.model(&effort, None);
    let d04 = node(&m, "decision:04");
    assert!(
        error(&d04["broken"]).contains("main's Status Record, line 10"),
        "{d04}"
    );
    assert!(error(&d04["broken"]).contains("path"), "{d04}");
    assert_eq!(d04["broken"]["since"], P + 2);
    assert_eq!(d04["label"], "04");
    assert_eq!(d04["title"], "Migration");
    assert_eq!(d04["lane"], "decisions");
    assert_eq!(d04["recorded"], Value::Null);

    // A re-recorded header that fails leaves the earlier header shown, broken.
    let d03 = node(&m, "decision:03");
    assert!(
        error(&d03["broken"]).contains("main's Status Record, line 11"),
        "{d03}"
    );
    assert_eq!(d03["title"], "Rollout");
    assert_eq!(d03["blockers"], json!([]));

    // Before its bad header, the broken ticket is a ghost in its final place.
    let early = w.model(&effort, Some(P + 1));
    assert_eq!(node(&early, "decision:04")["ghost"], true);
    assert_eq!(node(&early, "decision:04")["broken"], Value::Null);
    assert_eq!(node(&early, "decision:03")["broken"], Value::Null);
}

#[test]
fn a_malformed_room_record_line_gives_a_broken_card_and_one_naming_no_card_a_broken_room() {
    // from test/seam1/06-revalidate.test.ts ("a malformed room Record line
    // gives a broken Card, and one naming no Card a broken room")
    let Persisted { w, effort, .. } = persisted();
    let view = room_view(&w, &effort, "01");
    assert_eq!(view["record"]["status"], "waiting", "{view}");
    let c11 = card(&view, "1.1");
    assert_eq!(c11["kind"], "card", "{c11}");
    assert_eq!(c11["card"]["title"], "Where does it live?");
    let c12 = card(&view, "1.2");
    assert_eq!(c12["kind"], "broken", "{c12}");
    assert!(
        error(&c12["broken"]).contains("room 01's Record, line 3"),
        "{c12}"
    );
    assert!(error(&c12["broken"]).contains("unknown variant"), "{c12}");
    assert_eq!(c12["broken"]["since"], P + 8);
    // The line naming no Card (line 5) broke the room until line 8 folded.
    assert_eq!(view["broken"], Value::Null);
    // A broken line naming a new Card gives a broken Card after the others;
    // a later line that folds serves the Card again.
    let ids: Vec<String> = view["record"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .map(card_id)
        .collect();
    assert_eq!(ids, ["1.1", "1.2", "1.3", "1.9"]);
    let c19 = card(&view, "1.9");
    assert_eq!(c19["kind"], "broken", "{c19}");
    assert!(
        error(&c19["broken"]).contains("room 01's Record, line 6"),
        "{c19}"
    );
    let c13 = card(&view, "1.3");
    assert_eq!(c13["kind"], "card", "{c13}");
    assert_eq!(c13["card"]["title"], "Third");

    let m = w.model(&effort, None);
    assert_eq!(room_of(&m, "01").expect("room 01")["broken"], Value::Null);
    let between = w.model(&effort, Some(P + 12));
    let room_between = room_of(&between, "01").expect("room 01");
    assert!(
        error(&room_between["broken"]).contains("room 01's Record, line 5"),
        "{room_between}"
    );
    assert!(error(&node(&between, "decision:01")["room"]["broken"]).contains("line 5"));
    let d01 = node(&m, "decision:01");
    assert_eq!(d01["room"]["broken"], Value::Null, "{d01}");
    // A room that says waiting draws its decision ticket waiting.
    assert_eq!(d01["room"]["status"], "waiting");
    assert_eq!(d01["phase"], "waiting");
    assert_eq!(d01["broken"], Value::Null);
    for part in [
        "room 01's Record, line 3",
        "room 01's Record, line 5",
        "orch:alpha's Status Record, line 3",
    ] {
        assert!(listed(&m, part), "{part}: {}", m["broken"]);
    }
}

#[test]
fn a_matt_board_version_write_is_served_upgraded_in_every_record() {
    // from test/seam1/06-revalidate.test.ts ("a synthetic-prior-version write
    // is served upgraded, in every Record"), the prior version now
    // matt-board's own (MATT_BOARD_VERSION, read through its upgrader)
    let Persisted { w, effort, .. } = persisted();
    let m = w.model(&effort, None);
    let next: Vec<(Value, Value, Value)> = m["next"]
        .as_array()
        .expect("next")
        .iter()
        .map(|n| (n["writer"].clone(), n["line"].clone(), n["at"].clone()))
        .collect();
    assert!(
        next.contains(&(json!("main"), json!("pick up the ledger"), json!(P + 4))),
        "{next:?}"
    );
    assert!(
        next.contains(&(json!("orch:alpha"), json!("store first"), json!(P + 6))),
        "{next:?}"
    );
    for (at, writer) in [(P + 4, "main"), (P + 6, "orch:alpha"), (P + 9, "room:01")] {
        assert!(
            has_moment(&m, at, writer),
            "{at} {writer}: {}",
            m["moments"]
        );
    }
    // A matt-board line inside an agent-flow effort leaves it agent-flow's:
    // only the open line makes an effort Legacy (ADR 0032).
    assert_eq!(m["flags"]["legacy"], false);

    // The room patch folds without its Mod-era address.
    let c11 = card(&room_view(&w, &effort, "01"), "1.1").clone();
    assert_eq!(c11["kind"], "card", "{c11}");
    assert_eq!(c11["card"]["durable"], false);
}

#[test]
fn a_future_version_write_is_served_broken_saying_agent_flow_is_older_than_the_record() {
    // from test/seam1/06-revalidate.test.ts ("a future-version write is served
    // broken, saying the Board is older than the Record")
    let Persisted { w, effort, .. } = persisted();
    let newer = newer();
    let m = w.model(&effort, None);
    let d05 = node(&m, "decision:05");
    assert!(error(&d05["broken"]).contains(&newer), "{d05}");
    assert!(
        error(&d05["broken"]).contains("main's Status Record, line 13"),
        "{d05}"
    );
    assert_eq!(d05["broken"]["since"], P + 5);
    assert_eq!(
        node(&w.model(&effort, Some(P + 4)), "decision:05")["broken"],
        Value::Null
    );

    let room05 = room_of(&m, "05").expect("room 05");
    assert!(error(&room05["broken"]).contains(&newer), "{room05}");
    let view = room_view(&w, &effort, "05");
    assert_eq!(view["record"], Value::Null, "{view}");
    assert!(error(&view["broken"]).contains(&newer), "{view}");
    assert_eq!(view["broken"]["since"], P + 10);

    // A broken line's stamp is a moment of the Scrubber, and the range reaches every line.
    assert!(has_moment(&m, P + 10, "room:05"), "{}", m["moments"]);
    assert!(has_moment(&m, P + 5, "main"), "{}", m["moments"]);
    assert_eq!(m["range"]["end"], P + 14);
    let scrubbed = w.model(&effort, Some(P + 10));
    assert!(error(&room_of(&scrubbed, "05").expect("room 05")["broken"]).contains(&newer));
    // Before its one line, room 05 is not broken (matt-board drew no room
    // there; agent-flow lists every room folder, so only "not broken" is asserted).
    let earlier = w.model(&effort, Some(P + 9));
    assert!(
        room_of(&earlier, "05").is_none_or(|r| r["broken"].is_null()),
        "{}",
        earlier["rooms"]
    );
}

#[test]
fn every_journal_is_byte_for_byte_unchanged_after_reads_a_restart_and_writes_to_other_records() {
    // from test/seam1/06-revalidate.test.ts ("every journal is byte-for-byte
    // unchanged after the reads, a restart and writes to other Records")
    let Persisted {
        w,
        effort,
        persisted,
        ..
    } = persisted();
    let read = |w: &World| {
        w.model(&effort, None);
        w.model(&effort, Some(P + 3));
        room_view(w, &effort, "01");
        room_view(w, &effort, "05");
    };
    read(&w);
    assert_eq!(w.snapshot(), persisted);
    let w = restart(w);
    read(&w);
    assert_eq!(w.snapshot(), persisted);

    // A write to another Record: a new Orch's. (A new room's would be the
    // `room` verb's, ticket 46's.)
    w.clock().set(P + 20_000);
    assert_eq!(
        w.record(&effort, "orch:beta", &["group", "Rollout"]),
        "recorded group"
    );
    let after = w.snapshot();
    assert!(after.contains_key(&w.orch_journal(&effort, "beta")));
    for (path, bytes) in &persisted {
        assert_eq!(after.get(path), Some(bytes), "{}", path.display());
    }

    // A write to a Record holding bad lines appends after them; it names no
    // broken ticket, so those stay broken, and every bad line stays listed.
    let main_before = lines(&w.journal(&effort)).len();
    assert_eq!(
        w.record(&effort, "main", &["next", "carry on"]),
        "recorded next"
    );
    let now = w.snapshot();
    assert!(only_appended(&persisted, &now));
    assert_eq!(lines(&w.journal(&effort)).len(), main_before + 1);
    let m = w.model(&effort, None);
    assert!(error(&node(&m, "decision:02")["broken"]).contains("line 9"));
    assert!(error(&node(&m, "decision:04")["broken"]).contains("line 10"));
    assert!(
        listed(&m, "main's Status Record, line 8"),
        "{}",
        m["broken"]
    );
}

#[test]
fn an_effort_whose_open_line_cannot_be_read_is_a_broken_effort_and_never_takes_the_others_down() {
    // from test/seam1/06-revalidate.test.ts ("a future-version open line gives
    // a broken effort on home; the other efforts are served"), asserted
    // through the `effort` route (home's compiler is another ticket's)
    use std::os::unix::fs::PermissionsExt as _;

    let w = World::new();
    let files = w.place("06-revalidate");
    let good = w.open(&[]);
    let open = lines(&w.journal(&good))[0].clone();
    w.clock().set(T0 + 1000);
    w.record(&good, "main", &["ticket", &files["issues/01-storage.md"]]);
    w.clock().set(T0 + 2000);
    w.record(&good, "main", &["ticket", &files["issues/03-rollout.md"]]);
    append(
        &room_journal(&w, &good, "01"),
        &[
            write(&good, T0 + 3000, "room:01", room_create(&w, "01", "Room-01-Storage")).to_string(),
            write(
                &good,
                T0 + 4000,
                "room:01",
                room_patch(json!({ "status": "waiting", "cards": [{ "id": "1.1", "round": 1, "title": "Where?" }] })),
            )
            .to_string(),
        ],
    );
    // A room journal that cannot be read breaks only that room.
    let room03 = room_journal(&w, &good, "03");
    append(&room03, &["{}".to_owned()]);
    // A newer agent-flow's open line.
    let rolled = "rolled-back";
    let mut rolled_open = open.clone();
    rolled_open["effort"] = json!(rolled);
    rolled_open["at"] = json!(T0 + 5);
    append(
        &w.journal(rolled),
        &[at_version(rolled_open, FUTURE).to_string()],
    );
    // Records with no main Status Record beside them; a bare folder is not an effort (yet).
    append(
        &room_journal(&w, "orphan", "01"),
        &["{ not json".to_owned()],
    );
    std::fs::create_dir_all(w.instance().efforts_dir().join("bare")).expect("a bare folder");
    // A main Status Record that cannot be read.
    let mut locked_open = open;
    locked_open["effort"] = json!("locked");
    let locked = w.journal("locked");
    append(&locked, &[locked_open.to_string()]);
    let before = w.snapshot();
    let mode = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("the mode");
    };
    mode(&locked, 0o000);
    mode(&room03, 0o000);
    let w = restart(w);

    let effort_answer = |effort: &str| w.fixture.http().get(&format!("/api/efforts/{effort}"), &[]);
    let answer = effort_answer(rolled);
    assert_eq!(
        (answer.status, answer.code()),
        (500, Some("internal")),
        "{answer:?}"
    );
    assert_eq!(
        answer.error(),
        Some(
            format!(
                "effort {rolled} is broken: main's Status Record, line 1: {}",
                newer()
            )
            .as_str()
        )
    );
    let orphan = effort_answer("orphan");
    assert_eq!(
        (orphan.status, orphan.error()),
        (
            500,
            Some("effort orphan is broken: main's Status Record is missing")
        ),
        "{orphan:?}"
    );
    let locked_answer = effort_answer("locked");
    assert_eq!(locked_answer.status, 500, "{locked_answer:?}");
    assert!(
        locked_answer.error().is_some_and(|e| e.starts_with(
            "effort locked is broken: main's Status Record, line 1: the journal cannot be read: "
        )),
        "{locked_answer:?}"
    );
    // An unknown effort and a bare folder are not efforts.
    assert_eq!(effort_answer("no-such-effort").status, 404);
    assert_eq!(effort_answer("bare").status, 404);

    // The good effort is served, its unreadable room broken and only that room.
    let m = w.model(&good, None);
    let room03_summary = room_of(&m, "03").expect("room 03");
    assert!(
        error(&room03_summary["broken"])
            .starts_with("room 03's Record, line 1: the journal cannot be read"),
        "{room03_summary}"
    );
    assert_eq!(room_of(&m, "01").expect("room 01")["broken"], Value::Null);
    assert_eq!(room_view(&w, &good, "01")["record"]["status"], "waiting");

    mode(&locked, 0o644);
    mode(&room03, 0o644);
    assert_eq!(w.snapshot(), before);
}
