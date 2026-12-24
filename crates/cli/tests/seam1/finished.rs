//! Finished efforts, Settle, Abandon, the display state and presence
//! through the binary (ticket 58; ADR 0004, 0028, 0031; spec "The routes"):
//! `settle` (Settle), `unsettle` (Un-settle), `abandon`, `display` and `presence`
//! over raw HTTP to the fixture's daemon, signed with a paired device's key, each
//! write read back through `home` and `effort` (API-8).
//!
//! The efforts are `fixtures/finished/*.jsonl`, one `[writer, offset ms,
//! op]` line per write as `fixtures/api/` (`api::load_effort`'s format),
//! appended through the store at the test clock's `T0 + offset`.
//!
//! A Finished effort's merged fact is `fixtures/finished/merged.json`,
//! written where the store reads it, so these cases need no PR check
//! (ticket 61). Abandon needs Main down, ticket 51's liveness: main's
//! thread shows idle on the fake T3, then T3 archives it.
//!
//! Ported from matt-board's `test/seam1/10-finished.test.ts`. Not ported
//! here: the PR poller and its backoff (ticket 61's PR check); delivery in
//! a Finished effort, staging and Send refused, and a queued Send kept
//! through an Abandon (the Send is ticket 55's); open asks on a Finished
//! effort as history and a Finished effort leaving Requires attention (the
//! compiler's, ticket 47's table tests in `attention.rs`); the bus
//! notifications (the watcher maps the settled fact and the display state
//! to their topics, tickets 39 and 44, `events.rs`); the watch result's
//! rows (the drill's); and the resume command (main is a T3 thread, ADR
//! 0030).

use std::path::PathBuf;
use std::time::Duration;

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fixture::{Fixture, Http, HttpAnswer, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::device_key::{DeviceKey, FIXTURE_DEVICE_NAME};
use crate::support::frames;
use crate::support::whois::{FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};

/// The effort `effort.jsonl` is loaded as: a decision with its room, a
/// Group's and a Stage's build ticket, and the PR opened.
const EFFORT: &str = "fin-2026-12-12";

/// A grace for the daemon to stop and let go of its socket.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// The path of a fixture file, `fixtures/finished/<name>`.
fn fixture_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/finished")
        .join(name)
}

/// Appends every write of `fixtures/finished/<name>` to `effort`, each at
/// the test clock's `T0 + offset`; the clock is left at the last write.
fn load(fixture: &Fixture, name: &str, effort: &str) {
    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let id = EffortId::try_from(effort).expect("an effort id");
    let text = std::fs::read_to_string(fixture_file(name)).expect("the fixture effort");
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
}

/// A fixture on the test clock with the effort loaded, and its daemon.
fn started(builder: crate::fixture::Builder) -> (Fixture, Spawned) {
    let fixture = builder.with(clock::install).build();
    load(&fixture, "effort.jsonl", EFFORT);
    let daemon = fixture.daemon();
    (fixture, daemon)
}

/// [`started`] with the reach answering on the fake T3 and the effort's
/// main thread (`t-main`) idle there: main live (ticket 51).
fn started_live() -> (Fixture, Spawned) {
    let (fixture, daemon) = started(
        Fixture::builder()
            .t3_scenes(&["shell-subscribe"])
            .with(frames::reach),
    );
    daemon.wait_for("the reach's answer", crate::fixture::ARRIVAL, |d| {
        d.stderr().contains("t3 reach answers")
    });
    main_shown_idle(&fixture, "t-main");
    (fixture, daemon)
}

/// The fake T3 shows `thread` idle; returns once the model reads main live.
fn main_shown_idle(fixture: &Fixture, thread: &str) {
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", json!(thread))],
    ));
    let shown = std::time::Instant::now();
    while model(&fixture.http())["liveness"]["mainLive"] != true {
        assert!(
            shown.elapsed() < crate::fixture::ARRIVAL,
            "main never read live"
        );
        std::thread::sleep(crate::fixture::POLL);
    }
}

/// `path` written with `body` by `http`'s device.
fn post(http: &Http, path: &str, body: &Value) -> HttpAnswer {
    http.post(path, &WRITE, &body.to_string())
}

/// `verb` (`settle`: Settle, `unsettle`: Un-settle, or `abandon`) on
/// `effort`, empty-bodied.
fn verb(fixture: &Fixture, effort: &str, verb: &str) -> HttpAnswer {
    post(
        &fixture.http(),
        &format!("/api/efforts/{effort}/{verb}"),
        &json!({}),
    )
}

/// A 200 `{ ok: true }`.
fn ok(answer: &HttpAnswer) {
    assert_eq!(
        (answer.status, &answer.body),
        (200, &json!({ "ok": true })),
        "{answer:?}"
    );
}

/// A refusal's status and code.
fn refusal(answer: &HttpAnswer) -> (u16, Option<&str>) {
    (answer.status, answer.code())
}

