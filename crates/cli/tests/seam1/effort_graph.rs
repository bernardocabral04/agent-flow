//! The effort graph through the binary (ticket 45; RS-12, VRB-11, OP-11):
//! main records tickets by path with `agent-flow status … ticket`, and the
//! `effort` route serves their nodes, blocking edges, Swimlanes and depths,
//! the derived `next` and `ready-to-start`, the model at a moment (ghosts,
//! placeholders, moments, range), main's threads, and the broken lines of a
//! torn or malformed journal, which nothing ever rewrites.
//!
//! Ported from matt-board's `test/seam1/03-effort-graph.test.ts`, on the
//! effort world of `status_record.rs`; its tickets are
//! `fixtures/records/03-effort-graph/` (matt-board's `fixtures/03/`).
//!
//! Already ported in `status_record.rs`, so not here: open's minted id and
//! suffix, the refusal table (its `bad/` tickets included), the held lock,
//! concurrent writes and the clock's stamps.
//!
//! Not ported, and why:
//! - the live state directory guard ("pointed at the live state directory
//!   with a test clock set…"): the Instance itself refuses a test clock on a
//!   live instance, so no command reaches a write;
//! - the stale lock directory and the slow-write rename cases ("a lock older
//!   than 10 s is stale…", "a write whose lock was broken…", "a write whose
//!   journal grew under its lock…"): matt-board's lock directory and
//!   temp-file rename are a `flock` and an append in agent-flow, so there is
//!   no stale lock to break and no rename to race;
//! - the Mod-era cases (ticket 09's `main-session` warning) and the
//!   `profile` fields (`profileDir`, the home card's profile): agent-flow has
//!   no Mod and no profile; main is a T3 thread (`main-thread`, ADR 0030);
//! - a ticket path relative to the caller's cwd: a ticket path is absolute
//!   (a relative one is a usage error, in `status_record.rs`);
//! - home's cards (the efforts list, a card's NEXT): another ticket's area;
//!   here the `effort` route alone is asserted;
//! - the Markdown trees of a NEXT line and a state note (`md`, `noteMd`):
//!   the safe Markdown compiler is ticket 59's, and its own area tests them.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use agent_flow_schema::version::CURRENT_VERSION;
use serde_json::{Value, json};

use crate::rooms::Rooms;
use crate::status_record::{MAIN_THREAD, SCRATCH, World, edges, lines, node, ops, ticket_ids};
use crate::support::clock::T0;

// ---------------------------------------------------------------------------
// Helpers

/// The decision and build tickets of matt-board's first case, in the order it
/// records them: out of order, a blocker after the ticket it blocks.
const ALL_SEVEN: [&str; 7] = [
    "issues/03-conflict-resolution-ui.md",
    "issues/01-where-the-data-lives.md",
    "issues/02-sync-protocol.md",
    "issues/04-rollout.md",
    "build-issues/01-token-bucket-store.md",
    "build-issues/02-limiter-middleware.md",
    "build-issues/03-admin-overrides.md",
];

/// A world with the fixture's tickets placed and an effort open.
fn opened() -> (World, String, BTreeMap<String, String>) {
    let w = World::new();
    let tickets = w.place("03-effort-graph");
    let effort = w.open(&[]);
    (w, effort, tickets)
}

/// Records each named fixture ticket, checking its confirmation.
fn record_tickets(w: &World, effort: &str, tickets: &BTreeMap<String, String>, names: &[&str]) {
    for name in names {
        let line = w.record(effort, "main", &["ticket", &tickets[*name]]);
        assert!(line.starts_with("recorded ticket "), "{name}: {line}");
    }
}

/// A node's `[phase]`, or a ticket's `[phase, derived, recorded state]`.
fn phases(w: &World, effort: &str, ids: &[&str]) -> Vec<Value> {
    let m = w.model(effort, None);
    ids.iter()
        .map(|id| {
            let n = node(&m, id);
            if n["type"] == "ticket" {
                json!([n["phase"], n["derived"], n["recorded"]["state"]])
            } else {
                json!([n["phase"]])
            }
        })
        .collect()
}

/// The model's non-ticket edges (main, the spec, the placeholders), sorted.
fn structural_edges(m: &Value) -> Vec<String> {
    let tickets = edges(m, true);
    edges(m, false)
        .into_iter()
        .filter(|e| !tickets.contains(e))
        .collect()
}

