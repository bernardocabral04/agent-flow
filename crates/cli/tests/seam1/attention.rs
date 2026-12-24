//! Requires attention, home's order, the Banners and main's
//! live line through the binary (ticket 47; ADR 0028; BAN-9; spec "What it
//! computes that is new"). Rooms and asks are written by the real verbs from
//! their threads, on the test clock; the assertions read the `effort`,
//! `home` and `room` routes at the same clock moment, so they must carry the
//! same set.
//!
//! Ported from matt-board's `test/seam1/09-attention.test.ts`, now with
//! main's asks (one item each), ordered by wait. Not ported here:
//! Main down, its alarm and the Offline rooms (liveness, ticket 51; the
//! alarm, the watchdog's), the harness-unverified Banner (ticket 65), the
//! resume command (main is a T3 thread, ADR 0030), and the `queued` items
//! (a queued Send is main's to deliver). Their compiler rules are table
//! tests in `crates/compiler/src/attention.rs` and `banners.rs`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use agent_flow_schema::model::{MainLine, main_line_text};
use agent_flow_schema::vocab::EpochMs;
use serde_json::{Value, json};

use crate::fixture::{ARRIVAL, Fixture, POLL};
use crate::status_record::{MAIN_THREAD, World};
use crate::support::clock::T0;
use crate::support::frames;

/// A world of efforts, each opened by main, on the test clock.
struct Efforts {
    w: World,
}

/// The model every room's and agent's write records.
const MODEL: [&str; 6] = [
    "--provider",
    "anthropic",
    "--model",
    "claude-opus-5-5",
    "--harness",
    "claude-t3",
];

/// A Card for an ask, on stdin.
fn ask_card(title: &str) -> String {
    json!({ "title": title, "body": "Pick one.", "options": [
        { "letter": "A", "text": "Yes" }, { "letter": "B", "text": "No" }
    ] })
    .to_string()
}

/// A room Card.
fn card(id: &str, title: &str) -> Value {
    json!({ "id": id, "round": 1, "title": title })
}

/// The path of a ticket-47 fixture file, `fixtures/attention/<rel>`.
fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/attention")
        .join(rel)
}

impl Efforts {
    fn new() -> Efforts {
        Efforts { w: World::new() }
    }

    /// A world whose daemon's reach follows the fake T3 (ticket 51), so a
    /// live model reads main's and the rooms' threads as [`Efforts::idle`]
    /// shows them.
    fn reaching() -> Efforts {
        let builder = Fixture::builder()
            .t3_scenes(&["shell-subscribe"])
            .with(frames::reach)
            .env(
                agent_flow_daemon::LOG_VAR,
                "info,agent_flow_daemon::watchdog=debug",
            );
        Efforts {
            w: World::with(builder),
        }
    }

