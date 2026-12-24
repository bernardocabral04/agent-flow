//! The drill's rows through the binary (ticket 54; ADR 0019, 0021, 0022,
//! 0023, 0030, 0033; DRL-5): one world per row and per threshold edge, just
//! under and just over, read through `agent-flow drill`. Every world is
//! `drill.rs`'s: the effort written through the store as main writes it, on
//! the test clock, git a fake answering a clean worktree; T3 is the fake T3
//! behind the daemon, each thread a row recorded from a real T3 0.1.15
//! (`frames::thread_row`) with only the fields a case names changed.
//!
//! Here: the rooms' rows from their Record, their Send log and their
//! thread; the tickets without a lane, with every `QUEUED` reason (the
//! OpenAI lane slot, this effort's and the Environment's, included) and the
//! Sub-session count from Records alone, a Reviewer's `detach` included; the
//! effort's row; a lane's rows by its ticket's state and its thread; the
//! Orch's and the Reviewer's rows. The lane table's liveness rows are
//! `drill_lanes.rs`'s, the ladder `drill_ladder.rs`'s.
//!
//! The top of this file is the rows world the other drill areas share.
//!
//! Ported from matt-board's `test/seam1/44-drill-rows.test.ts`, the Mod's
//! agent list replaced by T3's thread state (ADR 0030). Not ported: the
//! effort's `TICK-MISSING` and `TICK-EXPIRING` rows, main's session report
//! and the tick rows' place before `REQUIRES-ATTENTION` (retired, DRL-4); the `UNKNOWN` effort row with no Mod (the T3
//! reach replaced the Mod; a drill with no T3 facts is the WARN of
//! `drill.rs`); and `OFFLINE` for a claimed research ticket whose helper is
//! not listed (a helper is a native subagent with no thread of its own, ADR
//! 0033, so the drill reads its ticket's room only).

use agent_flow_compiler::drill::{IDLE_GRACE, SPAWN_GRACE};
use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber};
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::{Value, json};

use crate::drill::{EFFORT, MIN, Report, World};
use crate::support::frames;
use crate::support::programs::Answer;

// ---------------------------------------------------------------------------
// The rows world (shared by the ticket-54 areas)

/// A second, in milliseconds.
pub const SEC: u64 = 1_000;

/// The spawn grace, in milliseconds.
pub const GRACE: u64 = SPAWN_GRACE.0;

/// The idle grace, in milliseconds.
pub const IDLE: u64 = IDLE_GRACE.0;

/// The scene whose last row is a thread idle after its turn (`completed`).
pub const IDLE_SCENE: &str = "dispatch";

/// The scene whose last row is a thread in a turn (`starting`).
pub const TURN_SCENE: &str = "launch-thread";

/// The scene whose last row is a turn that died on an API error.
pub const API_ERROR_SCENE: &str = "failed-api-error";

/// The scene whose last row holds a background step (`sleep 40`).
pub const STEP_SCENE: &str = "waiting-background";

/// The synthetic scene whose last row's model message opens a reply word.
pub const REPLY_SCENE: &str = "synthetic-assistant-reply";

/// `ms` epoch milliseconds as T3 writes a time.
pub fn iso(ms: u64) -> String {
    jiff::Timestamp::from_millisecond(i64::try_from(ms).expect("epoch ms"))
        .expect("a timestamp")
        .to_string()
}

/// T3 shows `thread` as the last row of `scene`, with `fields` changed.
pub fn show(w: &World, thread: &str, scene: &str, fields: &[(&str, Value)]) {
    let mut all = vec![("id", json!(thread))];
    all.extend(fields.iter().cloned());
    w.fixture
        .t3()
        .set_thread(&frames::with(frames::thread_row(scene, None), &all));
}

/// T3 shows `thread` archived, as the last row of `scene`.
pub fn archive(w: &World, thread: &str, scene: &str) {
    w.fixture.t3().set_archived_thread(&frames::with(
        frames::thread_row(scene, None),
        &[("id", json!(thread))],
    ));
}

/// The thread's model message, opening `text`, written at `at` (the
/// recorded synthetic message, its text and time changed).
pub fn said(text: &str, at: u64) -> (&'static str, Value) {
    let mut message = frames::thread_row(REPLY_SCENE, None)["latestVisibleMessage"].clone();
    message["text"] = json!(text);
    message["updatedAt"] = json!(iso(at));
    ("latestVisibleMessage", message)
}

/// Its recorded background step running (`sleep 40`); `awaited` by its turn
/// or left behind as the turn ended.
pub fn step(awaited: bool) -> (&'static str, Value) {
    let mut tasks = frames::thread_row(STEP_SCENE, None)["pendingBackgroundTasks"].clone();
    tasks[0]["awaited"] = json!(awaited);
    ("pendingBackgroundTasks", tasks)
}

/// Its item count.
pub fn items(n: u32) -> (&'static str, Value) {
    ("itemCount", json!(n))
}

/// A child thread of `parent`.
pub fn child_of(parent: &str) -> (&'static str, Value) {
    (
        "lineage",
        json!({ "parentThreadId": parent, "relationshipToParent": null, "rootThreadId": parent }),
    )
}

/// Drills until `subject`'s row reads `diagnosis`: T3's push reaches the
/// daemon's facts on its own time.
pub fn until_row(w: &World, subject: &str, diagnosis: &str) -> Report {
    w.drill_until(&format!("{subject} {diagnosis}"), |r| {
        r.find(subject)
            .is_some_and(|row| row.diagnosis == diagnosis)
    })
}

/// Drills until `subject`'s row reason holds `words`.
pub fn until_reason(w: &World, subject: &str, words: &str) -> Report {
    w.drill_until(&format!("{subject} {words}"), |r| {
        r.find(subject)
            .is_some_and(|row| row.reason.contains(words))
    })
}

/// Lane `n`'s thread, `t-lane-<n>`.
pub fn lane_thread(n: u32) -> String {
    format!("t-lane-{n}")
}

/// The thread room `NN` runs on, `t-room-NN`.
pub fn room_thread(n: u32) -> String {
    format!("t-room-{n:02}")
}

/// Records decision ticket `n`.
pub fn decision(w: &World, n: u32) {
    w.main(json!({
        "verb": "ticket", "path": format!("/home/b/drill/.scratch/e/issues/{n:02}-d.md"),
        "id": format!("decision:{n:02}"), "title": format!("Decision {n}"), "type": null,
        "blockers": []
    }));
}

