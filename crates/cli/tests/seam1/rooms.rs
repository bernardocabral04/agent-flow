//! Room Records through the binary (ticket 46; ADR 0003, 0013, 0030, 0031;
//! VRB-7, VRB-11, OP-4): `agent-flow room create` starts a room's Record, or
//! stamps a re-launched room's new thread and keeps every Card, and prints
//! the room's Board link; `room patch` merges a patch by the patch rules;
//! `room pending` prints every Send above the Record's handled mark, as the
//! Board delivers it. Each refusal is one line, exit 1, and leaves every
//! journal byte-for-byte unchanged. The `room` route serves the folded room.
//!
//! The top of this file is the room world `room_types.rs` and
//! `resolution_accept.rs` share: the effort world of `status_record.rs`, with
//! main's decision tickets recorded from `fixtures/rooms/`, and each room's
//! commands run from its own thread.
//!
//! Ported from matt-board's `test/seam1/05-rooms.test.ts`, and the `room
//! pending` case of `07-send.test.ts`. Not ported: the Board's copies of a
//! RESOLVED file, an ADR and a Prototype file (store copies lazily when it
//! serves one, ownership decision C11), the Prototype's URL on the configured
//! origin (the `prototype` route's, ticket 60), the refusal of a Prototype
//! file that cannot be read (with lazy copies a Record may name a file gone
//! since, which the `prototype` route reads as gone), and the profile and
//! session checks (a thread id is the address, ADR 0030).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::fixture::{ARRIVAL, Fixture, Outcome, POLL, T3_ENVIRONMENT};
use crate::status_record::{MAIN_THREAD, SCRATCH, World, lines, node};
use crate::support::clock::T0;
use crate::support::frames;

// ---------------------------------------------------------------------------
// The room world (shared by the ticket-46 areas)

/// The model every room's create records.
pub const MODEL: [&str; 4] = ["--provider", "anthropic", "--model", "claude-opus-5-5"];

/// The thread room `NN` runs on: `t-room-NN`.
pub fn room_thread(room: &str) -> String {
    format!("t-room-{room}")
}

/// The path of a ticket-46 fixture file, `fixtures/rooms/<rel>`.
pub fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/rooms")
        .join(rel)
}

/// The effort world with an open effort and its decision tickets recorded.
pub struct Rooms {
    pub w: World,
    pub effort: String,
}

impl Rooms {
    /// A fresh world: an effort opened by main, and decision tickets 04, 05
    /// and 06 recorded from `fixtures/rooms/issues/`.
    pub fn new() -> Rooms {
        Rooms::with_tickets(&["04-layout.md", "05-send-button.md", "06-naming.md"])
    }

    /// A fresh world recording these decision tickets.
    pub fn with_tickets(tickets: &[&str]) -> Rooms {
        let w = World::new();
        let effort = w.open(&[]);
        let rooms = Rooms { w, effort };
        for name in tickets {
            let path = rooms.place(&format!("issues/{name}"));
            rooms.main(&["ticket", &path]);
        }
        rooms
    }

    /// Copies `fixtures/rooms/<rel>` to `<scratch>/<rel>`; returns its path.
    pub fn place(&self, rel: &str) -> String {
        let text = std::fs::read_to_string(fixture_path(rel)).expect("a fixture file");
        self.w.write(rel, &text)
    }

    /// A status write by main that must land; returns its line.
    pub fn main(&self, args: &[&str]) -> String {
        self.w.record(&self.effort, "main", args)
    }

    /// The RESOLVED file room `NN`'s create names.
    pub fn resolved(&self, room: &str) -> String {
        self.w
            .repo
            .join(SCRATCH)
            .join(format!("ROOM-{room}-RESOLVED.md"))
            .display()
            .to_string()
    }

