//! Staging and a numbered Send through the binary (ticket 55; ADR 0003,
//! 0005, 0009, 0032; API-4, API-8): the `staged` and `send` routes over raw
//! HTTP to the fixture's daemon, signed with the fixture's device key. A
//! room is the real `agent-flow room` command, run from its own thread.
//!
//! In this world T3 does not answer the reach, so every room reads offline
//! and every Send stays queued in its Send log: delivery is `delivery.rs`'s.
//! The assertions read the routes' answers, `room pending`, and the bytes of
//! the Send log and of the staged items (the Board's display state, apart
//! from the effort's folder). A staged set the routes cannot produce (one
//! stored before a check existed) is written straight into its file, in the
//! shape the daemon writes (`store::staged`).
//!
//! The top of this file is the Send world `delivery.rs` and `stage_base.rs`
//! share.
//!
//! Ported from matt-board's `test/seam1/07-send.test.ts` and the half of
//! `test/seam1/24-resolution-accept.test.ts` that stages and Sends (ticket
//! 46's note). Changed in agent-flow: a credential is refused `409` (its
//! code's kind, API-5); ADR 0003's 5-minute unlock is back beside the idle
//! unlock (spec "The Send pipeline"), so a working room unlocks after five
//! minutes; the idle unlock reads the room's T3 thread (`delivery.rs`), not
//! main's Mod. Not ported: the persisted display state's salvage (staged
//! items are one file per room, and the next write replaces an unreadable
//! one), and the Mod's agent list.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fixture::{Builder, Fixture, HttpAnswer};
use crate::rooms::{Rooms, append, card, iso};
use crate::status_record::{World, snapshot};
use crate::support::clock::TestClock;
use crate::support::whois::{FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};

// ---------------------------------------------------------------------------
// The Send world (shared by `delivery.rs` and `stage_base.rs`)

/// The decision tickets every world records: rooms 04 to 07.
pub const TICKETS: [&str; 4] = [
    "04-layout.md",
    "05-send-button.md",
    "06-naming.md",
    "07-transport.md",
];

/// A world built on `builder` (the test clock is added): an effort opened
/// by main on [`MAIN_THREAD`], and decision tickets 04 to 07 recorded.
pub fn world(builder: Builder) -> Rooms {
    let w = World::with(builder);
    let effort = w.open(&[]);
    let r = Rooms { w, effort };
    for name in TICKETS {
        let path = r.place(&format!("issues/{name}"));
        r.main(&["ticket", &path]);
    }
    r
}

/// The default world: T3 does not answer the reach.
pub fn offline_world() -> Rooms {
    world(Fixture::builder())
}

/// Card 4.1 of matt-board's fixture.
pub fn card41() -> Value {
    json!({
        "id": "4.1", "round": 1, "title": "Where does the attention list sit?",
        "body": "Top of home, or in the Sidebar.",
        "options": [{ "letter": "A", "text": "Top of home" }, { "letter": "B", "text": "Sidebar only" }],
        "recommendation": { "option": "A", "text": "Top of home", "why": "It is the **first** thing to check." },
    })
}

/// Card 4.2 of matt-board's fixture.
pub fn card42() -> Value {
    json!({
        "id": "4.2", "round": 1, "title": "How wide is the Sidebar?",
        "options": [{ "letter": "A", "text": "240 px" }, { "letter": "B", "text": "300 px" }],
        "recommendation": { "option": "B", "text": "300 px", "why": "Room for names." },
    })
}

/// Card 4.3 of matt-board's fixture.
pub fn card43() -> Value {
    json!({
        "id": "4.3", "round": 1, "title": "Does it fold?",
        "recommendation": { "option": null, "text": "Yes", "why": "Rooms." },
    })
}

/// The test clock.
pub fn clock(r: &Rooms) -> &TestClock {
    r.w.clock()
}

/// Room `NN` created (`kind`), waiting on Cards 4.1 to 4.3, nothing handled.
pub fn waiting(r: &Rooms, room: &str, kind: &str) {
    r.create(room, kind, &[]);
    r.patch(
        room,
        &json!({ "status": "waiting", "cards": [card41(), card42(), card43()] }),
    );
}

/// Card `id` of room `NN`'s view as a staged item's snapshot: what the page
/// stages against.
pub fn snap(r: &Rooms, room: &str, id: &str) -> Value {
    snapshot_of(card(&r.view(room), id))
}

/// A Card's snapshot fields.
pub fn snapshot_of(card: &Value) -> Value {
    let or = |key: &str, default: Value| card.get(key).cloned().unwrap_or(default);
    json!({
        "round": card["round"], "title": card["title"],
        "body": or("body", json!("")), "options": or("options", json!([])),
        "recommendation": or("recommendation", Value::Null), "status": card["status"],
        "resolution": or("resolution", Value::Null),
    })
}

/// Staged items: `items`' fields over the empty set.
pub fn items(fields: Value) -> Value {
    let mut all = json!({ "cards": {}, "proto": [], "wrap": null });
    for (key, value) in fields.as_object().expect("an object") {
        all[key] = value.clone();
    }
    all
}

/// The `staged` route's path for room `NN`.
pub fn staged_path(r: &Rooms, room: &str) -> String {
    format!("/api/efforts/{}/rooms/{room}/staged", r.effort)
}

/// The `send` route's path for room `NN`.
pub fn send_path(r: &Rooms, room: &str) -> String {
    format!("/api/efforts/{}/rooms/{room}/send", r.effort)
}

/// POST `staged` for room `NN`: `items` written on revision `base`.
pub fn stage_post(r: &Rooms, room: &str, base: u64, items: &Value) -> HttpAnswer {
    let body = json!({ "base": base, "items": items });
    r.w.fixture
        .http()
        .post(&staged_path(r, room), &WRITE, &body.to_string())
}

/// POST `send` for room `NN`.
pub fn send_post(r: &Rooms, room: &str, expected: u64, revision: u64) -> HttpAnswer {
    let body = json!({ "expected": expected, "revision": revision });
    r.w.fixture
        .http()
        .post(&send_path(r, room), &WRITE, &body.to_string())
}

/// The view's staged revision.
pub fn revision(view: &Value) -> u64 {
    view["staged"]["revision"].as_u64().expect("a revision")
}

/// Stages `fields` on room `NN` on the view's revision; asserts a 200 and
/// returns the answer's body.
pub fn stage(r: &Rooms, room: &str, fields: Value) -> Value {
    let base = revision(&r.view(room));
    let answer = stage_post(r, room, base, &items(fields));
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// Stages one accept on Card `id`, against its snapshot now.
pub fn stage_accept(r: &Rooms, room: &str, id: &str) -> Value {
    let snapshot = snap(r, room, id);
    stage(
        r,
        room,
        json!({ "cards": { id: { "answer": { "choice": { "kind": "accept" }, "snapshot": snapshot },
            "replies": [] } } }),
    )
}

/// A Send with the view's own next number and revision, which must be
/// logged; returns the answer's body.
pub fn send_ok(r: &Rooms, room: &str) -> Value {
    let view = r.view(room);
    let next = view["sends"]["next"].as_u64().expect("a number");
    let answer = send_post(r, room, next, revision(&view));
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["n"], next, "{answer:?}");
    answer.body
}