/// A claimed room on decision ticket `n`: `Room-NN` attached on its thread
/// [`room_thread`], and its Record created from it (status `working`).
pub fn room(w: &World, n: u32) {
    decision(w, n);
    w.state(&format!("decision:{n:02}"), "claimed");
    w.main(json!({
        "verb": "attach", "name": format!("Room-{n:02}"), "role": "room",
        "ticket": format!("decision:{n:02}"), "thread": room_thread(n),
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "harness": "claude-t3", "brief": format!("/home/b/drill/.scratch/e/ROOM-{n:02}-BRIEF.md")
    }));
    room_write(
        w,
        n,
        json!({
            "verb": "create", "address": { "harness": "claude-t3", "threadId": room_thread(n) },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": format!("decision:{n:02}"), "name": format!("Room-{n:02}"),
            "kind": "grilling", "type": "domain",
            "resolvedPath": format!("/home/b/drill/.scratch/e/ROOM-{n:02}-RESOLVED.md")
        }),
    );
}

/// [`room`], T3 showing its thread idle; once the drill reads it.
pub fn idle_room(w: &World, n: u32) {
    room(w, n);
    show(w, &room_thread(n), IDLE_SCENE, &[]);
    until_reason(w, &format!("{n:02}"), "idle, nothing it owes");
}

/// Room `n`'s Record says it waits on Bernardo.
pub fn room_waiting(w: &World, n: u32) {
    room_patch(w, n, json!({ "status": "waiting" }));
}

/// Room `n` patches its Record.
pub fn room_patch(w: &World, n: u32, patch: Value) {
    room_write(
        w,
        n,
        json!({
            "verb": "patch", "address": { "harness": "claude-t3", "threadId": room_thread(n) },
            "patch": patch
        }),
    );
}

/// One write to room `n`'s Record, at the test clock.
fn room_write(w: &World, n: u32, op: Value) {
    let room = RoomNumber::try_from(format!("{n:02}").as_str()).expect("a room");
    let op: RoomOp = serde_json::from_value(op).expect("a room op");
    append_room_write(
        &w.fixture.instance(),
        &EffortId::try_from(EFFORT).expect("an effort id"),
        &room,
        op,
    )
    .expect("the room write lands");
}

/// Send `number` logged to room `n` now, as the daemon's Send pipeline logs
/// one (the pipeline itself is `send.rs`'s).
pub fn send(w: &World, n: u32, number: u32) {
    let path = w
        .fixture
        .instance()
        .send_log(EFFORT, &format!("{n:02}"))
        .expect("the Send log's path");
    std::fs::create_dir_all(path.parent().expect("its folder")).expect("the Send log's folder");
    let line = json!({
        "type": "send", "v": 2, "n": number, "at": w.clock().now(),
        "address": { "harness": "claude-t3", "threadId": room_thread(n) },
        "actions": [{ "kind": "answer", "card": "1", "answer": { "kind": "accept" } }]
    });
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{line}\n"));
    std::fs::write(&path, text).expect("the Send log line");
}

/// Main opens an ask of `kind`, naming `ticket` when given.
pub fn ask(w: &World, kind: &str, ticket: Option<&str>) {
    let options = if kind == "secret" {
        json!([])
    } else {
        json!([{ "letter": "A", "text": "go on" }])
    };
    let mut op = json!({
        "verb": "ask-open", "kind": kind,
        "card": { "title": "Which way?", "body": "", "options": options }
    });
    if kind == "consent" {
        op["card"]["consent"] = json!("A");
    }
    if let Some(ticket) = ticket {
        op["ticket"] = json!(ticket);
    }
    w.main(op);
}

/// Main closes ask `number`.
pub fn ask_closed(w: &World, number: u32) {
    w.main(json!({
        "verb": "ask-closed", "ask": number, "via": { "kind": "conversation" },
        "answer": { "kind": "option", "option": "A" }
    }));
}

/// Attaches `name` in `role` on build ticket `n`, on thread `t-<name>`.
pub fn attach(w: &World, name: &str, role: &str, n: u32) {
    w.main(json!({
        "verb": "attach", "name": name, "role": role, "ticket": format!("build:{n:02}"),
        "thread": format!("t-{name}"),
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "harness": "claude-t3", "brief": format!("/home/b/drill/.scratch/e/{name}-BRIEF.md")
    }));
}

/// Main detaches `name`.
pub fn detach(w: &World, name: &str) {
    w.main(json!({ "verb": "detach", "name": name }));
}

/// Records build ticket `n` owning `owns`, pinned to OpenAI.
pub fn pinned(w: &World, n: u32, owns: &[&str]) {
    w.main(json!({
        "verb": "ticket", "path": format!("/home/b/drill/.scratch/e/build-issues/{n:02}-t.md"),
        "id": format!("build:{n:02}"), "title": format!("Ticket {n}"), "type": null,
        "blockers": [], "owns": owns,
        "pin": { "provider": "openai", "model": "gpt-6.2-sol" }
    }));
}

/// A lane on build ticket `n` on provider OpenAI (Codex), working.
pub fn openai_lane(w: &World, n: u32) {
    w.build(n, &[&format!("src/{n}.rs")], &[]);
    w.main(json!({
        "verb": "attach", "name": format!("Lane-{n:02}"), "role": "lane",
        "ticket": format!("build:{n:02}"), "thread": lane_thread(n),
        "agent": { "provider": "openai", "model": "gpt-6.2-sol" },
        "harness": "codex-t3", "brief": format!("/home/b/drill/.scratch/e/LANE-{n:02}-BRIEF.md"),
        "worktree": World::worktree(n), "branch": format!("feat/{n:02}"), "base": "feat/e"
    }));
    w.state(&format!("build:{n:02}"), "working");
}

/// Git names these paths uncommitted (untracked) in lane `n`'s worktree.
pub fn uncommitted(w: &World, n: u32, paths: &[&str]) {
    let out: String = paths.iter().map(|p| format!("?? {p}\u{0}")).collect();
    w.git_answers(
        &World::worktree(n),
        &["status"],
        Answer::new(&[]).stdout(&out),
    );
}

/// Git says lane `n`'s branch last took a commit at `at` (epoch ms).
pub fn committed(w: &World, n: u32, at: u64) {
    w.git_answers(
        &World::worktree(n),
        &["log"],
        Answer::new(&[]).stdout(&format!("{}\n", at / 1000)),
    );
}

/// Runs the report's RECORD block as printed, when it has one: it lands.
pub fn record_printed(w: &World, r: &Report) {
    if r.record.is_some() {
        let out = w.record(r);
        assert_eq!(out.code, 0, "{out:?}");
    }
}

/// Rung 3's action on lane 1's row.
pub const B1_HARD_STOP: &str = "hard stop: `state B1 blocked`, then ask-open a hard stop naming B1";