/// `home`, as `http`'s device reads it.
fn home(http: &Http) -> Value {
    let answer = http.get("/api/home", &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// The live model, as `http`'s device reads it.
fn model(http: &Http) -> Value {
    let answer = http.get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// The effort ids of one of home's lists.
fn ids(home: &Value, list: &str) -> Vec<String> {
    home[list]
        .as_array()
        .unwrap_or_else(|| panic!("home's {list}: {home}"))
        .iter()
        .map(|card| card["effort"].as_str().expect("an effort id").to_owned())
        .collect()
}

/// The block `key` of the model: the decisions block, a Group or a Stage.
fn block(model: &Value, key: &str) -> Value {
    if key == "decisions" {
        return model["decisions"].clone();
    }
    ["groups", "stages"]
        .iter()
        .flat_map(|list| model[*list].as_array().cloned().unwrap_or_default())
        .find(|b| b["key"] == key)
        .unwrap_or_else(|| panic!("no block {key}: {model}"))
}

/// Pairs a second device through `agent-flow pair` and `pair-redeem`; HTTP
/// signed with its key.
fn second_device(fixture: &Fixture, name: &str) -> Http {
    let outcome = fixture.run(&["pair"]);
    assert_eq!(outcome.code, 0, "{outcome:?}");
    let link = outcome.out.first().expect("a Pairing code link");
    let code = link
        .rsplit('&')
        .next()
        .expect("the code after the link's `&`");
    let key = DeviceKey::random();
    let redeemed = post(
        &fixture.http().unsigned(),
        "/api/pair/redeem",
        &json!({ "code": code, "key": key.jwk(), "name": name, "pushes": false }),
    );
    assert_eq!(redeemed.status, 200, "{redeemed:?}");
    fixture.http().signed_by(key, fixture.instance())
}

// ---------------------------------------------------------------------------
// Settle and Abandon

#[test]
fn settle_and_abandon_refuse_the_wrong_state_with_their_code() {
    // from test/seam1/10-finished.test.ts ("Archive on an effort that is not
    // Finished is refused; Abandon on a live-main effort is refused")
    let (fixture, _daemon) = started_live();
    assert_eq!(
        refusal(&verb(&fixture, EFFORT, "settle")),
        (409, Some("not-finished"))
    );
    assert_eq!(
        refusal(&verb(&fixture, EFFORT, "abandon")),
        (409, Some("main-live"))
    );
    for v in ["settle", "unsettle", "abandon"] {
        assert_eq!(
            refusal(&verb(&fixture, "none-2026-12-12", v)),
            (404, Some("not-found")),
            "{v}"
        );
        let extra = post(
            &fixture.http(),
            &format!("/api/efforts/{EFFORT}/{v}"),
            &json!({ "extra": 1 }),
        );
        assert_eq!(refusal(&extra), (400, Some("invalid")), "{v}");
    }
    // Un-settling an effort that is not settled changes nothing.
    ok(&verb(&fixture, EFFORT, "unsettle"));
    let home = home(&fixture.http());
    assert_eq!(ids(&home, "settled"), Vec::<String>::new());
    assert_eq!(ids(&home, "efforts"), vec![EFFORT.to_owned()]);
    let flags = &model(&fixture.http())["flags"];
    assert_eq!(flags["settled"], Value::Null, "{flags}");
    assert_eq!(flags["abandoned"], Value::Null, "{flags}");
    assert!(
        !fixture.instance().settled_fact(EFFORT).unwrap().exists(),
        "a refused or empty write leaves no settled fact"
    );
}

/// When the fixture's PR merged: `merged.json`'s offset.
const MERGED_AT: u64 = T0 + 5000;

/// When a Finished fixture's daemon starts, after the merge.
const AFTER_MERGE: u64 = T0 + 6000;

/// The fixture's PR.
const PR: &str = "https://github.com/bernardo/fin/pull/7";

/// Writes the merged fact: `fixtures/finished/merged.json`, its `at` an
/// offset from the test clock's `T0`, at the effort's `pr_fact` path (the
/// shape `agent_flow_store::pr_fact` freezes; ticket 61 writes it live).
fn write_merged(fixture: &Fixture) {
    let text = std::fs::read_to_string(fixture_file("merged.json")).expect("the merged fact");
    let mut fact: Value = serde_json::from_str(&text).expect("JSON");
    let offset = fact["merged"]["at"].as_u64().expect("an offset");
    fact["merged"]["at"] = json!(T0 + offset);
    let path = fixture
        .instance()
        .pr_fact(EFFORT)
        .expect("the PR fact's path");
    std::fs::write(path, fact.to_string()).expect("the merged fact is written");
}

/// A fixture with the effort loaded and its PR merged, the clock at
/// [`AFTER_MERGE`], and its daemon.
fn finished() -> (Fixture, Spawned) {
    let fixture = Fixture::builder().with(clock::install).build();
    load(&fixture, "effort.jsonl", EFFORT);
    write_merged(&fixture);
    let clock: &TestClock = fixture.get();
    clock.set(AFTER_MERGE);
    let daemon = fixture.daemon();
    (fixture, daemon)
}

/// The model at `at`.
fn model_at(http: &Http, at: u64) -> Value {
    let answer = http.get(&format!("/api/efforts/{EFFORT}?at={at}"), &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// Home's Settled row for the effort.
fn settled_row(home: &Value) -> Value {
    home["settled"]
        .as_array()
        .expect("the Settled shelf")
        .iter()
        .find(|entry| entry["effort"] == EFFORT)
        .cloned()
        .unwrap_or_else(|| panic!("{EFFORT} is not on the Settled shelf: {home}"))
}

#[test]
fn a_finished_effort_is_read_only_and_replayable() {
    // from test/seam1/10-finished.test.ts ("staging and Send are refused for
    // a room whose Record still says waiting", "with main silent: no
    // Main-down item, banner, resume command or Abandon, the merged banner
    // instead")
    let (fixture, _daemon) = finished();
    let http = fixture.http();
    let live = model(&http);
    assert_eq!(
        live["flags"]["finished"],
        json!({ "at": MERGED_AT, "url": PR })
    );
    assert_eq!(live["phase"], "finished");
    assert_eq!(
        live["rooms"][0]["readOnly"], "finished",
        "{}",
        live["rooms"]
    );
    let room = http.get(&format!("/api/efforts/{EFFORT}/rooms/04"), &[]);
    assert_eq!(room.status, 200, "{room:?}");
    assert_eq!(room.body["readOnly"], "finished");
    let kinds: Vec<&Value> = live["banners"]
        .as_array()
        .expect("the Banners")
        .iter()
        .map(|b| &b["kind"])
        .collect();
    assert!(kinds.contains(&&json!("merged")), "{kinds:?}");
    // A Finished effort is settled, never abandoned.
    assert_eq!(
        refusal(&verb(&fixture, EFFORT, "abandon")),
        (409, Some("read-only"))
    );
    assert_eq!(model(&http)["flags"]["abandoned"], Value::Null);
    // Replayed: Finished from the merge on, and not before it.
    let before = model_at(&http, MERGED_AT - 1);
    assert_eq!(before["live"], false);
    assert_eq!(before["flags"]["finished"], Value::Null);
    assert_ne!(before["phase"], "finished");
    let at = model_at(&http, MERGED_AT);
    assert_eq!(
        at["flags"]["finished"],
        json!({ "at": MERGED_AT, "url": PR })
    );
}

#[test]
fn a_finished_efforts_replay_shows_its_projects_current_name() {
    // Ticket 24 (ADR 0043; user story 13): the Project's name is never
    // history. A Finished effort, live or replayed at any moment, is named
    // by its Project as T3 names it now, not as `open` stamped it nor as T3
    // named it then.
    use crate::project_identity::{on_t3, opened_stamped, rename_lighthouse};
    let world = on_t3();
    let effort = "lamp-2026-12-12";
    opened_stamped(&world, effort, "Csv import");
    let merged = json!({ "merged": { "at": T0, "url": PR }, "checkFailed": null });
    let path = world
        .instance()
        .pr_fact(effort)
        .expect("the PR fact's path");
    std::fs::write(path, merged.to_string()).expect("the merged fact");
    world.clock().advance(Duration::from_secs(60));
    assert_eq!(
        world.model(effort, Some(T0))["name"],
        "Lighthouse · Csv import"
    );

    rename_lighthouse(&world, "Lighthouse Two");
    for at in [None, Some(T0)] {
        let model = world.model(effort, at);
        assert_eq!(model["flags"]["finished"], json!({ "at": T0, "url": PR }));
        assert_eq!(model["name"], "Lighthouse Two · Csv import", "{at:?}");
        assert_eq!(model["project"]["name"], "Lighthouse Two", "{at:?}");
    }
}

#[test]
fn settle_puts_a_finished_effort_on_the_settled_shelf_and_unsettle_brings_it_back() {
    // from test/seam1/10-finished.test.ts ("Archive, bring back, the Sidebar
    // fold and Group/Stage collapse are accepted", "an Archive survives a
    // restart")
    let (fixture, daemon) = finished();
    let clock: &TestClock = fixture.get();
    let http = fixture.http();
    let phone = second_device(&fixture, "phone");
    ok(&verb(&fixture, EFFORT, "settle"));
    let home_now = home(&http);
    assert_eq!(ids(&home_now, "efforts"), Vec::<String>::new());
    let entry = settled_row(&home_now);
    assert_eq!(entry["flags"]["settled"], json!({ "at": AFTER_MERGE }));
    assert_eq!(entry["flags"]["abandoned"], Value::Null);
    assert_eq!(entry["flags"]["finished"]["url"], PR);
    assert_eq!(
        model(&http)["flags"]["settled"],
        json!({ "at": AFTER_MERGE })
    );
    // Written as the settled fact, file and keys (ticket 20).
    assert_eq!(
        stored(&fixture),
        Some(json!({ "settled": { "at": AFTER_MERGE }, "abandoned": null }))
    );
    // Replayed before the Settle, it is not settled yet.
    assert_eq!(
        model_at(&http, AFTER_MERGE - 1)["flags"]["settled"],
        Value::Null
    );
    // Settled again later: the first Settle's time stands.
    clock.advance(Duration::from_secs(1));
    ok(&verb(&fixture, EFFORT, "settle"));
    assert_eq!(
        model(&http)["flags"]["settled"],
        json!({ "at": AFTER_MERGE })
    );

    // Settled is the Environment's fact: it survives a restart.
    assert!(daemon.stop(STOP_GRACE).success());
    let _daemon = fixture.daemon();
    assert_eq!(
        settled_row(&home(&http))["flags"]["settled"],
        json!({ "at": AFTER_MERGE })
    );
    // It is the Environment's fact, not a device's: another device sees it.
    assert_eq!(
        settled_row(&home(&phone))["flags"]["settled"],
        json!({ "at": AFTER_MERGE })
    );

    ok(&verb(&fixture, EFFORT, "unsettle"));
    let back = home(&http);
    assert_eq!(ids(&back, "settled"), Vec::<String>::new());
    assert_eq!(ids(&back, "efforts"), vec![EFFORT.to_owned()]);
    let flags = &model(&http)["flags"];
    assert_eq!(flags["settled"], Value::Null, "{flags}");
    assert_eq!(flags["finished"]["url"], PR, "{flags}");
    assert_eq!(
        stored(&fixture),
        Some(json!({ "settled": null, "abandoned": null }))
    );
}

/// The settled fact as the store wrote it, if it did.
fn stored(fixture: &Fixture) -> Option<Value> {
    let path = fixture
        .instance()
        .settled_fact(EFFORT)
        .expect("the settled fact's path");
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).expect("the settled fact is JSON"))
}

/// The settled fact as an instance wrote it before the Settled rename: its
/// own file, its own key, and bytes no writer of today's would produce.
const FORMER_FACT: &str = "{ \"archived\": { \"at\": 1765500005500 },\n  \"abandoned\": null }\n";

#[test]
fn a_fact_written_before_the_settled_rename_reads_as_settled_and_is_never_rewritten() {
    // ticket 20 (user story 51; spec "Decisions this spec takes that no
    // source traces"): the former file and key are read while the settled
    // fact is absent; Un-settle and Settle write the settled fact, and the
    // former file is left byte for byte.
    let fixture = Fixture::builder().with(clock::install).build();
    load(&fixture, "effort.jsonl", EFFORT);
    write_merged(&fixture);
    let clock: &TestClock = fixture.get();
    clock.set(AFTER_MERGE);
    let former = fixture
        .instance()
        .former_settled_fact(EFFORT)
        .expect("the former file's path");
    std::fs::write(&former, FORMER_FACT).expect("the former archive fact");
    let _daemon = fixture.daemon();
    let http = fixture.http();
    let settled = json!({ "at": 1_765_500_005_500_u64 });
    assert_eq!(ids(&home(&http), "efforts"), Vec::<String>::new());
    assert_eq!(settled_row(&home(&http))["flags"]["settled"], settled);
    assert_eq!(model(&http)["flags"]["settled"], settled);
    assert_eq!(stored(&fixture), None, "reading writes nothing");

    ok(&verb(&fixture, EFFORT, "unsettle"));
    assert_eq!(model(&http)["flags"]["settled"], Value::Null);
    assert_eq!(ids(&home(&http), "efforts"), vec![EFFORT.to_owned()]);
    assert_eq!(
        stored(&fixture),
        Some(json!({ "settled": null, "abandoned": null }))
    );
    assert_eq!(
        std::fs::read_to_string(&former).expect("the former file stands"),
        FORMER_FACT
    );

    ok(&verb(&fixture, EFFORT, "settle"));
    assert_eq!(
        model(&http)["flags"]["settled"],
        json!({ "at": AFTER_MERGE })
    );
    assert_eq!(
        std::fs::read_to_string(&former).expect("the former file stands"),
        FORMER_FACT
    );
}

#[test]
fn unsettle_brings_back_a_broken_effort_and_leaves_its_former_fact_byte_for_byte() {
    // ticket 20 (spec "The store's writers"): Un-settle works on a broken
    // effort too, so a put-away effort can always come back; one settled
    // before the Settled rename gets the settled fact, and its former file
    // stands as it was.
    const BROKEN: &str = "bad-2026-12-12";
    let (fixture, _daemon) = finished();
    let instance = fixture.instance();
    let journal = instance.status_journal(BROKEN).expect("the journal's path");
    std::fs::create_dir_all(journal.parent().expect("its folder")).expect("the effort's folder");
    std::fs::write(&journal, "not json\n").expect("a broken Status Record");
    let former = instance
        .former_settled_fact(BROKEN)
        .expect("the former file's path");
    std::fs::write(&former, FORMER_FACT).expect("the former archive fact");

    ok(&verb(&fixture, BROKEN, "unsettle"));
    let path = instance
        .settled_fact(BROKEN)
        .expect("the settled fact's path");
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the settled fact"))
            .expect("JSON");
    assert_eq!(written, json!({ "settled": null, "abandoned": null }));
    assert_eq!(
        std::fs::read_to_string(&former).expect("the former file stands"),
        FORMER_FACT
    );
}

// ---------------------------------------------------------------------------
// Abandon (Main down is ticket 51's liveness: until it lands main is never
// down, and these cases wait on it)

/// The abandoned effort's main thread, as the fake T3's shell knows it.
const MAIN: &str = "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f";

/// The Secret Card of `fixtures/asks/asks.jsonl` (ticket 56's).
const SECRET_ASK: &str = "4";

/// The value stored on it; never printed.
const SECRET: &str = "sk_test_58-abandoned-value-7c3d1a";

/// How many test-clock steps Main down may take to read.
/// The effort opened in this Environment with main on [`MAIN`], every ask
/// of `fixtures/asks/asks.jsonl` open, its daemon with the reach answering
/// on the fake T3 and main's thread idle there (main live, ticket 51), and
/// a value stored on the Secret Card.
fn with_a_secret() -> (Fixture, Spawned) {
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .with(clock::install)
        .env("AGENT_FLOW_LOG", "debug")
        .build();
    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let environment = instance.environment_id().expect("the Environment id");
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let write = |op: Value| {
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        append_status_write(&instance, &effort, &Writer::main(), op).expect("the write lands");
    };
    clock.set(T0);
    write(
        json!({ "verb": "open", "repoRoot": "/home/b/fin", "scratchDir": "/home/b/fin/.scratch/finished",
        "title": "fin", "environment": environment.to_string(),
        "main": { "harness": "claude-t3", "threadId": MAIN } }),
    );
    let asks =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/seam1/fixtures/asks/asks.jsonl");
    let text = std::fs::read_to_string(asks).expect("the asks");
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a fixture line");
        clock.set(T0 + line[0].as_u64().expect("an offset"));
        write(line[1].clone());
    }
    let daemon = fixture.daemon();
    daemon.wait_for("the reach's answer", crate::fixture::ARRIVAL, |d| {
        d.stderr().contains("t3 reach answers")
    });
    main_shown_idle(&fixture, MAIN);
    fixture
        .t3()
        .script_verify(crate::fake_t3::Verify::default());
    let stored = post(
        &fixture.http(),
        &format!("/api/efforts/{EFFORT}/asks/{SECRET_ASK}/secret"),
        &json!({ "value": SECRET }),
    );
    assert_eq!(stored.status, 200, "the secret is stored");
    (fixture, daemon)
}

/// T3 archives main's thread; returns once the model reads main down, and
/// since when (the moment the reach saw it archived, ticket 51).
fn main_down(fixture: &Fixture) -> u64 {
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(30));
    fixture.t3().set_archived_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", json!(MAIN))],
    ));
    let archived_at = clock.now();
    let started = std::time::Instant::now();
    loop {
        let liveness = &model(&fixture.http())["liveness"];
        if liveness["mainLive"] == false {
            let since = liveness["mainDownSince"]
                .as_u64()
                .unwrap_or_else(|| panic!("no mainDownSince: {liveness}"));
            assert_eq!(since, archived_at, "down since the archiving");
            return since;
        }
        assert!(
            started.elapsed() < crate::fixture::ARRIVAL,
            "main never read down: {liveness}"
        );
        std::thread::sleep(crate::fixture::POLL);
    }
}