/// Every file under the efforts directory and the staged items' folder.
pub fn state(r: &Rooms) -> BTreeMap<PathBuf, Vec<u8>> {
    let instance = r.w.instance();
    let mut all = snapshot(&instance.efforts_dir());
    all.extend(snapshot(&instance.staged_dir()));
    all
}

/// A refused request: its status and code, one line of error, and the
/// efforts and the staged items byte-for-byte unchanged. Returns the line.
pub fn refused(r: &Rooms, request: impl FnOnce() -> HttpAnswer, status: u16, code: &str) -> String {
    let before = state(r);
    let answer = request();
    assert_eq!(
        (answer.status, answer.code()),
        (status, Some(code)),
        "{answer:?}"
    );
    let line = answer.error().expect("an error line").to_owned();
    assert!(!line.contains('\n'), "{line}");
    assert_eq!(state(r), before, "a refusal changed the state: {line}");
    line
}

/// A Send refused with `code` and a line holding `why`, with the view's own
/// number and revision unless given; the staged set and the Sends unchanged.
pub fn send_refused(
    r: &Rooms,
    room: &str,
    code: &str,
    why: &str,
    over: (Option<u64>, Option<u64>),
) -> String {
    let view = r.view(room);
    let expected = over
        .0
        .unwrap_or_else(|| view["sends"]["next"].as_u64().expect("a number"));
    let rev = over.1.unwrap_or_else(|| revision(&view));
    let line = refused(r, || send_post(r, room, expected, rev), 409, code);
    assert!(line.contains(why), "{line}\nexpected it to hold: {why}");
    let after = r.view(room);
    assert_eq!(after["staged"], view["staged"]);
    assert_eq!(after["sends"]["sends"], view["sends"]["sends"]);
    line
}

/// Room `NN`'s Send log, one JSON value per whole line.
pub fn send_log(r: &Rooms, room: &str) -> Vec<Value> {
    let path =
        r.w.instance()
            .send_log(&r.effort, room)
            .expect("a Send log path");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Room `NN`'s staged items' file.
pub fn staged_file(r: &Rooms, room: &str) -> PathBuf {
    r.w.instance()
        .staged_items(&r.effort, room)
        .expect("a staged items path")
}

/// Writes room `NN`'s staged items' file as the daemon writes it.
pub fn write_staged_file(r: &Rooms, room: &str, file: &Value) {
    let path = staged_file(r, room);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, format!("{file}\n")).expect("the staged items");
}

/// The daemon stopped and started again on the same fixture.
pub fn restart(r: Rooms) -> Rooms {
    let Rooms { w, effort } = r;
    let World {
        fixture,
        daemon,
        repo,
    } = w;
    daemon.stop(Duration::from_secs(10));
    let daemon = fixture.daemon();
    Rooms {
        w: World {
            fixture,
            daemon,
            repo,
        },
        effort,
    }
}

// ---------------------------------------------------------------------------
// Staged items

#[test]
fn a_room_starts_with_nothing_staged_at_revision_0() {
    // from test/seam1/07-send.test.ts ("a room starts with nothing staged at revision 0")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let view = r.view("04");
    assert_eq!(
        view["staged"],
        json!({ "revision": 0, "items": { "cards": {}, "proto": [], "wrap": null } })
    );
    assert_eq!(view["changed"], json!([]));
    assert_eq!(view["sends"]["next"], 1);
}

#[test]
fn a_write_replaces_the_set_and_the_last_edit_wins_outside_the_effort_folder() {
    // from test/seam1/07-send.test.ts ("a write replaces the set and bumps the
    // revision; a later write from another client wins", "the staged set is
    // display state: it survives a restart and lives outside the effort folder",
    // "unstaging everything is a write like any other")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let (s41, s42) = (snap(&r, "04", "4.1"), snap(&r, "04", "4.2"));
    let efforts = snapshot(&r.w.instance().efforts_dir());
    let first = stage_post(
        &r,
        "04",
        0,
        &items(json!({ "cards": {
            "4.1": { "answer": { "choice": { "kind": "option", "option": "B" }, "snapshot": s41 }, "replies": [] },
            "4.2": { "defer": { "snapshot": s42 }, "replies": [{ "text": "Why not 280?", "snapshot": s42 }] },
        } })),
    );
    assert_eq!(first.status, 200, "{first:?}");
    assert_eq!(first.body["staged"]["revision"], 1);
    assert_eq!(first.body["changed"], json!([]));
    assert_eq!(
        first.body["staged"]["items"]["cards"]["4.2"]["replies"][0]["text"],
        "Why not 280?"
    );

    // The phone, which last saw revision 0, writes its own set: the last edit wins.
    let second = stage_post(
        &r,
        "04",
        0,
        &items(json!({ "cards": { "4.2": { "explore": { "snapshot": s42 }, "replies": [] } } })),
    );
    assert_eq!(second.status, 200, "{second:?}");
    assert_eq!(second.body["staged"]["revision"], 2);
    let cards = second.body["staged"]["items"]["cards"]
        .as_object()
        .expect("cards");
    assert_eq!(cards.keys().collect::<Vec<_>>(), ["4.2"]);
    assert_eq!(cards["4.2"]["explore"]["snapshot"], s42);
    assert_eq!(r.view("04")["staged"], second.body["staged"]);
    assert!(send_log(&r, "04").is_empty());
    // Display state: the effort's folder did not change.
    assert_eq!(snapshot(&r.w.instance().efforts_dir()), efforts);
    assert!(staged_file(&r, "04").is_file());

    // It survives a restart.
    let r = restart(r);
    assert_eq!(r.view("04")["staged"], second.body["staged"]);

    // Unstaging everything is a write like any other.
    let cleared = stage(&r, "04", json!({}));
    assert_eq!(
        cleared["staged"],
        json!({ "revision": 3, "items": { "cards": {}, "proto": [], "wrap": null } })
    );
}