/// A world whose effort is moving: lane 9 in a turn, so the effort's own
/// row is `OK` and every other row is its own.
pub fn busy() -> World {
    let w = World::live();
    w.lane(9);
    show(&w, &lane_thread(9), TURN_SCENE, &[]);
    until_row(&w, "B9", "OK");
    w
}

/// Asserts a row's tag, kind and diagnosis, and the report's result code
/// by its rows (DRL-5): 1 with an `ACT` row, else 2 with an `ASK` row, else
/// 0.
pub fn assert_row(r: &Report, subject: &str, tag: &str, kind: &str, diagnosis: &str) {
    let row = r.row(subject);
    assert_eq!(
        (row.tag.as_str(), row.kind.as_str(), row.diagnosis.as_str()),
        (tag, kind, diagnosis),
        "{subject}: {:?}",
        r.outcome.out
    );
    let has = |tag: &str| r.rows.iter().any(|row| row.tag == tag);
    let code = if has("ACT") {
        1
    } else if has("ASK") {
        2
    } else {
        0
    };
    assert_eq!(r.code(), code, "the result code: {:?}", r.outcome.out);
}

/// Asserts a row's reason holds `words`.
pub fn assert_reason(r: &Report, subject: &str, words: &str) {
    let reason = &r.row(subject).reason;
    assert!(
        reason.contains(words),
        "{subject}'s reason holds {words:?}: {reason:?}"
    );
}

// ---------------------------------------------------------------------------
// Rooms: their Record, their Send log and their thread only

#[test]
fn unknown_a_claimed_room_with_no_t3_facts_asks_for_the_doorbell() {
    // from test/seam1/44-drill-rows.test.ts ("UNKNOWN: no Mod list for main,
    // and the row cannot be decided from Records alone"): no T3 facts in
    // place of no Mod list.
    let w = World::quiet();
    room(&w, 5);
    let r = w.drill();
    assert_row(&r, "05", "ASK", "room", "UNKNOWN");
    assert_reason(&r, "05", "room Room-05's liveness cannot be read");
    assert_eq!(
        r.row("05").action.as_deref(),
        Some("the doorbell: send it exactly `PENDING 05`")
    );
    assert_eq!(r.code(), 2);
}

#[test]
fn awaiting_main_a_room_resolved_by_its_record_before_main_recorded_it_also_with_no_t3_facts() {
    // from test/seam1/44-drill-rows.test.ts ("AWAITING-MAIN: its Record says
    // resolved and main has not recorded the ticket (a lost RESOLVED); also
    // with no Mod").
    for live in [true, false] {
        let w = if live { World::live() } else { World::quiet() };
        room(&w, 5);
        if live {
            show(&w, &room_thread(5), IDLE_SCENE, &[]);
        }
        room_patch(
            &w,
            5,
            json!({ "status": "resolved", "resolution": { "kind": "terms-only" } }),
        );
        let r = w.drill();
        assert_row(&r, "05", "ACT", "room", "AWAITING-MAIN");
        assert_eq!(
            r.row("05").action.as_deref(),
            Some("do its record step: record its ticket resolved"),
            "live {live}"
        );
    }
}

#[test]
fn lingering_a_room_resolved_and_recorded_whose_thread_is_not_archived_and_archived_no_row() {
    // from test/seam1/44-drill-rows.test.ts ("LINGERING: the ticket resolved
    // and recorded, the room still listed; gone from the list, no row"):
    // archived in T3 in place of gone from the Mod's list.
    let w = busy();
    idle_room(&w, 5);
    room_waiting(&w, 5);
    w.main(json!({
        "verb": "state", "ticket": "decision:05", "state": "resolved",
        "resolution": { "kind": "terms-only" }
    }));
    let r = w.drill();
    assert_row(&r, "05", "ACT", "room", "LINGERING");
    assert_eq!(
        r.row("05").action.as_deref(),
        Some("stop it: detach it and archive its thread")
    );
    archive(&w, &room_thread(5), IDLE_SCENE);
    w.drill_until("room 05's row gone", |r| r.find("05").is_none());
}

#[test]
fn requires_attention_an_open_hard_stop_names_the_rooms_ticket_also_when_its_thread_is_gone() {
    // from test/seam1/44-drill-rows.test.ts ("REQUIRES-ATTENTION: an open
    // hard stop names its ticket, also when the room is gone").
    let w = busy();
    room(&w, 5);
    w.advance(GRACE + MIN);
    ask(&w, "hard-stop", Some("decision:05"));
    let r = w.drill();
    assert_row(&r, "05", "ok", "room", "REQUIRES-ATTENTION");
    assert_reason(
        &r,
        "05",
        "hard-stop ask 1 is open on 05, room Room-05 offline",
    );
}

#[test]
fn offline_a_room_not_seen_past_the_spawn_grace_also_while_it_waits_on_bernardo_and_just_under_no_row_asks()
 {
    // from test/seam1/44-drill-rows.test.ts ("OFFLINE: not listed past the
    // spawn grace, also while it waits on Bernardo; just under, no row
    // asks"): T3 has not shown its thread.
    for waiting in [false, true] {
        let w = busy();
        room(&w, 5);
        if waiting {
            room_waiting(&w, 5);
        }
        w.advance(GRACE - SEC);
        let under = w.drill();
        if waiting {
            assert_row(&under, "05", "ok", "room", "REQUIRES-ATTENTION");
        } else {
            assert_row(&under, "05", "ok", "room", "OK");
            assert_reason(
                &under,
                "05",
                "room Room-05 attached, its thread not seen yet",
            );
        }
        w.advance(SEC);
        let over = w.drill();
        assert_row(&over, "05", "ACT", "room", "OFFLINE");
        assert_eq!(over.row("05").rung, Some(2), "waiting {waiting}");
        assert_eq!(
            over.row("05").action.as_deref(),
            Some("re-spawn it with the same prompt")
        );
        assert_reason(&over, "05", "its thread was never seen in T3");
    }
}

#[test]
fn requires_attention_its_record_says_waiting_and_every_send_is_applied() {
    // from test/seam1/44-drill-rows.test.ts ("REQUIRES-ATTENTION: its Record
    // says waiting and every Send is applied").
    let w = busy();
    idle_room(&w, 5);
    room_waiting(&w, 5);
    w.advance(10 * MIN);
    let r = w.drill();
    assert_row(&r, "05", "ok", "room", "REQUIRES-ATTENTION");
    assert_reason(
        &r,
        "05",
        "its Record says waiting, and every Send is applied",
    );
}