/// The ask log's line types and asks.
fn ask_log(fixture: &Fixture) -> Vec<(String, u64)> {
    let path = fixture
        .instance()
        .ask_log(EFFORT)
        .expect("the ask log's path");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            assert!(!line.contains(SECRET), "the ask log holds no value");
            let line: Value = serde_json::from_str(line).expect("an ask log line");
            (
                line["type"].as_str().expect("a type").to_owned(),
                line["ask"].as_u64().unwrap_or_default(),
            )
        })
        .filter(|(kind, _)| kind == "stored" || kind == "deleted")
        .collect()
}

#[test]
fn abandon_puts_a_main_down_effort_on_the_settled_shelf_and_purges_its_secrets() {
    // from test/seam1/10-finished.test.ts ("an Abandoned effort is in the
    // Archive marked abandoned with its down time, and out of Requires
    // attention"); the purge is new (ADR 0030)
    let (fixture, _daemon) = with_a_secret();
    let clock: &TestClock = fixture.get();
    let http = fixture.http();
    let secret = fixture
        .instance()
        .secret_file(EFFORT, SECRET_ASK)
        .expect("the secret's path");
    assert!(secret.exists(), "the secret is held before the Abandon");
    let since = main_down(&fixture);
    clock.advance(Duration::from_secs(1));
    let abandoned_at = clock.now();
    ok(&verb(&fixture, EFFORT, "abandon"));
    let home_now = home(&http);
    assert_eq!(ids(&home_now, "efforts"), Vec::<String>::new());
    assert_eq!(home_now.get("nextForYou"), None, "{home_now}");
    assert!(
        home_now["efforts"]
            .as_array()
            .expect("cards")
            .iter()
            .flat_map(|card| card["waiting"].as_array().expect("a card's items"))
            .all(|item| item["effort"] != EFFORT),
        "{home_now}"
    );
    let flags = settled_row(&home_now)["flags"].clone();
    assert_eq!(
        flags["abandoned"],
        json!({ "at": abandoned_at, "mainDownSince": since })
    );
    assert_eq!(flags["settled"], Value::Null);
    assert_eq!(flags["finished"], Value::Null);
    // Its remaining secrets are deleted, each logged.
    assert!(!secret.exists(), "the secret is deleted");
    assert_eq!(
        ask_log(&fixture),
        [("stored".to_owned(), 4), ("deleted".to_owned(), 4)]
    );
    // Abandoned again, the first Abandon stands.
    clock.advance(Duration::from_secs(1));
    ok(&verb(&fixture, EFFORT, "abandon"));
    assert_eq!(
        model(&http)["flags"]["abandoned"],
        json!({ "at": abandoned_at, "mainDownSince": since })
    );
}