#[test]
fn staging_a_set_the_record_cannot_take_is_refused_as_invalid_and_changes_nothing() {
    // from test/seam1/07-send.test.ts ("staging %s is refused as invalid and changes nothing")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let s41 = snap(&r, "04", "4.1");
    let no_rec = json!({ "recommendation": null });
    let mut bare = s41.clone();
    bare["recommendation"] = no_rec["recommendation"].clone();
    let rows = [
        (
            json!({ "cards": { "9.9": { "defer": { "snapshot": s41 }, "replies": [] } } }),
            "the room's Record holds no Card 9.9",
        ),
        (
            json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "option", "option": "C" },
                "snapshot": s41 }, "replies": [] } } }),
            "Card 4.1 offers no option C",
        ),
        (
            json!({ "proto": ["Make it bigger"] }),
            "Prototype feedback needs a prototype room",
        ),
        (
            json!({ "wrap": { "cards": { "4.1": bare } } }),
            "Wrap up cannot take a recommendation on Card 4.1: it has none",
        ),
        (json!({ "wrap": { "cards": {} } }), "Wrap up covers no Card"),
        (
            json!({ "cards": { "4.1": { "answer": "yes", "replies": [] } } }),
            "the body: ",
        ),
    ];
    for (fields, why) in rows {
        let view = r.view("04");
        let line = refused(
            &r,
            || stage_post(&r, "04", revision(&view), &items(fields.clone())),
            400,
            "invalid",
        );
        assert!(line.starts_with(why), "{line}\nexpected: {why}");
        assert_eq!(r.view("04")["staged"], view["staged"]);
    }
}

#[test]
fn an_unknown_room_or_effort_is_404_for_staging_and_send() {
    // from test/seam1/07-send.test.ts ("an unknown room is 404 for staging and Send")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let empty = items(json!({}));
    let room = refused(&r, || stage_post(&r, "09", 0, &empty), 404, "not-found");
    assert!(room.contains("09"), "{room}");
    refused(&r, || send_post(&r, "09", 1, 0), 404, "not-found");
    let body = json!({ "base": 0, "items": empty }).to_string();
    let none = r.w.fixture.http().post(
        "/api/efforts/none-2026-12-12/rooms/04/staged",
        &WRITE,
        &body,
    );
    assert_eq!((none.status, none.code()), (404, Some("not-found")));
    for bad in ["4", "x"] {
        let answer = stage_post(&r, bad, 0, &empty);
        assert_eq!(answer.status / 100, 4, "{bad}: {answer:?}");
    }
}

// ---------------------------------------------------------------------------
// The credential matcher (ADR 0005)

/// One example per prefix, as matt-board's test holds them.
fn credentials() -> [(&'static str, &'static str); 7] {
    [
        ("sk-", "use sk-live0123456789abcdef"),
        ("ghp_", "token ghp_0123456789abcdefABCDEF"),
        ("github_pat_", "github_pat_11ABCDEFG0123456789"),
        ("AKIA", "the key is AKIAIOSFODNN7EXAMPLE"),
        ("xox", "slack xoxb-1234-5678"),
        ("glpat-", "glpat-abcdefghij0123456789"),
        (
            "-----BEGIN … KEY",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAA\n-----END OPENSSH PRIVATE KEY-----",
        ),
    ]
}

#[test]
fn staging_a_credential_is_refused_before_anything_is_staged() {
    // from test/seam1/07-send.test.ts ("staging a text with %s is refused as a
    // credential and changes nothing"): 409 here, the code's kind (API-5)
    let r = offline_world();
    waiting(&r, "04", "grilling");
    waiting(&r, "05", "prototype");
    for (i, (prefix, text)) in credentials().into_iter().enumerate() {
        let s = snap(&r, "04", "4.1");
        // Each place a text goes: a text answer, a thread reply, Prototype feedback.
        let (room, fields) = match i % 3 {
            0 => (
                "04",
                json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "text", "text": text },
                    "snapshot": s }, "replies": [] } } }),
            ),
            1 => (
                "04",
                json!({ "cards": { "4.1": { "replies": [{ "text": format!("about this: {text}"),
                    "snapshot": s }] } } }),
            ),
            _ => ("05", json!({ "proto": [text] })),
        };
        let view = r.view(room);
        let line = refused(
            &r,
            || stage_post(&r, room, revision(&view), &items(fields)),
            409,
            "credential",
        );
        assert_eq!(
            line,
            format!(
                "this looks like a credential (it starts like {prefix}): a room's Send never carries a secret; give it in a terminal"
            )
        );
        assert!(!line.contains(text), "{line}");
        assert_eq!(r.view(room)["staged"], view["staged"]);
    }
}

#[test]
fn a_commit_sha_or_a_word_like_task_list_passes_and_is_sent() {
    // from test/seam1/07-send.test.ts ("a text holding a commit SHA, or a word like task-list, passes")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let s = snap(&r, "04", "4.1");
    let text = "Fixed in 5169fc2a0d3e4b6c8f1a2b3c4d5e6f7a8b9c0d1e; see the task-list and risk-based notes.";
    let staged = stage(
        &r,
        "04",
        json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "text", "text": text },
            "snapshot": s }, "replies": [] } } }),
    );
    assert_eq!(
        staged["staged"]["items"]["cards"]["4.1"]["answer"]["choice"],
        json!({ "kind": "text", "text": text })
    );
    assert_eq!(send_ok(&r, "04")["n"], 1);
    assert_eq!(
        send_log(&r, "04")[0]["actions"],
        json!([{ "kind": "answer", "card": "4.1", "answer": { "kind": "text", "text": text } }])
    );
}

#[test]
fn a_stored_set_holding_a_credential_is_refused_at_send_and_nothing_is_logged() {
    // from test/seam1/07-send.test.ts ("a persisted staged set holding %s is
    // refused at Send, and the Send log is unchanged")
    let r = offline_world();
    waiting(&r, "05", "prototype");
    stage_accept(&r, "05", "4.1");
    send_ok(&r, "05");
    r.patch("05", &json!({ "handled": 1 }));
    let log = send_log(&r, "05");
    for (prefix, text) in credentials() {
        let view = r.view("05");
        let s = snap(&r, "05", "4.2");
        let set = json!({ "cards": { "4.2": { "answer": { "choice": { "kind": "text", "text": text },
            "snapshot": s }, "replies": [] } }, "proto": [], "wrap": null });
        let rev = revision(&view) + 1;
        write_staged_file(&r, "05", &json!({ "revision": rev, "items": set }));
        let line = refused(&r, || send_post(&r, "05", 2, rev), 409, "credential");
        assert!(line.contains(prefix), "{line}");
        assert_eq!(send_log(&r, "05"), log);
        assert_eq!(
            r.view("05")["staged"]["items"]["cards"]["4.2"]["answer"]["choice"]["text"],
            text
        );
    }
}

// ---------------------------------------------------------------------------
// The Send