#[test]
fn stalled_idle_its_record_saying_working_for_the_idle_grace_and_the_action_is_the_doorbell() {
    // from test/seam1/44-drill-rows.test.ts ("STALLED: idle, and its Record
    // has said working for the idle grace; the action is exactly PENDING NN").
    let w = busy();
    idle_room(&w, 5);
    w.advance(IDLE - SEC);
    assert_row(&w.drill(), "05", "ok", "room", "OK");
    w.advance(SEC);
    let r = w.drill();
    assert_row(&r, "05", "ACT", "room", "STALLED");
    assert_eq!(r.row("05").rung, Some(1));
    assert_reason(&r, "05", "idle, and its Record says working");
    assert_eq!(
        r.row("05").action.as_deref(),
        Some("the doorbell: send it exactly `PENDING 05`")
    );
}

#[test]
fn stalled_idle_a_logged_send_unapplied_for_the_idle_grace_and_applied_it_waits_on_bernardo() {
    // from test/seam1/44-drill-rows.test.ts ("STALLED: idle, and a logged
    // Send has gone unapplied for the idle grace").
    let w = busy();
    idle_room(&w, 5);
    room_waiting(&w, 5);
    send(&w, 5, 1);
    w.advance(IDLE - SEC);
    // Waiting, with a Send not applied: it does not wait on Bernardo, and
    // the grace has not passed.
    assert_row(&w.drill(), "05", "ok", "room", "OK");
    w.advance(SEC);
    let r = w.drill();
    assert_row(&r, "05", "ACT", "room", "STALLED");
    assert_reason(&r, "05", "idle, and Send 1 is logged and not applied");
    // Applied: it waits on Bernardo again.
    room_patch(&w, 5, json!({ "handled": 1 }));
    assert_row(&w.drill(), "05", "ok", "room", "REQUIRES-ATTENTION");
}

#[test]
fn ok_a_room_in_a_turn_is_never_judged_however_long_its_record_has_said_working() {
    // from test/seam1/44-drill-rows.test.ts ("OK: a room in a turn is never
    // judged, however long its Record has said working").
    let w = World::live();
    room(&w, 5);
    room_patch(&w, 5, json!({ "status": "working" }));
    show(&w, &room_thread(5), TURN_SCENE, &[]);
    until_reason(&w, "05", "in a turn");
    w.advance(3 * 60 * MIN);
    let r = w.drill();
    assert_row(&r, "05", "ok", "room", "OK");
    assert_reason(&r, "05", "in a turn");
    assert_eq!(r.code(), 0, "{:?}", r.outcome);
}

// ---------------------------------------------------------------------------
// Tickets without a lane

#[test]
fn owns_missing_with_no_owned_files_also_while_its_blockers_are_open_and_a_ticket_only_waiting_gets_no_row()
 {
    // from test/seam1/44-drill-rows.test.ts ("OWNS-MISSING: no owned files,
    // also while its blockers are open; a ticket that only waits on a
    // blocker gets no row").
    let w = World::quiet();
    w.build(1, &["src/one.rs"], &[]);
    w.build(2, &["src/two.rs"], &[1]);
    w.build(3, &[], &[1]);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "ticket", "DISPATCHABLE");
    assert!(r.find("B2").is_none(), "{:?}", r.outcome.out);
    assert_row(&r, "B3", "ACT", "ticket", "OWNS-MISSING");
    assert_eq!(
        r.row("B3").action.as_deref(),
        Some(
            "add the ticket's **Owns:** lines, from the lane's branch and uncommitted files, and record it again"
        )
    );
}

#[test]
fn dispatchable_every_ready_ticket_that_can_start_together_in_number_order() {
    // from test/seam1/44-drill-rows.test.ts ("DISPATCHABLE: every ready
    // ticket that can start together, in number order").
    let w = World::quiet();
    w.build(1, &["src/one.rs"], &[]);
    w.build(2, &["src/two.rs"], &[]);
    w.build(3, &["src/three.rs"], &[2]);
    w.state("build:02", "merged");
    let r = w.drill();
    let dispatchable: Vec<&str> = r
        .rows
        .iter()
        .filter(|row| row.diagnosis == "DISPATCHABLE")
        .map(|row| row.subject.as_str())
        .collect();
    assert_eq!(dispatchable, ["B1", "B3"]);
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("dispatch it off the current head")
    );
    assert_reason(&r, "B1", "ready to start, and nothing stops its dispatch");
}

#[test]
fn queued_an_overlap_with_a_ticket_that_has_a_lane_equal_paths_and_a_folder_holding_a_path() {
    // from test/seam1/44-drill-rows.test.ts ("QUEUED: an overlap with a
    // ticket that has a lane, equal paths and a directory holding a path").
    let w = World::quiet();
    w.build(1, &["src/a.rs", "web/"], &[]);
    w.state("build:01", "working");
    w.build(2, &["src/a.rs"], &[]);
    w.build(3, &["web/views/x.tsx"], &[]);
    w.build(4, &["src/"], &[]);
    w.build(5, &["docs/x.md"], &[]);
    let r = w.drill();
    assert_row(&r, "B2", "ok", "ticket", "QUEUED");
    assert_reason(
        &r,
        "B2",
        "ready to start, queued: overlaps B1, which has a lane: src/a.rs",
    );
    assert_row(&r, "B3", "ok", "ticket", "QUEUED");
    assert_reason(&r, "B3", "overlaps B1, which has a lane: web/views/x.tsx");
    assert_row(&r, "B4", "ok", "ticket", "QUEUED");
    assert_reason(&r, "B4", "overlaps B1, which has a lane");
    assert_row(&r, "B5", "ACT", "ticket", "DISPATCHABLE");
}

#[test]
fn queued_an_overlap_with_a_lower_numbered_ready_ticket() {
    // from test/seam1/44-drill-rows.test.ts ("QUEUED: an overlap with a
    // lower-numbered ready ticket").
    let w = World::quiet();
    w.build(1, &["src/"], &[]);
    w.build(2, &["src/b.rs"], &[]);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "ticket", "DISPATCHABLE");
    assert_row(&r, "B2", "ok", "ticket", "QUEUED");
    assert_reason(&r, "B2", "overlaps B1, ready before it: src/b.rs");
}