#[test]
fn an_abandoned_effort_comes_back_when_main_registers_again() {
    // from test/seam1/10-finished.test.ts ("it returns on its own when a
    // main-session write arrives"), now a `main-thread` write
    let (fixture, _daemon) = with_a_secret();
    let clock: &TestClock = fixture.get();
    let http = fixture.http();
    main_down(&fixture);
    ok(&verb(&fixture, EFFORT, "abandon"));
    assert_eq!(ids(&home(&http), "efforts"), Vec::<String>::new());
    clock.advance(Duration::from_secs(1));
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let op: StatusOp = serde_json::from_value(json!({ "verb": "main-thread",
        "main": { "harness": "claude-t3", "threadId": "t-main-again" } }))
    .expect("a status op");
    append_status_write(&fixture.instance(), &effort, &Writer::main(), op)
        .expect("the write lands");
    let back = home(&http);
    assert_eq!(ids(&back, "efforts"), vec![EFFORT.to_owned()]);
    assert_eq!(ids(&back, "settled"), Vec::<String>::new());
    assert_eq!(model(&http)["flags"]["abandoned"], Value::Null);
}

#[test]
fn an_abandoned_effort_whose_pr_then_merges_is_finished_not_abandoned() {
    // from test/seam1/10-finished.test.ts ("an Abandoned effort whose PR then
    // merges is a Finished effort on home, not abandoned")
    let (fixture, _daemon) = with_a_secret();
    let http = fixture.http();
    main_down(&fixture);
    ok(&verb(&fixture, EFFORT, "abandon"));
    assert_eq!(ids(&home(&http), "settled"), vec![EFFORT.to_owned()]);
    write_merged(&fixture);
    let flags = &model(&http)["flags"];
    assert_eq!(flags["abandoned"], Value::Null, "{flags}");
    assert_eq!(flags["finished"]["url"], PR, "{flags}");
    let back = home(&http);
    assert_eq!(ids(&back, "settled"), Vec::<String>::new());
    assert_eq!(ids(&back, "efforts"), vec![EFFORT.to_owned()]);
}