#[test]
fn send_1_is_logged_numbered_with_its_room_address_and_the_staged_items_cleared() {
    // from test/seam1/07-send.test.ts ("Send 1 appends one numbered send line
    // with its stamp, the room address used and the actions, and stays queued")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    let staged = revision(&r.view("04"));
    clock(&r).advance(Duration::from_secs(30));
    let at = clock(&r).now();
    assert_eq!(send_ok(&r, "04"), json!({ "n": 1, "queued": true }));
    let view = r.view("04");
    assert_eq!(
        send_log(&r, "04"),
        vec![json!({
            "type": "send", "v": agent_flow_schema::version::CURRENT_VERSION, "n": 1, "at": at,
            "address": view["record"]["address"],
            "actions": [{ "kind": "answer", "card": "4.1", "answer": { "kind": "accept" } }],
        })]
    );
    assert_eq!(
        view["record"]["address"],
        json!({ "harness": "codex-t3", "threadId": "t-room-04" })
    );
    // The sent items are cleared, as a new revision.
    assert_eq!(
        view["staged"],
        json!({ "revision": staged + 1, "items": { "cards": {}, "proto": [], "wrap": null } })
    );
    assert_eq!(
        (
            &view["sends"]["handled"],
            &view["sends"]["next"],
            &view["sends"]["queued"],
            &view["sends"]["open"]
        ),
        (&json!(0), &json!(2), &json!(1), &json!(false))
    );
    assert_eq!(
        view["sends"]["sends"],
        json!([{ "n": 1, "at": at,
            "actions": [{ "kind": "answer", "card": "4.1", "answer": { "kind": "accept" } }],
            "cards": ["4.1"], "outstanding": true, "queued": true, "delivered": null }])
    );
}

/// Room `NN`'s ticket node in `model`.
pub fn room_node<'a>(model: &'a Value, room: &str) -> &'a Value {
    let id = format!("decision:{room}");
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|n| n["id"] == id)
        .unwrap_or_else(|| panic!("no node {id}"))
}

/// The served Send state of Card `id` in room `NN`'s view.
pub fn card_send(view: &Value, id: &str) -> Value {
    view["record"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|c| c["kind"] == "card" && c["card"]["id"] == id)
        .map(|c| c["send"].clone())
        .unwrap_or_else(|| panic!("no Card {id}"))
}

/// The node's phase, state word and text, needs-you and attention flags.
pub fn node_state(node: &Value) -> Value {
    json!([
        node["phase"],
        node["stateWord"],
        node["stateText"],
        node["needsYou"],
        node["attention"]
    ])
}