#[test]
fn queued_the_sub_session_cap_counting_the_tickets_found_dispatchable_in_the_same_pass() {
    // from test/seam1/44-drill-rows.test.ts ("QUEUED: the lane cap, counting
    // the tickets found dispatchable in the same pass"): the Sub-session cap
    // of 10, counted from the Records alone (ADR 0033): eight lanes and a
    // Reviewer open, so one slot; a Reviewer's `detach` frees one.
    let w = World::quiet();
    for n in 1..=8 {
        w.lane(n);
    }
    attach(&w, "Reviewer-01", "reviewer", 1);
    w.build(11, &["src/11.rs"], &[]);
    w.build(12, &["src/12.rs"], &[]);
    let r = w.drill();
    assert_row(&r, "B11", "ACT", "ticket", "DISPATCHABLE");
    assert_row(&r, "B12", "ok", "ticket", "QUEUED");
    assert_reason(
        &r,
        "B12",
        "ready to start, queued: waiting for a free Sub-session: 9 of 10 open",
    );
    // The Reviewer detached: two slots, both dispatchable.
    detach(&w, "Reviewer-01");
    let freed = w.drill();
    assert_row(&freed, "B11", "ACT", "ticket", "DISPATCHABLE");
    assert_row(&freed, "B12", "ACT", "ticket", "DISPATCHABLE");
}

#[test]
fn the_sub_session_count_is_the_records_alone_a_room_until_settled_a_helper_never_a_reviewer_until_detached()
 {
    // New in agent-flow (spec "Seam 1 … What it proves": the Sub-session
    // count from Records alone, a Reviewer's `detach` included): no T3
    // facts, so nothing but the Records counts. Seven lanes, a room, a
    // helper and a Reviewer: the helper never counts, so 9 of 10 open.
    let w = World::quiet();
    for n in 1..=7 {
        w.lane(n);
    }
    room(&w, 5);
    decision(&w, 6);
    w.state("decision:06", "claimed");
    w.main(json!({
        "verb": "attach", "name": "Research-06", "role": "helper", "ticket": "decision:06",
        "agentId": "aResearch06x",
        "agent": { "provider": "anthropic", "model": "claude-opus-5-5" }, "harness": "claude-t3",
        "brief": "/home/b/drill/.scratch/e/RESEARCH-06-BRIEF.md"
    }));
    attach(&w, "Reviewer-02", "reviewer", 2);
    w.build(11, &["src/11.rs"], &[]);
    w.build(12, &["src/12.rs"], &[]);
    let r = w.drill();
    assert_row(&r, "B11", "ACT", "ticket", "DISPATCHABLE");
    assert_reason(&r, "B12", "waiting for a free Sub-session: 9 of 10 open");
    // The room's ticket settles: its room no longer counts.
    w.main(json!({
        "verb": "state", "ticket": "decision:05", "state": "resolved",
        "resolution": { "kind": "terms-only" }
    }));
    let settled = w.drill();
    assert_row(&settled, "B12", "ACT", "ticket", "DISPATCHABLE");
    // A third ticket, and the Reviewer detached: 7 lanes open, three slots.
    w.build(13, &["src/13.rs"], &[]);
    w.build(14, &["src/14.rs"], &[]);
    let full = w.drill();
    assert_reason(&full, "B14", "waiting for a free Sub-session: 8 of 10 open");
    detach(&w, "Reviewer-02");
    let freed = w.drill();
    for subject in ["B11", "B12", "B13"] {
        assert_row(&freed, subject, "ACT", "ticket", "DISPATCHABLE");
    }
    assert_reason(
        &freed,
        "B14",
        "waiting for a free Sub-session: 7 of 10 open",
    );
}

#[test]
fn queued_an_open_ask_that_names_no_ticket_stops_every_dispatch() {
    // from test/seam1/44-drill-rows.test.ts ("QUEUED: %s stops every
    // dispatch": a pr ask, an fyi ask, a hard stop that names no ticket).
    for kind in ["pr", "fyi", "hard-stop"] {
        let w = World::quiet();
        w.build(1, &["src/one.rs"], &[]);
        ask(&w, kind, None);
        let r = w.drill();
        assert_row(&r, "B1", "ok", "ticket", "QUEUED");
        assert_reason(
            &r,
            "B1",
            &format!("ready to start, queued: the open {kind} ask 1 stops every dispatch"),
        );
    }
}

#[test]
fn queued_a_ticket_with_a_lane_and_no_owned_files_holds_every_dispatch() {
    // from test/seam1/44-drill-rows.test.ts ("QUEUED: a ticket with a lane
    // and no owned files").
    let w = World::quiet();
    w.build(1, &[], &[]);
    w.state("build:01", "working");
    w.build(2, &["src/two.rs"], &[]);
    let r = w.drill();
    assert_row(&r, "B2", "ok", "ticket", "QUEUED");
    assert_reason(
        &r,
        "B2",
        "ready to start, queued: the lane of B1 has no owned files",
    );
}

#[test]
fn queued_the_openai_lane_slot_this_efforts_lane_or_one_in_another_effort_of_the_environment() {
    // New in agent-flow (spec "Named defaults": one OpenAI lane slot per
    // Environment; "Seam 1 … What it proves": the drill's `QUEUED` reasons,
    // the OpenAI lane slot included): a ticket pinned to OpenAI queues while
    // an OpenAI lane runs, in this effort or in another of the Environment
    // (the daemon's count); a ticket on another provider does not.
    let w = World::live();
    openai_lane(&w, 1);
    pinned(&w, 2, &["src/two.rs"]);
    w.build(3, &["src/three.rs"], &[]);
    let own = w.drill();
    assert_row(&own, "B2", "ok", "ticket", "QUEUED");
    assert_reason(
        &own,
        "B2",
        "ready to start, queued: waiting for the OpenAI lane slot: another OpenAI lane runs in this Environment",
    );
    assert_row(&own, "B3", "ACT", "ticket", "DISPATCHABLE");
    // The lane merged (a merge detaches it): the slot is free, once the
    // daemon has counted its lanes again.
    w.state("build:01", "merged");
    let freed = until_row(&w, "B2", "DISPATCHABLE");
    assert_row(&freed, "B2", "ACT", "ticket", "DISPATCHABLE");

    // Another effort of this Environment runs an OpenAI lane.
    let other = "other-2025-12-12";
    let write = |op: Value| {
        append_status_write(
            &w.fixture.instance(),
            &EffortId::try_from(other).expect("an effort id"),
            &agent_flow_schema::vocab::Writer::main(),
            serde_json::from_value(op).expect("a status op"),
        )
        .expect("the write lands");
    };
    write(json!({
        "verb": "open", "repoRoot": "/home/b/other", "scratchDir": "/home/b/other/.scratch/o",
        "title": "other", "environment": crate::fixture::T3_ENVIRONMENT,
        "main": { "harness": "claude-t3", "threadId": "t-other-main" }
    }));
    write(json!({
        "verb": "ticket", "path": "/home/b/other/.scratch/o/build-issues/01-t.md",
        "id": "build:01", "title": "Other", "type": null, "blockers": [], "owns": ["src/o.rs"]
    }));
    write(json!({
        "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
        "thread": "t-other-lane-1", "agent": { "provider": "openai", "model": "gpt-6.2-sol" },
        "harness": "codex-t3", "brief": "/home/b/other/.scratch/o/LANE-01-BRIEF.md",
        "worktree": "/home/b/other/.worktrees/01", "branch": "feat/01", "base": "feat/o"
    }));
    write(json!({ "verb": "state", "ticket": "build:01", "state": "working" }));
    let environment = w.drill_until("the other effort's OpenAI lane counted", |r| {
        r.find("B2").is_some_and(|b2| b2.diagnosis == "QUEUED")
    });
    assert_reason(
        &environment,
        "B2",
        "waiting for the OpenAI lane slot: another OpenAI lane runs in this Environment",
    );
    assert_row(&environment, "B3", "ACT", "ticket", "DISPATCHABLE");
}