#[test]
fn an_effort_another_environment_owns_takes_no_settled_fact_write() {
    // new in agent-flow (ADR 0031): `open` records the Environment's id, and
    // every later write checks it, the settled fact's too
    let (fixture, _daemon) = finished();
    let id_file = fixture.instance().t3_environment_id_file();
    std::fs::write(&id_file, "env-other\n").expect("another Environment");
    let line = format!(
        "effort {EFFORT} lives in Environment {}, and this is Environment env-other; nothing was written",
        crate::fixture::T3_ENVIRONMENT
    );
    for v in ["settle", "unsettle", "abandon"] {
        let refused = verb(&fixture, EFFORT, v);
        assert_eq!(refusal(&refused), (409, Some("conflict")), "{v}");
        assert_eq!(refused.error(), Some(line.as_str()), "{v}");
    }
    assert!(
        !fixture.instance().settled_fact(EFFORT).unwrap().exists(),
        "nothing was written"
    );
}

#[test]
fn abandon_refuses_an_effort_whose_main_is_live_on_t3_and_keeps_its_secrets() {
    // from test/seam1/10-finished.test.ts ("Abandon on a live-main effort is
    // refused"), with main's thread answering on the fake T3; nothing is
    // purged
    let (fixture, _daemon) = with_a_secret();
    assert_eq!(
        refusal(&verb(&fixture, EFFORT, "abandon")),
        (409, Some("main-live"))
    );
    let secret = fixture
        .instance()
        .secret_file(EFFORT, SECRET_ASK)
        .expect("the secret's path");
    assert!(secret.exists(), "the secret is kept");
    assert_eq!(ask_log(&fixture), [("stored".to_owned(), 4)]);
    assert_eq!(model(&fixture.http())["flags"]["abandoned"], Value::Null);
}

