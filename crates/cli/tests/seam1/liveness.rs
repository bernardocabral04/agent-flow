//! Liveness from T3 thread state through the binary (ticket 51; ADR 0006,
//! 0030, 0033; spec "Liveness"; BAN-9). The fake T3 replays thread rows
//! recorded from a real T3 0.1.15 (`crates/t3/fixtures/t3-0.1.15/`) onto the
//! threads of `acme` (main `t-main`, room 04 `t-r4`); the assertions read the
//! `effort` route's model. A row from a `synthetic-*` scene was hand-built
//! (that folder's README, "Synthetic"), and its case says so.
//!
//! Ported from matt-board's `test/seam1/30-liveness.test.ts`, rewritten onto
//! T3 thread state: a thread id is the address (ADR 0030), so the cases on
//! the Mod's links, Lineages, profiles and resume commands are not ported,
//! nor the harness version a link reported (the reach does not say it;
//! ticket 65 brings the T3 version). The rows of the drill (`STALLED`'s
//! other causes, `QUIET`, a running step, an owed reply) are ticket 52's.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::{ACME, WRITE, load_effort};
use crate::drill_rows::child_of;
use crate::fixture::{ARRIVAL, Fixture, POLL, Spawned, T3_ENVIRONMENT};
use crate::support::clock::{self, TestClock};
use crate::support::frames;

/// The room of `acme` whose thread the table is read on.
const ROOM_THREAD: &str = "t-r4";

/// Main's thread in `acme`.
const MAIN_THREAD: &str = "t-main";

/// A fixture on the test clock whose reach follows the fake T3 (one
/// connection per scene given), whose descriptor names the home's
/// [`T3_ENVIRONMENT`], with `acme` loaded; its daemon, once the reach answers.
struct Live {
    fixture: Fixture,
    daemon: Spawned,
}

impl Live {
    fn new(scenes: &[&str]) -> Live {
        Live::with(scenes, &[])
    }

    fn with(scenes: &[&str], env: &[(&str, &str)]) -> Live {
        Live::described(scenes, env, Some(T3_ENVIRONMENT))
    }

    /// [`Live::with`], the descriptor naming `environment` (a 404 for none).
    fn described(scenes: &[&str], env: &[(&str, &str)], environment: Option<&str>) -> Live {
        let mut builder = Fixture::builder()
            .t3_scenes(scenes)
            .with(frames::reach)
            .with(clock::install)
            .env(
                agent_flow_daemon::LOG_VAR,
                "info,agent_flow_daemon::reach=debug,agent_flow_daemon::events=debug",
            );
        for (name, value) in env {
            builder = builder.env(name, *value);
        }
        let fixture = builder.build();
        if let Some(environment) = environment {
            fixture.t3().environment(environment);
        }
        load_effort(&fixture, "acme.jsonl", ACME);
        verified_on_the_fake_t3(&fixture);
        let daemon = fixture.daemon();
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr().contains("t3 reach answers")
        });
        Live { fixture, daemon }
    }

    fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// "Open in T3" for `thread`, as the fake T3's descriptor makes it.
    fn link(&self, thread: &str) -> String {
        format!(
            "http://{}/{T3_ENVIRONMENT}/{thread}",
            self.fixture.t3().addr()
        )
    }

    /// T3 shows `thread` as the last row of `scene`, with `fields` changed.
    fn show(&self, thread: &str, scene: &str, fields: &[(&str, Value)]) {
        let mut all = vec![("id", json!(thread))];
        all.extend(fields.iter().cloned());
        self.fixture
            .t3()
            .set_thread(&frames::with(frames::thread_row(scene, None), &all));
    }

    /// The live model of `acme`.
    fn model(&self) -> Value {
        let path = format!("/api/efforts/{ACME}");
        let answer = self.fixture.http().get(&path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }

    /// The live model, once `ok` holds on it: T3's push reaches the model
    /// on its own time.
    fn until(&self, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let model = self.model();
            if ok(&model) {
                return model;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "no {what}; the model's liveness: {}, rooms: {}, banners: {}",
                model["liveness"],
                model["rooms"],
                model["banners"]
            );
            std::thread::sleep(POLL);
        }
    }

    /// The model once room 04 reads `liveness`.
    fn room_reads(&self, liveness: &str) -> Value {
        self.until(&format!("room 04 {liveness}"), |m| {
            m["rooms"][0]["liveness"] == liveness
        })
    }

    /// The model once main's node reads `liveness`.
    fn main_reads(&self, liveness: &str) -> Value {
        self.until(&format!("main {liveness}"), |m| {
            main_node(m)["liveness"] == liveness
        })
    }
}