#[test]
fn a_hard_stop_that_names_a_ticket_never_queues_another_ticket() {
    // from test/seam1/44-drill-rows.test.ts ("a hard stop that names a
    // ticket never queues another ticket"); a consent and a secret ask
    // naming a ticket stop only it too (ADR 0023).
    for kind in ["hard-stop", "consent", "secret"] {
        let w = World::quiet();
        w.lane(1);
        w.state("build:01", "blocked");
        ask(&w, kind, Some("build:01"));
        w.build(2, &["src/two.rs"], &[]);
        let r = w.drill();
        assert_row(&r, "B1", "ok", "lane", "REQUIRES-ATTENTION");
        assert_row(&r, "B2", "ACT", "ticket", "DISPATCHABLE");
    }
}

#[test]
fn a_ticket_without_a_lane_under_a_hard_stop_naming_it_requires_attention_never_dispatchable_nor_owns_missing()
 {
    // from test/seam1/44-drill-rows.test.ts ("a ticket without a lane under
    // a hard stop naming it is REQUIRES-ATTENTION, never DISPATCHABLE nor
    // OWNS-MISSING").
    let w = World::quiet();
    w.build(7, &["src/seven.rs"], &[]);
    w.build(8, &[], &[]);
    ask(&w, "hard-stop", Some("build:07"));
    ask(&w, "hard-stop", Some("build:08"));
    w.build(9, &["src/nine.rs"], &[]);
    let r = w.drill();
    assert_row(&r, "B7", "ok", "ticket", "REQUIRES-ATTENTION");
    assert_reason(&r, "B7", "hard-stop ask 1 is open on B7");
    assert_row(&r, "B8", "ok", "ticket", "REQUIRES-ATTENTION");
    assert_row(&r, "B9", "ACT", "ticket", "DISPATCHABLE");
}

// ---------------------------------------------------------------------------
// The effort's row

#[test]
fn requires_attention_an_ask_that_names_no_ticket_is_open() {
    // from test/seam1/44-drill-rows.test.ts ("REQUIRES-ATTENTION: an ask
    // that names no ticket is open").
    let w = World::quiet();
    ask(&w, "fyi", None);
    let r = w.drill();
    assert_row(&r, "main", "ok", "effort", "REQUIRES-ATTENTION");
    assert_reason(&r, "main", "fyi ask 1 is open and names no ticket");
}

#[test]
fn requires_attention_under_hard_stops_only_with_nothing_left_to_serve() {
    // from test/seam1/44-drill-rows.test.ts ("REQUIRES-ATTENTION under hard
    // stops only with nothing left to serve").
    let w = World::quiet();
    w.lane(1);
    w.state("build:01", "blocked");
    ask(&w, "hard-stop", Some("build:01"));
    let r = w.drill();
    assert_row(&r, "main", "ok", "effort", "REQUIRES-ATTENTION");
    assert_reason(
        &r,
        "main",
        "asks are open on B1, and nothing is left for main to serve",
    );
    assert_eq!(r.code(), 0, "{:?}", r.outcome);
    // Another lane to serve: main is not stopped.
    w.lane(2);
    assert_eq!(w.drill().row("main").diagnosis, "OK");
}

#[test]
fn requires_attention_when_only_hard_stopped_work_is_left_a_stopped_room_a_stopped_ticket_without_a_lane()
 {
    // from test/seam1/44-drill-rows.test.ts ("REQUIRES-ATTENTION when only
    // hard-stopped work is left: a stopped room, a stopped ticket without a
    // lane").
    let rooms = World::quiet();
    room(&rooms, 5);
    ask(&rooms, "hard-stop", Some("decision:05"));
    assert_row(&rooms.drill(), "main", "ok", "effort", "REQUIRES-ATTENTION");

    let tickets = World::quiet();
    tickets.build(7, &["src/seven.rs"], &[]);
    ask(&tickets, "hard-stop", Some("build:07"));
    let r = tickets.drill();
    assert_row(&r, "main", "ok", "effort", "REQUIRES-ATTENTION");
    assert_eq!(r.code(), 0, "{:?}", r.outcome);
}

#[test]
fn parked_only_with_no_open_ask_and_no_room_waiting_on_bernardo() {
    // from test/seam1/44-drill-rows.test.ts ("PARKED only with no open ask
    // and no room waiting on Bernardo").
    let parked = World::quiet();
    parked.build(1, &["src/one.rs"], &[]);
    parked.state("build:01", "merged");
    let r = parked.drill();
    assert_row(&r, "main", "ACT", "effort", "PARKED");
    assert_reason(
        &r,
        "main",
        "nothing is moving and nothing waits on Bernardo",
    );

    let asked = World::quiet();
    ask(&asked, "pr", None);
    assert_row(&asked.drill(), "main", "ok", "effort", "REQUIRES-ATTENTION");

    let waiting = World::live();
    idle_room(&waiting, 5);
    room_waiting(&waiting, 5);
    let r = waiting.drill();
    assert_row(&r, "05", "ok", "room", "REQUIRES-ATTENTION");
    assert_row(&r, "main", "ok", "effort", "OK");
}

// ---------------------------------------------------------------------------
// Lanes, by their ticket's state and their thread

#[test]
fn lingering_the_ticket_merged_its_lanes_thread_not_archived_and_archived_no_row() {
    // from test/seam1/44-drill-rows.test.ts ("LINGERING: the ticket merged,
    // its lane still listed; gone from the list, no row"): archived in T3.
    let w = busy();
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    until_row(&w, "B1", "OK");
    w.state("build:01", "merged");
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "LINGERING");
    assert_reason(
        &r,
        "B1",
        "ticket merged, lane Lane-01's thread is not archived",
    );
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("stop it: detach it and archive its thread")
    );
    archive(&w, &lane_thread(1), IDLE_SCENE);
    w.drill_until("lane 1's row gone", |r| r.find("B1").is_none());
}