#[test]
fn every_route_is_behind_the_gate_the_session_and_the_origin() {
    // API-8: 403 without the gate, 401 unsigned or with a lapsed session,
    // 403 for a wrong Origin, on each of this ticket's routes; none writes.
    let (fixture, _daemon) = started(Fixture::builder());
    let routes = [
        (format!("/api/efforts/{EFFORT}/settle"), json!({})),
        (format!("/api/efforts/{EFFORT}/unsettle"), json!({})),
        (format!("/api/efforts/{EFFORT}/abandon"), json!({})),
        (
            "/api/display".to_owned(),
            json!({ "kind": "sidebar", "folded": false }),
        ),
        (
            "/api/presence".to_owned(),
            json!({ "effort": EFFORT, "visible": true }),
        ),
    ];
    for (path, body) in &routes {
        let raw = body.to_string();
        let unlisted = fixture.http().post(
            path,
            &[WRITE[0], WRITE[1], (FORWARDED_FOR, UNLISTED_DEVICE.ip)],
            &raw,
        );
        assert_eq!(refusal(&unlisted), (403, Some("gate")), "{path}");
        let unserved = fixture
            .http()
            .without_header(LOGIN_HEADER)
            .post(path, &WRITE, &raw);
        assert_eq!(refusal(&unserved), (403, Some("gate")), "{path}");
        let unsigned = fixture.http().unsigned().post(path, &WRITE, &raw);
        assert_eq!(refusal(&unsigned), (401, Some("session")), "{path}");
        let evil = fixture
            .http()
            .post(path, &[("origin", "https://evil.example"), WRITE[1]], &raw);
        assert_eq!(refusal(&evil), (403, Some("origin")), "{path}");
    }
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    for (path, body) in &routes {
        assert_eq!(
            refusal(&post(&fixture.http(), path, body)),
            (401, Some("session")),
            "{path}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(fixture.instance().display_state()).ok(),
        None,
        "no display choice was written"
    );
}

// ---------------------------------------------------------------------------
// The display state

#[test]
fn the_sidebar_fold_round_trips_per_device_and_folded_is_the_default() {
    // from test/seam1/10-finished.test.ts ("display state survives a restart
    // and the last edit wins"), per device now (ADR 0007's fold, 70's note:
    // folded inside rooms unless the device chose otherwise)
    let (fixture, _daemon) = started(Fixture::builder());
    let laptop = fixture.http();
    let phone = second_device(&fixture, "phone");
    assert_eq!(home(&laptop)["sidebarFolded"], true);
    for folded in [false, true, false] {
        ok(&post(
            &laptop,
            "/api/display",
            &json!({ "kind": "sidebar", "folded": folded }),
        ));
    }
    assert_eq!(home(&laptop)["sidebarFolded"], false);
    assert_eq!(home(&phone)["sidebarFolded"], true);
    ok(&post(
        &phone,
        "/api/display",
        &json!({ "kind": "sidebar", "folded": false }),
    ));
    assert_eq!(home(&phone)["sidebarFolded"], false);
}

#[test]
fn a_collapse_choice_overrides_its_blocks_default_per_device_and_null_returns_it() {
    // from test/seam1/10-finished.test.ts ("a collapsed choice overrides a
    // Group's default, and null returns it to the default"), per device now
    let (fixture, _daemon) = started(Fixture::builder());
    let laptop = fixture.http();
    let phone = second_device(&fixture, "phone");
    let collapse = |http: &Http, key: &str, collapsed: Value| {
        post(
            http,
            "/api/display",
            &json!({ "kind": "collapse", "effort": EFFORT, "key": key, "collapsed": collapsed }),
        )
    };
    for key in ["decisions", "group:alpha", "stage:Rollout"] {
        let first = block(&model(&laptop), key);
        assert_eq!(first["collapsed"], first["collapsedByDefault"], "{key}");
        let default = first["collapsedByDefault"].as_bool().expect("a default");
        ok(&collapse(&laptop, key, json!(!default)));
        let chosen = block(&model(&laptop), key);
        assert_eq!(chosen["collapsed"], !default, "{key}");
        assert_eq!(chosen["collapsedByDefault"], default, "{key}");
        // The other device keeps the default.
        assert_eq!(block(&model(&phone), key)["collapsed"], default, "{key}");
        ok(&collapse(&laptop, key, Value::Null));
        assert_eq!(block(&model(&laptop), key)["collapsed"], default, "{key}");
    }
    for bad in ["../x", "group:", "rooms"] {
        assert_eq!(
            refusal(&collapse(&laptop, bad, json!(true))),
            (400, Some("invalid")),
            "{bad}"
        );
    }
    // A choice for an effort this Environment does not have.
    let unknown = post(
        &laptop,
        "/api/display",
        &json!({ "kind": "collapse", "effort": "none-2026-12-12", "key": "decisions", "collapsed": true }),
    );
    assert_eq!(refusal(&unknown), (404, Some("not-found")));
}

#[test]
fn a_banner_fold_round_trips_per_device() {
    // new in agent-flow (ADR 0028: a Banner folds to one line, per device)
    let (fixture, _daemon) = started(Fixture::builder());
    let laptop = fixture.http();
    let phone = second_device(&fixture, "phone");
    let fold = |banner: &str, folded: bool| {
        post(
            &laptop,
            "/api/display",
            &json!({ "kind": "banner", "effort": EFFORT, "banner": banner, "folded": folded }),
        )
    };
    assert_eq!(model(&laptop)["foldedBanners"], json!([]));
    ok(&fold("merged", true));
    ok(&fold("main-down", true));
    ok(&fold("main-down", true));
    assert_eq!(
        model(&laptop)["foldedBanners"],
        json!(["main-down", "merged"])
    );
    assert_eq!(model(&phone)["foldedBanners"], json!([]));
    ok(&fold("main-down", false));
    assert_eq!(model(&laptop)["foldedBanners"], json!(["merged"]));
    assert_eq!(
        refusal(&fold("no-such-banner", true)),
        (400, Some("invalid"))
    );
}

#[test]
fn the_display_state_survives_a_restart_and_the_last_edit_wins() {
    // from test/seam1/10-finished.test.ts ("display state survives a restart
    // and the last edit wins")
    let (fixture, daemon) = started(Fixture::builder());
    let laptop = fixture.http();
    let default = block(&model(&laptop), "group:alpha")["collapsedByDefault"]
        .as_bool()
        .expect("a default");
    for collapsed in [default, !default] {
        ok(&post(
            &laptop,
            "/api/display",
            &json!({ "kind": "collapse", "effort": EFFORT, "key": "group:alpha", "collapsed": collapsed }),
        ));
    }
    for folded in [true, false] {
        ok(&post(
            &laptop,
            "/api/display",
            &json!({ "kind": "sidebar", "folded": folded }),
        ));
    }
    ok(&post(
        &laptop,
        "/api/display",
        &json!({ "kind": "banner", "effort": EFFORT, "banner": "merged", "folded": true }),
    ));
    assert!(daemon.stop(STOP_GRACE).success());
    let _daemon = fixture.daemon();
    assert_eq!(home(&laptop)["sidebarFolded"], false);
    let group = block(&model(&laptop), "group:alpha");
    assert_eq!(group["collapsed"], !default, "{group}");
    assert_eq!(group["collapsedByDefault"], default, "{group}");
    assert_eq!(model(&laptop)["foldedBanners"], json!(["merged"]));
}

// ---------------------------------------------------------------------------
// Presence

/// How often the daemon logged `what` (its debug lines).
fn logged(daemon: &Spawned, what: &str) -> usize {
    daemon.stderr().matches(what).count()
}

/// The devices whose presence lapsed, in order, by name.
fn lapsed(daemon: &Spawned) -> Vec<String> {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains("presence lapsed"))
        .filter_map(|line| {
            let name = line.split_once("device=")?.1;
            Some(name.split_whitespace().next()?.to_owned())
        })
        .collect()
}