/// The ids of the effort's items that Require attention.
pub fn attention_ids(model: &Value) -> Vec<String> {
    model["attention"]
        .as_array()
        .expect("attention")
        .iter()
        .map(|i| i["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The effort's card on home.
pub fn home_card(r: &Rooms) -> Value {
    let answer = r.w.fixture.http().get("/api/home", &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|c| c["effort"] == r.effort.as_str())
        .cloned()
        .expect("the effort's card")
}

#[test]
fn a_queued_send_is_working_send_queued_and_never_needs_you() {
    // New in agent-flow (ADR 0046; CHIP-17): from the moment the Send is
    // logged the room's node is working with `Send queued`, never "needs
    // you"; the effort rolls up working; nothing Requires attention, on the
    // effort or on home; the Card it carries is sent, queued, with the
    // answer it carries.
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let model = r.model(None);
    assert_eq!(
        node_state(room_node(&model, "04")),
        json!(["waiting", "waiting", "needs you", true, true])
    );
    assert_eq!(attention_ids(&model), [format!("{}/room/04", r.effort)]);
    assert_eq!(home_card(&r)["dot"], "waiting");

    stage_accept(&r, "04", "4.1");
    assert_eq!(send_ok(&r, "04"), json!({ "n": 1, "queued": true }));
    let model = r.model(None);
    assert_eq!(
        node_state(room_node(&model, "04")),
        json!(["working", "Send queued", "Send queued", false, false])
    );
    assert_eq!(
        crate::rooms::summary(&model, "04")["outstanding"],
        json!({ "n": 1, "delivered": null })
    );
    assert_eq!(model["decisions"]["state"], "working");
    assert_eq!(attention_ids(&model), Vec::<String>::new());
    let card = home_card(&r);
    assert_eq!(
        (&card["dot"], &card["waiting"]),
        (&json!("working"), &json!([]))
    );
    let view = r.view("04");
    assert_eq!(
        card_send(&view, "4.1"),
        json!({ "kind": "sent", "n": 1, "delivered": null, "answer": { "kind": "accept" } })
    );
    assert_eq!(card_send(&view, "4.2"), Value::Null);
}

#[test]
fn nothing_staged_is_refused_and_two_sends_of_one_number_log_one() {
    // from test/seam1/07-send.test.ts ("nothing staged: Send is refused", "two
    // Sends of the same number at once: the one writer logs one, and refuses the other")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    send_ok(&r, "04");
    r.patch("04", &json!({ "handled": 1 }));
    assert_eq!(r.view("04")["sends"]["open"], true);
    send_refused(&r, "04", "send-gate", "nothing is staged", (None, None));

    stage_accept(&r, "04", "4.2");
    let view = r.view("04");
    let (next, rev) = (view["sends"]["next"].as_u64().expect("n"), revision(&view));
    let body = json!({ "expected": next, "revision": rev }).to_string();
    let path = send_path(&r, "04");
    let clients = [r.w.fixture.http(), r.w.fixture.http()];
    let mut statuses: Vec<u16> = std::thread::scope(|scope| {
        let runs: Vec<_> = clients
            .into_iter()
            .map(|http| {
                let (path, body) = (path.clone(), body.clone());
                scope.spawn(move || http.post(&path, &WRITE, &body).status)
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("a Send"))
            .collect()
    });
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    let numbers: Vec<Value> = send_log(&r, "04").iter().map(|l| l["n"].clone()).collect();
    assert_eq!(numbers, [json!(1), json!(2)]);
}

// ---------------------------------------------------------------------------
// The Send gate, one condition at a time

#[test]
fn a_working_room_is_refused_until_its_record_says_waiting_or_five_minutes_pass() {
    // from test/seam1/07-send.test.ts ("a room whose Record says working, not
    // listed by main's Mod, is refused for as long as it says so"); ADR 0003's
    // 5-minute unlock is back (spec "The Send pipeline")
    let r = offline_world();
    let since = clock(&r).now();
    r.create("04", "grilling", &[]);
    r.patch("04", &json!({ "cards": [card41()] }));
    stage_accept(&r, "04", "4.1");
    let view = r.view("04");
    // T3 does not answer: the room is offline, and the gate reads its Record.
    assert_eq!(
        (
            &view["status"]["kind"],
            &view["status"]["record"],
            &view["status"]["queued"]
        ),
        (&json!("offline"), &json!("working"), &Value::Null)
    );
    assert_eq!(view["sends"]["open"], false);
    assert_eq!(view["sends"]["unlocksAt"], since + 300_000);
    let line = send_refused(&r, "04", "send-gate", "the room is working", (None, None));
    assert_eq!(
        line,
        "the room is working: Send unlocks when its Record says waiting, its thread is idle, or after 5 minutes of working"
    );
    clock(&r).set(since + 299_999);
    send_refused(&r, "04", "send-gate", "the room is working", (None, None));
    clock(&r).set(since + 300_000);
    assert_eq!(r.view("04")["sends"]["open"], true);
    assert_eq!(send_ok(&r, "04")["n"], 1);

    // Its Record saying waiting opens it too.
    r.create("05", "grilling", &[]);
    r.patch("05", &json!({ "cards": [card41()] }));
    stage_accept(&r, "05", "4.1");
    send_refused(&r, "05", "send-gate", "the room is working", (None, None));
    r.patch("05", &json!({ "status": "waiting" }));
    assert_eq!(r.view("05")["sends"]["open"], true);
    assert_eq!(send_ok(&r, "05")["n"], 1);
}

#[test]
fn an_earlier_send_delivered_but_not_handled_is_refused_though_it_is_not_queued() {
    // from test/seam1/07-send.test.ts ("an earlier Send delivered but not
    // handled is refused, though it is not queued")
    let r = offline_world();
    waiting(&r, "05", "grilling");
    stage_accept(&r, "05", "4.1");
    send_ok(&r, "05");
    // Send 1 delivered by an earlier daemon, not yet handled.
    let path = r.w.instance().send_log(&r.effort, "05").expect("a path");
    let delivered_at = clock(&r).now();
    append(
        &path,
        &[
            json!({ "type": "delivered", "v": agent_flow_schema::version::CURRENT_VERSION, "n": 1, "at": delivered_at }),
        ],
    );
    stage_accept(&r, "05", "4.2");
    let view = r.view("05");
    assert_eq!(
        (
            &view["sends"]["sends"][0]["outstanding"],
            &view["sends"]["sends"][0]["queued"],
            &view["sends"]["sends"][0]["delivered"]
        ),
        (&json!(true), &json!(false), &json!(delivered_at))
    );
    assert_eq!(
        (&view["sends"]["queued"], &view["sends"]["open"]),
        (&Value::Null, &json!(false))
    );
    send_refused(
        &r,
        "05",
        "send-gate",
        "the room has not handled Send #1 yet",
        (None, None),
    );
    r.patch("05", &json!({ "handled": 1 }));
    assert_eq!(send_ok(&r, "05")["n"], 2);
}

#[test]
fn a_queued_send_refuses_the_next_even_after_the_unlock() {
    // from test/seam1/07-send.test.ts ("a queued Send N refuses Send N+1 even
    // after the Record has said working for an hour"): one Send in flight
    let r = offline_world();
    waiting(&r, "05", "grilling");
    stage_accept(&r, "05", "4.1");
    send_ok(&r, "05");
    r.patch("05", &json!({ "status": "working" }));
    clock(&r).advance(Duration::from_secs(6 * 60));
    stage_accept(&r, "05", "4.2");
    let view = r.view("05");
    assert_eq!(view["status"]["queued"], 1);
    assert_eq!(
        (&view["sends"]["queued"], &view["sends"]["open"]),
        (&json!(1), &json!(false))
    );
    let line = send_refused(
        &r,
        "05",
        "send-gate",
        "Send #1 is still queued",
        (None, None),
    );
    assert_eq!(
        line,
        "Send #1 is still queued: the room has not handled it, so Send #2 waits"
    );
    clock(&r).advance(Duration::from_secs(60 * 60));
    send_refused(
        &r,
        "05",
        "send-gate",
        "Send #1 is still queued",
        (None, None),
    );

    // Once the room patches handled 1, Send 1 is neither outstanding nor
    // queued, and Send 2 is taken.
    r.patch("05", &json!({ "status": "waiting", "handled": 1 }));
    let view = r.view("05");
    assert_eq!(
        (
            &view["sends"]["sends"][0]["outstanding"],
            &view["sends"]["sends"][0]["queued"]
        ),
        (&json!(false), &json!(false))
    );
    assert_eq!(view["sends"]["open"], true);
    assert_eq!(send_ok(&r, "05")["n"], 2);
}

#[test]
fn a_wrong_expected_number_or_a_stale_revision_is_refused() {
    // from test/seam1/07-send.test.ts ("a wrong expected number is refused; the
    // next free one is accepted", "a stale staged revision is refused; the stored one is accepted")
    let r = offline_world();
    waiting(&r, "06", "grilling");
    stage_accept(&r, "06", "4.1");
    let line = send_refused(
        &r,
        "06",
        "send-gate",
        "the next Send is #1",
        (Some(2), None),
    );
    assert_eq!(line, "the next Send is #1, not #2: reload the room");
    let rev = revision(&r.view("06"));
    stage_accept(&r, "06", "4.2");
    send_refused(
        &r,
        "06",
        "stale-revision",
        "the staged items changed",
        (None, Some(rev)),
    );
    assert_eq!(send_ok(&r, "06")["n"], 1);
}

#[test]
fn a_resolved_room_or_a_dropped_ticket_is_read_only_for_staging_and_send() {
    // from test/seam1/07-send.test.ts ("a resolved room is read-only …", "a room
    // on a ticket main recorded dropped is read-only …", "on a read-only room,
    // the Send is refused as read-only first")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    r.patch(
        "04",
        &json!({ "status": "resolved", "resolution": { "kind": "terms-only" } }),
    );
    let view = r.view("04");
    assert_eq!(
        (&view["readOnly"], &view["sends"]["open"]),
        (&json!("resolved"), &json!(false))
    );
    let line = send_refused(&r, "04", "read-only", "read-only: resolved", (None, None));
    assert_eq!(line, "the room is read-only: resolved");
    let s = snap(&r, "04", "4.2");
    let fields =
        items(json!({ "cards": { "4.2": { "defer": { "snapshot": s }, "replies": [] } } }));
    refused(
        &r,
        || stage_post(&r, "04", revision(&view), &fields),
        409,
        "read-only",
    );
    assert!(send_log(&r, "04").is_empty());

    waiting(&r, "05", "grilling");
    stage_accept(&r, "05", "4.1");
    r.main(&["state", "05", "dropped"]);
    let view = r.view("05");
    assert_eq!(
        (
            &view["readOnly"],
            &view["record"]["status"],
            &view["sends"]["open"]
        ),
        (&json!("dropped"), &json!("waiting"), &json!(false))
    );
    send_refused(&r, "05", "read-only", "read-only: dropped", (None, None));
    let empty = items(json!({}));
    refused(
        &r,
        || stage_post(&r, "05", revision(&view), &empty),
        409,
        "read-only",
    );
    assert!(send_log(&r, "05").is_empty());

    // A stored set the Record cannot take: invalid at Send, but read-only first.
    waiting(&r, "06", "grilling");
    write_staged_file(
        &r,
        "06",
        &json!({ "revision": 3, "items": { "cards": {}, "proto": ["Bigger."], "wrap": null } }),
    );
    assert_eq!(revision(&r.view("06")), 3);
    let line = refused(&r, || send_post(&r, "06", 1, 3), 400, "invalid");
    assert_eq!(line, "Prototype feedback needs a prototype room");
    r.patch(
        "06",
        &json!({ "status": "resolved", "resolution": { "kind": "terms-only" } }),
    );
    send_refused(&r, "06", "read-only", "read-only: resolved", (None, None));
    assert!(send_log(&r, "06").is_empty());
}

#[test]
fn a_finished_efforts_rooms_are_read_only_for_staging_and_send() {
    // from test/seam1/07-send.test.ts (the gate's read-only reasons, "its
    // effort is finished", matt-board's `readOnlyReason`): the merged fact
    // makes the effort Finished, and its rooms read-only
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    let fact = r.w.instance().pr_fact(&r.effort).expect("a path");
    std::fs::create_dir_all(fact.parent().expect("a folder")).expect("the folder");
    let merged = json!({ "merged": { "at": clock(&r).now(), "url": "https://github.com/o/r/pull/7" },
        "checkFailed": null });
    std::fs::write(&fact, merged.to_string()).expect("the merged fact");
    let view = r.view("04");
    assert_eq!(
        (&view["readOnly"], &view["sends"]["open"]),
        (&json!("finished"), &json!(false))
    );
    let line = send_refused(&r, "04", "read-only", "read-only", (None, None));
    assert_eq!(line, "the room is read-only: the effort is finished");
    let s = snap(&r, "04", "4.2");
    let fields =
        items(json!({ "cards": { "4.2": { "defer": { "snapshot": s }, "replies": [] } } }));
    let line = refused(
        &r,
        || stage_post(&r, "04", revision(&view), &fields),
        409,
        "read-only",
    );
    assert_eq!(line, "the room is read-only: the effort is finished");
    assert!(send_log(&r, "04").is_empty());
}

#[test]
fn a_send_to_a_legacy_effort_is_refused_with_its_code() {
    // New in agent-flow (ADR 0032; ticket 49): a Legacy effort's room takes
    // no staging write and no Send, and nothing is written anywhere.
    let r = offline_world();
    let legacy = "mod-int-2026-10-07";
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/matt-board-journals")
        .join(legacy);
    let target =
        r.w.instance()
            .matt_board_state_dir()
            .join("efforts")
            .join(legacy);
    for (path, bytes) in snapshot(&source) {
        let rel = path.strip_prefix(&source).expect("under the fixture");
        if path.is_dir() {
            continue;
        }
        let to = target.join(rel);
        std::fs::create_dir_all(to.parent().expect("a folder")).expect("the folder");
        std::fs::write(&to, bytes).expect("the file");
    }
    let matt_board = snapshot(&target);
    let path = |route: &str| format!("/api/efforts/{legacy}/rooms/02/{route}");
    let view =
        r.w.fixture
            .http()
            .get(&format!("/api/efforts/{legacy}/rooms/02"), &[]);
    assert_eq!(view.status, 200, "{view:?}");
    assert_eq!(view.body["readOnly"], "legacy");
    assert_eq!(view.body["sends"]["open"], false);
    let next = view.body["sends"]["next"].as_u64().expect("a number");
    let staging = json!({ "base": 0, "items": items(json!({})) }).to_string();
    let line = refused(
        &r,
        || r.w.fixture.http().post(&path("staged"), &WRITE, &staging),
        409,
        "legacy",
    );
    assert_eq!(
        line,
        "the effort is a Legacy effort, read-only for good: its rooms take no Send"
    );
    let sending = json!({ "expected": next, "revision": 0 }).to_string();
    refused(
        &r,
        || r.w.fixture.http().post(&path("send"), &WRITE, &sending),
        409,
        "legacy",
    );
    assert_eq!(snapshot(&target), matt_board);
}

// ---------------------------------------------------------------------------
// "Card changed since you staged this"

#[test]
fn a_staged_item_whose_card_changed_is_flagged_and_send_waits_until_it_is_kept_or_dropped() {
    // from test/seam1/07-send.test.ts ("is flagged with what changed, and Send
    // is refused until it is kept", "is flagged, and Send is refused until it is dropped")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let s41 = snap(&r, "04", "4.1");
    stage(
        &r,
        "04",
        json!({ "cards": { "4.1": {
            "answer": { "choice": { "kind": "option", "option": "B" }, "snapshot": s41 },
            "replies": [{ "text": "B, surely", "snapshot": s41 }] } } }),
    );
    r.patch(
        "04",
        &json!({ "cards": [{ "id": "4.1", "recommendation":
            { "option": "B", "text": "Sidebar only", "why": "Less to scan." } }] }),
    );
    let view = r.view("04");
    let changed: Vec<(Value, Value, Value, Value)> = view["changed"]
        .as_array()
        .expect("changed")
        .iter()
        .map(|c| {
            (
                c["card"].clone(),
                c["item"].clone(),
                c["index"].clone(),
                c["fields"].clone(),
            )
        })
        .collect();
    assert_eq!(
        changed,
        [
            (
                json!("4.1"),
                json!("answer"),
                Value::Null,
                json!(["recommendation"])
            ),
            (
                json!("4.1"),
                json!("reply"),
                json!(0),
                json!(["recommendation"])
            ),
        ]
    );
    // The Card as staged, as trees, so the view can name what changed.
    let was = &view["changed"][0]["was"];
    assert!(
        was["title"]
            .to_string()
            .contains("Where does the attention list sit?"),
        "{was}"
    );
    assert!(
        was["recommendation"]["why"].to_string().contains("first"),
        "{was}"
    );
    assert_eq!(view["sends"]["open"], true);
    let line = send_refused(
        &r,
        "04",
        "changed-item",
        "changed since staged",
        (None, None),
    );
    assert_eq!(
        line,
        "2 staged items' Cards changed since staged: keep or drop them"
    );

    // Keep: staged again against the Card now.
    let now = snap(&r, "04", "4.1");
    let kept = stage(
        &r,
        "04",
        json!({ "cards": { "4.1": {
            "answer": { "choice": { "kind": "option", "option": "B" }, "snapshot": now },
            "replies": [{ "text": "B, surely", "snapshot": now }] } } }),
    );
    assert_eq!(kept["changed"], json!([]));
    assert_eq!(r.view("04")["changed"], json!([]));
    assert_eq!(send_ok(&r, "04")["n"], 1);

    // Drop: the room handles Send 1; a changed item is flagged until dropped.
    r.patch("04", &json!({ "status": "waiting", "handled": 1 }));
    let (s42, s43) = (snap(&r, "04", "4.2"), snap(&r, "04", "4.3"));
    stage(
        &r,
        "04",
        json!({ "cards": {
            "4.2": { "defer": { "snapshot": s42 }, "replies": [] },
            "4.3": { "answer": { "choice": { "kind": "accept" }, "snapshot": s43 }, "replies": [] } } }),
    );
    r.patch(
        "04",
        &json!({ "cards": [{ "id": "4.3", "body": "It folds to 60 px inside a room." }] }),
    );
    let changed = r.view("04")["changed"].clone();
    assert_eq!(changed.as_array().map(Vec::len), Some(1));
    assert_eq!(
        (
            &changed[0]["card"],
            &changed[0]["item"],
            &changed[0]["fields"]
        ),
        (&json!("4.3"), &json!("answer"), &json!(["body"]))
    );
    let line = send_refused(
        &r,
        "04",
        "changed-item",
        "changed since staged",
        (None, None),
    );
    assert_eq!(
        line,
        "1 staged item's Card changed since staged: keep or drop it"
    );
    stage(
        &r,
        "04",
        json!({ "cards": { "4.2": { "defer": { "snapshot": s42 }, "replies": [] } } }),
    );
    assert_eq!(send_ok(&r, "04")["n"], 2);
    assert_eq!(
        send_log(&r, "04")[1]["actions"],
        json!([{ "kind": "defer", "card": "4.2" }])
    );
}

// ---------------------------------------------------------------------------
// Every action in one numbered Send, replayed through `room pending`

#[test]
fn every_action_goes_in_one_send_which_room_pending_prints_until_handled() {
    // from test/seam1/07-send.test.ts ("room pending prints Send N headed SEND
    // N · from Bernardo on the Board · with every action", "after the room
    // patches handled: N, Send N is neither outstanding nor queued, …"),
    // the head naming its maker (RCH-4)
    let r = offline_world();
    let file =
        r.w.write("send-button.html", "<!doctype html><p>three states</p>");
    r.create("05", "prototype", &[]);
    r.patch(
        "05",
        &json!({ "status": "waiting", "cards": [card41(), card42(), card43(),
            { "id": "4.4", "round": 1, "title": "Dots or numbers?",
              "recommendation": { "option": null, "text": "Dots", "why": "Quieter." } },
            { "id": "4.5", "round": 1, "title": "J/K?",
              "recommendation": { "option": null, "text": "Yes", "why": "Vim habits." } }],
            "prototype": { "question": "How does the Send button read?", "branch": "UI",
              "file": file, "version": 1, "note": "Three states." } }),
    );
    let s = |id: &str| snap(&r, "05", id);
    stage(
        &r,
        "05",
        json!({
            "cards": {
                "4.1": { "answer": { "choice": { "kind": "accept" }, "snapshot": s("4.1") },
                         "replies": [{ "text": "Top, but compact.", "snapshot": s("4.1") }] },
                "4.2": { "answer": { "choice": { "kind": "option", "option": "A" }, "snapshot": s("4.2") },
                         "replies": [] },
                "4.3": { "answer": { "choice": { "kind": "text", "text": "Only inside a room." },
                         "snapshot": s("4.3") }, "reopen": { "snapshot": s("4.3") }, "replies": [] },
                "4.4": { "defer": { "snapshot": s("4.4") }, "replies": [] },
                "4.5": { "explore": { "snapshot": s("4.5") }, "replies": [] },
            },
            "proto": ["Make the queued state louder."],
            "wrap": { "cards": { "4.4": s("4.4"), "4.5": s("4.5") } },
        }),
    );
    assert_eq!(send_ok(&r, "05")["n"], 1);
    let at = send_log(&r, "05")[0]["at"].as_u64().expect("a stamp");
    assert_eq!(
        r.pending("05"),
        [
            format!(
                "SEND 1 · from Bernardo on the Board · created by agent-flow · 9 actions · {}",
                iso(at)
            ),
            "4.1 · answer: accept your recommendation".to_owned(),
            "4.1 · thread: Top, but compact.".to_owned(),
            "4.2 · answer: option A".to_owned(),
            "4.3 · answer (text): Only inside a room.".to_owned(),
            "4.3 · reopen".to_owned(),
            "4.4 · defer".to_owned(),
            "4.5 · explore: fill a pros/cons table".to_owned(),
            "wrap up · take your recommendation on 4.4, 4.5, then post your Resolution card"
                .to_owned(),
            "prototype feedback: Make the queued state louder.".to_owned(),
        ]
    );

    // Handled: nothing pending, no `delivered` line was ever needed, and Send 2 goes.
    r.patch("05", &json!({ "status": "waiting", "handled": 1 }));
    assert_eq!(r.pending("05"), ["no Sends above handled 1"]);
    assert!(send_log(&r, "05").iter().all(|line| line["type"] == "send"));
    stage_accept(&r, "05", "4.2");
    assert_eq!(send_ok(&r, "05")["n"], 2);
    let pending = r.pending("05");
    assert!(pending[0].starts_with("SEND 2 · "), "{pending:?}");
    assert!(
        !pending.iter().any(|line| line.starts_with("SEND 1 ")),
        "{pending:?}"
    );
}

#[test]
fn a_torn_send_log_line_is_skipped_and_later_appends_keep_earlier_bytes() {
    // from test/seam1/07-send.test.ts ("a persisted torn line is skipped, and
    // later appends never change earlier bytes")
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    send_ok(&r, "04");
    r.patch("04", &json!({ "handled": 1 }));
    let path = r.w.instance().send_log(&r.effort, "04").expect("a path");
    let mut bytes = std::fs::read(&path).expect("the log");
    bytes.extend_from_slice(br#"{"v":2,"type":"send","n":2,"at":"#);
    std::fs::write(&path, &bytes).expect("a torn line");
    let view = r.view("04");
    assert_eq!(view["sends"]["sends"].as_array().map(Vec::len), Some(1));
    assert_eq!(view["sends"]["next"], 2);

    stage_accept(&r, "04", "4.2");
    assert_eq!(send_ok(&r, "04")["n"], 2);
    let after = std::fs::read(&path).expect("the log");
    assert!(after.starts_with(&bytes), "an earlier byte changed");
    let numbers: Vec<Value> = send_log(&r, "04").iter().map(|l| l["n"].clone()).collect();
    assert_eq!(numbers, [json!(1), json!(2)]);
}

#[test]
fn a_torn_whole_send_line_keeps_its_number_and_no_number_is_given_twice() {
    // review S1.1: a Send line torn at its newline is a whole line once the
    // next line lands after it, so its number is taken
    let r = offline_world();
    waiting(&r, "04", "grilling");
    stage_accept(&r, "04", "4.1");
    send_ok(&r, "04");
    r.patch("04", &json!({ "handled": 1 }));
    let path = r.w.instance().send_log(&r.effort, "04").expect("a path");
    let mut torn = send_log(&r, "04")[0].clone();
    torn["n"] = json!(2);
    let mut bytes = std::fs::read(&path).expect("the log");
    bytes.extend_from_slice(torn.to_string().as_bytes());
    std::fs::write(&path, &bytes).expect("a torn whole line");
    assert_eq!(r.view("04")["sends"]["next"], 2);

    stage_accept(&r, "04", "4.2");
    let rev = revision(&r.view("04"));
    let answer = send_post(&r, "04", 2, rev);
    assert_eq!(
        (answer.status, answer.code(), answer.error()),
        (
            409,
            Some("send-gate"),
            Some("Send #2 is not the next free number (#3): reload the room")
        )
    );
    // review R1: the refusal finished the torn line on disk, so a reload
    // reads the number the writer counted and the room is not stuck.
    bytes.push(b'\n');
    assert_eq!(std::fs::read(&path).expect("the log"), bytes);
    assert_eq!(r.view("04")["sends"]["next"], 3);
    r.patch("04", &json!({ "handled": 2 }));
    assert_eq!(send_ok(&r, "04")["n"], 3);
}

// ---------------------------------------------------------------------------
// Accepting the Resolution card (ticket 46's note)

/// Room 04 waiting on an ordinary Card and a Resolution card proposing
/// terms only, neither with a recommendation.
fn proposing(r: &Rooms) {
    r.create("04", "grilling", &[]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [
            { "id": "4.1", "round": 1, "title": "How long do journals keep history?" },
            { "id": "R", "round": 2, "title": "The room proposes to resolve", "resolution": {
                "decision": "Journals keep thirty days.",
                "adr": { "kind": "terms-only" }, "terms": ["Journal"], "assumptions": [],
            } },
        ] }),
    );
}

#[test]
fn an_accept_on_an_ordinary_card_without_a_recommendation_is_refused_as_invalid() {
    // from test/seam1/24-resolution-accept.test.ts ("an accept on an ordinary
    // Card without a recommendation is still refused as invalid, and nothing changes")
    let r = offline_world();
    proposing(&r);
    let s = snap(&r, "04", "4.1");
    let fields = items(
        json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "accept" },
        "snapshot": s }, "replies": [] } } }),
    );
    let line = refused(&r, || stage_post(&r, "04", 0, &fields), 400, "invalid");
    assert_eq!(line, "Card 4.1 has no recommendation to accept");
    assert_eq!(revision(&r.view("04")), 0);
}