#[test]
fn starting_just_under_the_spawn_grace_offline_just_over_on_rung_2() {
    // from test/seam1/44-drill-rows.test.ts ("STARTING, just under the
    // spawn grace; OFFLINE just over, re-spawned on rung 2").
    let w = busy();
    w.lane(1);
    w.advance(GRACE - SEC);
    let under = w.drill();
    assert_row(&under, "B1", "ok", "lane", "STARTING");
    assert_reason(
        &under,
        "B1",
        "lane Lane-01 attached, its thread not seen yet",
    );
    w.advance(SEC);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "OFFLINE");
    assert_eq!(r.row("B1").rung, Some(2));
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("re-spawn it from its brief, same name; recovery report first; attach it again")
    );
}

#[test]
fn unknown_working_with_no_lane_attached_asks_to_attach_it_again_and_attached_it_is_read() {
    // from test/seam1/44-drill-rows.test.ts ("UNKNOWN: no agent id on record
    // and not listed by name, asking for its address; listed by name, it is
    // read"): a lane is attached with its thread, its address (ADR 0030), so
    // no lane's address on record is a ticket working with no lane attached.
    let w = busy();
    w.build(1, &["src/1.rs"], &[]);
    w.state("build:01", "working");
    let r = w.drill();
    assert_row(&r, "B1", "ASK", "lane", "UNKNOWN");
    assert_reason(&r, "B1", "working, and no lane is attached to it");
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("attach it again with its address: its thread, --worktree, --branch and --base")
    );
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    w.state("build:01", "blocked");
    assert_row(
        &until_row(&w, "B1", "BLOCKED"),
        "B1",
        "ACT",
        "lane",
        "BLOCKED",
    );
}

#[test]
fn ready_unreviewed_the_ticket_ready_also_with_its_lane_gone() {
    // from test/seam1/44-drill-rows.test.ts ("READY-UNREVIEWED: ticket
    // ready, also with no agent id on record and the lane gone").
    let w = busy();
    w.lane(1);
    w.state("build:01", "ready");
    w.advance(GRACE);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "READY-UNREVIEWED");
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("review it and give the verdict")
    );
    assert_reason(&r, "B1", "READY at abc1234, lane Lane-01 offline");
}

#[test]
fn a_ready_lane_not_seen_inside_its_spawn_grace_is_not_offline() {
    // from test/seam1/44-drill-rows.test.ts ("a ready lane not listed inside
    // its spawn grace says so, not offline").
    let w = busy();
    w.lane(1);
    w.state("build:01", "ready");
    w.advance(GRACE - SEC);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "READY-UNREVIEWED");
    assert!(!r.row("B1").reason.contains("offline"), "{:?}", r.row("B1"));
}

#[test]
fn accepted_unmerged_the_ticket_accepted() {
    // from test/seam1/44-drill-rows.test.ts ("ACCEPTED-UNMERGED: ticket
    // accepted").
    let w = World::quiet();
    w.lane(1);
    w.state("build:01", "ready");
    w.state("build:01", "accepted");
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "ACCEPTED-UNMERGED");
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("run the merge gate and merge")
    );
}

#[test]
fn blocked_the_question_is_mains_to_answer() {
    // from test/seam1/44-drill-rows.test.ts ("BLOCKED: the question is
    // main's to answer").
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    w.main(
        json!({ "verb": "state", "ticket": "build:01", "state": "blocked", "note": "which one?" }),
    );
    let r = until_row(&w, "B1", "BLOCKED");
    assert_row(&r, "B1", "ACT", "lane", "BLOCKED");
    assert_reason(&r, "B1", "blocked on main");
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("answer it, or open a room")
    );
}

#[test]
fn blocked_waiting_on_a_room_requires_attention_until_the_room_settles_then_blocked() {
    // from test/seam1/44-drill-rows.test.ts ("blocked: REQUIRES-ATTENTION
    // while its --waits-on decision ticket is open, BLOCKED with 'room NN
    // settled' once it settles").
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    room(&w, 5);
    w.main(json!({
        "verb": "state", "ticket": "build:01", "state": "blocked", "waitsOn": "decision:05"
    }));
    let r = w.drill();
    assert_row(&r, "B1", "ok", "lane", "REQUIRES-ATTENTION");
    assert_reason(&r, "B1", "blocked, waiting on room 05");
    w.main(json!({
        "verb": "state", "ticket": "decision:05", "state": "resolved",
        "resolution": { "kind": "terms-only" }
    }));
    let settled = until_row(&w, "B1", "BLOCKED");
    assert_row(&settled, "B1", "ACT", "lane", "BLOCKED");
    assert_reason(&settled, "B1", "blocked on main");
}

#[test]
fn blocked_under_a_hard_stop_naming_it_requires_attention_whatever_the_order_of_the_writes() {
    // from test/seam1/44-drill-rows.test.ts ("blocked: REQUIRES-ATTENTION
    // under a hard stop naming it, whatever the order of the writes").
    for stop_first in [true, false] {
        let w = World::live();
        w.lane(1);
        show(&w, &lane_thread(1), IDLE_SCENE, &[]);
        if stop_first {
            ask(&w, "hard-stop", Some("build:01"));
            w.state("build:01", "blocked");
        } else {
            w.state("build:01", "blocked");
            ask(&w, "hard-stop", Some("build:01"));
        }
        let r = w.drill();
        assert_row(&r, "B1", "ok", "lane", "REQUIRES-ATTENTION");
        assert_reason(&r, "B1", "hard-stop ask 1 is open on B1");
        ask_closed(&w, 1);
        assert_row(
            &until_row(&w, "B1", "BLOCKED"),
            "B1",
            "ACT",
            "lane",
            "BLOCKED",
        );
    }
}

#[test]
fn a_hard_stopped_ticket_whose_lane_is_gone_requires_attention_never_offline() {
    // from test/seam1/44-drill-rows.test.ts ("a hard-stopped ticket whose
    // lane is gone is REQUIRES-ATTENTION, never OFFLINE").
    let w = busy();
    w.lane(1);
    w.state("build:01", "blocked");
    ask(&w, "hard-stop", Some("build:01"));
    w.advance(GRACE + MIN);
    let r = w.drill();
    assert_row(&r, "B1", "ok", "lane", "REQUIRES-ATTENTION");
    assert_reason(&r, "B1", "lane Lane-01 offline");
}