    /// `room --effort <effort> --room <NN> <args…>` from `thread` (none: no
    /// `T3CODE_THREAD_ID`), with `stdin` when given.
    pub fn run(
        &self,
        thread: Option<&str>,
        room: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> Outcome {
        let mut all = vec!["room", "--effort", &self.effort, "--room", room];
        all.extend_from_slice(args);
        self.w.run_from(thread, &all, stdin)
    }

    /// `room create` from the room's own thread: name `Room-NN`, `kind`, the
    /// world's RESOLVED file, the model, and `extra`.
    pub fn create_args(&self, room: &str, kind: &str, extra: &[&str]) -> Vec<String> {
        let mut args: Vec<String> = ["create", "--name", &format!("Room-{room}"), "--kind", kind]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        args.extend(["--resolved".to_owned(), self.resolved(room)]);
        args.extend(MODEL.iter().map(|s| (*s).to_owned()));
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        args
    }

    /// A create that must land, from `thread`: prints the Board link alone.
    pub fn create_from(&self, thread: &str, room: &str, kind: &str, extra: &[&str]) {
        let args = self.create_args(room, kind, extra);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.run(Some(thread), room, &args, None);
        assert_eq!(
            (out.code, out.err.as_slice(), out.out.as_slice()),
            (0, &[][..], &[self.link(room)][..]),
            "{args:?}: {out:?}"
        );
    }

    /// A create that must land, from the room's own thread.
    pub fn create(&self, room: &str, kind: &str, extra: &[&str]) {
        self.create_from(&room_thread(room), room, kind, extra);
    }

    /// The room's Board link, as `create` prints it.
    pub fn link(&self, room: &str) -> String {
        format!(
            "{}/e/{T3_ENVIRONMENT}/{}/rooms/{room}",
            self.w.instance().page_origin(),
            self.effort
        )
    }

    /// A patch from `thread` that must land: prints `patched room NN`.
    pub fn patch_from(&self, thread: &str, room: &str, patch: &Value) {
        let text = patch.to_string();
        let out = self.run(Some(thread), room, &["patch"], Some(&text));
        assert_eq!(
            (out.code, out.err.as_slice(), out.out.as_slice()),
            (0, &[][..], &[format!("patched room {room}")][..]),
            "{patch}: {out:?}"
        );
    }

    /// A patch from the room's own thread that must land.
    pub fn patch(&self, room: &str, patch: &Value) {
        self.patch_from(&room_thread(room), room, patch);
    }

    /// A room command that must be refused: exit 1, one
    /// `agent-flow room <sub>:` line, nothing on stdout, and the efforts
    /// directory byte-for-byte unchanged. Returns the line.
    pub fn refused(
        &self,
        thread: Option<&str>,
        room: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> String {
        let before = self.w.snapshot();
        let out = self.run(thread, room, args, stdin);
        assert_eq!(out.code, 1, "{args:?}: {out:?}");
        assert!(out.out.is_empty(), "{args:?}: {out:?}");
        assert_eq!(out.err.len(), 1, "{args:?}: {out:?}");
        assert!(
            out.err[0].starts_with(&format!("agent-flow room {}: ", args[0])),
            "{out:?}"
        );
        assert_eq!(self.w.snapshot(), before, "{args:?}: the efforts changed");
        out.err[0].clone()
    }

    /// A patch from the room's own thread that must be refused; its line.
    pub fn patch_refused(&self, room: &str, patch: &str) -> String {
        self.refused(Some(&room_thread(room)), room, &["patch"], Some(patch))
    }

    /// Room `NN`'s journal.
    pub fn journal(&self, room: &str) -> PathBuf {
        self.w
            .instance()
            .room_journal(&self.effort, room)
            .expect("a journal path")
    }

    /// The `room` route's answer for room `NN`.
    pub fn get_room(&self, room: &str) -> crate::fixture::HttpAnswer {
        let path = format!("/api/efforts/{}/rooms/{room}", self.effort);
        self.w.fixture.http().get(&path, &[])
    }

    /// The `room` route's view; asserts a 200.
    pub fn view(&self, room: &str) -> Value {
        let answer = self.get_room(room);
        assert_eq!(answer.status, 200, "room {room}: {answer:?}");
        answer.body
    }

    /// The `effort` route's model, live or at `at`.
    pub fn model(&self, at: Option<u64>) -> Value {
        self.w.model(&self.effort, at)
    }

    /// `room pending` from the room's own thread: exit 0 and nothing on
    /// stderr; its stdout lines.
    pub fn pending(&self, room: &str) -> Vec<String> {
        let out = self.run(Some(&room_thread(room)), room, &["pending"], None);
        assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
        out.out
    }

    /// Appends Send log lines to room `NN`'s Send log, as the daemon writes
    /// them (ticket 55's appends).
    pub fn log_sends(&self, room: &str, lines: &[Value]) {
        let path = self
            .w
            .instance()
            .send_log(&self.effort, room)
            .expect("a Send log path");
        append(&path, lines);
    }
}

/// Appends each value as one line to the file at `path`, making its folders.
pub fn append(path: &Path, lines: &[Value]) {
    use std::io::Write as _;
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("the file");
    for line in lines {
        writeln!(file, "{line}").expect("the line");
    }
}

/// `line` is `expected`, or its start when a long temp path took the line
/// past a refusal's length cap (cut with `...`).
pub fn assert_cut(line: &str, expected: &str) {
    let kept = line.strip_suffix("...").unwrap_or(line);
    assert!(
        line == expected || (kept.len() < expected.len() && expected.starts_with(kept)),
        "{line}\nexpected {expected}"
    );
}

/// The view's Card `id`, folded; panics on a missing or broken one.
pub fn card<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["record"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|c| c["kind"] == "card" && c["card"]["id"] == id)
        .map(|c| &c["card"])
        .unwrap_or_else(|| panic!("no Card {id} in {}", view["record"]["cards"]))
}

/// The ids of the view's Cards, in order.
pub fn card_ids(view: &Value) -> Vec<String> {
    view["record"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .map(|c| c["card"]["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The model's summary of room `NN`.
pub fn summary<'a>(model: &'a Value, room: &str) -> &'a Value {
    model["rooms"]
        .as_array()
        .expect("rooms")
        .iter()
        .find(|r| r["room"] == room)
        .unwrap_or_else(|| panic!("no room {room} in {}", model["rooms"]))
}

/// One Send log `send` line.
pub fn send_line(n: u32, at: u64, room: &str, actions: Value) -> Value {
    json!({
        "type": "send", "v": agent_flow_schema::version::CURRENT_VERSION, "n": n, "at": at,
        "address": { "harness": "codex-t3", "threadId": room_thread(room) },
        "actions": actions,
    })
}

/// The ISO time `room pending` heads a Send with.
pub fn iso(millis: u64) -> String {
    jiff::Timestamp::from_millisecond(i64::try_from(millis).expect("a time"))
        .expect("a time")
        .strftime("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

/// Card 4.1 of matt-board's fixture.
pub fn card41() -> Value {
    json!({
        "id": "4.1", "round": 1, "title": "Where does the attention list sit?",
        "body": "Top of home, or in the Sidebar.",
        "options": [{ "letter": "A", "text": "Top of home" }, { "letter": "B", "text": "Sidebar only" }],
        "recommendation": { "option": "A", "text": "Top of home", "why": "It is the first thing to check." },
        "durable": true,
        "thread": [{ "who": "agent", "text": "Ask me anything about it." }],
    })
}

/// Card 4.2 of matt-board's fixture.
pub fn card42() -> Value {
    json!({ "id": "4.2", "round": 1, "title": "How wide is the Sidebar?" })
}

// ---------------------------------------------------------------------------
// `room create`

#[test]
fn create_stamps_the_rooms_thread_and_prints_its_board_link() {
    // from test/seam1/05-rooms.test.ts ("stamps the room's address from its
    // environment and prints its Board link on the configured origin"); the
    // address is the room's thread (ADR 0030), the link names the Environment
    let r = Rooms::new();
    r.create("04", "grilling", &[]);

    assert_eq!(
        lines(&r.journal("04")),
        [json!({
            "v": agent_flow_schema::version::CURRENT_VERSION,
            "at": T0,
            "effort": r.effort,
            "writer": "room:04",
            "op": {
                "verb": "create",
                "address": { "harness": "codex-t3", "threadId": "t-room-04" },
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": "decision:04",
                "name": "Room-04",
                "kind": "grilling",
                "resolvedPath": r.resolved("04"),
            },
        })]
    );

    let view = r.view("04");
    assert_eq!(
        (
            &view["ticket"],
            &view["label"],
            &view["title"],
            &view["broken"],
            &view["readOnly"]
        ),
        (
            &json!("decision:04"),
            &json!("04"),
            &json!("Board layout"),
            &Value::Null,
            &Value::Null
        )
    );
    let record = &view["record"];
    assert_eq!(
        record,
        &json!({
            "name": "Room-04", "kind": "grilling", "type": null, "status": "working", "since": T0,
            "handled": 0,
            "address": { "harness": "codex-t3", "threadId": "t-room-04" },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "resolution": null, "cards": [], "prototype": null,
        })
    );
    assert_eq!(view["sends"]["handled"], 0);
    assert_eq!(view["sends"]["next"], 1);

    // The effort's model names the room on its ticket, and the write is a moment.
    let model = r.model(None);
    let room = summary(&model, "04");
    assert_eq!(
        (
            &room["ticket"],
            &room["name"],
            &room["kind"],
            &room["status"],
            &room["thread"]
        ),
        (
            &json!("decision:04"),
            &json!("Room-04"),
            &json!("grilling"),
            &json!("working"),
            &json!("t-room-04")
        )
    );
    assert_eq!(&node(&model, "decision:04")["room"], room);
    let moments = model["moments"].as_array().expect("moments");
    assert_eq!(
        (
            &moments.last().expect("a moment")["at"],
            &moments.last().expect("a moment")["writer"]
        ),
        (&json!(T0), &json!("room:04"))
    );
}

#[test]
fn create_from_claude_stamps_the_claude_harness_and_session() {
    // new in agent-flow (ADR 0030): on Claude the address carries the session
    let r = Rooms::new();
    let args = r.create_args("04", "grilling", &[]);
    let mut all = vec!["room", "--effort", r.effort.as_str(), "--room", "04"];
    all.extend(args.iter().map(String::as_str));
    let mut command = r.w.fixture.command(&all);
    command
        .env("T3CODE_THREAD_ID", "t-room-04")
        .env("CLAUDECODE", "1")
        .env("CLAUDE_CODE_SESSION_ID", "session-04");
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!((out.code, out.err.len()), (0, 0), "{out:?}");
    assert_eq!(
        lines(&r.journal("04"))[0]["op"]["address"],
        json!({ "harness": "claude-t3", "threadId": "t-room-04", "claudeSessionId": "session-04" })
    );
}

#[test]
fn create_without_a_thread_its_model_or_an_effort_is_refused_and_writes_nothing() {
    // from test/seam1/05-rooms.test.ts ("refuses a create without the room's
    // environment, and a room of an effort that does not exist"); the room's
    // model is new in agent-flow (the room Record's header carries it)
    let r = Rooms::new();
    let create = r.create_args("06", "grilling", &[]);
    let create: Vec<&str> = create.iter().map(String::as_str).collect();
    let line = r.refused(None, "06", &create, None);
    assert_eq!(
        line,
        "agent-flow room create: run it from a T3 thread (T3CODE_THREAD_ID is not set)"
    );

    let without_model = &create[..create.len() - MODEL.len()];
    let line = r.refused(Some("t-room-06"), "06", without_model, None);
    assert_eq!(
        line,
        "agent-flow room create: agent: a room records its provider and model"
    );

    let before = r.w.snapshot();
    let mut nowhere = vec!["room", "--effort", "nowhere-2025-12-12", "--room", "06"];
    nowhere.extend_from_slice(&create);
    let out = r.w.run_from(Some("t-room-06"), &nowhere, None);
    assert_eq!(
        (out.code, out.out.len(), out.err.as_slice()),
        (
            1,
            0,
            &["agent-flow room create: effort nowhere-2025-12-12 is not open: it has no readable open line".to_owned()][..]
        ),
        "{out:?}"
    );
    assert_eq!(r.w.snapshot(), before);
    assert_eq!(r.get_room("06").status, 404);
}

#[test]
fn a_relaunched_rooms_create_stamps_its_new_thread_and_keeps_every_card() {
    // from test/seam1/05-rooms.test.ts ("a room re-spawned under a new name
    // re-registers its name and address without resetting its Cards"); the
    // old thread's patch is refused (ADR 0030: a thread id is the address)
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch("04", &json!({ "status": "waiting", "cards": [card41()] }));
    r.w.clock().advance(Duration::from_secs(1));

    let args = r.create_args("04", "grilling", &[]);
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    args[2] = "Room-04-Again";
    let out = r.run(Some("t-room-04-b"), "04", &args, None);
    assert_eq!(
        (out.code, out.err.as_slice(), out.out.as_slice()),
        (0, &[][..], &[r.link("04")][..]),
        "{out:?}"
    );
    let view = r.view("04");
    assert_eq!(view["record"]["name"], "Room-04-Again");
    assert_eq!(
        view["record"]["address"],
        json!({ "harness": "codex-t3", "threadId": "t-room-04-b" })
    );
    assert_eq!(view["record"]["status"], "waiting");
    assert_eq!(card_ids(&view), ["4.1"]);
    assert_eq!(card(&view, "4.1")["title"], card41()["title"]);

    // The old thread is no longer the room's.
    let line = r.patch_refused("04", r#"{ "cards": [{ "id": "4.1", "durable": false }] }"#);
    assert_eq!(
        line,
        "agent-flow room patch: room 04's Record belongs to Room-04-Again on thread t-room-04-b; a re-launched room runs room create first"
    );
    // The new thread patches, and the Record keeps its address.
    r.patch_from(
        "t-room-04-b",
        "04",
        &json!({ "cards": [{ "id": "4.1", "body": "Again." }] }),
    );
    let view = r.view("04");
    assert_eq!(card(&view, "4.1")["body"], "Again.");
    assert_eq!(view["record"]["address"]["threadId"], "t-room-04-b");
}

#[test]
fn a_resolved_file_outside_the_repo_is_refused_and_leaves_no_room() {
    // from test/seam1/05-rooms.test.ts ("a create naming a RESOLVED file
    // outside the effort's repo is refused and leaves no room behind")
    let r = Rooms::new();
    let outside =
        r.w.fixture
            .root()
            .join("ROOM-06-RESOLVED.md")
            .display()
            .to_string();
    let mut args = r.create_args("06", "grilling", &[]);
    let at = args
        .iter()
        .position(|a| a == "--resolved")
        .expect("--resolved")
        + 1;
    args[at] = outside.clone();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let line = r.refused(Some("t-room-06"), "06", &args, None);
    assert_cut(
        &line,
        &format!("agent-flow room create: resolvedPath: {outside} is outside the effort's repo"),
    );
    assert_eq!(r.get_room("06").status, 404);
}

#[test]
fn a_create_never_changes_the_rooms_kind() {
    // from test/seam1/05-rooms.test.ts ("a create cannot change the room's kind")
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    let args = r.create_args("04", "prototype", &[]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let line = r.refused(Some("t-room-04"), "04", &args, None);
    assert_eq!(
        line,
        "agent-flow room create: room 04 is a grilling room: a create never changes its kind"
    );
}

// ---------------------------------------------------------------------------
// `room patch`

/// [`Rooms::new`]'s world, whose daemon's reach follows the fake T3 (ticket
/// 51): a room reads its liveness from T3, and offline while main is down.
fn reaching() -> Rooms {
    let w = World::with(
        Fixture::builder()
            .t3_scenes(&["shell-subscribe"])
            .with(frames::reach),
    );
    let effort = w.open(&[]);
    let r = Rooms { w, effort };
    for name in ["04-layout.md", "05-send-button.md", "06-naming.md"] {
        let path = r.place(&format!("issues/{name}"));
        r.main(&["ticket", &path]);
    }
    r
}

/// T3 shows main's thread and room `room`'s thread idle (a recorded
/// `completed` row); returns once the live model reads main live and the
/// room idle.
fn idle(r: &Rooms, room: &str) {
    // A push before the reach's snapshot is lost to it: wait for T3's answer.
    let started = Instant::now();
    while r.model(None)["liveness"]["t3Answers"] != true {
        assert!(started.elapsed() < ARRIVAL, "the reach never answered");
        std::thread::sleep(POLL);
    }
    for thread in [MAIN_THREAD.to_owned(), room_thread(room)] {
        r.w.fixture.t3().set_thread(&frames::with(
            frames::thread_row("dispatch", None),
            &[("id", json!(thread))],
        ));
    }
    let started = Instant::now();
    loop {
        let model = r.model(None);
        let room_idle = model["rooms"]
            .as_array()
            .expect("rooms")
            .iter()
            .any(|r| r["room"] == room && r["liveness"] == "idle");
        if model["liveness"]["mainLive"] == true && room_idle {
            return;
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "T3's threads never reached the model: {} {}",
            model["liveness"],
            model["rooms"]
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn a_patch_merges_by_the_patch_rules_and_the_command_stamps_every_time() {
    // from test/seam1/05-rooms.test.ts ("a new Card needs only id, round and
    // title …", "null deletes a key, fields merge one level deep …", "an
    // explore table is stamped, and a status change stamps since")
    let r = reaching();
    r.create("04", "grilling", &[]);
    idle(&r, "04");

    r.w.clock().advance(Duration::from_secs(60));
    let first = r.w.clock().now();
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [card41(), card42()] }),
    );
    let view = r.view("04");
    assert_eq!(
        (&view["record"]["status"], &view["record"]["since"]),
        (&json!("waiting"), &json!(first))
    );
    assert_eq!(
        view["status"],
        json!({ "kind": "waiting", "since": first, "handled": 0 })
    );
    assert_eq!(card_ids(&view), ["4.1", "4.2"]);
    let c41 = card(&view, "4.1");
    for key in [
        "round",
        "title",
        "body",
        "options",
        "recommendation",
        "durable",
    ] {
        assert_eq!(c41[key], card41()[key], "{key}");
    }
    assert_eq!(
        (
            &c41["dependsOn"],
            &c41["status"],
            &c41["answer"],
            &c41["updated"],
            &c41["explore"],
            &c41["resolution"]
        ),
        (
            &json!([]),
            &json!("open"),
            &Value::Null,
            &json!(false),
            &Value::Null,
            &Value::Null
        )
    );
    assert_eq!(
        c41["thread"],
        json!([{ "who": "agent", "text": "Ask me anything about it.", "at": first }])
    );
    let c42 = card(&view, "4.2");
    assert_eq!(
        (
            &c42["body"],
            &c42["options"],
            &c42["recommendation"],
            &c42["thread"],
            &c42["durable"]
        ),
        (
            &json!(""),
            &json!([]),
            &Value::Null,
            &json!([]),
            &json!(false)
        )
    );

    // null deletes, keys merge one level deep, threads append, and an
    // unchanged status keeps since; this patch comes from --file
    r.w.clock().advance(Duration::from_secs(60));
    let second = r.w.clock().now();
    let file = r.w.write(
        "patch-04.json",
        &json!({ "status": "waiting", "cards": [
            { "id": "4.1", "recommendation": null, "body": "Top of home, the Sidebar, or both.",
              "thread": [{ "who": "agent", "text": "I changed my mind." }], "updated": true },
            { "id": "4.3", "round": 2, "title": "Does the strip jump across efforts?", "dependsOn": ["4.1"] },
        ] })
        .to_string(),
    );
    let out = r.run(Some("t-room-04"), "04", &["patch", "--file", &file], None);
    assert_eq!(
        (out.code, out.err.as_slice(), out.out.as_slice()),
        (0, &[][..], &["patched room 04".to_owned()][..]),
        "{out:?}"
    );
    let view = r.view("04");
    assert_eq!(view["record"]["since"], first);
    let c41 = card(&view, "4.1");
    assert_eq!(c41["recommendation"], Value::Null);
    assert_eq!(c41["body"], "Top of home, the Sidebar, or both.");
    assert_eq!(c41["options"], card41()["options"]);
    assert_eq!(
        (&c41["durable"], &c41["updated"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        c41["thread"],
        json!([
            { "who": "agent", "text": "Ask me anything about it.", "at": first },
            { "who": "agent", "text": "I changed my mind.", "at": second },
        ])
    );
    assert_eq!(card_ids(&view), ["4.1", "4.2", "4.3"]);
    assert_eq!(card(&view, "4.3")["dependsOn"], json!(["4.1"]));

    // an explore table is stamped, and a status change stamps since
    r.w.clock().advance(Duration::from_secs(60));
    let third = r.w.clock().now();
    let rows = json!([
        { "option": "Top of home", "pros": "Seen first", "cons": "Pushes the cards down" },
        { "option": "Sidebar only", "pros": "Always there", "cons": "Narrow" },
    ]);
    r.patch(
        "04",
        &json!({ "status": "working", "cards": [{ "id": "4.1", "explore": { "rows": rows } }] }),
    );
    let view = r.view("04");
    assert_eq!(
        (&view["record"]["status"], &view["record"]["since"]),
        (&json!("working"), &json!(third))
    );
    assert_eq!(
        card(&view, "4.1")["explore"],
        json!({ "rows": rows, "at": third })
    );
    assert_eq!(lines(&r.journal("04")).len(), 4);
}

#[test]
fn a_bad_patch_is_one_line_and_leaves_every_journal_unchanged() {
    // from test/seam1/05-rooms.test.ts ("a bad patch (%s) prints one line …",
    // "a patch carrying an explicit time (%s) is rejected", "a patch that
    // lowers handled is refused", "… a patch before the room's create")
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "handled": 2, "cards": [card41(), card42()] }),
    );
    let cases: [(&str, &str); 14] = [
        (
            "{ status: waiting",
            "the patch on stdin is not JSON: key must be a string at line 1 column 3",
        ),
        (
            r#"{ "status": "waiting", "mood": "fine" }"#,
            "the patch: unknown field `mood`, expected one of `status`, `handled`, `resolution`, `cards`, `prototype`",
        ),
        (
            r#"{ "status": "sleeping" }"#,
            "the patch: unknown variant `…`, expected one of `waiting`, `working`, `resolved`",
        ),
        (
            r#"{ "cards": [{ "id": "4.9", "round": 1 }] }"#,
            "no Card 4.9 in the Record (ids: 4.1, 4.2); a new Card needs title",
        ),
        (
            r#"{ "cards": [{ "id": "4.1", "recommendation": { "option": "Z", "text": "Z", "why": "?" } }] }"#,
            "cards: Card 4.1: its recommendation names no option Z",
        ),
        (
            r#"{ "cards": [{ "id": "4.2", "dependsOn": ["9.9"] }] }"#,
            "cards: Card 4.2: no Card 9.9",
        ),
        (
            r#"{ "prototype": { "question": "?", "branch": "UI", "file": "/tmp/p.html", "version": 1 } }"#,
            "prototype: only a prototype room has a Prototype",
        ),
        (
            r#"{ "status": "resolved" }"#,
            "resolution: a resolved room names its ADR or terms only",
        ),
        (
            r#"{ "cards": [{ "id": "4.1", "thread": [{ "who": "agent", "text": "hi", "at": 1 }] }] }"#,
            "never pass a time (cards.0.thread.0.at): the command stamps every write",
        ),
        (
            r#"{ "status": "working", "since": 1000 }"#,
            "never pass a time (since): the command stamps every write",
        ),
        (
            r#"{ "cards": [{ "id": "4.1", "explore": { "rows": [{ "option": "A", "pros": "", "cons": "" }], "at": 5 } }] }"#,
            "never pass a time (cards.0.explore.at): the command stamps every write",
        ),
        (
            r#"{ "prototype": { "version": 2, "versionAt": 5 } }"#,
            "never pass a time (prototype.versionAt): the command stamps every write",
        ),
        (
            r#"{ "handled": 1 }"#,
            "handled only goes up (it is 2, not 1)",
        ),
        (
            "",
            "the patch: nothing on stdin; give it as JSON in a quoted here-document",
        ),
    ];
    let wrong: Vec<(String, String)> = cases
        .iter()
        .map(|(patch, reason)| {
            (
                r.patch_refused("04", patch),
                format!("agent-flow room patch: {reason}"),
            )
        })
        .filter(|(line, expected)| line != expected)
        .collect();
    assert_eq!(wrong, [], "the lines refused, and the lines expected");
    // Before the room's create, and from no thread.
    let line = r.refused(
        Some("t-room-06"),
        "06",
        &["patch"],
        Some(r#"{ "status": "waiting" }"#),
    );
    assert_eq!(
        line,
        "agent-flow room patch: room 06 has no Record yet: its first write is room create"
    );
    let line = r.refused(None, "04", &["patch"], Some(r#"{ "status": "waiting" }"#));
    assert_eq!(
        line,
        "agent-flow room patch: run it from a T3 thread (T3CODE_THREAD_ID is not set)"
    );
    let missing = r.w.repo.join("missing.json").display().to_string();
    let line = r.refused(
        Some("t-room-04"),
        "04",
        &["patch", "--file", &missing],
        None,
    );
    assert_eq!(
        line,
        format!("agent-flow room patch: cannot read {missing}: entity not found")
    );
}

#[test]
fn an_answer_typed_in_the_conversation_reads_via_conversation() {
    // from test/seam1/05-rooms.test.ts ("an answer recorded via transcript
    // shows on its Card with no Send number"), "via transcript" now "via
    // conversation" in the model and the docs (spec "The room Record")
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [card41(), card42()] }),
    );
    r.patch(
        "04",
        &json!({ "cards": [
            { "id": "4.1", "status": "answered",
              "answer": { "choice": { "kind": "option", "option": "B" }, "via": { "kind": "conversation" } } },
            { "id": "4.2", "status": "answered",
              "answer": { "choice": { "kind": "text", "text": "About 240 px." }, "via": { "kind": "conversation" } } },
        ] }),
    );
    let view = r.view("04");
    assert_eq!(
        card(&view, "4.1")["answer"],
        json!({ "choice": { "kind": "option", "option": "B" }, "via": { "kind": "conversation" } })
    );
    assert_eq!(card(&view, "4.1")["status"], "answered");
    assert_eq!(
        card(&view, "4.2")["answer"]["via"],
        json!({ "kind": "conversation" })
    );
    assert_eq!(view["sends"]["sends"], json!([]));

    // A new write says conversation: "transcript" is matt-board's word, read
    // only from a Legacy line.
    let line = r.patch_refused(
        "04",
        r#"{ "cards": [{ "id": "4.1", "answer": { "choice": { "kind": "accept" }, "via": { "kind": "transcript" } } }] }"#,
    );
    assert_eq!(
        line,
        "agent-flow room patch: the patch: unknown variant `…`, expected one of `send`, `wrap-up`, `conversation`"
    );

    // The docs say it the new way only.
    let docs = r.w.fixture.run(&["docs"]);
    assert_eq!(docs.code, 0, "{docs:?}");
    let text = docs.out.join("\n");
    assert!(text.contains("via conversation"), "{text}");
    assert!(!text.contains("via transcript"), "{text}");
}

#[test]
fn a_room_resolves_only_through_its_record() {
    // from test/seam1/05-rooms.test.ts ("with a persisted RESOLVED file and the
    // Record still waiting, the room is waiting live and scrubbed", "after the
    // Record's resolved write the room is resolved from that write's time, and
    // its ticket carries the ADR", "a resolved room cannot be moved back")
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch("04", &json!({ "status": "waiting", "cards": [card41()] }));

    // The room wrote its ADR and RESOLVED file, then stopped before its Record.
    let adr = r.place("docs/0007-board-layout.md");
    std::fs::write(
        r.resolved("04"),
        std::fs::read(fixture_path("docs/ROOM-04-RESOLVED.md")).expect("the fixture"),
    )
    .expect("the RESOLVED file");
    r.w.clock().advance(Duration::from_secs(60));
    let before = r.w.clock().now();
    assert_eq!(r.view("04")["record"]["status"], "waiting");
    for model in [r.model(None), r.model(Some(before))] {
        assert_eq!(summary(&model, "04")["status"], "waiting");
        assert_eq!(node(&model, "decision:04")["adr"], Value::Null);
        assert_eq!(summary(&model, "04")["readOnly"], Value::Null);
    }

    // Its ADR must lie inside the effort's repo.
    let resolve = |path: &str| {
        json!({ "status": "resolved", "resolution": { "kind": "adr", "path": path } }).to_string()
    };
    let outside = r.w.fixture.root().join("0007-elsewhere.md");
    std::fs::write(&outside, "# Elsewhere\n").expect("an ADR outside the repo");
    let outside = outside.display().to_string();
    assert_cut(
        &r.patch_refused("04", &resolve(&outside)),
        &format!(
            "agent-flow room patch: resolution: the ADR {outside} is outside the effort's repo"
        ),
    );

    r.w.clock().advance(Duration::from_secs(60));
    let resolved_at = r.w.clock().now();
    r.patch(
        "04",
        &json!({
            "status": "resolved", "handled": 0,
            "resolution": { "kind": "adr", "path": adr },
            "cards": [{ "id": "R", "round": 2, "title": "Resolution", "resolution": {
                "decision": "A sidebar, an attention table and swimlanes.",
                "adr": { "kind": "adr", "title": "The Board is a sidebar, an attention table and swimlanes" },
                "terms": ["Sidebar", "Swimlane"], "assumptions": [],
            } }],
        }),
    );
    let view = r.view("04");
    assert_eq!(view["record"]["status"], "resolved");
    assert_eq!(
        view["record"]["resolution"],
        json!({ "kind": "adr", "path": adr })
    );
    assert_eq!(
        view["status"],
        json!({ "kind": "resolved", "since": resolved_at, "resolution": { "kind": "adr", "path": adr } })
    );
    assert_eq!(view["readOnly"], "resolved");
    assert_eq!(
        card(&view, "R")["resolution"]["adr"],
        json!({ "kind": "adr", "title": "The Board is a sidebar, an attention table and swimlanes" })
    );
    for model in [r.model(None), r.model(Some(resolved_at))] {
        assert_eq!(summary(&model, "04")["status"], "resolved");
        assert_eq!(summary(&model, "04")["readOnly"], "resolved");
        let found = &node(&model, "decision:04")["adr"];
        assert_eq!(
            (&found["path"], &found["title"]),
            (
                &json!(adr),
                &json!("The Board is a sidebar, an attention table and swimlanes")
            )
        );
    }
    let scrubbed = r.model(Some(before));
    assert_eq!(summary(&scrubbed, "04")["status"], "waiting");
    assert_eq!(node(&scrubbed, "decision:04")["adr"], Value::Null);

    let line = r.patch_refused("04", r#"{ "status": "waiting" }"#);
    assert_eq!(
        line,
        "agent-flow room patch: room 04 is resolved: its status never changes again"
    );
}

#[test]
fn a_prototype_room_names_its_prototype_inside_the_scratch_dir() {
    // from test/seam1/05-rooms.test.ts ("its view names the question, branch,
    // version and note …", "a version bump restamps versionAt, a note-only
    // patch does not …", "feedback entries append and are stamped …", "a
    // Prototype file outside the effort's scratch dir is refused")
    let r = Rooms::new();
    let file = r.place("docs/send-button.html");
    r.create("05", "prototype", &[]);

    r.w.clock().advance(Duration::from_secs(60));
    let first = r.w.clock().now();
    r.patch(
        "05",
        &json!({ "status": "waiting", "prototype": {
            "question": "How does the Send button read?", "branch": "UI", "file": file,
            "version": 1, "note": "Three states.",
        } }),
    );
    let prototype = |r: &Rooms| r.view("05")["record"]["prototype"]["prototype"].clone();
    assert_eq!(
        prototype(&r),
        json!({
            "question": "How does the Send button read?", "branch": "UI", "file": file,
            "version": 1, "versionAt": first, "note": "Three states.", "feedback": [],
            "captureBranch": null,
        })
    );

    // A note-only patch keeps versionAt; a version bump restamps it.
    r.w.clock().advance(Duration::from_secs(60));
    r.patch(
        "05",
        &json!({ "prototype": { "note": "Three states, bigger." } }),
    );
    assert_eq!(prototype(&r)["versionAt"], first);
    r.w.clock().advance(Duration::from_secs(60));
    let bump = r.w.clock().now();
    r.patch(
        "05",
        &json!({ "prototype": { "version": 2, "note": "Now with a queued state." } }),
    );
    assert_eq!(
        (&prototype(&r)["version"], &prototype(&r)["versionAt"]),
        (&json!(2), &json!(bump))
    );

    // Feedback appends, stamped.
    r.w.clock().advance(Duration::from_secs(60));
    let fed = r.w.clock().now();
    r.patch(
        "05",
        &json!({ "prototype": { "feedback": [{ "who": "agent", "text": "Revised per your note." }] } }),
    );
    assert_eq!(
        prototype(&r)["feedback"],
        json!([{ "who": "agent", "text": "Revised per your note.", "at": fed }])
    );

    // A Prototype file outside the effort's scratch dir is refused.
    let outside = r.w.repo.join("elsewhere/secret.html");
    std::fs::create_dir_all(outside.parent().expect("a folder")).expect("the folder");
    std::fs::write(&outside, "<p>not the effort's</p>").expect("the file");
    let outside = outside.display().to_string();
    let line = r.patch_refused(
        "05",
        &json!({ "prototype": { "file": outside, "version": 3 } }).to_string(),
    );
    assert_cut(
        &line,
        &format!(
            "agent-flow room patch: prototype: its file {outside} is outside the effort's scratch dir"
        ),
    );
}

#[test]
fn a_room_on_a_dropped_ticket_is_read_only_and_an_unknown_room_is_404() {
    // from test/seam1/05-rooms.test.ts ("a room on a ticket main recorded
    // dropped is read-only, and a waiting room is not", "an unknown room is 404")
    let r = Rooms::new();
    r.create("06", "grilling", &[]);
    r.patch("06", &json!({ "status": "waiting", "cards": [card42()] }));
    assert_eq!(r.view("06")["readOnly"], Value::Null);

    r.main(&["state", "06", "dropped"]);
    let view = r.view("06");
    assert_eq!(
        (&view["readOnly"], &view["record"]["status"]),
        (&json!("dropped"), &json!("waiting"))
    );
    let model = r.model(None);
    assert_eq!(summary(&model, "06")["readOnly"], "dropped");
    assert_eq!(node(&model, "decision:06")["room"]["readOnly"], "dropped");

    let unknown = r.get_room("09");
    assert_eq!(unknown.status, 404, "{unknown:?}");
    assert!(unknown.error().is_some(), "{unknown:?}");
}

#[test]
fn a_broken_line_stays_and_a_later_write_keeps_every_earlier_byte() {
    // from test/seam1/05-rooms.test.ts ("a malformed line is a broken line of
    // the model, a torn line is skipped, and later writes keep every earlier
    // byte"); the broken line's own cases are revalidate.rs's (ticket 45)
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch("04", &json!({ "status": "waiting", "cards": [card41()] }));
    let journal = r.journal("04");
    {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&journal)
            .expect("the journal");
        file.write_all(b"{ not json\n{\"v\":2,\"at\":")
            .expect("the bytes");
    }
    let before = std::fs::read(&journal).expect("the journal");
    let view = r.view("04");
    assert_eq!(view["record"]["status"], "waiting");
    assert_eq!(card(&view, "4.1")["title"], card41()["title"]);

    r.patch(
        "04",
        &json!({ "cards": [{ "id": "4.1", "durable": false }] }),
    );
    let after = std::fs::read(&journal).expect("the journal");
    assert_eq!(
        &after[..before.len()],
        &before[..],
        "an earlier byte changed"
    );
    assert_eq!(card(&r.view("04"), "4.1")["durable"], false);
}

#[test]
fn a_rooms_create_is_a_moment_and_its_ticket_is_never_research_again() {
    // from test/seam1/05-rooms.test.ts ("a decision ticket with a room is
    // never research, from the room's create on")
    let r = Rooms::with_tickets(&["07-transport.md"]);
    assert_eq!(r.model(None)["phase"], "research");
    r.w.clock().advance(Duration::from_secs(60));
    let created = r.w.clock().now();
    r.create("07", "grilling", &[]);
    let model = r.model(None);
    assert_eq!(model["phase"], "decisions");
    let last = model["moments"]
        .as_array()
        .expect("moments")
        .last()
        .cloned();
    assert_eq!(
        last,
        Some(json!({ "at": created, "writer": "room:07", "phase": "decisions" }))
    );
    assert_eq!(r.model(Some(created - 1))["phase"], "research");
}

// ---------------------------------------------------------------------------
// What a room may never write

#[test]
fn a_room_never_writes_a_status_record() {
    // OP-4: a room writes only its own Record
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    let before = r.w.snapshot();
    let out = r.w.run_from(
        Some("t-room-04"),
        &[
            "status", "--effort", &r.effort, "--as", "room:04", "next", "mine",
        ],
        None,
    );
    assert_eq!(
        (out.code, out.out.len(), out.err.as_slice()),
        (
            1,
            0,
            &["agent-flow status: a room never writes a Status Record".to_owned()][..]
        ),
        "{out:?}"
    );
    assert_eq!(r.w.snapshot(), before);
}

#[test]
fn a_room_write_from_another_environment_is_refused() {
    // new in agent-flow (ADR 0031; the note from 45's merge): an effort lives
    // in its Environment for life, and a room's write is checked like main's
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    let id_file = r.w.instance().t3_environment_id_file();
    std::fs::write(&id_file, "env-other\n").expect("another Environment");
    let refusal = format!(
        "effort {} lives in Environment {T3_ENVIRONMENT}, and this is Environment env-other; nothing was written",
        r.effort
    );
    let line = r.patch_refused("04", r#"{ "status": "waiting" }"#);
    assert_eq!(line, format!("agent-flow room patch: {refusal}"));
    let args = r.create_args("05", "prototype", &[]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let line = r.refused(Some("t-room-05"), "05", &args, None);
    assert_eq!(line, format!("agent-flow room create: {refusal}"));
}

// ---------------------------------------------------------------------------
// `room pending`

#[test]
fn pending_prints_only_what_is_pending_and_nothing_after_it_is_applied() {
    // from test/seam1/07-send.test.ts ("room pending prints Send N headed SEND
    // N · from Bernardo on the Board · with every action"), its Sends logged
    // as the daemon logs them (ticket 55); ADR 0009: the Send log decides
    let r = Rooms::new();
    r.create("05", "prototype", &[]);
    r.patch(
        "05",
        &json!({ "status": "waiting", "cards": [
            card41(), card42(),
            { "id": "4.3", "round": 1, "title": "Where do asks go?" },
            { "id": "4.4", "round": 1, "title": "Dots or numbers?",
              "recommendation": { "option": null, "text": "Dots", "why": "Quieter." } },
            { "id": "4.5", "round": 1, "title": "J/K?",
              "recommendation": { "option": null, "text": "Yes", "why": "Vim habits." } },
        ] }),
    );
    assert_eq!(r.pending("05"), ["no Sends above handled 0"]);

    let (at1, at2) = (T0 + 5_000, T0 + 9_000);
    let send1 = send_line(
        1,
        at1,
        "05",
        json!([
            { "kind": "answer", "card": "4.1", "answer": { "kind": "accept" } },
            { "kind": "thread", "card": "4.1", "text": "Top, but compact.\nAnd quiet." },
            { "kind": "answer", "card": "4.2", "answer": { "kind": "option", "option": "A" } },
            { "kind": "answer", "card": "4.3", "answer": { "kind": "text", "text": "Only inside a room." } },
            { "kind": "reopen", "card": "4.3" },
            { "kind": "defer", "card": "4.4" },
            { "kind": "explore", "card": "4.5" },
            { "kind": "wrap-up", "cards": ["4.4", "4.5"] },
            { "kind": "prototype-feedback", "text": "Make the queued state louder." },
        ]),
    );
    let send2 = send_line(2, at2, "05", json!([{ "kind": "defer", "card": "4.2" }]));
    // Logged out of order, Send 1 twice and delivered once: printed once
    // each, in number order.
    r.log_sends(
        "05",
        &[
            send2.clone(),
            send1.clone(),
            json!({ "type": "delivered", "v": agent_flow_schema::version::CURRENT_VERSION, "n": 1, "at": at1 + 1 }),
            send1,
        ],
    );
    let head = |n: u32, k: &str, at: u64| {
        format!(
            "SEND {n} · from Bernardo on the Board · created by agent-flow · {k} · {}",
            iso(at)
        )
    };
    let block2 = vec![head(2, "1 action", at2), "4.2 · defer".to_owned()];
    let mut both = vec![
        head(1, "9 actions", at1),
        "4.1 · answer: accept your recommendation".to_owned(),
        "4.1 · thread: Top, but compact.".to_owned(),
        "  And quiet.".to_owned(),
        "4.2 · answer: option A".to_owned(),
        "4.3 · answer (text): Only inside a room.".to_owned(),
        "4.3 · reopen".to_owned(),
        "4.4 · defer".to_owned(),
        "4.5 · explore: fill a pros/cons table".to_owned(),
        "wrap up · take your recommendation on 4.4, 4.5, then post your Resolution card".to_owned(),
        "prototype feedback: Make the queued state louder.".to_owned(),
        String::new(),
    ];
    both.extend(block2.clone());
    assert_eq!(r.pending("05"), both);

    // The room applies Send 1: only Send 2 is pending.
    r.patch("05", &json!({ "handled": 1 }));
    assert_eq!(r.pending("05"), block2);
    // It applies Send 2: nothing is pending, however often it asks.
    r.patch("05", &json!({ "handled": 2 }));
    for _ in 0..2 {
        assert_eq!(r.pending("05"), ["no Sends above handled 2"]);
    }
}

#[test]
fn pending_before_a_create_or_in_no_effort_is_refused() {
    // from command/src/verbs/room.ts (`pending` refuses a room with no Record)
    let r = Rooms::new();
    let line = r.refused(Some("t-room-04"), "04", &["pending"], None);
    assert_eq!(
        line,
        "agent-flow room pending: room 04 has no Record yet: its first write is room create"
    );
    let out = r.w.run_from(
        Some("t-room-04"),
        &[
            "room",
            "--effort",
            "nowhere-2025-12-12",
            "--room",
            "04",
            "pending",
        ],
        None,
    );
    assert_eq!(
        (out.code, out.out.len(), out.err.as_slice()),
        (
            1,
            0,
            &["agent-flow room pending: no effort nowhere-2025-12-12".to_owned()][..]
        ),
        "{out:?}"
    );
}

// ---------------------------------------------------------------------------
// Each Card's Send state (ADR 0046)

#[test]
fn the_room_route_serves_each_cards_send_state() {
    // New in agent-flow (ADR 0046; spec "A room's Cards"): read from the Send
    // log and the Record, no Card status. Sent while the room has not handled
    // the Send (queued, then with the room); then taken in, asked back with
    // the room's thread entries since the Send, or continued in the Card of
    // a later Round that depends on it.
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    let card = |id: &str, title: &str| json!({ "id": id, "round": 1, "title": title });
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [
            card41(), card("4.2", "How wide?"), card("4.4", "Does it fold?"), card("4.6", "Untouched?")
        ] }),
    );
    let sent = r.w.clock().now();
    let text = |t: &str| json!({ "kind": "text", "text": t });
    r.log_sends(
        "04",
        &[send_line(
            1,
            sent,
            "04",
            json!([
                { "kind": "answer", "card": "4.1", "answer": { "kind": "option", "option": "B" } },
                { "kind": "answer", "card": "4.2", "answer": text("Narrow") },
                { "kind": "answer", "card": "4.4", "answer": text("Yes") },
            ]),
        )],
    );
    let send_of = |view: &Value, id: &str| {
        view["record"]["cards"]
            .as_array()
            .expect("cards")
            .iter()
            .find(|c| c["card"]["id"] == id)
            .map(|c| c["send"].clone())
            .expect("the Card")
    };
    let view = r.view("04");
    assert_eq!(
        send_of(&view, "4.1"),
        json!({ "kind": "sent", "n": 1, "delivered": null,
            "answer": { "kind": "option", "option": "B" } })
    );
    assert_eq!(
        send_of(&view, "4.2"),
        json!({ "kind": "sent", "n": 1, "delivered": null, "answer": text("Narrow") })
    );
    assert_eq!(send_of(&view, "4.6"), Value::Null);

    let delivered = sent + 1_000;
    r.log_sends(
        "04",
        &[
            json!({ "type": "delivered", "v": agent_flow_schema::version::CURRENT_VERSION,
            "n": 1, "at": delivered }),
        ],
    );
    assert_eq!(send_of(&r.view("04"), "4.1")["delivered"], json!(delivered));

    // The room handles Send 1: it takes 4.1 in, asks back on 4.2 in its
    // thread, and follows 4.4 up in a new Round.
    r.w.clock().advance(std::time::Duration::from_secs(60));
    let via = json!({ "kind": "send", "n": 1 });
    r.patch(
        "04",
        &json!({ "handled": 1, "cards": [
            { "id": "4.1", "status": "answered",
              "answer": { "choice": { "kind": "option", "option": "B" }, "via": via } },
            { "id": "4.2", "thread": [{ "who": "agent", "text": "Narrow how?" }] },
            { "id": "4.4", "status": "answered", "answer": { "choice": text("Yes"), "via": via } },
            { "id": "4.5", "round": 2, "title": "Then how far?", "dependsOn": ["4.4"] },
        ] }),
    );
    let journal = std::fs::read_to_string(r.journal("04")).expect("the journal");
    let last: Value = serde_json::from_str(journal.lines().last().expect("a line")).expect("JSON");
    let view = r.view("04");
    assert_eq!(
        send_of(&view, "4.1"),
        json!({ "kind": "taken-in", "n": 1, "at": last["at"] })
    );
    assert_eq!(
        send_of(&view, "4.2"),
        json!({ "kind": "asked-back", "n": 1, "answer": text("Narrow"), "threadNew": 1 })
    );
    assert_eq!(
        send_of(&view, "4.4"),
        json!({ "kind": "continued-in", "card": "4.5" })
    );
    assert_eq!(send_of(&view, "4.5"), Value::Null);
    assert_eq!(send_of(&view, "4.6"), Value::Null);
}