#[test]
fn an_accept_on_the_resolution_card_is_staged_sent_and_pending_until_resolved() {
    // from test/seam1/24-resolution-accept.test.ts ("an accept on a Resolution
    // card without a recommendation is staged and Sent"); ticket 46's
    // `resolution_accept.rs` reads the same line from the room's side
    let r = offline_world();
    proposing(&r);
    stage_accept(&r, "04", "R");
    assert_eq!(send_ok(&r, "04")["n"], 1);
    assert_eq!(
        send_log(&r, "04")[0]["actions"],
        json!([{ "kind": "answer", "card": "R", "answer": { "kind": "accept" } }])
    );
    let at = send_log(&r, "04")[0]["at"].as_u64().expect("a stamp");
    assert_eq!(
        r.pending("04"),
        [
            format!(
                "SEND 1 · from Bernardo on the Board · created by agent-flow · 1 action · {}",
                iso(at)
            ),
            "R · answer: resolution accepted".to_owned(),
        ]
    );
    r.patch(
        "04",
        &json!({ "status": "resolved", "handled": 1, "resolution": { "kind": "terms-only" },
                 "cards": [{ "id": "R", "status": "answered", "answer": {
                     "choice": { "kind": "accept" }, "via": { "kind": "send", "n": 1 } } }] }),
    );
    assert_eq!(r.pending("04"), ["no Sends above handled 1"]);
    assert_eq!(r.view("04")["readOnly"], "resolved");
}