#[test]
fn a_presence_renewed_within_90_s_holds_and_one_not_renewed_for_90_s_is_dropped() {
    // new in agent-flow (ADR 0035; spec "The routes", `presence`)
    let (fixture, daemon) = started(Fixture::builder().env("AGENT_FLOW_LOG", "debug"));
    let clock: &TestClock = fixture.get();
    let laptop = fixture.http();
    let phone = second_device(&fixture, "tablet");
    let shows = |http: &Http, effort: Value, visible: bool| {
        ok(&post(
            http,
            "/api/presence",
            &json!({ "effort": effort, "visible": visible }),
        ));
    };
    shows(&laptop, json!(EFFORT), true);
    shows(&phone, Value::Null, false);
    assert_eq!(
        logged(&daemon, "presence renewed"),
        2,
        "{}",
        daemon.stderr()
    );
    // 89 s after its renewal the tablet's presence holds; at 90 s it is dropped.
    clock.advance(Duration::from_secs(89));
    shows(&laptop, json!(EFFORT), true);
    assert_eq!(lapsed(&daemon), Vec::<String>::new(), "{}", daemon.stderr());
    clock.advance(Duration::from_secs(1));
    shows(&laptop, json!(EFFORT), true);
    assert_eq!(lapsed(&daemon), ["tablet"], "{}", daemon.stderr());
    // The laptop, renewed then, holds 89 s and is dropped at 90 s in turn.
    clock.advance(Duration::from_secs(89));
    shows(&phone, json!(EFFORT), false);
    assert_eq!(lapsed(&daemon), ["tablet"], "{}", daemon.stderr());
    clock.advance(Duration::from_secs(1));
    shows(&phone, json!(EFFORT), false);
    assert_eq!(
        lapsed(&daemon),
        ["tablet", FIXTURE_DEVICE_NAME],
        "{}",
        daemon.stderr()
    );
    // Its body is the route's: an effort or null, and visible.
    for bad in [
        json!({ "effort": EFFORT }),
        json!({ "effort": "NOT AN ID", "visible": true }),
        json!({ "effort": null, "visible": true, "extra": 1 }),
    ] {
        assert_eq!(
            refusal(&post(&laptop, "/api/presence", &bad)),
            (400, Some("invalid")),
            "{bad}"
        );
    }
}