    /// T3 shows main's thread and rooms `rooms`' threads of `effort` idle
    /// (a recorded `completed` row); returns once the live model reads main
    /// live and each of those rooms idle.
    fn idle(&self, effort: &str, rooms: &[&str]) {
        // A push before the reach's snapshot is lost to it: wait for T3's answer.
        let started = Instant::now();
        while self.model(effort, None)["liveness"]["t3Answers"] != true {
            assert!(started.elapsed() < ARRIVAL, "the reach never answered");
            std::thread::sleep(POLL);
        }
        let mut threads = vec![MAIN_THREAD.to_owned()];
        threads.extend(rooms.iter().map(|room| format!("t-{effort}-{room}")));
        for thread in &threads {
            self.w.fixture.t3().set_thread(&frames::with(
                frames::thread_row("dispatch", None),
                &[("id", json!(thread))],
            ));
        }
        let started = Instant::now();
        loop {
            let model = self.model(effort, None);
            let rooms_idle = model["rooms"]
                .as_array()
                .expect("rooms")
                .iter()
                .filter(|r| rooms.contains(&r["room"].as_str().unwrap_or_default()))
                .all(|r| r["liveness"] == "idle");
            if model["liveness"]["mainLive"] == true && rooms_idle {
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

    /// Waits until the watchdog has passed every write made so far, so a
    /// model shows the drill rows of now: it opens one more effort, whose id
    /// sorts after the others, and awaits its first pass. The watchdog makes
    /// its passes one at a time, in the order they were asked, and logs each
    /// once what it kept is written.
    fn passed(&self) {
        let last = format!("effort={} ", self.w.open(&[]));
        self.w
            .daemon
            .wait_for("the watchdog's last pass", ARRIVAL, |d| {
                d.stderr()
                    .lines()
                    .any(|l| l.contains("watchdog: passed") && l.contains(&last))
            });
    }

    /// Opens an effort and records decision tickets 04 to 07 and build
    /// ticket 01 from `fixtures/attention/`.
    fn open(&self) -> String {
        let effort = self.w.open(&[]);
        for rel in [
            "issues/04-board-layout.md",
            "issues/05-send-button.md",
            "issues/06-naming.md",
            "issues/07-transport.md",
            "build-issues/01-exporters.md",
        ] {
            let text = std::fs::read_to_string(fixture_path(rel)).expect("a fixture ticket");
            let path = self.w.write(rel, &text);
            self.main(&effort, &["ticket", &path]);
        }
        effort
    }

    /// Moves the test clock on by `secs` seconds; returns the new time.
    fn tick(&self, secs: u64) -> u64 {
        self.w.clock().advance(Duration::from_secs(secs));
        self.w.clock().now()
    }

    /// A status write by main that must land.
    fn main(&self, effort: &str, args: &[&str]) -> String {
        self.w.record(effort, "main", args)
    }

    /// Opens an ask by main, its Card on stdin.
    fn ask(&self, effort: &str, args: &[&str], title: &str) -> String {
        let mut all = vec!["ask-open"];
        all.extend_from_slice(args);
        self.w
            .record_in(effort, "main", &all, Some(&ask_card(title)))
    }

    /// `room <sub> …` in `effort` from room `NN`'s own thread (`t-<effort>-NN`,
    /// so rooms of two efforts never share a thread); must land.
    fn room(&self, effort: &str, room: &str, args: &[&str], stdin: Option<&str>) {
        let thread = format!("t-{effort}-{room}");
        let mut all = vec!["room", "--effort", effort, "--room", room];
        all.extend_from_slice(args);
        let out = self.w.run_from(Some(&thread), &all, stdin);
        assert_eq!(
            (out.code, out.err.as_slice()),
            (0, &[][..]),
            "{all:?}: {out:?}"
        );
    }

    /// Room `NN` created by its own thread: `Room-NN`, grilling.
    fn create_room(&self, effort: &str, room: &str) {
        let resolved = self
            .w
            .repo
            .join(format!("ROOM-{room}-RESOLVED.md"))
            .display()
            .to_string();
        let name = format!("Room-{room}");
        let mut create = vec![
            "create",
            "--name",
            &name,
            "--kind",
            "grilling",
            "--resolved",
            &resolved,
        ];
        create.extend_from_slice(&MODEL[..4]);
        self.room(effort, room, &create, None);
    }

    /// Room `NN` created and waiting on `cards`.
    fn waiting_room(&self, effort: &str, room: &str, cards: &Value) {
        self.create_room(effort, room);
        self.patch(
            effort,
            room,
            &json!({ "status": "waiting", "cards": cards }),
        );
    }

    /// A room patch that must land.
    fn patch(&self, effort: &str, room: &str, patch: &Value) {
        self.room(effort, room, &["patch"], Some(&patch.to_string()));
    }

    /// `attach <name> <role> <ticket>` by main with a thread, a brief, the
    /// model and, for a lane, its worktree, branch and base.
    fn attach(&self, effort: &str, name: &str, role: &str, ticket: &str) {
        let brief = self.w.write(&format!("briefs/{name}.md"), "# Brief\n");
        let thread = format!("t-{name}");
        let worktree = self
            .w
            .repo
            .join(".worktrees")
            .join(name)
            .display()
            .to_string();
        let branch = format!("feat/{name}");
        let mut args = vec![
            "attach", name, role, ticket, "--thread", &thread, "--brief", &brief,
        ];
        if role == "lane" {
            args.extend_from_slice(&[
                "--worktree",
                &worktree,
                "--branch",
                &branch,
                "--base",
                "feat/base",
            ]);
        }
        args.extend_from_slice(&MODEL);
        self.main(effort, &args);
    }

    /// The `effort` route's model, live or at `at`.
    fn model(&self, effort: &str, at: Option<u64>) -> Value {
        self.w.model(effort, at)
    }

    /// The `home` route's view.
    fn home(&self) -> Value {
        let answer = self.w.fixture.http().get("/api/home", &[]);
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body
    }

    /// The `room` route's view.
    fn room_view(&self, effort: &str, room: &str) -> Value {
        let path = format!("/api/efforts/{effort}/rooms/{room}");
        let answer = self.w.fixture.http().get(&path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }
}

/// An item as (id after its effort, kind, where, since after `T0`).
fn shape(item: &Value) -> (String, String, String, u64) {
    let id = item["id"].as_str().unwrap_or_default();
    let effort = item["effort"].as_str().unwrap_or_default();
    (
        id.strip_prefix(&format!("{effort}/"))
            .unwrap_or(id)
            .to_owned(),
        item["subject"]["kind"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        item["where"].as_str().unwrap_or_default().to_owned(),
        item["since"].as_u64().unwrap_or_default() - T0,
    )
}

/// The shapes of a list of items.
fn shapes(items: &Value) -> Vec<(String, String, String, u64)> {
    items.as_array().expect("items").iter().map(shape).collect()
}

/// `(id, kind, where, since)` for the expected rows.
fn row(id: &str, kind: &str, at: &str, since: u64) -> (String, String, String, u64) {
    (id.to_owned(), kind.to_owned(), at.to_owned(), since)
}

/// The ids of the nodes the model flags.
fn flagged(model: &Value) -> Vec<String> {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["attention"] == true)
        .map(|n| match n["type"].as_str() {
            Some("ticket") => n["id"].as_str().unwrap_or_default().to_owned(),
            other => other.unwrap_or_default().to_owned(),
        })
        .collect()
}

/// One effort: rooms 04 (waiting, 1 s), 05 (working), 06 (waiting, its
/// ticket then dropped) and 07 (waiting, 3 s); a hard stop naming no ticket
/// (2 s), an fyi then closed, and a hard stop on B1 (4 s).
fn one_effort(e: &Efforts) -> String {
    let id = e.open();
    e.tick(1);
    e.waiting_room(
        &id,
        "04",
        &json!([
            card("1.1", "Where does **it** sit?"),
            card("1.2", "How wide?")
        ]),
    );
    e.create_room(&id, "05");
    e.patch(
        &id,
        "05",
        &json!({ "status": "working", "cards": [card("1.1", "Five?")] }),
    );
    e.waiting_room(&id, "06", &json!([card("1.1", "Six?")]));
    e.tick(1);
    assert_eq!(
        e.ask(&id, &["hard-stop"], "Stop everything?"),
        "recorded ask 1: hard-stop"
    );
    assert_eq!(e.ask(&id, &["fyi"], "Heads up"), "recorded ask 2: fyi");
    e.main(&id, &["ask-closed", "2", "--conversation", "--option", "A"]);
    e.main(&id, &["state", "06", "dropped"]);
    e.tick(1);
    e.waiting_room(&id, "07", &json!([card("1.1", "Seven?")]));
    e.tick(1);
    assert_eq!(
        e.ask(&id, &["hard-stop", "--ticket", "B1"], "Ship B1?"),
        "recorded ask 3: hard-stop B1"
    );
    e.tick(1);
    id
}

#[test]
fn each_item_kind_appears_for_its_situation_ordered_by_wait() {
    // from test/seam1/09-attention.test.ts ("each item kind appears for its
    // situation, labelled with where Bernardo acts", "a room on a dropped
    // ticket, and a live working room, have no item", "main's ask item
    // carries its kind and never its content"), now one item per open ask,
    // ordered by how long each has waited
    let e = Efforts::new();
    let id = one_effort(&e);
    let model = e.model(&id, None);
    assert_eq!(
        shapes(&model["attention"]),
        [
            row("room/04", "room", "board", 1_000),
            row("ask/1", "ask", "board", 2_000),
            row("room/07", "room", "board", 3_000),
            row("ask/3", "ask", "board", 4_000),
        ],
        "{}",
        model["attention"]
    );
    for item in model["attention"].as_array().expect("items") {
        assert_eq!(item["effort"], id.as_str());
        assert_eq!(item["effortTitle"], model["name"]);
    }
    let asks: Vec<&Value> = model["attention"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|i| i["subject"]["kind"] == "ask")
        .map(|i| &i["subject"])
        .collect();
    assert_eq!(
        asks,
        [
            &json!({ "kind": "ask", "ask": 1, "askKind": "hard-stop", "ticket": null, "title": "Stop everything?" }),
            &json!({ "kind": "ask", "ask": 3, "askKind": "hard-stop", "ticket": "build:01", "title": "Ship B1?" }),
        ]
    );
}

#[test]
fn a_room_item_names_the_room_its_next_open_card_and_its_ticket() {
    // from test/seam1/09-attention.test.ts ("a room item names the room, its
    // next open Card and its link")
    let e = Efforts::reaching();
    let id = one_effort(&e);
    e.idle(&id, &["04", "05", "06", "07"]);
    let model = e.model(&id, None);
    let item = model["attention"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["id"] == format!("{id}/room/04"))
        .expect("room 04's item");
    let room = &item["subject"]["room"];
    assert_eq!(
        (
            &room["room"],
            &room["ticket"],
            &room["label"],
            &room["title"],
            &room["name"],
            &room["kind"],
            &room["offline"],
            &room["prototype"],
        ),
        (
            &json!("04"),
            &json!("decision:04"),
            &json!("04"),
            &json!("Board layout"),
            &json!("Room-04"),
            &json!("grilling"),
            &json!(false),
            &Value::Null,
        )
    );
    assert_eq!(room["nextCard"]["id"], "1.1");
    let open: Vec<&Value> = room["openCards"]
        .as_array()
        .expect("open Cards")
        .iter()
        .map(|c| &c["id"])
        .collect();
    assert_eq!(open, [&json!("1.1"), &json!("1.2")]);
    // The title is a tree, never raw Markdown.
    assert!(
        room["nextCard"]["title"].is_object(),
        "{}",
        room["nextCard"]
    );
}

#[test]
fn the_nodes_that_require_attention_are_flagged_from_the_same_set() {
    // from test/seam1/09-attention.test.ts ("the nodes that require
    // attention are flagged from the same set")
    let e = Efforts::reaching();
    let id = one_effort(&e);
    e.idle(&id, &["04", "05", "06", "07"]);
    let model = e.model(&id, None);
    assert_eq!(
        flagged(&model),
        ["main", "decision:04", "decision:07", "build:01"]
    );
    // A live effort with nothing down and no verification carries no Banner.
    assert_eq!(model["banners"], json!([]));
}

#[test]
fn home_puts_the_longest_waiting_effort_first_and_serves_no_cross_effort_list() {
    // from test/seam1/09-attention.test.ts ("home, the Status band, every
    // per-effort count and the strip carry the same set at the same
    // moment", "the jump goes … same effort first"), reordered by ADR 0028:
    // the effort whose item has waited longest leads, though another was
    // written since; a working effort follows
    let e = Efforts::new();
    let a = e.open();
    let b = e.open();
    let idle = e.open();
    e.tick(1);
    assert_eq!(e.ask(&b, &["fyi"], "B first"), "recorded ask 1: fyi");
    e.tick(1);
    e.waiting_room(&a, "04", &json!([card("1.1", "A's room?")]));
    e.tick(1);
    assert_eq!(e.ask(&a, &["fyi"], "A later"), "recorded ask 1: fyi");
    e.tick(1);
    e.main(&idle, &["next", "write the spec"]);

    let home = e.home();
    let ma = e.model(&a, None);
    let mb = e.model(&b, None);
    let cards: Vec<&str> = home["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .map(|c| c["effort"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(cards, [b.as_str(), a.as_str(), idle.as_str()]);
    // Next for you left the API (ticket 22): no cross-effort list; each
    // card's own items are ordered by wait.
    assert_eq!(home.get("nextForYou"), None, "{home}");
    let waited: Vec<Vec<(String, u64)>> = home["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .map(|c| {
            c["waiting"]
                .as_array()
                .expect("a card's items")
                .iter()
                .map(|i| {
                    (
                        i["id"].as_str().unwrap_or_default().to_owned(),
                        i["since"].as_u64().unwrap_or_default() - T0,
                    )
                })
                .collect()
        })
        .collect();
    assert_eq!(
        waited,
        [
            vec![(format!("{b}/ask/1"), 1_000)],
            vec![
                (format!("{a}/room/04"), 2_000),
                (format!("{a}/ask/1"), 3_000)
            ],
            vec![],
        ]
    );
    // Each card carries its effort's own set, as the effort model does.
    let card = |id: &str| {
        home["efforts"]
            .as_array()
            .expect("cards")
            .iter()
            .find(|c| c["effort"] == id)
            .cloned()
            .expect("a card")
    };
    assert_eq!(card(&a)["waiting"], ma["attention"]);
    assert_eq!(card(&b)["waiting"], mb["attention"]);
    assert_eq!(card(&a)["dot"], "waiting");
    assert_eq!(card(&idle)["waiting"], json!([]));
    assert_eq!(card(&idle)["next"]["line"], "write the spec");
    assert_eq!(home["settled"], json!([]));
    assert_eq!(home.get("archive"), None, "the Settled rename: {home}");
    // The strip counts every other item, in every effort, and jumps to the
    // same effort's next item first.
    let strip = &e.room_view(&a, "04")["strip"];
    assert_eq!(strip["attentionCount"], 2);
    assert_eq!(strip["jump"]["id"], format!("{a}/ask/1"));
}

#[test]
fn the_served_phase_is_working_with_a_send_outstanding_merged_once_merged_or_broken_with_its_error()
{
    // New in agent-flow (ADR 0046, 0050): the effort's served rolled-up
    // phase, which the Sidebar's State badge reads with no new field. A room
    // with a Send of Bernardo's outstanding rolls its effort up working, in
    // the model and on its home card, and leaves home's waiting items and
    // the Count; a merged effort's card is Finished, its dot done; an effort
    // whose `open` line cannot be read is a broken card carrying why.
    let e = Efforts::new();
    let sent = e.open();
    let merged = e.open();
    e.waiting_room(&sent, "04", &json!([card("1.1", "Sent?")]));
    let card_of = |home: &Value, id: &str| {
        home["efforts"]
            .as_array()
            .expect("cards")
            .iter()
            .find(|c| c["effort"] == id)
            .cloned()
            .expect("a card")
    };
    let home = e.home();
    assert_eq!(card_of(&home, &sent)["dot"], "waiting");
    assert_eq!(
        card_of(&home, &sent)["waiting"].as_array().map(Vec::len),
        Some(1)
    );

    let instance = e.w.instance();
    let log = instance.send_log(&sent, "04").expect("a Send log path");
    crate::rooms::append(
        &log,
        &[
            json!({ "type": "send", "v": agent_flow_schema::version::CURRENT_VERSION, "n": 1,
            "at": e.tick(1), "address": { "harness": "claude-t3", "threadId": format!("t-{sent}-04") },
            "actions": [{ "kind": "defer", "card": "1.1" }] }),
        ],
    );
    let fact = json!({ "merged": { "at": e.tick(1), "url": "https://github.com/bernardo/fx/pull/7" },
        "checkFailed": null });
    std::fs::write(instance.pr_fact(&merged).expect("a path"), fact.to_string())
        .expect("the merged fact");
    let broken = "broken-2026-12-15";
    let journal = instance.status_journal(broken).expect("a path");
    std::fs::create_dir_all(journal.parent().expect("a folder")).expect("the folder");
    std::fs::write(&journal, "not json\n").expect("the journal");

    let model = e.model(&sent, None);
    assert_eq!(model["decisions"]["state"], "working");
    assert_eq!(model["attention"], json!([]));
    let home = e.home();
    let card = card_of(&home, &sent);
    assert_eq!(
        (&card["dot"], &card["waiting"]),
        (&json!("working"), &json!([]))
    );
    assert_eq!(home.get("nextForYou"), None, "{home}");
    let card = card_of(&home, &merged);
    assert_eq!(card["dot"], "done");
    assert_eq!(
        card["finished"]["url"],
        "https://github.com/bernardo/fx/pull/7"
    );
    assert_eq!(
        e.model(&merged, None)["flags"]["finished"]["url"],
        "https://github.com/bernardo/fx/pull/7"
    );
    let broken_cards: Vec<(&str, &str)> = home["broken"]
        .as_array()
        .expect("broken")
        .iter()
        .map(|b| {
            (
                b["effort"].as_str().unwrap_or_default(),
                b["error"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(broken_cards.len(), 1, "{broken_cards:?}");
    assert_eq!(broken_cards[0].0, broken);
    assert!(broken_cards[0].1.contains("line 1"), "{broken_cards:?}");
}

#[test]
fn the_scrubbed_set_is_the_moments_and_its_banner_is_history() {
    // from test/seam1/09-attention.test.ts ("the scrubbed set has the rooms
    // waiting and main's open ask at that moment"); a history Banner under
    // the Scrubber (BAN-8, BAN-9)
    let e = Efforts::reaching();
    let id = e.open();
    let before_rooms = e.tick(1);
    e.tick(1);
    e.waiting_room(&id, "04", &json!([card("1.1", "Where?")]));
    let before_ask = e.tick(1);
    e.tick(1);
    e.ask(&id, &["fyi"], "Heads up");
    let then = e.tick(1);
    e.tick(1);
    e.main(&id, &["ask-closed", "1", "--conversation", "--option", "B"]);
    e.idle(&id, &["04"]);

    let at = |t: u64| e.model(&id, Some(t));
    let kinds =
        |m: &Value| -> Vec<String> { shapes(&m["attention"]).into_iter().map(|r| r.0).collect() };
    assert_eq!(kinds(&at(then)), ["room/04", "ask/1"]);
    assert_eq!(kinds(&at(before_ask)), ["room/04"]);
    assert_eq!(kinds(&at(before_rooms)), Vec::<String>::new());
    // Live, the ask is closed since.
    assert_eq!(kinds(&e.model(&id, None)), ["room/04"]);

    assert_eq!(
        at(then)["banners"],
        json!([{ "kind": "history", "at": then }])
    );
    assert_eq!(e.model(&id, None)["banners"], json!([]));
}

#[test]
fn mains_live_line_counts_sub_sessions_from_records_alone() {
    // New in agent-flow (spec "Main's live line", "The Sub-session count";
    // ADR 0004, 0030, 0036): rooms not resolved or dropped, Orchs whose
    // Group is not all merged, lanes not merged or cancelled, and Reviewers
    // attached and not detached; a Reviewer's `detach` frees its slot
    let e = Efforts::reaching();
    let id = e.open();
    e.idle(&id, &[]);
    // Main's thread is idle since the reach saw it (ticket 51). The turn
    // reads idle, not `unknown`: `unknown` now reads only while main is
    // down, and then there is no main's line.
    let shown = e.w.clock().now();
    let line = |e: &Efforts| e.model(&id, None)["mainLine"].clone();
    let count = |e: &Efforts| {
        let model = e.model(&id, None);
        assert_eq!(model["subSessions"], model["mainLine"]["subSessions"]);
        model["subSessions"]["open"].as_u64().unwrap_or(u64::MAX)
    };
    assert_eq!(
        line(&e),
        json!({ "turn": { "state": "idle", "since": shown }, "waiting": null, "subSessions": { "open": 0, "cap": 10 } })
    );
    e.attach(&id, "Room-04", "room", "04");
    e.attach(&id, "Room-06", "room", "06");
    e.attach(&id, "Lane-B1", "lane", "B1");
    e.attach(&id, "Rev-B1", "reviewer", "B1");
    assert_eq!(count(&e), 4);
    e.main(&id, &["state", "06", "dropped"]);
    assert_eq!(count(&e), 3, "a room on a dropped ticket is not counted");
    assert_eq!(e.main(&id, &["detach", "Rev-B1"]), "detached Rev-B1");
    assert_eq!(count(&e), 2, "a Reviewer's detach frees its slot");
    e.main(&id, &["state", "B1", "cancelled"]);
    assert_eq!(count(&e), 1, "a cancelled ticket's lane is not counted");

    let text = std::fs::read_to_string(fixture_path("build-issues/02-export-queue.md"))
        .expect("a fixture ticket");
    let b2 = e.w.write("build-issues/02-export-queue.md", &text);
    e.main(&id, &["ticket", &b2, "--group", "orch-a"]);
    e.attach(&id, "orch-a", "orch", "B2");
    e.main(&id, &["delegate", "B2", "orch-a"]);
    e.w.record(&id, "orch:orch-a", &["group", "Exports"]);
    assert_eq!(count(&e), 2, "an Orch whose Group is open is counted");
    e.w.record(
        &id,
        "orch:orch-a",
        &["state", "B2", "merged", "--sha", "0123abc"],
    );
    assert_eq!(count(&e), 1, "an Orch whose Group is all merged is not");
    // Main's live line is one composed line (CHIP-15), from what the model
    // serves; what waits on main is read from the watchdog's last pass.
    e.passed();
    let served: MainLine = serde_json::from_value(line(&e)).expect("main's line");
    assert_eq!(
        main_line_text(&served, EpochMs(e.w.clock().now())),
        "main: idle 0m · nothing waiting · Sub-sessions 1 of 10"
    );
    // Main's thread is the one the effort was opened from.
    assert_eq!(
        e.model(&id, None)["nodes"][0]["address"]["threadId"],
        MAIN_THREAD
    );
}