// ---------------------------------------------------------------------------
// The routes' refusals (API-8)

#[test]
fn both_routes_are_behind_the_gate_the_session_and_the_origin() {
    // API-8: 403 without the gate, 401 unsigned or lapsed, 403 for a wrong
    // Origin, 400 for a body outside the schema, on both routes.
    let r = offline_world();
    waiting(&r, "04", "grilling");
    let staging = json!({ "base": 0, "items": items(json!({})) }).to_string();
    let sending = json!({ "expected": 1, "revision": 0 }).to_string();
    let routes = [
        (staged_path(&r, "04"), staging),
        (send_path(&r, "04"), sending),
    ];
    let http = || r.w.fixture.http();
    for (path, body) in &routes {
        let unlisted = (FORWARDED_FOR, UNLISTED_DEVICE.ip);
        let answer = http().post(path, &[WRITE[0], WRITE[1], unlisted], body);
        assert_eq!(
            (answer.status, answer.code()),
            (403, Some("gate")),
            "{path}"
        );
        let answer = http().without_header(LOGIN_HEADER).post(path, &WRITE, body);
        assert_eq!(
            (answer.status, answer.code()),
            (403, Some("gate")),
            "{path}"
        );
        let answer = http().unsigned().post(path, &WRITE, body);
        assert_eq!(
            (answer.status, answer.code(), answer.error()),
            (
                401,
                Some("session"),
                Some("the request carries no single DPoP proof")
            ),
            "{path}"
        );
        let answer = http().post(path, &[("origin", "https://evil.example"), WRITE[1]], body);
        assert_eq!(
            (answer.status, answer.code(), answer.error()),
            (403, Some("origin"), Some("a write needs the page's Origin")),
            "{path}"
        );
        for bad in ["[]", r#"{"base":0}"#, r#"{"expected":0,"revision":0}"#] {
            let answer = http().post(path, &WRITE, bad);
            assert_eq!(
                (answer.status, answer.code()),
                (400, Some("invalid")),
                "{path} {bad}"
            );
        }
    }
    clock(&r).advance(Duration::from_secs(31 * 24 * 60 * 60));
    for (path, body) in &routes {
        let answer = http().post(path, &WRITE, body);
        assert_eq!(
            (answer.status, answer.code(), answer.error()),
            (
                401,
                Some("session"),
                Some("the session lapsed after 30 days unused")
            ),
            "{path}"
        );
    }
    assert!(send_log(&r, "04").is_empty());
    assert!(!staged_file(&r, "04").exists());
}