#[test]
fn an_offline_lane_is_re_spawned_only_when_it_has_work() {
    // from test/seam1/44-drill-rows.test.ts ("an offline lane is re-spawned
    // only when it has work: ready, or blocked on Bernardo, keeps its own
    // row").
    let w = busy();
    w.lane(1);
    w.state("build:01", "ready");
    w.lane(2);
    room(&w, 5);
    show(&w, &room_thread(5), TURN_SCENE, &[]);
    w.main(json!({
        "verb": "state", "ticket": "build:02", "state": "blocked", "waitsOn": "decision:05"
    }));
    w.lane(3);
    w.state("build:03", "blocked");
    w.advance(GRACE + MIN);
    let r = w.drill();
    assert_row(&r, "B1", "ACT", "lane", "READY-UNREVIEWED");
    assert_row(&r, "B2", "ok", "lane", "REQUIRES-ATTENTION");
    assert_reason(&r, "B2", "offline");
    assert_row(&r, "B3", "ACT", "lane", "OFFLINE");
    assert_eq!(r.row("B3").rung, Some(2));
}

#[test]
fn a_working_lane_with_no_t3_facts_is_ask_unknown_naming_the_reach_and_in_a_turn_it_is_ok() {
    // from test/seam1/44-drill-rows.test.ts ("a working lane in a turn comes
    // to a liveness row: ASK UNKNOWN, naming lane liveness as the source not
    // read"): with no T3 facts the row names the reach; with them, read.
    let quiet = World::quiet();
    quiet.lane(1);
    let r = quiet.drill();
    assert_row(&r, "B1", "ASK", "lane", "UNKNOWN");
    assert_reason(
        &r,
        "B1",
        "lane Lane-01's liveness cannot be read: the T3 reach gave the drill no facts",
    );
    assert_eq!(
        r.row("B1").action.as_deref(),
        Some("ask it directly, in one line: what are you doing, and what is running?")
    );

    let live = World::live();
    live.lane(1);
    show(&live, &lane_thread(1), TURN_SCENE, &[]);
    let r = until_row(&live, "B1", "OK");
    assert_reason(&r, "B1", "in a turn");
}

#[test]
fn requires_attention_a_permission_prompt_waits_in_t3_for_a_lane_a_room_an_orch_and_a_reviewer() {
    // New in agent-flow (spec "Liveness": a pending runtime request is
    // Requires attention, for a lane too): the recorded permission prompt.
    let w = World::live();
    w.lane(1);
    room(&w, 5);
    attach(&w, "Reviewer-01", "reviewer", 1);
    w.state("build:01", "ready");
    w.lane(2);
    for thread in [lane_thread(2), room_thread(5), "t-Reviewer-01".to_owned()] {
        show(&w, &thread, "permission-prompt", &[]);
    }
    let r = w.drill_until("three prompts read", |r| {
        ["B2", "05", "reviewer:B1"].iter().all(|s| {
            r.find(s)
                .is_some_and(|row| row.diagnosis == "REQUIRES-ATTENTION")
        })
    });
    for (subject, kind) in [("B2", "lane"), ("05", "room"), ("reviewer:B1", "reviewer")] {
        assert_row(&r, subject, "ok", kind, "REQUIRES-ATTENTION");
        assert_reason(&r, subject, "a permission prompt waits in T3");
    }
}

// ---------------------------------------------------------------------------
// Orchs and Reviewers (new in agent-flow)

#[test]
fn an_orch_idle_between_its_lanes_reports_is_ok_and_owed_a_reply_on_its_question() {
    // New in agent-flow (spec "Orchs"): an Orch's turn ends as its lanes
    // report to it, so idle with no reply word is the Orch at work; its
    // QUESTION is owed a reply; its READY is its Group done, main's review.
    let w = World::live();
    w.build_in(3, &["src/three.rs"], "alpha");
    w.main(json!({
        "verb": "attach", "name": "alpha", "role": "orch", "ticket": "build:03",
        "thread": "t-orch-alpha", "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "harness": "claude-t3", "brief": "/home/b/drill/.scratch/e/ORCH-ALPHA-BRIEF.md"
    }));
    show(&w, "t-orch-alpha", IDLE_SCENE, &[]);
    let idle = until_row(&w, "orch:alpha", "OK");
    assert_row(&idle, "orch:alpha", "ok", "orch", "OK");
    assert_reason(
        &idle,
        "orch:alpha",
        "idle between its lanes' reports, nothing running",
    );
    w.advance(30 * MIN);
    assert_eq!(w.drill().row("orch:alpha").diagnosis, "OK");
    let now = w.clock().now();
    show(
        &w,
        "t-orch-alpha",
        IDLE_SCENE,
        &[said("QUESTION which way?", now)],
    );
    let owed = until_row(&w, "orch:alpha", "AWAITING-MAIN");
    assert_row(&owed, "orch:alpha", "ACT", "orch", "AWAITING-MAIN");
    assert_reason(&owed, "orch:alpha", "its last message opens QUESTION");
    show(&w, "t-orch-alpha", IDLE_SCENE, &[said("READY alpha", now)]);
    let done = w.drill_until("the Orch's READY read", |r| {
        r.find("orch:alpha")
            .is_some_and(|row| row.reason.contains("idle after its READY"))
    });
    assert_row(&done, "orch:alpha", "ok", "orch", "OK");
}

#[test]
fn a_reviewers_ready_is_owed_only_while_its_ticket_is_ready_and_it_lingers_until_detached() {
    // New in agent-flow (spec "Reviewers"): a Reviewer reports by ending its
    // turn; after the verdict its READY waits for its next round; its
    // ticket merged, it lingers until main detaches it (its archive is its
    // `detach`).
    let w = World::live();
    w.lane(1);
    show(&w, &lane_thread(1), IDLE_SCENE, &[]);
    w.state("build:01", "ready");
    attach(&w, "Reviewer-01", "reviewer", 1);
    let now = w.clock().now();
    show(
        &w,
        "t-Reviewer-01",
        IDLE_SCENE,
        &[said("READY no findings", now)],
    );
    let owed = until_row(&w, "reviewer:B1", "AWAITING-MAIN");
    assert_row(&owed, "reviewer:B1", "ACT", "reviewer", "AWAITING-MAIN");
    w.state("build:01", "accepted");
    let r = w.drill();
    assert_row(&r, "reviewer:B1", "ok", "reviewer", "OK");
    assert_reason(
        &r,
        "reviewer:B1",
        "idle, its report read; waiting for its next round",
    );
    w.state("build:01", "merged");
    let merged = w.drill();
    assert_row(&merged, "reviewer:B1", "ACT", "reviewer", "LINGERING");
    assert_reason(
        &merged,
        "reviewer:B1",
        "ticket merged, its Reviewer Reviewer-01 is still attached",
    );
    detach(&w, "Reviewer-01");
    assert!(w.drill().find("reviewer:B1").is_none());
}