/// Main's node.
fn main_node(model: &Value) -> &Value {
    &model["nodes"][0]
}

/// The kinds of the model's Banners, in order.
fn banner_kinds(model: &Value) -> Vec<String> {
    model["banners"]
        .as_array()
        .expect("banners")
        .iter()
        .map(|b| b["kind"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// A passing claude-t3 verification on the fake T3's version (0.1.15), so
/// main's harness is verified and no Harness unverified Banner (ticket 65)
/// stands in a liveness case.
fn verified_on_the_fake_t3(fixture: &Fixture) {
    let file = fixture.instance().harness_result();
    std::fs::create_dir_all(file.parent().expect("the result's directory"))
        .expect("the result's directory");
    std::fs::write(
        &file,
        json!({ "claude-t3": {
            "at": 5, "harnessVersion": "2.1.5 (Claude Code)", "t3Version": "0.1.15",
            "passed": true, "missing": [],
        } })
        .to_string(),
    )
    .expect("a passing verification");
}

/// The ids of the model's Requires-attention items, in order.
fn attention_ids(model: &Value) -> Vec<String> {
    model["attention"]
        .as_array()
        .expect("attention")
        .iter()
        .map(|i| i["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// A row of the Liveness table: the scene whose last thread row T3 shows,
/// the fields changed on it, and how the thread reads.
struct Row {
    scene: &'static str,
    fields: Vec<(&'static str, Value)>,
    reads: &'static str,
}

fn row(scene: &'static str, reads: &'static str) -> Row {
    Row {
        scene,
        fields: Vec::new(),
        reads,
    }
}

#[test]
fn each_thread_state_reads_its_row_of_the_liveness_table() {
    // New in agent-flow (ADR 0030, 0033; spec "Liveness"), replacing
    // test/seam1/30-liveness.test.ts ("a room listed running or idle is
    // live", "a room listed completed, failed, killed, pending or waiting is
    // an Offline room"): the thread's own T3 state, read on room 04.
    let live = Live::new(&["shell-subscribe"]);
    live.show(MAIN_THREAD, "dispatch", &[]);
    let table = [
        // `starting`, as launched.
        row("launch-thread", "in-turn"),
        // `running`: the permission scene's row before T3 raised its request.
        Row {
            scene: "permission-prompt",
            fields: vec![("pendingRuntimeRequest", Value::Null)],
            reads: "in-turn",
        },
        // Synthetic: the shell's `queued` and `preparing`, before a start.
        row("synthetic-queued-status", "in-turn"),
        row("synthetic-preparing-status", "in-turn"),
        // `completed`.
        row("dispatch", "idle"),
        // Synthetic: the shell's literal `idle`.
        row("synthetic-idle-status", "idle"),
        // `pendingRuntimeRequest`: waiting on a person in T3.
        row("permission-prompt", "prompt"),
        // `completed` with `sleep 40` awaited in the background.
        row("waiting-background", "background"),
        // Synthetic: the shell's literal `waiting`, no active run.
        row("synthetic-waiting-status", "background"),
        // `failed`, `api_error_400`.
        row("failed-api-error", "stalled"),
        // Synthetic: `failed`, `usage_limit`, `api_error_429`.
        row("synthetic-failed-usage-limit", "stalled"),
        // Synthetic: `failed`, class `unknown`, no code.
        row("synthetic-failed-unknown", "unknown"),
        // `failed`, `t3_workspace_missing`: any other failure.
        row("failed-workspace-missing", "offline"),
        row("interrupted-stop", "offline"),
        row("cancelled-queued", "offline"),
    ];
    for row in &table {
        // A different state first, so the model is seen to move onto the row.
        let (between, reads) = if row.reads == "in-turn" {
            ("dispatch", "idle")
        } else {
            ("launch-thread", "in-turn")
        };
        live.show(ROOM_THREAD, between, &[]);
        live.room_reads(reads);
        live.show(ROOM_THREAD, row.scene, &row.fields);
        let model = live.room_reads(row.reads);
        assert_eq!(main_node(&model)["liveness"], "idle", "{}", row.scene);
    }

    // Archived, then missing: offline.
    live.show(ROOM_THREAD, "launch-thread", &[]);
    live.room_reads("in-turn");
    live.fixture.t3().set_archived_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", json!(ROOM_THREAD))],
    ));
    live.room_reads("offline");
    live.show(ROOM_THREAD, "launch-thread", &[]);
    live.room_reads("in-turn");
    live.fixture.t3().remove_thread(ROOM_THREAD);
    let model = live.room_reads("offline");
    // An Offline room still Requires attention only when it waits for a
    // Send; nothing else changed for main.
    assert_eq!(banner_kinds(&model), Vec::<String>::new());

    // The scrubbed model carries no liveness (from
    // test/seam1/30-liveness.test.ts, "the scrubbed model carries no
    // liveness").
    let at = live.clock().now();
    let scrubbed = live
        .fixture
        .http()
        .get(&format!("/api/efforts/{ACME}?at={at}"), &[])
        .body;
    assert_eq!(
        json!([
            scrubbed["liveness"],
            scrubbed["rooms"][0]["liveness"],
            main_node(&scrubbed)["liveness"]
        ]),
        json!([null, null, null])
    );
}

#[test]
fn a_room_whose_thread_another_thread_launched_reads_offline_and_takes_no_send() {
    // Spec "The address": a room belongs to its effort when its thread's
    // `parentThreadId` is main's thread. A room whose thread T3 shows under
    // another parent is not this effort's: it reads offline, so its Sends
    // stay queued. A parent T3 does not show leaves the room as it reads.
    let live = Live::new(&["shell-subscribe"]);
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(ROOM_THREAD, "dispatch", &[]);
    live.room_reads("idle");
    live.show(ROOM_THREAD, "dispatch", &[child_of("t-other-main")]);
    live.room_reads("offline");
    let room = live
        .fixture
        .http()
        .get(&format!("/api/efforts/{ACME}/rooms/04"), &[])
        .body;
    assert_eq!(room["status"]["kind"], "offline", "{}", room["status"]);
    live.show(ROOM_THREAD, "dispatch", &[child_of(MAIN_THREAD)]);
    live.room_reads("idle");
}

#[test]
fn a_permission_prompt_on_any_thread_requires_attention_in_t3_a_lanes_included() {
    // New in agent-flow (ADR 0030, 0033; spec "Liveness", user story 59): a
    // thread waiting on a person in T3 Requires attention, acted on in T3
    // with its thread's T3 link, whoever's thread it is; since T3 raised it.
    let live = Live::new(&["shell-subscribe"]);
    let lane = "t-lane";
    attach_lane(&live.fixture, lane);
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(lane, "launch-thread", &[]);
    let model = live.until("the lane in a turn", |m| {
        lane_of(m)["liveness"] == "in-turn"
    });
    assert_eq!(attention_ids(&model), Vec::<String>::new());

    live.show(lane, "permission-prompt", &[]);
    let model = live.until("the lane's prompt", |m| lane_of(m)["liveness"] == "prompt");
    let item = &model["attention"][0];
    assert_eq!(attention_ids(&model), [format!("{ACME}/prompt/{lane}")]);
    assert_eq!(
        json!([item["where"], item["since"], item["subject"]["kind"]]),
        json!(["t3", raised_at(&prompt_row()), "prompt"])
    );
    assert_eq!(
        json!([
            item["subject"]["thread"]["role"],
            item["subject"]["thread"]["name"],
            item["subject"]["thread"]["ticket"],
            item["subject"]["thread"]["thread"],
            item["subject"]["thread"]["t3"]
        ]),
        json!(["lane", "Lane-01", "build:01", lane, live.link(lane)])
    );
    assert_eq!(lane_of(&model)["t3"], live.link(lane));
    assert_eq!(build_node(&model)["attention"], true);

    // Main's own prompt, raised a minute later, joins it after it: Next for
    // you is oldest first.
    let mut request = prompt_row()["pendingRuntimeRequest"].clone();
    request["createdAt"] = json!("2026-12-12T00:57:18.686Z");
    live.show(
        MAIN_THREAD,
        "permission-prompt",
        &[("pendingRuntimeRequest", request)],
    );
    let model = live.main_reads("prompt");
    assert_eq!(
        attention_ids(&model),
        [
            format!("{ACME}/prompt/{lane}"),
            format!("{ACME}/prompt/{MAIN_THREAD}")
        ]
    );
    // A prompt is no Main down.
    assert_eq!(banner_kinds(&model), Vec::<String>::new());

    // Answered in T3: the lane runs on, and nothing waits.
    live.show(lane, "launch-thread", &[]);
    live.show(MAIN_THREAD, "dispatch", &[]);
    let model = live.until("nothing waiting", |m| {
        lane_of(m)["liveness"] == "in-turn" && main_node(m)["liveness"] == "idle"
    });
    assert_eq!(attention_ids(&model), Vec::<String>::new());
}

/// The recorded permission prompt's thread row.
fn prompt_row() -> Value {
    frames::thread_row("permission-prompt", None)
}

/// When T3 raised `row`'s pending runtime request, in epoch milliseconds.
fn raised_at(row: &Value) -> i64 {
    row["pendingRuntimeRequest"]["createdAt"]
        .as_str()
        .expect("a createdAt")
        .parse::<jiff::Timestamp>()
        .expect("a timestamp")
        .as_millisecond()
}

/// Records build ticket 01 in `acme` and attaches its lane, `Lane-01`, on
/// T3 thread `thread`.
fn attach_lane(fixture: &Fixture, thread: &str) {
    use agent_flow_schema::status_record::StatusOp;
    use agent_flow_schema::vocab::{EffortId, Writer};
    use agent_flow_store::journal_write::append_status_write;
    let ops = [
        json!({ "verb": "ticket", "path": "/home/b/acme/.scratch/e/build-issues/01-core.md",
                "id": "build:01", "title": "Core", "type": null, "blockers": [] }),
        json!({ "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
                "thread": thread, "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "harness": "claude-t3", "brief": "/home/b/acme/.scratch/e/LANE-01-BRIEF.md",
                "worktree": "/home/b/acme/.worktrees/01", "branch": "feat/01", "base": "feat/e" }),
    ];
    for op in ops {
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        append_status_write(
            &fixture.instance(),
            &EffortId::try_from(ACME).expect("an effort id"),
            &Writer::try_from("main").expect("a writer"),
            op,
        )
        .expect("the write lands");
    }
}

/// Build ticket 01's node.
fn build_node(model: &Value) -> &Value {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|n| n["id"] == "build:01")
        .expect("build:01's node")
}

/// Build ticket 01's lane.
fn lane_of(model: &Value) -> Value {
    build_node(model)["agents"]
        .as_array()
        .and_then(|agents| agents.iter().find(|a| a["name"] == "Lane-01"))
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn main_is_down_when_its_thread_is_archived_missing_or_failed_and_never_when_idle() {
    // New in agent-flow (ADR 0030; spec "Liveness", "Main down"): main's own
    // T3 thread decides; an idle main, one with work in the background, and
    // an interrupted or cancelled one are not down (a message resumes it).
    let live = Live::new(&["shell-subscribe"]);
    // (scene, how main reads, Main down's reason; null when it is not down)
    let table = [
        ("dispatch", "idle", Value::Null),
        ("waiting-background", "background", Value::Null),
        ("interrupted-stop", "offline", Value::Null),
        ("cancelled-queued", "offline", Value::Null),
        ("failed-api-error", "stalled", json!("failed")),
        // Synthetic: `failed`, class `unknown`.
        ("synthetic-failed-unknown", "unknown", json!("failed")),
        ("failed-workspace-missing", "offline", json!("failed")),
    ];
    for (scene, reads, reason) in &table {
        live.show(MAIN_THREAD, "launch-thread", &[]);
        let model = live.main_reads("in-turn");
        assert_eq!(banner_kinds(&model), Vec::<String>::new(), "{scene}");
        live.show(MAIN_THREAD, scene, &[]);
        let model = live.main_reads(reads);
        assert_main_down(&model, reason, scene);
    }

    // Archived and missing are down since the reach first saw them so, never
    // since an earlier run state or the reach's start: the 3-minute alarm
    // never fires early.
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.main_reads("idle");
    live.clock().advance(Duration::from_secs(600));
    let archived_at = live.clock().now();
    live.fixture.t3().set_archived_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", json!(MAIN_THREAD))],
    ));
    let model = live.main_reads("offline");
    assert_main_down(&model, &json!("archived"), "archived");
    assert_eq!(model["liveness"]["mainDownSince"], archived_at);
    assert_eq!(model["banners"][0]["t3"], live.link(MAIN_THREAD));
    assert_eq!(model["liveness"]["linked"], false);

    live.show(MAIN_THREAD, "dispatch", &[]);
    live.main_reads("idle");
    live.clock().advance(Duration::from_secs(600));
    let gone_at = live.clock().now();
    live.fixture.t3().remove_thread(MAIN_THREAD);
    let model = live.main_reads("offline");
    assert_main_down(&model, &json!("missing"), "missing");
    assert_eq!(model["liveness"]["mainDownSince"], gone_at);
}

/// Asserts the model's Main down: its Banner first, with `reason`, and the
/// model's liveness, or neither when `reason` is null.
fn assert_main_down(model: &Value, reason: &Value, case: &str) {
    let liveness = &model["liveness"];
    if reason.is_null() {
        assert_eq!(banner_kinds(model), Vec::<String>::new(), "{case}");
        assert_eq!(
            json!([
                liveness["mainLive"],
                liveness["mainDownSince"],
                main_node(model)["live"]
            ]),
            json!([true, null, true]),
            "{case}"
        );
        assert!(
            model["mainLine"].is_object(),
            "{case}: {}",
            model["mainLine"]
        );
        return;
    }
    let banner = &model["banners"][0];
    assert_eq!(
        json!([banner["kind"], banner["reason"], banner["abandonOffered"]]),
        json!(["main-down", reason, true]),
        "{case}"
    );
    assert_eq!(
        json!([liveness["mainLive"], main_node(model)["live"]]),
        json!([false, false]),
        "{case}"
    );
    assert_eq!(banner["since"], liveness["mainDownSince"], "{case}");
    assert_eq!(
        main_node(model)["downSince"],
        liveness["mainDownSince"],
        "{case}"
    );
    assert_eq!(model["mainLine"], Value::Null, "{case}");
}

#[test]
fn main_is_down_while_t3_does_not_answer_and_up_again_after_reconnect_and_resync() {
    // From test/seam1/30-liveness.test.ts ("with no client at all, main
    // reads Main down", "in a Main-down effort every room is an Offline
    // room, main down, though still listed"), onto the T3 reach (ADR 0030,
    // RCH-6): T3 stops answering, so main is down since then and every
    // thread reads offline; after the reconnect and the whole shell's
    // resync, main is up again.
    let live = Live::new(&["shell-subscribe", "shell-subscribe"]);
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(ROOM_THREAD, "dispatch", &[]);
    let model = live.room_reads("idle");
    assert_main_down(&model, &Value::Null, "linked");
    assert_eq!(
        json!([model["liveness"]["t3Answers"], model["liveness"]["linked"]]),
        json!([true, true])
    );
    assert_eq!(
        model["mainLine"]["turn"]["state"], "idle",
        "{}",
        model["mainLine"]
    );

    let silent = live.clock().now();
    live.fixture.t3().stop_answering();
    let model = live.main_reads("offline");
    assert_main_down(&model, &json!("t3-silent"), "silent");
    assert_eq!(
        json!([
            model["banners"][0]["since"],
            model["liveness"]["t3Answers"],
            model["liveness"]["linked"],
            model["rooms"][0]["liveness"]
        ]),
        json!([silent, false, false, "offline"])
    );
    // A Banner built from liveness shows in the live view only (BAN-8):
    // the same moment under the Scrubber shows its History alone.
    let scrubbed = live
        .fixture
        .http()
        .get(&format!("/api/efforts/{ACME}?at={silent}"), &[])
        .body;
    assert_eq!(banner_kinds(&scrubbed), ["history"]);

    // T3 answers again; the next connection resyncs the whole shell, which
    // shows main's thread as T3 holds it.
    live.fixture.t3().answer_again();
    live.daemon.wait_for("the reconnect armed", ARRIVAL, |d| {
        d.stderr().contains("t3 reconnect armed")
    });
    live.clock()
        .advance_and_wake(&live.fixture, Duration::from_secs(1));
    live.daemon.wait_for("the resync", ARRIVAL, |d| {
        d.stderr().matches("t3 reach answers").count() == 2
    });
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(ROOM_THREAD, "dispatch", &[]);
    let model = live.until("main up again", |m| m["liveness"]["mainLive"] == true);
    assert_main_down(&model, &Value::Null, "resynced");
    assert_eq!(model["liveness"]["t3Answers"], true);
    live.room_reads("idle");
}

#[test]
fn open_in_t3_encodes_the_opaque_thread_id_as_one_segment() {
    let live = Live::new(&["shell-subscribe"]);
    let id = "thread:delegated-task:command%3Amcp/é?#";
    live.show(id, "dispatch", &[]);
    live.show(".", "dispatch", &[]);
    live.show("..", "dispatch", &[]);
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.main_reads("idle");

    let asked = live.fixture.run(&["test-probe", "facts", "--effort", ACME]);
    assert_eq!(asked.code, 0, "{asked:?}");
    let facts: Value = serde_json::from_str(&asked.out[0]).expect("the facts");
    let threads = facts["threads"].as_array().expect("threads");
    let link = |id: &str| {
        &threads
            .iter()
            .find(|t| t["thread"] == id)
            .expect("a thread")["t3"]
    };
    assert_eq!(
        link(id),
        &live.link("thread%3Adelegated-task%3Acommand%253Amcp%2F%C3%A9%3F%23")
    );
    for dot in [".", ".."] {
        assert!(link(dot).is_null());
    }
}

#[test]
fn open_in_t3_waits_for_the_environment_descriptor_then_links_each_thread() {
    // New in agent-flow (ADR 0031; spec "Liveness"): "Open in T3" is
    // `http://<T3 host:port>/<environmentId>/<threadId>`, the id read from
    // T3's descriptor on each connection. Until one is read, every link is
    // `null`, and each failed read is logged once; an id the schema refuses
    // is no Environment either.
    let live = Live::described(
        &["shell-subscribe", "shell-subscribe", "shell-subscribe"],
        &[],
        None,
    );
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(ROOM_THREAD, "dispatch", &[]);
    let model = live.room_reads("idle");
    assert_eq!(
        json!([model["rooms"][0]["t3"], main_node(&model)["t3"]]),
        json!([null, null])
    );
    let not_read = |d: &Spawned| d.stderr().matches("t3 environment not read").count();
    assert_eq!(not_read(&live.daemon), 1, "{}", live.daemon.stderr());
    assert!(
        live.daemon
            .stderr()
            .contains("T3 sent an unreadable Environment descriptor (a 404: this T3 serves none)"),
        "{}",
        live.daemon.stderr()
    );
    let reconnect = |n: usize| {
        live.fixture.t3().drop_client();
        live.daemon.wait_for("the reconnect armed", ARRIVAL, |d| {
            d.stderr().matches("t3 reconnect armed").count() == n
        });
        live.clock()
            .advance_and_wake(&live.fixture, Duration::from_secs(1));
        live.daemon.wait_for("the resync", ARRIVAL, |d| {
            d.stderr().matches("t3 reach answers").count() == n + 1
        });
    };
    live.fixture.t3().environment("not an id");
    reconnect(1);
    assert_eq!(not_read(&live.daemon), 2, "{}", live.daemon.stderr());
    assert!(
        live.daemon
            .stderr()
            .contains("an Environment id the schema refuses"),
        "{}",
        live.daemon.stderr()
    );

    // The next connection reads it: every thread gets its link.
    live.fixture.t3().environment(T3_ENVIRONMENT);
    reconnect(2);
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(ROOM_THREAD, "dispatch", &[]);
    let model = live.until("the links", |m| !m["rooms"][0]["t3"].is_null());
    assert_eq!(
        json!([model["rooms"][0]["t3"], main_node(&model)["t3"]]),
        json!([live.link(ROOM_THREAD), live.link(MAIN_THREAD)])
    );
    assert_eq!(not_read(&live.daemon), 2, "{}", live.daemon.stderr());

    // A descriptor GET with no answer at all is T3 not answering: the
    // attempt fails there, as a refused socket would.
    live.fixture.t3().stop_answering();
    live.daemon
        .wait_for("the reconnect armed again", ARRIVAL, |d| {
            d.stderr().matches("t3 reconnect armed").count() == 3
        });
    live.clock()
        .advance_and_wake(&live.fixture, Duration::from_secs(1));
    let refused = format!(
        "http://{}/.well-known/t3/environment",
        live.fixture.t3().addr()
    );
    live.daemon
        .wait_for("the refused descriptor", ARRIVAL, |d| {
            d.stderr()
                .lines()
                .any(|l| l.contains("t3 reach not answering") && l.contains(&refused))
        });
    assert_eq!(not_read(&live.daemon), 2, "{}", live.daemon.stderr());
}

#[test]
fn ask_facts_for_a_held_effort_lists_every_thread_a_thread_no_model_names_too() {
    // New in agent-flow (VRB-6): `facts --effort` answers every thread the
    // reach sees, also while the daemon holds the effort's model. A thread
    // whose Record has not landed in that model yet (here one `acme` never
    // names) is listed, so a verb never reads it missing.
    const UNNAMED: &str = "t-not-named-yet";
    let live = Live::new(&["shell-subscribe"]);
    let minted = live.fixture.http().post("/api/events-ticket", &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    let stream = crate::events::open_with(
        &live.fixture,
        minted.body["ticket"].as_str().expect("a ticket"),
    );
    assert_eq!(stream.status, 200);
    // An open once the stream is ready holds the model: the held compile
    // logs.
    let held = |d: &Spawned| {
        d.stderr()
            .lines()
            .any(|l| l.contains("events: compiled") && l.contains(ACME))
    };
    let started = Instant::now();
    while !held(&live.daemon) {
        assert!(started.elapsed() < ARRIVAL, "acme's model was never held");
        let _ = live.model();
        std::thread::sleep(POLL);
    }
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(UNNAMED, "dispatch", &[]);
    let listed = || -> Vec<String> {
        let asked = live.fixture.run(&["test-probe", "facts", "--effort", ACME]);
        assert_eq!(asked.code, 0, "{asked:?}");
        let facts: Value = serde_json::from_str(&asked.out[0]).expect("the facts");
        let mut threads: Vec<String> = facts["threads"]
            .as_array()
            .expect("threads")
            .iter()
            .filter_map(|t| t["thread"].as_str().map(str::to_owned))
            .collect();
        threads.sort();
        threads
    };
    let started = Instant::now();
    loop {
        let threads = listed();
        if threads == [MAIN_THREAD, UNNAMED] {
            break;
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "the held effort's facts: {threads:?}"
        );
        std::thread::sleep(POLL);
    }
    stream.close();
}

#[test]
fn ask_facts_answers_within_the_board_answer_wait_while_a_compile_runs() {
    // New in agent-flow (VRB-6; spec Risks, "The 1 s Board answer wait
    // under load"): the daemon answers `facts` from what it holds, never
    // compiling on the answer path. A test instance's slow compile holds
    // the effort's open on the test clock; `facts` is asked meanwhile,
    // within the Board answer wait, and answers. The answer is every thread,
    // with an effort too: one whose Record has not landed in a model yet
    // (here a thread `acme` never names) is not read as missing.
    const UNNAMED: &str = "t-not-named-yet";
    let live = Live::with(
        &["shell-subscribe"],
        &[("AGENT_FLOW_TEST_SLOW_COMPILE", "60000")],
    );
    let listed = |args: &[&str]| -> Vec<String> {
        let asked = live.fixture.run(args);
        assert_eq!(
            (asked.code, asked.err.as_slice()),
            (0, &[][..]),
            "{args:?}: {asked:?}"
        );
        let facts: Value = serde_json::from_str(&asked.out[0]).expect("the facts");
        assert_eq!(facts["answers"], true, "{facts}");
        facts["threads"]
            .as_array()
            .expect("threads")
            .iter()
            .filter_map(|t| t["thread"].as_str().map(str::to_owned))
            .collect()
    };
    live.show(MAIN_THREAD, "dispatch", &[]);
    live.show(UNNAMED, "dispatch", &[]);
    let started = Instant::now();
    while listed(&["test-probe", "facts"]).len() < 2 {
        assert!(
            started.elapsed() < ARRIVAL,
            "the threads never reached the facts"
        );
        std::thread::sleep(POLL);
    }
    let http = live.fixture.http();
    let path = format!("/api/efforts/{ACME}");
    let open = std::thread::spawn(move || http.get(&path, &[]));
    live.daemon
        .wait_for("the open's slowed compile", ARRIVAL, |d| {
            d.stderr().contains("events: slow compile")
        });

    // Each probe waits the Board answer wait and no longer (VRB-6): exit 0
    // is an answer within it.
    let compiles = |d: &Spawned| d.stderr().matches("events: slow compile").count();
    let before = compiles(&live.daemon);
    for args in [
        vec!["test-probe", "facts"],
        vec!["test-probe", "facts", "--effort", ACME],
    ] {
        let mut threads = listed(&args);
        threads.sort();
        assert_eq!(threads, [MAIN_THREAD, UNNAMED], "{args:?}");
    }
    assert_eq!(
        compiles(&live.daemon),
        before,
        "an answer compiled: {}",
        live.daemon.stderr()
    );
    assert!(!open.is_finished(), "the open's compile still waits");

    live.clock()
        .advance_and_wake(&live.fixture, Duration::from_secs(60));
    let opened = open.join().expect("the open");
    assert_eq!(opened.status, 200, "{opened:?}");
}