/// The lane keys of the model, top to bottom.
fn lane_keys(m: &Value) -> Vec<String> {
    m["lanes"]
        .as_array()
        .expect("lanes")
        .iter()
        .map(|l| l["key"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Appends raw bytes to a journal, as a writer outside the command would.
fn append_bytes(path: &Path, bytes: &[u8]) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("the journal");
    file.write_all(bytes).expect("the bytes");
}

/// Every file of `before` is still there and starts with its earlier bytes,
/// and no file was added: a write only appended.
fn only_appended(before: &BTreeMap<PathBuf, Vec<u8>>, after: &BTreeMap<PathBuf, Vec<u8>>) {
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>(),
        "a file was added or removed"
    );
    for (path, bytes) in before {
        assert!(
            after[path].starts_with(bytes),
            "{} lost bytes",
            path.display()
        );
    }
}

/// The `next` lines of a journal, read lossily (a line that is not UTF-8
/// or not JSON is skipped).
fn next_lines_lossy(path: &Path) -> Vec<String> {
    let bytes = std::fs::read(path).expect("the journal");
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["op"]["verb"] == "next")
        .map(|v| v["op"]["line"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// An `open` line as a hand-written manifest carries it.
fn manifest(effort: &str, at: u64) -> String {
    let line = json!({
        "v": CURRENT_VERSION,
        "at": at,
        "effort": effort,
        "writer": "main",
        "op": {
            "verb": "open",
            "repoRoot": "/nowhere/elsewhere",
            "scratchDir": "/nowhere/elsewhere/.scratch/x",
            "environment": crate::fixture::T3_ENVIRONMENT,
            "main": { "harness": "codex-t3", "threadId": "t-elsewhere-0001" },
        },
    });
    format!("{line}\n")
}

/// Writes `text` at `path`, making its folders.
fn write_file(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the file");
}

// ---------------------------------------------------------------------------
// Tickets, nodes and blocking edges

#[test]
fn tickets_in_both_blocker_formats_give_nodes_edges_lanes_depths_and_documents() {
    // from test/seam1/03-effort-graph.test.ts ("tickets in both blocker
    // formats give nodes with identity from the header's kind and only
    // blocking edges"); its relative-path re-record is dropped (paths are
    // absolute), so 04 is recorded again by its absolute path
    let (w, effort, tickets) = opened();
    record_tickets(&w, &effort, &tickets, &ALL_SEVEN);
    assert_eq!(
        w.record(
            &effort,
            "main",
            &["ticket", &tickets["issues/04-rollout.md"]]
        ),
        "recorded ticket 04"
    );

    let m = w.model(&effort, None);
    let identity: Vec<Value> = ticket_ids(&m)
        .iter()
        .map(|id| {
            let t = node(&m, id);
            json!([t["id"], t["kind"], t["label"], t["title"], t["ticketType"]])
        })
        .collect();
    assert_eq!(
        identity,
        [
            json!([
                "decision:01",
                "decision",
                "01",
                "Where the data lives",
                "research"
            ]),
            json!([
                "decision:02",
                "decision",
                "02",
                "Sync protocol",
                "grilling (technical)"
            ]),
            json!([
                "decision:03",
                "decision",
                "03",
                "Conflict resolution UI",
                "prototype (experience)"
            ]),
            json!([
                "decision:04",
                "decision",
                "04",
                "Rollout and migration",
                "grilling, then a prototype"
            ]),
            json!(["build:01", "build", "B1", "Token bucket store", null]),
            json!(["build:02", "build", "B2", "Limiter middleware", null]),
            json!(["build:03", "build", "B3", "Admin overrides", null]),
        ]
    );
    // The Ticket type and the room's kind (ADR 0049), before any room: read
    // from the header's Type line (`<kind> (<type>)`, `research`), build for
    // every build ticket, none for a line that reads as neither.
    let types: Vec<Value> = ticket_ids(&m)
        .iter()
        .map(|id| {
            let t = node(&m, id);
            json!([t["id"], t["typeBadge"], t["roomKind"]])
        })
        .collect();
    assert_eq!(
        types,
        [
            json!(["decision:01", "research", null]),
            json!(["decision:02", "technical", "grilling"]),
            json!(["decision:03", "experience", "prototype"]),
            json!(["decision:04", null, null]),
            json!(["build:01", "build", null]),
            json!(["build:02", "build", null]),
            json!(["build:03", "build", null]),
        ]
    );
    // `Blocked by: 01, 02` on a decision ticket and `**Blocked by:** 1` on a
    // build ticket each resolve within their own kind.
    assert_eq!(
        edges(&m, true),
        [
            "build:01>build:02",
            "build:01>build:03",
            "build:02>build:03",
            "decision:01>decision:03",
            "decision:02>decision:03",
        ]
    );
    assert_eq!(
        node(&m, "decision:03")["blockers"],
        json!(["decision:01", "decision:02"])
    );
    assert_eq!(node(&m, "decision:01")["unblocks"], json!(["decision:03"]));
    assert_eq!(
        node(&m, "build:03")["blockers"],
        json!(["build:01", "build:02"])
    );
    // Every ticket is rooted at main: main to the decision tickets with no
    // blocker, the decisions nothing waits on to the spec, the spec to the
    // build tickets with no blocker.
    assert_eq!(
        structural_edges(&m),
        [
            "decision:03>spec",
            "decision:04>spec",
            "main>decision:01",
            "main>decision:02",
            "main>decision:04",
            "spec>build:01",
        ]
    );
    // Swimlanes and depth: research tickets in their own lane, left to right
    // by blocking depth.
    assert_eq!(node(&m, "decision:01")["lane"], "research");
    assert_eq!(node(&m, "decision:03")["lane"], "decisions");
    assert_eq!(node(&m, "build:02")["lane"], "build");
    assert_eq!(
        lane_keys(&m),
        ["main", "research", "decisions", "spec", "build"]
    );
    let depth = |ids: &[&str]| -> Vec<Value> {
        ids.iter().map(|id| node(&m, id)["depth"].clone()).collect()
    };
    assert_eq!(
        depth(&[
            "main",
            "decision:01",
            "decision:02",
            "decision:03",
            "decision:04",
            "spec"
        ]),
        [json!(0), json!(1), json!(1), json!(2), json!(1), json!(3)]
    );
    assert_eq!(
        depth(&["build:01", "build:02", "build:03"]),
        [json!(4), json!(5), json!(6)]
    );
    // Each ticket node lists its ticket file as a Document (agent-flow's
    // DocumentRef has no `link`: the page builds it).
    assert_eq!(
        node(&m, "build:02")["documents"],
        json!([{
            "kind": "ticket",
            "ticket": "B2",
            "document": "02-limiter-middleware.md",
            "path": tickets["build-issues/02-limiter-middleware.md"],
        }])
    );
}

#[test]
fn re_recording_an_edited_header_changes_the_edges_from_that_writes_time_on() {
    // from test/seam1/03-effort-graph.test.ts ("re-recording an edited header
    // changes the edges from that write's time on")
    let (w, effort, tickets) = opened();
    record_tickets(&w, &effort, &tickets, &ALL_SEVEN);
    let before = w.clock().now();
    w.clock().set(before + 60_000);
    let path = &tickets["issues/03-conflict-resolution-ui.md"];
    let text = std::fs::read_to_string(path).expect("the ticket");
    std::fs::write(path, text.replace("Blocked by: 01, 02", "Blocked by: 02")).expect("the edit");
    assert_eq!(
        w.record(&effort, "main", &["ticket", path]),
        "recorded ticket 03"
    );

    assert_eq!(
        edges(&w.model(&effort, None), true),
        [
            "build:01>build:02",
            "build:01>build:03",
            "build:02>build:03",
            "decision:02>decision:03",
        ]
    );
    let then = w.model(&effort, Some(before));
    assert_eq!(then["live"], false);
    assert!(
        edges(&then, true).contains(&"decision:01>decision:03".to_owned()),
        "{:?}",
        edges(&then, true)
    );
    assert_eq!(
        node(&then, "decision:03")["blockers"],
        json!(["decision:01", "decision:02"])
    );
}

#[test]
fn only_the_header_counts_the_decision_number_is_the_file_names_and_body_lines_are_not_fields() {
    // from test/seam1/03-effort-graph.test.ts ("only the header counts: a
    // decision ticket's number comes from its file name, body lines are not
    // fields")
    let (w, effort, tickets) = opened();
    record_tickets(
        &w,
        &effort,
        &tickets,
        &[
            "issues/05-roadmap.md",
            "build-issues/01-token-bucket-store.md",
            "build-issues/02-limiter-middleware.md",
            "build-issues/03-admin-overrides.md",
        ],
    );
    let m = w.model(&effort, None);
    let five = node(&m, "decision:05");
    assert_eq!(
        json!([five["title"], five["ticketType"], five["blockers"]]),
        json!(["2026: a roadmap in C#", "grilling", []])
    );
    // A bare kind names the room's kind and no Ticket type.
    assert_eq!(
        json!([five["typeBadge"], five["roomKind"]]),
        json!([null, "grilling"])
    );
    // B3's body holds `Type:` and `Blocked by:` lines in a code block and an
    // indented block; they are not its header.
    let b3 = node(&m, "build:03");
    assert_eq!(
        json!([b3["ticketType"], b3["blockers"]]),
        json!([null, ["build:01", "build:02"]])
    );
}

// ---------------------------------------------------------------------------
// Next and ready to start: derived, never recorded

/// A world with decision tickets 01, 02 and 03 recorded.
fn three_decisions() -> (World, String, BTreeMap<String, String>) {
    let (w, effort, tickets) = opened();
    record_tickets(
        &w,
        &effort,
        &tickets,
        &[
            "issues/01-where-the-data-lives.md",
            "issues/02-sync-protocol.md",
            "issues/03-conflict-resolution-ui.md",
        ],
    );
    (w, effort, tickets)
}

#[test]
fn decision_tickets_are_next_while_a_blocker_is_unfinished_and_ready_once_every_blocker_is_done() {
    // from test/seam1/03-effort-graph.test.ts ("decision tickets: next while
    // a blocker is unfinished, ready to start once every blocker is done")
    let (w, effort, _) = three_decisions();
    assert_eq!(
        phases(
            &w,
            &effort,
            &["decision:01", "decision:02", "decision:03", "spec"]
        ),
        [
            json!(["ready-to-start", "ready-to-start", null]),
            json!(["ready-to-start", "ready-to-start", null]),
            json!(["next", "next", null]),
            json!(["next"]),
        ]
    );
    assert_eq!(
        w.record(
            &effort,
            "main",
            &["state", "01", "resolved", "--terms-only"]
        ),
        "recorded 01 resolved"
    );
    assert_eq!(
        w.record(
            &effort,
            "main",
            &["state", "02", "claimed", "--note", "Grill-02 has it"]
        ),
        "recorded 02 claimed"
    );
    assert_eq!(
        phases(&w, &effort, &["decision:01", "decision:02", "decision:03"]),
        [
            json!(["done", null, "resolved"]),
            json!(["working", null, "claimed"]),
            json!(["next", "next", null]),
        ]
    );
    let adr = w.write("docs/adr/0001-sync.md", "# Sync\n");
    w.record(&effort, "main", &["state", "02", "resolved", "--adr", &adr]);
    assert_eq!(
        phases(&w, &effort, &["decision:03", "spec"]),
        [
            json!(["ready-to-start", "ready-to-start", null]),
            json!(["next"])
        ]
    );
    let m = w.model(&effort, None);
    assert_eq!(
        node(&m, "decision:02")["recorded"]["resolution"],
        json!({ "kind": "adr", "path": adr })
    );

    w.record(&effort, "main", &["state", "03", "dropped"]);
    // Every decision ticket is resolved or dropped: main is writing the spec.
    assert_eq!(phases(&w, &effort, &["spec"]), [json!(["working"])]);
}

#[test]
fn no_verb_records_next_or_ready_to_start() {
    // from test/seam1/03-effort-graph.test.ts ("no verb records next or ready
    // to start"): neither is a state word, so the command line is refused
    let (w, effort, _) = three_decisions();
    for state in ["next", "ready-to-start"] {
        let before = w.snapshot();
        let out = w.status(&effort, "main", &["state", "03", state]);
        assert!(matches!(out.code, 1 | 2), "{state}: {out:?}");
        assert!(out.out.is_empty(), "{state}: {out:?}");
        assert_eq!(out.err.len(), 1, "{state}: {out:?}");
        assert!(out.err[0].starts_with("agent-flow status: "), "{out:?}");
        assert_eq!(w.snapshot(), before, "{state}: the efforts changed");
    }
    let verbs: Vec<Value> = ops(&w.journal(&effort))
        .into_iter()
        .map(|op| op["verb"].clone())
        .collect();
    assert_eq!(verbs, ["open", "ticket", "ticket", "ticket"]);
}

#[test]
fn a_recorded_ready_build_ticket_is_in_review_not_ready_to_start_and_merged_unblocks() {
    // from test/seam1/03-effort-graph.test.ts ("build tickets: a recorded
    // ready is the review state, not ready to start; merged unblocks"), after
    // the previous case's decision writes
    let (w, effort, tickets) = three_decisions();
    let adr = w.write("docs/adr/0001-sync.md", "# Sync\n");
    w.record(
        &effort,
        "main",
        &["state", "01", "resolved", "--terms-only"],
    );
    w.record(&effort, "main", &["state", "02", "resolved", "--adr", &adr]);
    w.record(&effort, "main", &["state", "03", "dropped"]);
    record_tickets(
        &w,
        &effort,
        &tickets,
        &[
            "build-issues/01-token-bucket-store.md",
            "build-issues/02-limiter-middleware.md",
        ],
    );
    assert_eq!(
        phases(&w, &effort, &["build:01", "build:02", "spec"]),
        [
            json!(["ready-to-start", "ready-to-start", null]),
            json!(["next", "next", null]),
            json!(["done"]),
        ]
    );
    assert_eq!(
        w.record(
            &effort,
            "main",
            &["state", "B1", "ready", "--sha", "a41c9e2"]
        ),
        "recorded B1 ready"
    );
    assert_eq!(
        phases(&w, &effort, &["build:01", "build:02"]),
        [
            json!(["working", null, "ready"]),
            json!(["next", "next", null])
        ]
    );
    assert_eq!(
        w.record(
            &effort,
            "main",
            &["state", "B1", "merged", "--sha", "a41c9e2"]
        ),
        "recorded B1 merged"
    );
    assert_eq!(
        phases(&w, &effort, &["build:01", "build:02"]),
        [
            json!(["done", null, "merged"]),
            json!(["ready-to-start", "ready-to-start", null]),
        ]
    );
    assert_eq!(
        node(&w.model(&effort, None), "build:01")["recorded"]["sha"],
        "a41c9e2"
    );
}

// ---------------------------------------------------------------------------
// The model at a moment, the placeholders and main's threads

/// matt-board's prefix of this block: ticket 01 at `T0 + 1 s`, claimed at
/// `T0 + 2 s`.
fn claimed_one() -> (World, String, BTreeMap<String, String>) {
    let (w, effort, tickets) = opened();
    w.clock().set(T0 + 1_000);
    record_tickets(
        &w,
        &effort,
        &tickets,
        &["issues/01-where-the-data-lives.md"],
    );
    w.clock().set(T0 + 2_000);
    w.record(&effort, "main", &["state", "01", "claimed"]);
    (w, effort, tickets)
}

#[test]
fn before_any_build_ticket_the_model_carries_the_build_and_pr_placeholders() {
    // from test/seam1/03-effort-graph.test.ts ("before any build ticket, the
    // model carries the build and PR placeholders")
    let (w, effort, _) = claimed_one();
    let m = w.model(&effort, None);
    let placeholders: Vec<Value> = m["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["type"] == "placeholder")
        .map(|n| json!([n["id"], n["lane"], n["phase"]]))
        .collect();
    assert_eq!(
        placeholders,
        [
            json!(["placeholder:build", "build", "next"]),
            json!(["placeholder:pr", "ship", "next"]),
        ]
    );
    let all = edges(&m, false);
    for edge in ["spec>placeholder:build", "placeholder:build>placeholder:pr"] {
        assert!(all.contains(&edge.to_owned()), "{edge}: {all:?}");
    }
    assert_eq!(lane_keys(&m), ["main", "research", "spec", "build", "ship"]);
}

#[test]
fn the_model_at_an_earlier_moment_shows_the_states_then_ghosts_and_no_next_and_live_shows_next() {
    // from test/seam1/03-effort-graph.test.ts ("the model at an earlier
    // moment shows the states then, ghosts for later tickets, and no NEXT;
    // live shows NEXT"); home's card NEXT is the home area's
    let (w, effort, tickets) = claimed_one();
    w.clock().set(T0 + 3_000);
    record_tickets(&w, &effort, &tickets, &["issues/02-sync-protocol.md"]);
    w.clock().set(T0 + 4_000);
    let research = w
        .repo
        .join(SCRATCH)
        .join("research/01.md")
        .display()
        .to_string();
    w.record(
        &effort,
        "main",
        &["state", "01", "resolved", "--research", &research],
    );
    w.clock().set(T0 + 5_000);
    assert_eq!(
        w.record(&effort, "main", &["next", "grill 02 with Bernardo"]),
        "recorded next"
    );
    w.clock().set(T0 + 9_000);

    let then = w.model(&effort, Some(T0 + 2_500));
    assert_eq!(
        json!([
            then["live"],
            then["at"],
            then["next"],
            then["eta"],
            then["liveness"]
        ]),
        json!([false, T0 + 2_500, null, null, null])
    );
    let one = node(&then, "decision:01");
    assert_eq!(
        json!([one["ghost"], one["phase"], one["recorded"]["state"]]),
        json!([false, "working", "claimed"])
    );
    let two = node(&then, "decision:02");
    assert_eq!(
        json!([two["ghost"], two["recorded"], two["derived"]]),
        json!([true, null, null])
    );
    // A ghost sits in its final place: the same Swimlane and depth as live.
    let live = w.model(&effort, None);
    let two_live = node(&live, "decision:02");
    assert_eq!(
        json!([two["lane"], two["depth"]]),
        json!([two_live["lane"], two_live["depth"]])
    );
    assert_eq!(two_live["ghost"], false);

    assert_eq!(json!([live["live"], live["at"]]), json!([true, T0 + 9_000]));
    assert_eq!(
        node(&live, "decision:01")["recorded"]["resolution"],
        json!({ "kind": "research", "path": research })
    );
    let next: Vec<Value> = live["next"]
        .as_array()
        .expect("next, live")
        .iter()
        .map(|n| json!([n["writer"], n["line"], n["at"]]))
        .collect();
    assert_eq!(
        next,
        [json!(["main", "grill 02 with Bernardo", T0 + 5_000])]
    );
    assert_eq!(live["range"], json!({ "start": T0, "end": T0 + 9_000 }));
    let moments: Vec<Value> = live["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .map(|x| json!([x["at"], x["writer"]]))
        .collect();
    assert_eq!(
        moments,
        (0..=5_u64)
            .map(|k| json!([T0 + 1_000 * k, "main"]))
            .collect::<Vec<_>>()
    );
    // A state note is agent prose: it is served as written (its tree is
    // the Markdown compiler's, ticket 59).
    w.clock().set(T0 + 9_500);
    w.record(
        &effort,
        "main",
        &["state", "02", "claimed", "--note", "Grill-02 **started**"],
    );
    let m = w.model(&effort, None);
    let noted = &node(&m, "decision:02")["recorded"];
    assert_eq!(noted["note"], "Grill-02 **started**");
}

#[test]
fn before_its_rooms_first_write_a_decision_ticket_takes_its_type_from_its_header() {
    // New in agent-flow (ADR 0049; ticket 34, finding C1): at a Scrubber
    // moment before the room's first write its Record has no line, so the
    // header's Type line still names the Ticket type and the room's kind.
    let (w, effort, tickets) = opened();
    w.clock().set(T0 + 1_000);
    record_tickets(&w, &effort, &tickets, &["issues/02-sync-protocol.md"]);
    w.clock().set(T0 + 5_000);
    let r = Rooms { w, effort };
    r.create("02", "prototype", &["--type", "experience"]);
    r.w.clock().set(T0 + 9_000);
    let types = |m: &Value| {
        let t = node(m, "decision:02");
        json!([t["ghost"], t["typeBadge"], t["roomKind"]])
    };
    // The header says `grilling (technical)`.
    assert_eq!(
        types(&r.model(Some(T0 + 2_500))),
        json!([false, "technical", "grilling"])
    );
    // Once the room wrote, its Record wins.
    assert_eq!(
        types(&r.model(Some(T0 + 5_000))),
        json!([false, "experience", "prototype"])
    );
    assert_eq!(
        types(&r.model(None)),
        json!([false, "experience", "prototype"])
    );
}

#[test]
fn once_a_build_ticket_is_recorded_the_placeholders_are_gone() {
    // from test/seam1/03-effort-graph.test.ts ("once a build ticket is
    // recorded the placeholders are gone")
    let (w, effort, tickets) = claimed_one();
    w.clock().set(T0 + 10_000);
    record_tickets(
        &w,
        &effort,
        &tickets,
        &["build-issues/01-token-bucket-store.md"],
    );
    let m = w.model(&effort, None);
    let placeholder = |m: &Value| {
        m["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .any(|n| n["type"] == "placeholder")
    };
    assert!(!placeholder(&m), "{}", m["nodes"]);
    assert!(
        !edges(&m, false).iter().any(|e| e.contains("placeholder:")),
        "{:?}",
        edges(&m, false)
    );
    // Scrubbed back to before it, the build ticket is a ghost and nothing moves.
    let then = w.model(&effort, Some(T0 + 9_000));
    assert!(!placeholder(&then), "{}", then["nodes"]);
    assert_eq!(node(&then, "build:01")["ghost"], true);
}

#[test]
fn a_main_thread_write_moves_main_to_the_new_thread() {
    // from test/seam1/03-effort-graph.test.ts ("a main-session write moves
    // the root to the new session"): the session is a T3 thread (ADR 0030),
    // recorded from the new thread itself
    let (w, effort, _) = claimed_one();
    let first = json!({ "harness": "codex-t3", "threadId": MAIN_THREAD });
    let m0 = w.model(&effort, None);
    assert_eq!(
        json!([m0["nodes"][0]["type"], m0["nodes"][0]["address"]]),
        json!(["main", first])
    );
    w.clock().set(T0 + 11_000);
    let resumed = "t-main-0002";
    let out = w.run_from(
        Some(resumed),
        &[
            "status",
            "--effort",
            &effort,
            "--as",
            "main",
            "main-thread",
            resumed,
        ],
        None,
    );
    assert_eq!(
        (out.code, out.out.as_slice(), out.err.as_slice()),
        (0, &["recorded main-thread".to_owned()][..], &[][..]),
        "{out:?}"
    );
    let second = json!({ "harness": "codex-t3", "threadId": resumed });
    let m = w.model(&effort, None);
    let root = &m["nodes"][0];
    assert_eq!(root["type"], "main");
    assert_eq!(root["address"], second);
    assert_eq!(
        root["threads"],
        json!([{ "address": first, "at": T0 }, { "address": second, "at": T0 + 11_000 }])
    );
    // Scrubbed to before the write, main is still the first thread.
    assert_eq!(
        w.model(&effort, Some(T0 + 10_500))["nodes"][0]["address"],
        first
    );
}

#[test]
fn a_moment_before_the_open_or_not_in_epoch_ms_is_refused_and_an_unknown_effort_is_not_found() {
    // from test/seam1/03-effort-graph.test.ts ("a moment before the effort
    // was opened, or not in epoch ms, is refused")
    let w = World::new();
    let effort = w.open(&[]);
    let http = w.fixture.http();
    let early = http.get(&format!("/api/efforts/{effort}?at={}", T0 - 1), &[]);
    assert_eq!(
        (early.status, early.code()),
        (400, Some("invalid")),
        "{early:?}"
    );
    let words = http.get(&format!("/api/efforts/{effort}?at=yesterday"), &[]);
    assert_eq!(words.status, 400, "{words:?}");
    let unknown = http.get("/api/efforts/no-such-effort", &[]);
    assert_eq!(unknown.status, 404, "{unknown:?}");
}

// ---------------------------------------------------------------------------
// Where the Board finds an effort

#[test]
fn the_board_finds_an_effort_only_in_its_efforts_directory() {
    // from test/seam1/03-effort-graph.test.ts ("the Board finds efforts only
    // by listing its efforts directory"): a manifest written straight into
    // the efforts directory, naming a repo that does not exist, is served;
    // the same manifest under the state dir's root, the home or the repo is
    // not (home's card list is the home area's)
    let w = World::new();
    let instance = w.instance();
    let found = "elsewhere-2025-12-11";
    let journal = instance.status_journal(found).expect("a journal path");
    write_file(&journal, &manifest(found, T0 + 5));
    let decoys = [
        (
            "decoy-2025-12-11",
            instance.state_dir().join("decoy-2025-12-11/status.jsonl"),
        ),
        (
            "decoy-b-2025-12-11",
            w.fixture
                .home()
                .join("efforts/decoy-b-2025-12-11/status.jsonl"),
        ),
        (
            "decoy-c-2025-12-11",
            w.repo
                .join(".scratch/efforts/decoy-c-2025-12-11/status.jsonl"),
        ),
    ];
    for (id, path) in &decoys {
        write_file(path, &manifest(id, T0 + 5));
    }

    let m = w.model(found, None);
    assert_eq!(
        json!([
            m["effort"],
            m["repoRoot"],
            m["scratchDir"],
            m["environment"]
        ]),
        json!([
            found,
            "/nowhere/elsewhere",
            "/nowhere/elsewhere/.scratch/x",
            crate::fixture::T3_ENVIRONMENT
        ])
    );
    for (id, _) in &decoys {
        let answer = w.fixture.http().get(&format!("/api/efforts/{id}"), &[]);
        assert_eq!(answer.status, 404, "{id}: {answer:?}");
    }
    // The effort's own Record is read, never written.
    assert_eq!(
        std::fs::read_to_string(&journal).expect("the manifest"),
        manifest(found, T0 + 5)
    );
}

// ---------------------------------------------------------------------------
// A tolerant read, an append that keeps every byte

#[test]
fn torn_and_malformed_journal_lines_are_shown_broken_and_never_rewritten() {
    // from test/seam1/03-effort-graph.test.ts ("torn and malformed journal
    // lines are skipped or shown broken, and never rewritten")
    let (w, effort, tickets) = opened();
    record_tickets(&w, &effort, &tickets, &["issues/02-sync-protocol.md"]);
    let journal = w.journal(&effort);
    let merged = json!({
        "v": CURRENT_VERSION,
        "at": T0 + 1,
        "effort": effort,
        "writer": "main",
        "op": { "verb": "state", "ticket": "decision:02", "state": "merged" },
    });
    append_bytes(&journal, format!("{{ not json\n{merged}\n").as_bytes());
    append_bytes(
        &journal,
        format!("{{\"v\":{CURRENT_VERSION},\"at\":").as_bytes(),
    );
    let before = w.snapshot();

    let m = w.model(&effort, None);
    let two = node(&m, "decision:02");
    // Line 3 names no node: the model's broken list shows it. Line 4 claims
    // a state no decision ticket takes: it is broken from its own stamp, in
    // the model's list or on decision 02's node. The torn line 5 is skipped.
    let mut broken: Vec<(String, Value)> = m["broken"]
        .as_array()
        .expect("broken")
        .iter()
        .map(|b| {
            (
                b["error"].as_str().unwrap_or_default().to_owned(),
                b["since"].clone(),
            )
        })
        .collect();
    assert!(
        broken.iter().any(|(e, _)| e.contains("line 3")),
        "{broken:?}"
    );
    if !two["broken"].is_null() {
        broken.push((
            two["broken"]["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            two["broken"]["since"].clone(),
        ));
    }
    let line4: Vec<&Value> = broken
        .iter()
        .filter(|(e, _)| e.contains("line 4"))
        .map(|(_, since)| since)
        .collect();
    assert!(!line4.is_empty(), "{broken:?}");
    assert!(
        line4.iter().all(|since| **since == json!(T0 + 1)),
        "{broken:?}"
    );
    assert!(
        !broken.iter().any(|(e, _)| e.contains("line 5")),
        "{broken:?}"
    );
    assert_eq!(two["recorded"], Value::Null, "{two}");
    assert_eq!(w.snapshot(), before, "a read changed the efforts");

    // A later write appends after the torn line, never onto it.
    assert_eq!(
        w.record(&effort, "main", &["state", "02", "claimed"]),
        "recorded 02 claimed"
    );
    let after = w.snapshot();
    only_appended(&before, &after);
    let added = &after[&journal][before[&journal].len()..];
    assert!(
        added.starts_with(b"\n{"),
        "{}",
        String::from_utf8_lossy(added)
    );
    assert_eq!(
        node(&w.model(&effort, None), "decision:02")["recorded"]["state"],
        "claimed"
    );
}

#[test]
fn an_append_keeps_every_earlier_byte_invalid_utf8_included() {
    // from test/seam1/03-effort-graph.test.ts ("an append keeps every earlier
    // byte, invalid UTF-8 included")
    let w = World::new();
    let effort = w.open(&[]);
    let journal = w.journal(&effort);
    append_bytes(&journal, &[0x7b, 0xff, 0xfe, 0x22, 0xc3, 0x7d, 0x0a]);
    let before = w.snapshot();
    assert_eq!(
        w.record(&effort, "main", &["next", "after the bad bytes"]),
        "recorded next"
    );
    only_appended(&before, &w.snapshot());
    assert_eq!(
        next_lines_lossy(&journal).last().map(String::as_str),
        Some("after the bad bytes")
    );
}

// ---------------------------------------------------------------------------
// An empty Blocked by line, and a refusal under a long path

#[test]
fn an_empty_blocked_by_line_on_either_kind_of_ticket_means_no_blockers() {
    // from test/seam1/03-effort-graph.test.ts ("an empty Blocked by line on
    // either kind of ticket means no blockers")
    let w = World::new();
    let effort = w.open(&[]);
    let decision = w.write(
        "issues/07-no-blockers.md",
        "# Nothing waits\n\nType: grilling\nStatus: open\nBlocked by: \n\n## Question\n\nAnything?\n",
    );
    let build = w.write(
        "build-issues/07-no-blockers.md",
        "# 07: Nothing waits either\n\n**Blocked by:**\n\n**Status:** ready-for-agent\n",
    );
    assert_eq!(
        w.record(&effort, "main", &["ticket", &decision]),
        "recorded ticket 07"
    );
    assert_eq!(
        w.record(&effort, "main", &["ticket", &build]),
        "recorded ticket B7"
    );
    let m = w.model(&effort, None);
    assert_eq!(node(&m, "decision:07")["blockers"], json!([]));
    assert_eq!(node(&m, "build:07")["blockers"], json!([]));
}

#[test]
fn a_refusal_keeps_its_reason_however_long_the_tickets_path() {
    // from test/seam1/03-effort-graph.test.ts ("a refusal keeps its reason
    // however long the ticket's path")
    let w = World::new();
    let effort = w.open(&[]);
    let deep = format!(
        "{}08-bad-blocker.md",
        "a-rather-long-directory-name/".repeat(6)
    );
    let path = w.write(
        &deep,
        "# Telemetry\n\nType: grilling\nBlocked by: 01, seven\n",
    );
    let line = w.refused(&effort, "main", &["ticket", &path]);
    assert!(
        line.contains("blocker \"seven\" is not a ticket number"),
        "{line}"
    );
    assert!(line.contains(&path), "{line}");
    let verbs: Vec<Value> = lines(&w.journal(&effort))
        .into_iter()
        .map(|l| l["op"]["verb"].clone())
        .collect();
    assert_eq!(verbs, ["open"]);
}
