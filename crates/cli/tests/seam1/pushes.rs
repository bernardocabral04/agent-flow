//! Pushes through the binary (ticket 64; ADR 0020, 0035, 0039; spec
//! "Pushes"; PSH-1 to PSH-7). The daemon runs on the test clock over the
//! fake T3, past its start grace; every push goes to the fake Web Push or
//! the fake Pushover endpoint (`support::push_fakes`), never to a real
//! service, and every key is a fixture's. A Web Push is read as the
//! subscribed browser reads it, decrypted with the fixture subscription's
//! keys; a Pushover push as its form fields.
//!
//! The model is read where it does not acknowledge: home and `agent-flow
//! show`. Reading `/api/efforts/<effort>` is the effort's open, which
//! acknowledges its pushes (spec "Escalation"), and is read only where a
//! test opens the effort. A plan that a Record write starts is awaited by
//! its debug line, `pushes: planned`; one the clock starts, by the clock's
//! wake. Pushes go on their own task after the plan: a batch's outcomes are
//! awaited by its `pushes: sent` line (and, when one was not sent, the
//! plan after it that arms the try a minute on), or by what the fakes
//! received.
//!
//! Ported from matt-board's `test/seam1/51-pushes.test.ts` and, for "push
//! not sent" on the alarm's row and Banner, `test/seam1/41-watch-model.test.ts`
//! (deferred here by ticket 63). matt-board's Normal pushes went by
//! Pushover, so "no credentials file" now shows at the Emergency push.

use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::instance::PAGE_ORIGIN;
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fake_t3::Verify;
use crate::fixture::{ARRIVAL, Fixture, Outcome, POLL, Setup, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::frames;
use crate::support::push_fakes::{
    self, APP_TOKEN, PushFakes, SUBSCRIPTION_ENDPOINT, Subscriber, USER_KEY,
};
use crate::watchdog::{chmod, close_ask, unwatched};

/// A minute, in milliseconds.
const MIN: u64 = 60_000;

/// The daemon start grace (spec "Named defaults").
const GRACE: Duration = Duration::from_secs(3 * 60);

/// A grace for the daemon to stop.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// A Card's title no Emergency push, log or kept state may carry.
const CARD: &str = "Pick the cache layer for the orders page";

/// What the daemon logs: the watchdog's passes, each push plan and the
/// reach's facts.
const LOG: &str = "info,agent_flow_daemon::watchdog=debug,agent_flow_daemon::reach=debug,agent_flow_daemon::push=debug";

/// The barrier efforts' main thread, shown idle from each daemon start.
const BARRIER_MAIN: &str = "t-zz-barrier-main";

/// A fixture on the test clock with the push fakes, and its daemon.
struct Bell {
    fixture: Fixture,
    daemon: Option<Spawned>,
    /// How many barriers were asked for.
    barriers: Cell<u32>,
}

impl Bell {
    /// A started daemon past its start grace, the fakes named by the
    /// instance.
    fn running() -> Bell {
        Bell::with(push_fakes::install)
    }

    /// The same, the fakes started by `fakes`.
    fn with(fakes: fn(&mut Setup<'_>) -> PushFakes) -> Bell {
        let mut bell = Bell::new(fakes, 1);
        bell.start();
        bell.advance(GRACE);
        bell
    }

    /// A fixture for `starts` daemon starts, the fakes started by `fakes`,
    /// its daemon not started.
    fn new(fakes: fn(&mut Setup<'_>) -> PushFakes, starts: usize) -> Bell {
        let fixture = Fixture::builder()
            .t3_scenes(&vec!["shell-subscribe"; starts])
            .with(frames::reach)
            .with(clock::install)
            .with(fakes)
            .env(agent_flow_daemon::LOG_VAR, LOG)
            .build();
        Bell {
            fixture,
            daemon: None,
            barriers: Cell::new(0),
        }
    }

    /// Starts the daemon, waits for its reach's answer, then shows the
    /// barrier's main idle and waits for the daemon's facts to hold it, as
    /// `fixture_worlds`' `Board::start` does: no barrier's pass reads its
    /// main down, and its facts never land in a later pass.
    fn start(&mut self) {
        let daemon = self.fixture.daemon();
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr().contains("t3 reach answers")
        });
        self.show(BARRIER_MAIN);
        daemon.wait_for("the barrier's main in the facts", ARRIVAL, |d| {
            d.stderr()
                .lines()
                .skip_while(|l| !l.contains("t3 reach answers"))
                .filter(|l| l.contains("t3 facts"))
                .any(|l| !l.split_whitespace().any(|w| w == "threads=0"))
        });
        self.fixture.t3().script_verify(Verify::default());
        self.daemon = Some(daemon);
    }

    /// Stops the daemon.
    fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            daemon.stop(STOP_GRACE);
        }
    }

    fn daemon(&self) -> &Spawned {
        self.daemon.as_ref().expect("the daemon runs")
    }

    fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    fn fakes(&self) -> &PushFakes {
        self.fixture.get()
    }

    /// Now, on the test clock.
    fn now(&self) -> u64 {
        self.clock().now()
    }

    /// Moves the clock on by `by` and waits for every deadline then due.
    fn advance(&self, by: Duration) {
        self.clock().advance_and_wake(&self.fixture, by);
    }

    /// Sets the clock to `at` and waits for every deadline then due.
    fn at(&self, at: u64) {
        self.clock().set(at);
        clock::wake(&self.fixture);
    }

    /// The Environment's id.
    fn environment(&self) -> String {
        self.fixture
            .instance()
            .environment_id()
            .expect("the Environment id")
            .as_str()
            .to_owned()
    }

    /// The page path of `effort`.
    fn link(&self, effort: &str) -> String {
        format!("/e/{}/{effort}", self.environment())
    }

    /// Writes `op` to `effort`'s main journal, at the clock.
    fn write(&self, effort: &str, op: Value) {
        let id = EffortId::try_from(effort).expect("an effort id");
        let writer = Writer::try_from("main").expect("a writer");
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        append_status_write(&self.fixture.instance(), &id, &writer, op)
            .expect("the status write lands");
    }

    /// Writes `op` to room `NN`'s Record in `effort`, at the clock.
    fn room_write(&self, effort: &str, room: &str, op: Value) {
        let id = EffortId::try_from(effort).expect("an effort id");
        let room = RoomNumber::try_from(room).expect("a room");
        let op: RoomOp = serde_json::from_value(op).expect("a room op");
        append_room_write(&self.fixture.instance(), &id, &room, op).expect("the room write lands");
    }

    /// Opens `effort`, its main on `main` and idle, and waits for the
    /// watchdog to read it so.
    fn open(&self, effort: &str, main: &str) {
        self.open_with(effort, main, json!({ "title": effort }));
    }

    /// [`Bell::open`], the `open` line also carrying `fields` (its
    /// title, a stamped project).
    fn open_with(&self, effort: &str, main: &str, fields: Value) {
        self.show(main);
        let environment = self.environment();
        let mut op = json!({
            "verb": "open", "repoRoot": format!("/home/b/{effort}"),
            "scratchDir": format!("/home/b/{effort}/.scratch/e"),
            "environment": environment,
            "main": { "harness": "claude-t3", "threadId": main }
        });
        for (key, value) in fields.as_object().expect("the fields") {
            op[key] = value.clone();
        }
        self.after_pass(effort, "main=idle", || self.write(effort, op));
    }

    /// A barrier: an effort of its own opened, its id sorting after every
    /// effort a test here lays, and its first pass awaited. The watchdog runs
    /// one pass at a time and takes the store's change events in order, an
    /// effort's passes in id order, so every pass an earlier write asked for
    /// has run by then. It does not order T3's pushes. An effort's open may
    /// ask for two passes: were the id one for all, an earlier barrier's late
    /// second pass could stand in for this one's (ticket 66).
    fn barrier(&self) {
        let n = self.barriers.get();
        self.barriers.set(n + 1);
        let id = format!("zz-barrier-{n}-2026-12-13");
        let open = json!({
            "verb": "open", "repoRoot": format!("/home/b/{id}"),
            "scratchDir": format!("/home/b/{id}/.scratch/e"), "title": id,
            "environment": self.environment(),
            "main": { "harness": "claude-t3", "threadId": BARRIER_MAIN }
        });
        self.after_pass(&id, "main=idle", || self.write(&id, open));
    }

    /// T3 shows `thread` idle.
    fn show(&self, thread: &str) {
        self.fixture.t3().set_thread(&frames::with(
            frames::thread_row("dispatch", None),
            &[("id", json!(thread))],
        ));
    }

    /// T3 shows `thread` in a turn.
    fn show_in_turn(&self, thread: &str) {
        self.fixture.t3().set_thread(&frames::with(
            frames::thread_row("launch-thread", None),
            &[("id", json!(thread))],
        ));
    }

    /// T3 shows `thread` archived: main is down.
    fn archive(&self, effort: &str, thread: &str) {
        self.after_pass(effort, "main=down", || {
            self.fixture.t3().set_archived_thread(&frames::with(
                frames::thread_row("dispatch", None),
                &[("id", json!(thread))],
            ));
        });
    }

    /// Main opens a hard stop with `title`, and the plan it starts ran.
    fn hard_stop(&self, effort: &str, title: &str) {
        self.ask(effort, "hard-stop", title);
    }

    /// Main opens an ask of `kind` with `title` (a Consent ask's option A
    /// allows), and the plan it starts ran.
    fn ask(&self, effort: &str, kind: &str, title: &str) {
        let mut card = json!({ "title": title, "body": "",
            "options": [{ "letter": "A", "text": "x" }, { "letter": "B", "text": "y" }] });
        if kind == "consent" {
            card["consent"] = json!("A");
        }
        self.planned(|| {
            self.write(
                effort,
                json!({ "verb": "ask-open", "kind": kind, "card": card }),
            );
        });
    }

    /// The daemon's lines holding `what`.
    fn lines(&self, what: &str) -> Vec<String> {
        self.daemon()
            .stderr()
            .lines()
            .filter(|l| l.contains(what))
            .map(str::to_owned)
            .collect()
    }

    /// Runs `act`, then waits for a watchdog pass of `effort` whose line
    /// holds `field`.
    fn after_pass(&self, effort: &str, field: &str, act: impl FnOnce()) {
        let effort = format!("effort={effort}");
        let passes = || {
            self.lines("watchdog: passed")
                .into_iter()
                .filter(|l| l.split_whitespace().any(|w| w == effort))
                .collect::<Vec<_>>()
        };
        let before = passes().len();
        act();
        let started = Instant::now();
        while !passes()
            .iter()
            .skip(before)
            .any(|l| l.split_whitespace().any(|w| w == field))
        {
            assert!(
                started.elapsed() < ARRIVAL,
                "no pass of {effort} with {field}: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Waits until `n` lines hold `what`; those lines.
    fn until_lines(&self, what: &str, n: usize) -> Vec<String> {
        let started = Instant::now();
        loop {
            let lines = self.lines(what);
            if lines.len() >= n {
                return lines;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{} lines with {what}, not {n}: {}",
                lines.len(),
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// A barrier on the delivery (ticket 71): every pass asked for so far has
    /// run ([`Bell::barrier`]), and every batch its plan decided was answered
    /// by its service. A push goes on its own task after the plan, so a count
    /// read once the plan is over can miss one still on its way: every check
    /// that no push came yet waits here first. Never with a service held.
    fn settled(&self) {
        self.barrier();
        let started = Instant::now();
        loop {
            let decided = self
                .lines("pushes: planned")
                .iter()
                .filter(|l| !l.split_whitespace().any(|w| w == "sends=0"))
                .count();
            let sent = self.lines("pushes: sent").len();
            if sent >= decided {
                return;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{decided} batches decided, {sent} sent: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Every Web Push received, once none is on its way ([`Bell::settled`]).
    fn web_pushes(&self) -> Vec<push_fakes::Received> {
        self.settled();
        self.fakes().web_push.received()
    }

    /// Waits until `n` batches were sent and their outcomes kept, and,
    /// after the `n`th when one of its pushes was not sent, the plan that
    /// arms its try a minute on.
    fn delivered(&self, n: usize) {
        let started = Instant::now();
        loop {
            let stderr = self.daemon().stderr();
            let lines: Vec<&str> = stderr
                .lines()
                .filter(|l| l.contains("pushes: sent") || l.contains("pushes: planned"))
                .collect();
            let nth = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.contains("pushes: sent"))
                .nth(n.saturating_sub(1));
            if let Some((at, line)) = nth
                && (line.contains("not_sent=0")
                    || lines[at..].iter().any(|l| l.contains("pushes: planned")))
            {
                return;
            }
            assert!(started.elapsed() < ARRIVAL, "no batch {n} kept: {stderr}");
            std::thread::sleep(POLL);
        }
    }

    /// The paired devices' `pushes` once they read `want`.
    fn until_device_pushes(&self, want: &str) {
        let started = Instant::now();
        while self.device_pushes() != vec![json!(want)] {
            assert!(
                started.elapsed() < ARRIVAL,
                "devices read {:?}, not {want}",
                self.device_pushes()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Runs `act`, then waits for a push plan after it.
    fn planned(&self, act: impl FnOnce()) {
        let before = self.lines("pushes: planned").len();
        act();
        let started = Instant::now();
        while self.lines("pushes: planned").len() <= before {
            assert!(
                started.elapsed() < ARRIVAL,
                "no push plan: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// This device's push settings: opted in, the fixture subscription, and
    /// `quiet` hours; the VAPID public key the answer carries.
    fn subscribe(&self, quiet: Value) -> String {
        let body = json!({
            "optIn": true,
            "subscription": Subscriber::fixture().subscription(),
            "quietHours": quiet,
        });
        let answer = self
            .fixture
            .http()
            .post("/api/push-settings", &WRITE, &body.to_string());
        assert_eq!(answer.status, 200, "{answer:?}");
        let key = answer.body["vapidPublicKey"]
            .as_str()
            .expect("the VAPID public key")
            .to_owned();
        assert_eq!(answer.body.as_object().map(serde_json::Map::len), Some(1));
        key
    }

    /// This device's page shows `effort`, `visible` or not.
    fn presence(&self, effort: &str, visible: bool) {
        let body = json!({ "effort": effort, "visible": visible });
        let answer = self
            .fixture
            .http()
            .post("/api/presence", &WRITE, &body.to_string());
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    /// `agent-flow pushover set` with the fixture's keys on stdin.
    fn pushover_set(&self) {
        let out = pushover_set(&self.fixture, &[], &format!("{APP_TOKEN}\n{USER_KEY}\n"));
        assert_eq!(out.code, 0, "{out:?}");
    }

    /// The items of `effort`'s home card.
    fn rows(&self, effort: &str) -> Vec<Value> {
        let answer = self.fixture.http().get("/api/home", &[]);
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body["efforts"]
            .as_array()
            .expect("cards")
            .iter()
            .filter(|card| card["effort"] == effort)
            .flat_map(|card| card["waiting"].as_array().expect("a card's items").clone())
            .collect()
    }

    /// Home's alarm row of `effort` once `ok` holds on its alarm.
    fn alarm_row(&self, effort: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let row = self.rows(effort).into_iter().find(is_alarm_row);
            if let Some(row) = row.filter(|row| ok(&row["subject"]["alarm"])) {
                return row;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{effort}: no such alarm row: {:?}",
                self.rows(effort)
            );
            std::thread::sleep(POLL);
        }
    }

    /// The paired devices' `pushes`, as `devices` lists them.
    fn device_pushes(&self) -> Vec<Value> {
        let answer = self.fixture.http().get("/api/devices", &[]);
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body["devices"]
            .as_array()
            .expect("devices")
            .iter()
            .map(|d| d["pushes"].clone())
            .collect()
    }

    /// Asserts no key, endpoint or Card title reached the daemon's log or
    /// its kept state.
    fn assert_secret_kept(&self) {
        let subscriber = Subscriber::fixture();
        let stderr = self.daemon().stderr();
        let kept =
            std::fs::read_to_string(self.fixture.instance().watchdog_state()).unwrap_or_default();
        let fakes = self.fakes();
        for secret in [
            APP_TOKEN,
            USER_KEY,
            SUBSCRIPTION_ENDPOINT,
            &subscriber.p256dh(),
            &subscriber.auth(),
            fakes.web_push.url(),
            fakes.pushover.url(),
            CARD,
        ] {
            assert!(!stderr.contains(secret), "the log holds {secret}: {stderr}");
            assert!(
                !kept.contains(secret),
                "watchdog.json holds {secret}: {kept}"
            );
        }
    }
}

impl Drop for Bell {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `agent-flow pushover set` with `args` after it and `stdin`.
fn pushover_set(fixture: &Fixture, args: &[&str], stdin: &str) -> Outcome {
    let mut words = vec!["pushover", "set"];
    words.extend_from_slice(args);
    let output = fixture
        .command(&words)
        .write_stdin(stdin.to_owned())
        .output()
        .expect("the binary runs");
    Outcome::of(&output)
}

/// Whether a home card's item is an alarm's (Main down, Drill late).
fn is_alarm_row(row: &Value) -> bool {
    ["down", "late"].contains(&row["subject"]["kind"].as_str().unwrap_or(""))
}

/// Each Pushover push's fields, once none is on its way
/// ([`Bell::settled`]).
fn emergencies(bell: &Bell) -> Vec<Value> {
    bell.settled();
    bell.fakes()
        .pushover
        .received()
        .iter()
        .map(push_fakes::Received::fields)
        .collect()
}

#[test]
fn a_normal_push_carries_the_cards_title_encrypted_for_the_subscription_and_not_while_the_effort_is_on_screen()
 {
    // New in agent-flow (ADR 0035; spec "Pushes"): matt-board pushed
    // through Pushover only. A Normal push by Web Push, carrying the Card's
    // title, read as the subscribed browser reads it; nobody while an
    // Allowed device's presence shows that effort visible.
    let bell = Bell::running();
    // The answer is the key a page subscribes with: an uncompressed P-256
    // point, the one every push is signed with.
    let key = bell.subscribe(Value::Null);
    let point = URL_SAFE_NO_PAD.decode(&key).expect("base64url");
    assert_eq!((point.len(), point[0]), (65, 4), "{key}");
    let (effort, main) = ("normal-2026-12-13", "t-normal-main");
    bell.open(effort, main);

    bell.hard_stop(effort, CARD);
    let pushes = bell.fakes().web_push.until(1);
    let push = &pushes[0];
    assert_eq!(
        (push.method.as_str(), push.path.as_str()),
        ("POST", "/push")
    );
    assert_eq!(push.header("content-encoding"), Some("aes128gcm"));
    assert_eq!(push.header("ttl"), Some("43200"));
    let vapid = push.header("authorization").unwrap_or_default();
    assert!(vapid.starts_with("vapid t="), "{vapid}");
    assert!(vapid.ends_with(&format!(", k={key}")), "{vapid}");
    assert_eq!(
        Subscriber::fixture().decrypt(&push.body),
        json!({ "title": CARD, "body": effort, "link": bell.link(effort) })
    );

    // On screen: no push for what starts waiting, then or later.
    bell.presence(effort, true);
    bell.hard_stop(effort, "Which queue takes the retries");
    bell.presence(effort, false);
    bell.hard_stop(effort, "Which region hosts the replica");
    let pushes = bell.fakes().web_push.until(2);
    assert_eq!(pushes.len(), 2, "the hard stop on screen was not pushed");
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[1].body)["title"],
        "Which region hosts the replica"
    );
    bell.advance(Duration::from_secs(60));
    assert_eq!(bell.web_pushes().len(), 2);
    bell.assert_secret_kept();
}

#[test]
fn a_push_names_the_effort_by_its_compiled_name() {
    // Ticket 23 (PSH-5; user story 11): a push's text carries the effort
    // name, the Project `open` stamped and its own title, never the repo's
    // folder: the Normal push's body, and the Emergency push's title.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let (effort, main) = ("named-2026-12-13", "t-named-main");
    bell.open_with(
        effort,
        main,
        json!({ "title": "Orders page",
                "project": { "id": "5a7e2c1d-0000-4000-8000-00000000a0a0", "title": "Work / Bakery" } }),
    );
    let name = "Work / Bakery · Orders page";
    let asked = bell.now();
    bell.ask(effort, "consent", CARD);
    let pushes = bell.fakes().web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body),
        json!({ "title": CARD, "body": name, "link": bell.link(effort) })
    );
    bell.at(asked + 30 * MIN);
    bell.fakes().pushover.until(1);
    let sent = emergencies(&bell);
    assert_eq!(sent[0]["title"], name, "{sent:?}");
    assert_eq!(sent[0]["message"], "Consent ask for 30 min", "{sent:?}");
}

#[test]
fn a_room_waiting_with_a_send_outstanding_is_never_pushed_and_its_next_round_is() {
    // New in agent-flow (ADR 0046; CHIP-17, PSH-1): a Send logged while the
    // room works waits for its turn to end; the room then waits with that
    // Send still outstanding, which Requires no attention, so nothing is
    // pushed. Once it handles the Send and asks its next Round, that Round
    // is pushed.
    let bell = Bell::running();
    bell.subscribe(Value::Null);
    let (effort, main) = ("sent-2026-12-13", "t-sent-main");
    bell.open(effort, main);
    let address = json!({ "harness": "claude-t3", "threadId": "t-sent-room-04" });
    let patch = |patch: Value| {
        bell.planned(|| {
            bell.room_write(
                effort,
                "04",
                json!({ "verb": "patch", "address": address, "patch": patch }),
            );
        });
    };
    bell.planned(|| {
        bell.room_write(
            effort,
            "04",
            json!({ "verb": "create", "address": address,
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": "decision:04", "name": "room-4", "kind": "grilling",
                "resolvedPath": format!("/home/b/{effort}/.scratch/e/RESOLVED-04.md") }),
        );
    });
    patch(json!({ "status": "working" }));
    let log = bell
        .fixture
        .instance()
        .send_log(effort, "04")
        .expect("a Send log path");
    crate::rooms::append(
        &log,
        &[
            json!({ "type": "send", "v": agent_flow_schema::version::CURRENT_VERSION, "n": 1,
            "at": bell.now(), "address": address,
            "actions": [{ "kind": "defer", "card": "4.0" }] }),
        ],
    );
    patch(json!({ "status": "waiting", "cards": [
        { "id": "4.1", "round": 1, "title": "Which cache sits before the orders page" }
    ] }));
    bell.barrier();
    bell.advance(Duration::from_secs(60));
    assert_eq!(bell.web_pushes().len(), 0);

    patch(json!({ "status": "working" }));
    patch(json!({ "status": "waiting", "handled": 1, "cards": [
        { "id": "4.1", "status": "deferred" },
        { "id": "4.2", "round": 2, "title": "Which region hosts the cache" }
    ] }));
    let pushes = bell.fakes().web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body)["title"],
        "Which region hosts the cache"
    );
}

#[test]
fn an_alarm_is_pushed_normal_after_two_minutes_and_emergency_after_thirty_unseen_carrying_nothing_from_a_card()
 {
    // from test/seam1/51-pushes.test.ts: "efforts that alarm together share
    // one normal push, 2 min after the first" and "the emergency push at 30
    // min" (priority 2, retry 30, expire 600), and "what a push says": no
    // Card text, the credentials in no log line and no response.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let (effort, main) = ("alarm-2026-12-13", "t-alarm-main");
    bell.open(effort, main);
    // A Consent ask: a hard stop with nothing else to serve would silence
    // the watchdog (ADR 0023), and no alarm would stand.
    let asked = bell.now();
    bell.ask(effort, "consent", CARD);
    bell.fakes().web_push.until(1);

    let down = bell.now();
    bell.archive(effort, main);
    bell.at(down + 3 * MIN);
    bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    // Gathered 2 minutes from the alarm.
    bell.at(down + 5 * MIN - 1000);
    assert_eq!(bell.web_pushes().len(), 1);
    bell.at(down + 5 * MIN);
    let pushes = bell.fakes().web_push.until(2);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[1].body),
        json!({
            "title": "Main down",
            "body": format!("{effort}: main has been down for 3 min"),
            "link": bell.link(effort)
        })
    );

    // The Consent ask unseen 30 minutes: one Emergency push.
    bell.at(asked + 30 * MIN - 1000);
    assert!(emergencies(&bell).is_empty());
    bell.at(asked + 30 * MIN);
    bell.fakes().pushover.until(1);
    // The alarm unseen 30 minutes: another.
    bell.at(down + 33 * MIN);
    bell.fakes().pushover.until(2);
    let url = format!("{PAGE_ORIGIN}{}", bell.link(effort));
    let sent = emergencies(&bell);
    for (push, reason) in sent
        .iter()
        .zip(["Consent ask for 30 min", "Main down for 30 min"])
    {
        assert_eq!(
            push,
            &json!({
                "token": APP_TOKEN, "user": USER_KEY, "title": effort, "message": reason,
                "url": url, "url_title": "Open on the Board",
                "priority": "2", "retry": "30", "expire": "600"
            })
        );
        assert!(!push.to_string().contains(CARD), "{push}");
    }
    // The alarm's push was sent: nothing says otherwise.
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    assert_eq!(row["subject"]["alarm"]["pushNotSent"], Value::Null);

    // One push per alarm: nothing more while it stands.
    bell.at(down + 60 * MIN);
    assert_eq!(emergencies(&bell).len(), 2);
    assert_eq!(bell.web_pushes().len(), 2);
    bell.assert_secret_kept();
    let home = bell.fixture.http().get("/api/home", &[]).body.to_string();
    for secret in [APP_TOKEN, USER_KEY, SUBSCRIPTION_ENDPOINT] {
        assert!(!home.contains(secret), "home holds {secret}");
    }
}

#[test]
fn opening_the_effort_acknowledges_and_without_pushover_conf_the_main_down_row_and_banner_say_push_not_sent()
 {
    // from test/seam1/51-pushes.test.ts: "the emergency push at 30 min,
    // only for an effort a person opened ... since its alarm" and "with no
    // credentials file the same"; from test/seam1/41-watch-model.test.ts:
    // "under a Main down alarm the Main-down row and Banner carry it, push
    // not sent and why included" (deferred by ticket 63).
    let bell = Bell::running();
    let (seen, seen_main) = ("seen-2026-12-13", "t-seen-main");
    let (unseen, unseen_main) = ("unseen-2026-12-13", "t-unseen-main");
    bell.open(seen, seen_main);
    bell.open(unseen, unseen_main);
    let down = bell.now();
    bell.archive(seen, seen_main);
    bell.archive(unseen, unseen_main);
    bell.at(down + 3 * MIN);
    bell.alarm_row(unseen, |alarm| alarm["kind"] == "main-down");
    // Bernardo opens one on the paired device.
    bell.at(down + 10 * MIN);
    let opened = bell
        .fixture
        .http()
        .get(&format!("/api/efforts/{seen}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");

    bell.at(down + 33 * MIN);
    let why = "no pushover.conf in the config directory";
    let row = bell.alarm_row(unseen, |alarm| alarm["pushNotSent"] == why);
    assert_eq!(row["subject"]["kind"], "down");
    let row = bell.alarm_row(seen, |alarm| alarm["kind"] == "main-down");
    assert_eq!(
        row["subject"]["alarm"]["pushNotSent"],
        Value::Null,
        "acknowledged"
    );
    assert!(emergencies(&bell).is_empty());
    assert!(bell.web_pushes().is_empty());

    let shown = bell.fixture.run(&["show", unseen]);
    assert_eq!(shown.code, 0, "{shown:?}");
    let line = format!("push not sent: {why}");
    assert!(shown.out.iter().any(|l| l.contains(&line)), "{shown:?}");
    let model = bell
        .fixture
        .http()
        .get(&format!("/api/efforts/{unseen}"), &[])
        .body;
    let banner = &model["banners"][0];
    assert_eq!(banner["kind"], "main-down", "{}", model["banners"]);
    assert_eq!(banner["pushNotSent"], why);
    bell.assert_secret_kept();
}

/// `effort`'s open as watchdog.json keeps it.
fn kept_open(bell: &Bell, effort: &str) -> Option<u64> {
    let text =
        std::fs::read_to_string(bell.fixture.instance().watchdog_state()).unwrap_or_default();
    let kept: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    kept["efforts"][effort]["opened"].as_u64()
}

/// Waits until watchdog.json keeps `effort` opened at `at` (it is written
/// on its own task).
fn until_kept_open(bell: &Bell, effort: &str, at: u64) {
    let started = Instant::now();
    while kept_open(bell, effort) != Some(at) {
        assert!(
            started.elapsed() < ARRIVAL,
            "{effort} kept opened at {:?}, not {at}",
            kept_open(bell, effort)
        );
        std::thread::sleep(POLL);
    }
}

/// How many times the daemon wrote watchdog.json, as its debug lines say.
fn writes(bell: &Bell) -> usize {
    bell.lines("watchdog: kept state written").len()
}

/// Waits until the daemon wrote watchdog.json `want` times, then a while
/// more, and asserts it wrote it exactly `want` times.
fn assert_writes(bell: &Bell, want: usize, what: &str) {
    let started = Instant::now();
    while writes(bell) < want {
        assert!(
            started.elapsed() < ARRIVAL,
            "{what}: {} writes, not {want}: {}",
            writes(bell),
            bell.daemon().stderr()
        );
        std::thread::sleep(POLL);
    }
    // The kept state is written on its own task: a later write would land.
    std::thread::sleep(POLL * 25);
    assert_eq!(writes(bell), want, "{what}: {}", bell.daemon().stderr());
}

/// Opens `effort` on the paired device, as its page reads it live: what it
/// served, and whether the open was kept, as its acknowledge line says
/// (logged before the answer).
fn open_page(bell: &Bell, effort: &str) -> (Value, bool) {
    let said = |kept: bool| {
        bell.lines("push::acknowledge")
            .into_iter()
            .filter(|l| {
                l.split_whitespace()
                    .any(|w| w == format!("effort={effort}"))
                    && l.split_whitespace().any(|w| w == format!("kept={kept}"))
            })
            .count()
    };
    let before = (said(true), said(false));
    let answer = bell
        .fixture
        .http()
        .get(&format!("/api/efforts/{effort}"), &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    let started = Instant::now();
    loop {
        match (said(true) - before.0, said(false) - before.1) {
            (0, 0) => {}
            (1, 0) => return (answer.body, true),
            (0, 1) => return (answer.body, false),
            lines => panic!("one open, acknowledge lines {lines:?}"),
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "no acknowledge line: {}",
            bell.daemon().stderr()
        );
        std::thread::sleep(POLL);
    }
}

/// Opens `effort` `n` times, the clock a second on before each; whether
/// each was kept.
fn opens(bell: &Bell, effort: &str, n: usize) -> Vec<bool> {
    (0..n)
        .map(|_| {
            bell.advance(Duration::from_secs(1));
            open_page(bell, effort).1
        })
        .collect()
}

#[test]
fn an_open_is_kept_only_when_it_acknowledges_something_new_so_a_page_reading_its_effort_writes_nothing()
 {
    // New (ticket 97): every write of watchdog.json tells every page to read
    // its effort again, and that read is an open. An open kept each time
    // made a page and its daemon read and write in a loop, about a hundred
    // times a second. An open is kept only when what it served shows an
    // item that began since the open kept.
    let bell = Bell::running();
    let (effort, main) = ("acked-2026-12-13", "t-acked-main");
    bell.open(effort, main);
    bell.hard_stop(effort, CARD);

    // Six opens in a row: the first acknowledges the hard stop, kept; the
    // five after it acknowledge nothing new. One write in all.
    let before = writes(&bell);
    assert_eq!(
        opens(&bell, effort, 6),
        [true, false, false, false, false, false]
    );
    assert_writes(&bell, before + 1, "six opens, one new item");
    let first = bell.now() - 5_000;
    assert_eq!(kept_open(&bell, effort), Some(first));

    // A new item, begun after the last open: the next open acknowledges
    // it, kept; the five after it are not. One write in all.
    bell.advance(Duration::from_secs(1));
    bell.ask(effort, "fyi", "Which region hosts the replica");
    let before = writes(&bell);
    assert_eq!(
        opens(&bell, effort, 6),
        [true, false, false, false, false, false]
    );
    assert_writes(&bell, before + 1, "six opens after a new item");
    assert_eq!(kept_open(&bell, effort), Some(bell.now() - 5_000));
}

/// Drill late on the ring rule for `effort` (main on `main`, its lane on
/// `lane`): main rung once, for its lane's `READY-UNREVIEWED`, its limit 5
/// minutes on; when it was rung.
///
/// Main is in a turn while the Records are written, and idle only once every
/// pass they asked for has run (a barrier): the ring is the last thing the
/// watchdog does here. Rung while idle, main was rung for the working lane's
/// row, and the lane's `ready` ended that row and started another, still to
/// be passed: at a clock a caller had moved on, that pass rang main again,
/// and now raises the alarm itself (ticket 68), before the caller's wake.
///
/// T3 shows the lane before main: the reach folds T3's pushes in order, so
/// the open's pass reading main idle means the lane's facts landed before
/// it, and the pass they ask for runs before any write after it. Shown
/// after the writes, the lane's push could land after a caller moved the
/// clock, and its pass, at that clock, raise the alarm with no wake.
fn rung(bell: &Bell, effort: &str, main: &str, lane: &str) -> u64 {
    bell.show(lane);
    bell.open(effort, main);
    bell.after_pass(effort, "main=busy", || bell.show_in_turn(main));
    for op in [
        json!({ "verb": "ticket", "path": "/home/b/issues/build:01.md", "id": "build:01",
            "title": "t", "type": null, "blockers": [], "owns": ["src/a.rs"] }),
        json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
        json!({ "verb": "attach", "name": "lane-1", "role": "lane", "ticket": "build:01",
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "thread": lane, "brief": "/home/b/briefs/lane-1.md",
            "worktree": "/home/b/wt/lane-1", "branch": "feat/lane-1", "base": "main" }),
        json!({ "verb": "state", "ticket": "build:01", "state": "ready", "sha": "abc1234" }),
    ] {
        bell.write(effort, op);
    }
    bell.barrier();
    bell.after_pass(effort, "rung=1", || bell.show(main));
    bell.now()
}

/// The kinds of the Banners a served model carries.
fn banner_kinds(model: &Value) -> Vec<String> {
    model["banners"]
        .as_array()
        .expect("banners")
        .iter()
        .filter_map(|b| b["kind"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn an_open_before_its_alarm_was_raised_does_not_acknowledge_it_and_drill_late_still_goes_emergency()
{
    // Ticket 97 (main's ruling; ADR 0020, "Opening the effort is the
    // acknowledgement"; ADR 0035): an open acknowledges what it served.
    // Drill late's `since` is when its rule passed its limit, before the
    // pass that raises it: an open in between never showed it.
    let bell = Bell::running();
    bell.pushover_set();
    let effort = "early-2026-12-13";
    let rung_at = rung(&bell, effort, "t-early-main", "t-early-lane");
    // The limit passed at 5 minutes; the pass that raises Drill late waits
    // for the clock's wake. The page opens the effort before it.
    bell.clock().set(rung_at + 7 * MIN);
    let (served, kept) = open_page(&bell, effort);
    assert!(
        !banner_kinds(&served).contains(&"drill-late".to_owned()),
        "{served}"
    );
    assert!(!kept, "an open that showed no alarm keeps nothing");
    clock::wake(&bell.fixture);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    let since = row["subject"]["alarm"]["since"].as_u64().expect("since");
    assert!(since < rung_at + 7 * MIN, "begun before the open: {row}");
    assert_eq!(kept_open(&bell, effort), None);

    // Unseen 30 minutes from its `since`: Emergency.
    bell.at(since + 30 * MIN);
    let sent = bell.fakes().pushover.until(1);
    assert_eq!(sent.len(), 1);
    assert_eq!(emergencies(&bell)[0]["message"], "Drill late for 30 min");
}

#[test]
fn a_drill_late_raised_with_a_second_ring_is_pushed_once_and_goes_emergency_once() {
    // Ticket 68: the row main was rung for ends and another starts, so the
    // held second ring and Drill late come in one pass: one push for the
    // alarm 2 minutes later, one Emergency 30 minutes from its `since`.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let effort = "twice-2026-12-13";
    let rung_at = rung(&bell, effort, "t-twice-main", "t-twice-lane");
    bell.write(
        effort,
        json!({ "verb": "state", "ticket": "build:01", "state": "accepted", "sha": "abc1234" }),
    );
    bell.barrier();
    let due = rung_at + 5 * MIN;
    // Every earlier deadline fires first: no other pass comes at the limit.
    bell.at(due - 1000);
    bell.at(due);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["alarm"]["since"], due, "{row}");

    bell.at(due + 2 * MIN - 1000);
    assert!(bell.web_pushes().is_empty());
    bell.at(due + 2 * MIN);
    let pushes = bell.fakes().web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body),
        json!({
            "title": "Drill late",
            "body": format!("{effort}: ring rule: main was rung 5 min ago and has taken no turn"),
            "link": bell.link(effort)
        })
    );
    bell.at(due + 30 * MIN);
    bell.fakes().pushover.until(1);
    bell.at(due + 40 * MIN);
    assert_eq!(bell.web_pushes().len(), 1);
    assert_eq!(emergencies(&bell).len(), 1);
    assert_eq!(emergencies(&bell)[0]["message"], "Drill late for 30 min");
}

#[test]
fn a_ring_after_a_quiet_gap_gives_main_its_answer_time_before_drill_late_and_its_pushes() {
    // Ticket 68: main is rung, takes no turn, and a minute later nothing asks
    // it. At the hour a new row rings it: that ring counts alone, so no alarm
    // and no push comes with it. Drill late comes 5 minutes after it, its
    // Normal push 2 minutes later and its Emergency 30.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let effort = "quiet-2026-12-13";
    let rung_at = rung(&bell, effort, "t-quiet-main", "t-quiet-lane");
    bell.at(rung_at + MIN);
    for state in ["accepted", "merged"] {
        bell.write(
            effort,
            json!({ "verb": "state", "ticket": "build:01", "state": state, "sha": "abc1234" }),
        );
    }
    bell.fixture.t3().set_archived_thread(&frames::with(
        frames::thread_row("dispatch", None),
        &[("id", json!("t-quiet-lane"))],
    ));
    // A Consent ask waits on Bernardo and stops every dispatch: build:02,
    // ready within the first ring's answer time, is queued behind it, and
    // nothing asks main.
    bell.after_pass(effort, "asking=0", || bell.ask(effort, "consent", CARD));
    bell.at(rung_at + 2 * MIN);
    bell.after_pass(effort, "asking=0", || {
        bell.write(
            effort,
            json!({ "verb": "ticket", "path": "/home/b/issues/build:02.md", "id": "build:02",
                "title": "t", "type": null, "blockers": [], "owns": ["src/b.rs"] }),
        );
    });
    // The ask's own pushes, in their time; the alarm's come after them.
    bell.at(rung_at + 31 * MIN);
    bell.fakes().web_push.until(1);
    bell.fakes().pushover.until(1);

    bell.at(rung_at + 60 * MIN);
    let rung_again = bell.now();
    bell.after_pass(effort, "rung=1", || {
        bell.write(effort, close_ask(1));
    });
    // The ring's pass is over, its push plan with it.
    bell.barrier();
    assert!(bell.lines("alarm raised").is_empty());
    bell.at(rung_again + 5 * MIN - 1000);
    bell.barrier();
    assert!(bell.lines("alarm raised").is_empty());
    assert_eq!(bell.web_pushes().len(), 1);
    assert_eq!(emergencies(&bell).len(), 1);
    bell.at(rung_again + 5 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(
        row["subject"]["alarm"]["since"],
        rung_again + 5 * MIN,
        "{row}"
    );
    bell.at(rung_again + 7 * MIN - 1000);
    assert_eq!(bell.web_pushes().len(), 1);
    bell.at(rung_again + 7 * MIN);
    bell.fakes().web_push.until(2);
    bell.at(rung_again + 35 * MIN - 1000);
    assert_eq!(emergencies(&bell).len(), 1);
    bell.at(rung_again + 35 * MIN);
    bell.fakes().pushover.until(2);
    assert_eq!(emergencies(&bell)[1]["message"], "Drill late for 30 min");
}

#[test]
fn a_second_ring_after_a_silence_loses_no_push_of_a_due_drill_late() {
    // Ticket 71 (fix-forward of 68): main is rung for build:01, then waits on
    // Bernardo's answer to an FYI from 1 to 3 minutes. build:01 still asks
    // and main takes no turn: Drill late comes at 8. build:02 rings main at 9,
    // which gives it no more time: the Normal push comes at 10.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let effort = "again-2026-12-13";
    let rung_at = rung(&bell, effort, "t-again-main", "t-again-lane");
    bell.at(rung_at + MIN);
    bell.ask(effort, "fyi", "Which region hosts the replica");
    let fyi = bell.fakes().web_push.until(1).len();
    bell.barrier();
    let spoke = rung_at + 3 * MIN;
    bell.at(spoke);
    bell.write(effort, close_ask(1));
    bell.barrier();
    bell.at(spoke + 5 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    let alarm = &row["subject"]["alarm"];
    assert_eq!(alarm["since"], spoke + 5 * MIN, "{row}");

    bell.at(spoke + 6 * MIN);
    bell.after_pass(effort, "rung=1", || {
        bell.write(
            effort,
            json!({ "verb": "ticket", "path": "/home/b/issues/build:02.md", "id": "build:02",
                "title": "t", "type": null, "blockers": [], "owns": ["src/b.rs"] }),
        );
    });
    bell.at(spoke + 7 * MIN);
    let pushes = bell.fakes().web_push.until(fyi + 1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[fyi].body)["title"],
        "Drill late"
    );
    bell.barrier();
    assert!(bell.lines("alarm cleared").is_empty());
}

#[test]
fn an_open_that_served_the_raised_alarm_acknowledges_it_and_no_emergency_comes() {
    // Ticket 97: the open whose served model holds the alarm is the
    // acknowledgement (ADR 0020), kept, and the Emergency never comes.
    let bell = Bell::running();
    bell.pushover_set();
    let effort = "shown-2026-12-13";
    let rung_at = rung(&bell, effort, "t-shown-main", "t-shown-lane");
    bell.at(rung_at + 7 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    let since = row["subject"]["alarm"]["since"].as_u64().expect("since");
    bell.at(rung_at + 8 * MIN);
    let (served, kept) = open_page(&bell, effort);
    assert!(
        banner_kinds(&served).contains(&"drill-late".to_owned()),
        "{served}"
    );
    assert!(kept, "the open showed the alarm");
    until_kept_open(&bell, effort, rung_at + 8 * MIN);

    bell.at(since + 30 * MIN);
    bell.at(since + 40 * MIN);
    assert!(emergencies(&bell).is_empty());
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["alarm"]["pushNotSent"], Value::Null);
}

/// The alarm of `kind` (`drill-late`, `main-down`) on `effort`, raised
/// after an open kept for the Consent ask that waits there: once every pass
/// the setup's writes asked for has run (a barrier), the clock is set past
/// the alarm's limit with no wake, the page opens the effort and
/// is served the ask, no alarm (Main down's Banner shows from main's state
/// alone, its alarm only once raised), and the open is kept; a second on,
/// the clock's wake raises the alarm. Its `since`, earlier than the open.
fn raised_after_an_open_kept_for_an_ask(bell: &Bell, effort: &str, limit: u64, kind: &str) -> u64 {
    bell.barrier();
    bell.clock().set(limit + 2 * MIN);
    let (served, kept) = open_page(bell, effort);
    assert_eq!(served["alarm"], Value::Null, "{served}");
    assert!(kept, "the open showed the ask");
    until_kept_open(bell, effort, limit + 2 * MIN);
    bell.at(limit + 2 * MIN + 1000);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == kind);
    let since = row["subject"]["alarm"]["since"].as_u64().expect("since");
    assert!(since < limit + 2 * MIN, "begun before the open: {row}");
    since
}

/// Sets up an alarm on an effort, a Consent ask waiting; its limit.
type AlarmSetup = fn(&Bell, &str) -> u64;

/// Drill late on the ring rule for `effort`, a Consent ask waiting; its
/// limit, 5 minutes after the ring.
fn rung_with_an_ask(bell: &Bell, effort: &str) -> u64 {
    let rung_at = rung(
        bell,
        effort,
        &format!("t-{effort}-main"),
        &format!("t-{effort}-lane"),
    );
    bell.ask(effort, "consent", CARD);
    rung_at + 5 * MIN
}

/// Main down for `effort`, a Consent ask waiting; its limit, 3 minutes
/// after main went down.
fn down_with_an_ask(bell: &Bell, effort: &str) -> u64 {
    let main = format!("t-{effort}-main");
    bell.open(effort, &main);
    bell.ask(effort, "consent", CARD);
    let down = bell.now();
    bell.archive(effort, &main);
    down + 3 * MIN
}

#[test]
fn an_open_kept_for_an_ask_before_the_alarm_was_raised_does_not_acknowledge_it_and_its_emergency_comes()
 {
    // Ticket 99 (fix-forward of 64 and 97; ADR 0020, "Opening the effort is
    // the acknowledgement"; ADR 0035): an open acknowledges an alarm only if
    // it came after the alarm was raised. Both alarms are dated before their
    // raise: Drill late from its limit, Main down from its limit. An open in
    // between, kept for the ask it showed, once acknowledged the alarm too,
    // and its Emergency never came.
    let rows: [(&str, &str, &str, AlarmSetup); 2] = [
        (
            "ask-late-2026-12-13",
            "drill-late",
            "Drill late",
            rung_with_an_ask,
        ),
        (
            "ask-down-2026-12-13",
            "main-down",
            "Main down",
            down_with_an_ask,
        ),
    ];
    for (effort, kind, word, setup) in rows {
        let bell = Bell::running();
        bell.pushover_set();
        let limit = setup(&bell, effort);
        let since = raised_after_an_open_kept_for_an_ask(&bell, effort, limit, kind);

        // Unseen 30 minutes from its `since`: Emergency, and only its own
        // (the open acknowledged the ask).
        bell.at(since + 30 * MIN - 1000);
        assert!(emergencies(&bell).is_empty(), "{kind}: not before 30 min");
        bell.at(since + 30 * MIN);
        bell.fakes().pushover.until(1);
        bell.at(since + 60 * MIN);
        let sent = emergencies(&bell);
        assert_eq!(sent.len(), 1, "{kind}: {sent:?}");
        assert_eq!(sent[0]["message"], format!("{word} for 30 min"), "{kind}");
    }
}

#[test]
fn an_open_after_the_alarm_was_raised_acknowledges_it_though_an_earlier_open_was_kept_and_no_emergency_comes()
 {
    // Ticket 99: the open kept for the ask came before the alarm's raise;
    // an open after the raise shows the alarm, is kept, and acknowledges it.
    let rows: [(&str, &str, AlarmSetup); 2] = [
        ("seen-late-2026-12-13", "drill-late", rung_with_an_ask),
        ("seen-down-2026-12-13", "main-down", down_with_an_ask),
    ];
    for (effort, kind, setup) in rows {
        let bell = Bell::running();
        bell.pushover_set();
        let limit = setup(&bell, effort);
        let since = raised_after_an_open_kept_for_an_ask(&bell, effort, limit, kind);

        bell.at(limit + 3 * MIN);
        let (served, kept) = open_page(&bell, effort);
        assert_eq!(served["alarm"]["kind"], kind, "{served}");
        assert!(
            kept,
            "{kind}: the open showed the alarm, raised after the kept open"
        );
        until_kept_open(&bell, effort, limit + 3 * MIN);

        bell.at(since + 30 * MIN);
        bell.at(since + 60 * MIN);
        assert!(
            emergencies(&bell).is_empty(),
            "{kind}: {:?}",
            emergencies(&bell)
        );
    }
}

/// Waits until home shows no alarm row for `effort`.
fn until_no_alarm_row(bell: &Bell, effort: &str) {
    let started = Instant::now();
    while bell.rows(effort).iter().any(is_alarm_row) {
        assert!(
            started.elapsed() < ARRIVAL,
            "{effort}: the alarm stands: {:?}",
            bell.rows(effort)
        );
        std::thread::sleep(POLL);
    }
}

/// Clears `effort`'s standing alarm with an FYI ask (ask 2), which keeps the
/// watchdog silent (ADR 0023), at `at`.
fn cleared_by_an_fyi(bell: &Bell, effort: &str, at: u64) {
    bell.clock().set(at);
    bell.ask(effort, "fyi", "Which region hosts the replica");
    until_no_alarm_row(bell, effort);
}

/// Closes the FYI ask (ask 2) at `at`: the watchdog speaks again, and the
/// alarm of `kind`, whose rule still holds, is raised again within
/// 30 minutes as the same alarm, its `since` still `since`.
fn raised_again(bell: &Bell, effort: &str, at: u64, kind: &str, since: u64) {
    bell.clock().set(at);
    bell.write(effort, close_ask(2));
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == kind);
    assert_eq!(row["subject"]["alarm"]["since"], since, "the same alarm");
}

/// The alarms ticket 100 raises, clears and raises again: each one's
/// effort, kind, Pushover word and setup.
const RAISED_AGAIN: [(&str, &str, &str, AlarmSetup); 2] = [
    ("late", "drill-late", "Drill late", rung_with_an_ask),
    ("down", "main-down", "Main down", down_with_an_ask),
];

#[test]
fn an_open_kept_for_an_ask_after_the_alarm_cleared_does_not_acknowledge_it_raised_again_and_its_emergency_comes()
 {
    // Ticket 100 (fix-forward of 99; ADR 0020, "Opening the effort is the
    // acknowledgement" and "an alarm that clears and comes back within 30
    // min is the same alarm"; ADR 0035): an open acknowledges an alarm only
    // if it stood when the open came. The same alarm raised again kept its
    // first raise, so an open in the cleared gap, kept for the ask it showed,
    // counted as after the raise, and the Emergency never came.
    for (name, kind, word, setup) in RAISED_AGAIN {
        let bell = Bell::running();
        bell.pushover_set();
        let effort = format!("gap-{name}-2026-12-13");
        let effort = effort.as_str();
        let limit = setup(&bell, effort);
        bell.at(limit + MIN);
        let row = bell.alarm_row(effort, |alarm| alarm["kind"] == kind);
        let since = row["subject"]["alarm"]["since"].as_u64().expect("since");

        // Cleared; the page opens the effort in the gap and is served the
        // asks, no alarm; the open is kept for them.
        cleared_by_an_fyi(&bell, effort, limit + 2 * MIN);
        bell.clock().set(limit + 3 * MIN);
        let (served, kept) = open_page(&bell, effort);
        assert_eq!(served["alarm"], Value::Null, "{kind}: {served}");
        assert!(kept, "{kind}: the open showed the asks");
        until_kept_open(&bell, effort, limit + 3 * MIN);

        // Raised again as the same alarm, after the open.
        raised_again(&bell, effort, limit + 4 * MIN, kind, since);

        // Unseen 30 minutes from its `since`: Emergency, and only its own.
        bell.at(since + 30 * MIN - 1000);
        assert!(emergencies(&bell).is_empty(), "{kind}: not before 30 min");
        bell.at(since + 30 * MIN);
        bell.fakes().pushover.until(1);
        bell.at(since + 60 * MIN);
        let sent = emergencies(&bell);
        assert_eq!(sent.len(), 1, "{kind}: {sent:?}");
        assert_eq!(sent[0]["message"], format!("{word} for 30 min"), "{kind}");
    }
}

#[test]
fn an_open_while_the_alarm_first_stood_still_acknowledges_it_raised_again_and_no_push_comes_again()
{
    // Ticket 100 (ADR 0020's anti-spam rules: one push per alarm, and one
    // that clears and comes back within 30 min is the same alarm): an
    // acknowledgement made while the alarm stood holds when it is raised
    // again. No Emergency, and no second Normal push.
    for (name, kind, word, setup) in RAISED_AGAIN {
        let bell = Bell::running();
        bell.pushover_set();
        let _ = bell.subscribe(Value::Null);
        let effort = format!("held-{name}-2026-12-13");
        let effort = effort.as_str();
        let limit = setup(&bell, effort);
        bell.at(limit + MIN);
        let row = bell.alarm_row(effort, |alarm| alarm["kind"] == kind);
        let since = row["subject"]["alarm"]["since"].as_u64().expect("since");
        // Its Normal push, 2 minutes from the alarm.
        bell.at(limit + 3 * MIN);
        let normal = |bell: &Bell| {
            bell.web_pushes()
                .iter()
                .filter(|p| Subscriber::fixture().decrypt(&p.body)["title"] == word)
                .count()
        };
        let started = Instant::now();
        while normal(&bell) < 1 {
            assert!(started.elapsed() < ARRIVAL, "{kind}: no Normal push");
            std::thread::sleep(POLL);
        }

        // Opened while it stood: kept.
        bell.clock().set(limit + 4 * MIN);
        let (served, kept) = open_page(&bell, effort);
        assert_eq!(served["alarm"]["kind"], kind, "{served}");
        assert!(kept, "{kind}: the open showed the alarm");
        until_kept_open(&bell, effort, limit + 4 * MIN);

        // Cleared, and raised again as the same alarm.
        cleared_by_an_fyi(&bell, effort, limit + 5 * MIN);
        raised_again(&bell, effort, limit + 6 * MIN, kind, since);

        bell.at(since + 30 * MIN);
        bell.at(since + 60 * MIN);
        assert!(
            emergencies(&bell).is_empty(),
            "{kind}: {:?}",
            emergencies(&bell)
        );
        assert_eq!(normal(&bell), 1, "{kind}: one Normal push per alarm");
    }
}

/// Drill late on the ticket rule stands for `effort` when an FYI silences the
/// watchdog for 2 hours, with (`event`) or without a pass in the silence past
/// the same-alarm time. As the ask closes main's limits start anew: nothing
/// is raised or pushed, and Drill late comes 90 minutes later.
fn long_silence(effort: &str, event: bool) {
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let main = format!("t-{effort}-main");
    let rung_at = rung(&bell, effort, &main, &format!("t-{effort}-lane"));
    // Main takes a turn a minute later (its run state begins after the ring)
    // and stays in it: the ticket rule alone can hold.
    bell.at(rung_at + MIN);
    bell.after_pass(effort, "main=busy", || bell.show_in_turn(&main));
    bell.at(rung_at + 90 * MIN);
    bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    cleared_by_an_fyi(&bell, effort, rung_at + 91 * MIN);
    if event {
        bell.at(rung_at + 130 * MIN);
        bell.write(effort, json!({ "verb": "next", "line": "wait" }));
        bell.barrier();
    }

    let closed = rung_at + 211 * MIN;
    bell.at(closed);
    bell.after_pass(effort, "asking=1", || {
        bell.write(effort, close_ask(1));
    });
    bell.barrier();
    assert_eq!(bell.lines("alarm raised").len(), 1);
    bell.at(closed + 90 * MIN - 1000);
    bell.barrier();
    assert_eq!(
        bell.lines("alarm raised").len(),
        1,
        "{}",
        bell.daemon().stderr()
    );
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
    bell.at(closed + 90 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["alarm"]["since"], closed + 90 * MIN, "{row}");
}

#[test]
fn a_long_silence_after_drill_late_with_no_event_in_it_sends_no_emergency_as_it_ends() {
    long_silence("hush-2026-12-13", false);
}

#[test]
fn a_long_silence_after_drill_late_with_an_event_in_it_ends_the_same() {
    long_silence("stir-2026-12-13", true);
}

#[test]
fn a_row_late_as_it_turns_is_pushed_two_minutes_later_and_goes_emergency_after_thirty() {
    // Ticket 68: 80 minutes into a review's 90, build:01 is blocked, due in
    // 45. Drill late comes at once, and its pushes count from it.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let effort = "turned-2026-12-13";
    let rung_at = rung(&bell, effort, "t-turned-main", "t-turned-lane");
    // Main takes a turn a minute later (its run state begins after the ring)
    // and stays in it: the ticket rule alone can hold.
    bell.at(rung_at + MIN);
    bell.after_pass(effort, "main=busy", || bell.show_in_turn("t-turned-main"));
    let late = rung_at + 80 * MIN;
    bell.at(late);
    bell.write(
        effort,
        json!({ "verb": "state", "ticket": "build:01", "state": "blocked" }),
    );
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["alarm"]["since"], late, "{row}");
    bell.barrier();
    bell.at(late + 2 * MIN - 1000);
    assert!(bell.web_pushes().is_empty());
    bell.at(late + 2 * MIN);
    bell.fakes().web_push.until(1);
    bell.at(late + 30 * MIN - 1000);
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
    bell.at(late + 30 * MIN);
    bell.fakes().pushover.until(1);
    assert_eq!(emergencies(&bell)[0]["message"], "Drill late for 30 min");
}

#[test]
fn a_watchdog_json_kept_before_ticket_100_loads_unchanged() {
    // Ticket 100: the kept alarm's `acknowledged` is new. A watchdog.json
    // kept before it, which lacks it, reads as it was: its alarm stands with
    // its `since`, and the open it kept still acknowledges it.
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    let (effort, main) = ("kept-2026-12-13", "t-kept-main");
    bell.open(effort, main);
    let down = bell.now();
    bell.archive(effort, main);
    bell.at(down + 3 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    let since = row["subject"]["alarm"]["since"].clone();
    bell.clock().set(down + 4 * MIN);
    let (_, kept) = open_page(&bell, effort);
    assert!(kept, "the open showed the alarm");
    until_kept_open(&bell, effort, down + 4 * MIN);
    bell.stop();

    // The file as the watchdog kept it before ticket 100: no `acknowledged`.
    let path = bell.fixture.instance().watchdog_state();
    let mut file: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("watchdog.json"))
            .expect("JSON");
    let alarm = file["efforts"][effort]["alarm"]
        .as_object_mut()
        .expect("the kept alarm");
    assert!(alarm.remove("acknowledged").is_some(), "{alarm:?}");
    std::fs::write(&path, file.to_string()).expect("written");

    bell.start();
    bell.advance(GRACE);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    assert_eq!(row["subject"]["alarm"]["since"], since, "{row}");
    assert_eq!(kept_open(&bell, effort), Some(down + 4 * MIN));
    let since = since.as_u64().expect("since");
    bell.at(since + 30 * MIN);
    bell.at(since + 40 * MIN);
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
}

#[test]
fn without_pushover_conf_the_drill_late_row_and_banner_say_push_not_sent() {
    // from test/seam1/41-watch-model.test.ts: "\"push not sent\" and why are
    // on the Drill late row and Banner" (deferred by ticket 63). Drill late
    // on the ring rule: main rung, and no turn 5 minutes after.
    let bell = Bell::running();
    let effort = "late-2026-12-13";
    let rung_at = rung(&bell, effort, "t-late-main", "t-late-lane");
    bell.at(rung_at + 5 * MIN);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["kind"], "late");
    assert_eq!(row["subject"]["alarm"]["pushNotSent"], Value::Null);

    bell.at(rung_at + 35 * MIN);
    let why = "no pushover.conf in the config directory";
    let row = bell.alarm_row(effort, |alarm| alarm["pushNotSent"] == why);
    assert_eq!(row["subject"]["alarm"]["kind"], "drill-late");
    let shown = bell.fixture.run(&["show", effort]);
    assert!(
        shown
            .out
            .iter()
            .any(|l| l.contains(&format!("push not sent: {why}"))),
        "{shown:?}"
    );
    let model = bell
        .fixture
        .http()
        .get(&format!("/api/efforts/{effort}"), &[])
        .body;
    let banner = model["banners"]
        .as_array()
        .expect("banners")
        .iter()
        .find(|b| b["kind"] == "drill-late")
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(banner["pushNotSent"], why, "{}", model["banners"]);
    assert!(emergencies(&bell).is_empty());
}

#[test]
fn push_settings_answers_the_vapid_public_key_on_every_call_and_never_the_private_half() {
    // New in agent-flow (main's grant for ticket 79): a device opts in with
    // no subscription, reads the key, subscribes with it; every answer
    // carries the public half of the pair on disk, and the private half
    // reaches no body and no log (PSH-4).
    let bell = Bell::running();
    let http = bell.fixture.http();
    let opt_in = json!({ "optIn": true, "subscription": null, "quietHours": null });
    let first = http.post("/api/push-settings", &WRITE, &opt_in.to_string());
    assert_eq!(first.status, 200, "{first:?}");
    let key = first.body["vapidPublicKey"]
        .as_str()
        .expect("the key")
        .to_owned();
    assert_eq!(
        bell.subscribe(Value::Null),
        key,
        "the same key on every call"
    );

    let file: Value = serde_json::from_slice(
        &std::fs::read(bell.fixture.instance().push_keys()).expect("the VAPID key file"),
    )
    .expect("JSON");
    let private = file["privateKey"]
        .as_str()
        .expect("the private key")
        .to_owned();
    let scalar = URL_SAFE_NO_PAD.decode(&private).expect("base64url");
    let pair = p256::SecretKey::from_slice(&scalar).expect("a P-256 key");
    assert_eq!(
        URL_SAFE_NO_PAD.encode(pair.public_key().to_sec1_bytes()),
        key
    );

    let bodies = [
        first.body.to_string(),
        http.get("/api/home", &[]).body.to_string(),
        http.get("/api/devices", &[]).body.to_string(),
    ];
    for body in bodies {
        assert!(!body.contains(&private), "a body holds the private key");
    }
    assert!(
        !bell.daemon().stderr().contains(&private),
        "the log holds the private key"
    );
}

#[test]
fn a_lanes_permission_prompt_is_pushed_normal_and_never_escalates() {
    // New in agent-flow (spec "When a push is born"; Testing Decisions:
    // `pendingRuntimeRequest`, for a lane too): a thread that starts
    // waiting on a permission prompt is pushed Normal and, not being a hard
    // stop, never Emergency.
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let (effort, main) = ("prompt-2026-12-13", "t-prompt-main");
    let lane = "t-prompt-lane";
    bell.open(effort, main);
    // Main in a turn: never rung, so no Drill late on the ring rule.
    bell.show_in_turn(main);
    for op in [
        json!({ "verb": "ticket", "path": "/home/b/issues/build:01.md", "id": "build:01",
            "title": "t", "type": null, "blockers": [], "owns": ["src/a.rs"] }),
        json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
        json!({ "verb": "attach", "name": "lane-1", "role": "lane", "ticket": "build:01",
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "thread": lane, "brief": "/home/b/briefs/lane-1.md",
            "worktree": "/home/b/wt/lane-1", "branch": "feat/lane-1", "base": "main" }),
    ] {
        bell.write(effort, op);
    }
    bell.show(lane);
    let asked = bell.now();
    bell.planned(|| {
        bell.fixture.t3().set_thread(&frames::with(
            frames::thread_row("permission-prompt", None),
            &[("id", json!(lane))],
        ));
    });
    let pushes = bell.fakes().web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body),
        json!({ "title": "a permission prompt waits in T3", "body": effort, "link": bell.link(effort) })
    );
    bell.at(asked + 31 * MIN);
    assert!(emergencies(&bell).is_empty());
    assert_eq!(bell.web_pushes().len(), 1);
}

#[test]
fn an_emergency_not_sent_is_tried_again_each_minute_until_one_is_sent_and_then_never() {
    // from test/seam1/51-pushes.test.ts: "a refused push shows push not
    // sent and why on the Banner and the row, and is tried again once a
    // minute until one is sent" and "with no credentials file the same, and
    // the file is read at every push" (main's round-1 ruling on ticket 64).
    let bell = Bell::running();
    let (effort, main) = ("retry-2026-12-13", "t-retry-main");
    bell.open(effort, main);
    let down = bell.now();
    bell.archive(effort, main);
    bell.at(down + 3 * MIN);
    bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");

    // No pushover.conf: not sent, and why.
    let due = down + 33 * MIN;
    bell.at(due);
    bell.alarm_row(effort, |alarm| {
        alarm["pushNotSent"] == "no pushover.conf in the config directory"
    });
    bell.delivered(1);
    assert!(emergencies(&bell).is_empty());

    // The keys are written, and Pushover refuses: tried again a minute on,
    // not before, and read from the file then (no restart).
    bell.pushover_set();
    bell.fakes().pushover.refuse(Some(503));
    bell.at(due + MIN - 1000);
    assert!(emergencies(&bell).is_empty());
    bell.at(due + MIN);
    bell.fakes().pushover.until(1);
    bell.alarm_row(effort, |alarm| {
        alarm["pushNotSent"] == "Pushover refused the push (HTTP 503)"
    });
    bell.delivered(2);

    // Pushover takes it: sent, and the line goes.
    bell.fakes().pushover.refuse(None);
    bell.at(due + 2 * MIN);
    bell.fakes().pushover.until(2);
    bell.alarm_row(effort, |alarm| alarm["pushNotSent"].is_null());
    bell.delivered(3);

    // Sent once: never again while the alarm stands.
    bell.at(due + 20 * MIN);
    let sent = emergencies(&bell);
    assert_eq!(sent.len(), 2, "one refused, one taken");
    assert_eq!(sent[1]["priority"], "2");
    assert_eq!(sent[1]["message"], "Main down for 32 min");
}

#[test]
fn an_emergency_still_awaiting_its_answer_when_the_daemon_stops_is_tried_after_the_restart() {
    // New in agent-flow (main's round-2 ruling on ticket 64; ADR 0020's "a
    // restart neither repeats nor forgets"): an Emergency is at least once.
    // One decided whose answer never came is owed after a restart, and its
    // alarm says why until it is sent.
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    let (effort, main) = ("restart-2026-12-13", "t-restart-main");
    bell.open(effort, main);
    let down = bell.now();
    bell.archive(effort, main);
    bell.at(down + 3 * MIN);
    bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");

    // Pushover holds the Emergency unanswered, and the daemon stops.
    bell.fakes().pushover.hold();
    bell.at(down + 33 * MIN);
    bell.fakes().pushover.until(1);
    bell.stop();
    bell.fakes().pushover.release();

    // Restarted: owed, and said so; tried once the start grace passed.
    bell.start();
    bell.alarm_row(effort, |alarm| {
        alarm["pushNotSent"] == "the daemon stopped before Pushover answered"
    });
    assert_eq!(emergencies(&bell).len(), 1);
    bell.advance(GRACE);
    bell.fakes().pushover.until(2);
    bell.alarm_row(effort, |alarm| alarm["pushNotSent"].is_null());
    let sent = emergencies(&bell);
    assert_eq!(sent[1]["priority"], "2");
    assert!(
        sent[1]["message"]
            .as_str()
            .is_some_and(|m| m.starts_with("Main down for ")),
        "{}",
        sent[1]
    );
    bell.delivered(1);
    bell.advance(Duration::from_secs(10 * 60));
    assert_eq!(emergencies(&bell).len(), 2, "sent once");
}

#[test]
fn an_alarm_a_silence_ends_while_the_daemon_is_stopped_sends_no_emergency_as_the_grace_ends() {
    // Ticket 71: Drill late stands, the daemon stops, main waits on
    // Bernardo's answer to an FYI, and the daemon starts 38 minutes later,
    // past the kept alarm's Emergency. As the grace ends the watchdog clears
    // it, so nothing is pushed for it: not by the push deadline, due at the
    // same moment, nor by the plan another effort's pass runs before its own.
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    bell.open("early-2026-12-13", "t-early-main");
    let (effort, main, lane) = ("stale-2026-12-13", "t-stale-main", "t-stale-lane");
    let rung_at = rung(&bell, effort, main, lane);
    let since = rung_at + 5 * MIN;
    bell.at(since);
    bell.alarm_row(effort, |alarm| alarm["since"] == since);
    bell.settled();
    bell.stop();
    let kept = std::fs::read_to_string(bell.fixture.instance().watchdog_state());
    assert!(kept.is_ok_and(|text| text.contains("\"drill-late\"")));
    bell.write(
        effort,
        json!({ "verb": "ask-open", "kind": "fyi", "card": { "title": "Which region hosts it",
            "body": "", "options": [{ "letter": "A", "text": "x" }] } }),
    );
    bell.clock().advance(Duration::from_secs(38 * 60));

    bell.start();
    bell.show(lane);
    bell.after_pass(effort, "main=idle", || bell.show(main));
    bell.alarm_row(effort, |alarm| alarm["since"] == since);
    bell.advance(GRACE);
    until_no_alarm_row(&bell, effort);
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
    bell.advance(Duration::from_secs(10 * 60));
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
}

/// Two mains are down past their Emergency when the grace after a restart
/// ends. The watchdog judges one effort at a time; their push waits for both,
/// when the efforts could be listed only a minute later (`unlisted`) too.
fn kept_alarms_share_a_push(unlisted: bool) {
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    let efforts = [
        ("both-a-2026-12-13", "t-both-a-main"),
        ("both-b-2026-12-13", "t-both-b-main"),
    ];
    for (effort, main) in efforts {
        bell.open(effort, main);
    }
    let down = bell.now();
    for (effort, main) in efforts {
        bell.archive(effort, main);
    }
    bell.at(down + 3 * MIN);
    for (effort, _) in efforts {
        bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    }
    bell.settled();
    bell.stop();
    bell.clock().advance(Duration::from_secs(38 * 60));

    bell.start();
    for (effort, main) in efforts {
        bell.archive(effort, main);
    }
    assert!(emergencies(&bell).is_empty(), "none in the grace");
    let folder = bell.fixture.instance().efforts_dir();
    let open = mode(&folder);
    if unlisted {
        chmod(&folder, 0o300);
    }
    bell.advance(GRACE);
    if unlisted {
        bell.until_lines("were not listed", 1);
        chmod(&folder, open);
        assert!(emergencies(&bell).is_empty(), "none judged yet");
        bell.advance(Duration::from_secs(60));
    }
    let sent = emergencies(&bell);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["title"], "2 efforts need you", "{sent:?}");
}

#[test]
fn alarms_kept_over_a_restart_still_share_one_emergency_as_the_grace_ends() {
    // Ticket 71, the control (ADR 0020: efforts that alarm together share one
    // push).
    kept_alarms_share_a_push(false);
}

#[test]
fn alarms_kept_over_a_restart_share_one_emergency_when_the_efforts_are_listed_a_minute_late() {
    // Ticket 71, round 2.
    kept_alarms_share_a_push(true);
}

#[test]
fn an_alarm_raised_after_a_grace_whose_end_listed_no_effort_is_still_pushed() {
    // Ticket 71, round 2, the control: with no alarm kept, no other look is
    // armed, so nothing waits for one.
    let mut bell = Bell::new(push_fakes::install, 1);
    bell.start();
    bell.pushover_set();
    let (effort, main) = ("fresh-2026-12-13", "t-fresh-main");
    bell.open(effort, main);
    let folder = bell.fixture.instance().efforts_dir();
    let open = mode(&folder);
    chmod(&folder, 0o300);
    bell.advance(GRACE);
    bell.until_lines("were not listed", 1);
    chmod(&folder, open);
    let down = bell.now();
    bell.archive(effort, main);
    bell.at(down + 3 * MIN);
    bell.alarm_row(effort, |alarm| alarm["kind"] == "main-down");
    bell.at(down + 33 * MIN);
    assert_eq!(emergencies(&bell).len(), 1);
}

/// The mode of `path`.
fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path)
        .expect("its mode")
        .permissions()
        .mode()
}

/// Main idle and rung at 0, Drill late at 5, the daemon stopped at 6 with
/// `effort`'s journal kept, and started again at `starts`, its passes in the
/// grace over; `stopped` runs before the start. When main was rung.
fn restarted_late(bell: &mut Bell, effort: &str, starts: u64, stopped: impl FnOnce(&Bell)) -> u64 {
    let (main, lane) = (format!("t-{effort}-main"), format!("t-{effort}-lane"));
    let rung_at = rung(bell, effort, &main, &lane);
    let since = rung_at + 5 * MIN;
    bell.at(since);
    bell.alarm_row(effort, |alarm| alarm["since"] == since);
    bell.settled();
    bell.stop();
    bell.clock().set(rung_at + 7 * MIN);
    stopped(bell);
    bell.clock().set(rung_at + starts * MIN);
    bell.start();
    bell.show(&lane);
    bell.after_pass(effort, "main=idle", || bell.show(&main));
    bell.alarm_row(effort, |alarm| alarm["since"] == since);
    rung_at
}

/// An FYI opens with the daemon stopped and closes at `closes`: main waited on
/// Bernardo for as long as the watchdog knows, so it is rung again at
/// `rings`, and with no turn Drill late is a new alarm 5 minutes on, with its
/// own Normal push 2 minutes later and its own Emergency 30.
fn unseen_silence(effort: &str, closes: u64, rings: u64) {
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let rung_at = restarted_late(&mut bell, effort, 44, |bell| {
        bell.write(
            effort,
            json!({ "verb": "ask-open", "kind": "fyi", "card": { "title": "Which region hosts it",
                "body": "", "options": [{ "letter": "A", "text": "x" }] } }),
        );
    });
    if closes > 47 {
        bell.at(rung_at + 47 * MIN);
    }
    bell.at(rung_at + closes * MIN);
    bell.write(effort, close_ask(1));
    bell.barrier();
    let late = rung_at + (rings + 5) * MIN;
    bell.at(late - 5 * MIN);
    bell.barrier();
    assert_eq!(bell.lines("ring dispatched").len(), 1);
    bell.at(late - 1000);
    until_no_alarm_row(&bell, effort);
    bell.at(late);
    let row = bell.alarm_row(effort, |alarm| alarm["kind"] == "drill-late");
    assert_eq!(row["subject"]["alarm"]["since"], late, "a new alarm: {row}");
    let before = bell.web_pushes().len();
    bell.at(late + 2 * MIN);
    assert_eq!(bell.web_pushes().len(), before + 1, "its Normal push");
    bell.at(late + 30 * MIN - 1000);
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
    bell.at(late + 30 * MIN);
    let sent = emergencies(&bell);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["message"], "Drill late for 30 min");
}

#[test]
fn an_idle_mains_drill_late_after_an_unseen_silence_past_the_grace_is_a_new_alarm() {
    // Ticket 71, round 1.
    unseen_silence("past-2026-12-13", 50, 50);
}

#[test]
fn an_idle_mains_drill_late_after_an_unseen_silence_in_the_grace_is_a_new_alarm() {
    // Ticket 71, round 1.
    unseen_silence("within-2026-12-13", 46, 47);
}

/// Drill late stands over a restart at 10, and as the grace ends at 13
/// `path` cannot be read (`shut`); it can again by 14, and nothing else
/// changes. The watchdog looks again: main has been silent all along, so the
/// Emergency goes at 35, and no look is armed any longer.
fn held_alarm(effort: &str, shut: u32, path: impl Fn(&Bell) -> PathBuf, said: &str) {
    let mut bell = Bell::new(push_fakes::install, 2);
    bell.start();
    bell.advance(GRACE);
    bell.pushover_set();
    let mut shuts = PathBuf::new();
    let rung_at = restarted_late(&mut bell, effort, 10, |bell| shuts = path(bell));
    bell.barrier();
    let open = mode(&shuts);
    chmod(&shuts, shut);
    bell.at(rung_at + 13 * MIN);
    bell.until_lines(said, 1);
    // Still so at the next look: it is tried again after that one too.
    bell.at(rung_at + 14 * MIN);
    chmod(&shuts, open);
    bell.at(rung_at + 15 * MIN);
    bell.barrier();
    let looks = |bell: &Bell| {
        bell.lines("deadline fired")
            .iter()
            .filter(|l| l.contains("watchdog-"))
            .count()
    };
    let looked = looks(&bell);
    bell.at(rung_at + 20 * MIN);
    bell.at(rung_at + 35 * MIN - 1000);
    assert!(emergencies(&bell).is_empty(), "{:?}", emergencies(&bell));
    bell.at(rung_at + 35 * MIN);
    let sent = emergencies(&bell);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["message"], "Drill late for 30 min");
    assert_eq!(looks(&bell), looked, "judged, it is looked at no more");
}

#[test]
fn an_alarm_held_because_its_effort_was_not_read_as_the_grace_ended_is_looked_at_again() {
    // Ticket 71, round 1.
    let effort = "reread-2026-12-13";
    held_alarm(
        effort,
        0o000,
        |bell| {
            let journal = bell.fixture.instance().status_journal(effort);
            unwatched(&bell.fixture, &journal.expect("the journal's path"))
        },
        &format!("{effort} was not read"),
    );
}

#[test]
fn an_alarm_held_because_no_effort_was_listed_as_the_grace_ended_is_looked_at_again() {
    // Ticket 71, round 1: the folder can be entered, never listed.
    held_alarm(
        "relist-2026-12-13",
        0o300,
        |bell| bell.fixture.instance().efforts_dir(),
        "were not listed",
    );
}

#[test]
fn a_push_its_service_holds_holds_no_watchdog_pass_and_no_other_plan() {
    // New in agent-flow (main's round-1 ruling on ticket 64): pushes are
    // sent outside the watchdog's pass and the plan's lock, so a service
    // that does not answer stalls no other effort.
    let bell = Bell::running();
    let _ = bell.subscribe(Value::Null);
    let (held, held_main) = ("held-2026-12-13", "t-held-main");
    bell.open(held, held_main);
    bell.fakes().web_push.hold();
    bell.hard_stop(held, CARD);
    bell.fakes().web_push.until(1);

    // While it waits unanswered: another effort's pass, and its plan.
    let (other, other_main) = ("other-2026-12-13", "t-other-main");
    bell.open(other, other_main);
    bell.hard_stop(other, "Which queue takes the retries");
    bell.fakes().web_push.until(2);
    // Neither answered nor given up on: no pass waited for them.
    assert!(bell.lines("push sent").is_empty(), "both still held");
    assert!(bell.lines("push not sent").is_empty(), "none timed out");

    bell.fakes().web_push.release();
    bell.until_lines("push sent", 2);
}

#[test]
fn a_gone_subscription_is_dropped_and_its_device_reads_subscription_expired() {
    // New in agent-flow (PSH-6): a Web Push answered 410 drops that
    // device's subscription; the device's line reads it; a new subscription
    // takes pushes again.
    let bell = Bell::running();
    let _ = bell.subscribe(Value::Null);
    assert_eq!(bell.device_pushes(), vec![json!("on")]);
    bell.fakes().web_push.refuse(Some(410));
    let (effort, main) = ("gone-2026-12-13", "t-gone-main");
    bell.open(effort, main);
    bell.hard_stop(effort, CARD);
    bell.fakes().web_push.until(1);
    bell.until_device_pushes("expired");
    assert!(
        bell.until_lines("push not sent", 1)
            .iter()
            .any(|l| l.contains("the subscription expired (HTTP 410)")),
        "{}",
        bell.daemon().stderr()
    );
    bell.delivered(1);

    // Nothing more goes to it.
    bell.hard_stop(effort, "Which queue takes the retries");
    assert_eq!(bell.web_pushes().len(), 1);

    // Subscribed again: on, and pushed.
    bell.fakes().web_push.refuse(None);
    let _ = bell.subscribe(Value::Null);
    assert_eq!(bell.device_pushes(), vec![json!("on")]);
    bell.hard_stop(effort, "Which region hosts the replica");
    bell.fakes().web_push.until(2);
}

#[test]
fn quiet_hours_hold_normal_pushes_end_with_one_summary_and_hold_a_hard_stops_escalation() {
    // New in agent-flow (ADR 0035; spec "Quiet hours", "Escalation"): a
    // device's quiet hours hold its Normal pushes and end with one "N things
    // wait for you"; a hard stop does not escalate while every push device
    // is quiet, its 30 minutes restarting when the first leaves them.
    let midnight = T0 - 40 * MIN;
    let bell = Bell::running();
    bell.pushover_set();
    let _ = bell.subscribe(json!({ "from": "00:00", "to": "02:00", "zone": "UTC" }));
    let (effort, main) = ("quiet-2026-12-13", "t-quiet-main");
    bell.open(effort, main);
    bell.hard_stop(effort, CARD);
    bell.advance(Duration::from_secs(60));
    bell.hard_stop(effort, "Which queue takes the retries");
    bell.at(midnight + 2 * 60 * MIN - 1000);
    assert!(bell.web_pushes().is_empty());
    assert!(emergencies(&bell).is_empty());

    // The quiet hours end: one summary, linking to home.
    let ended = midnight + 2 * 60 * MIN;
    bell.at(ended);
    let pushes = bell.fakes().web_push.until(1);
    assert_eq!(
        Subscriber::fixture().decrypt(&pushes[0].body),
        json!({ "title": "2 things wait for you", "body": effort, "link": "/" })
    );

    // The hard stops escalate 30 minutes after the quiet hours ended.
    bell.at(ended + 30 * MIN - 1000);
    assert!(emergencies(&bell).is_empty());
    bell.at(ended + 30 * MIN);
    let sent = bell.fakes().pushover.until(2);
    assert_eq!(sent.len(), 2);
    assert_eq!(bell.web_pushes().len(), 1);
}

#[test]
fn pushover_set_reads_both_keys_from_stdin_only_and_writes_them_at_0600() {
    // New in agent-flow (spec "Emergency pushes"; PSH-4): the keys come
    // from stdin only, never as an argument, and no output repeats them.
    let fixture = Fixture::new();
    let conf = fixture.instance().pushover_conf();

    let given = pushover_set(&fixture, &["a-key-given-as-an-argument"], "");
    assert_eq!(given.code, 2, "{given:?}");
    let said = format!("{:?}{:?}", given.out, given.err);
    assert!(!said.contains("a-key-given-as-an-argument"), "{said}");
    let one = pushover_set(&fixture, &[], &format!("{APP_TOKEN}\n"));
    assert_eq!(one.code, 1, "{one:?}");
    assert!(
        one.err
            .iter()
            .any(|l| l.contains("give the app token and the user key on stdin, one per line")),
        "{one:?}"
    );
    assert!(!conf.exists(), "nothing written");

    let set = pushover_set(&fixture, &[], &format!("{APP_TOKEN}\n{USER_KEY}\n"));
    assert_eq!(set.code, 0, "{set:?}");
    assert_eq!(set.out, vec!["pushover.conf written"]);
    let said = format!("{:?}{:?}", set.out, set.err);
    assert!(
        !said.contains(APP_TOKEN) && !said.contains(USER_KEY),
        "{said}"
    );
    let mode = std::fs::metadata(&conf)
        .expect("pushover.conf")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let text = std::fs::read_to_string(&conf).expect("pushover.conf");
    assert!(
        text.contains(&format!("PUSHOVER_APP_TOKEN={APP_TOKEN}")),
        "{text}"
    );
    assert!(
        text.contains(&format!("PUSHOVER_USER_KEY={USER_KEY}")),
        "{text}"
    );
}

#[test]
fn with_no_endpoints_nothing_is_sent_and_the_log_says_why() {
    // from test/seam1/51-pushes.test.ts: "with no push endpoint the same".
    // A test instance names no endpoint: nothing reaches the fakes, nor
    // anything else (PSH-7).
    let bell = Bell::with(push_fakes::unnamed);
    bell.pushover_set();
    let _ = bell.subscribe(Value::Null);
    let (effort, main) = ("bare-2026-12-13", "t-bare-main");
    bell.open(effort, main);
    let asked = bell.now();
    bell.hard_stop(effort, CARD);
    bell.at(asked + 30 * MIN);
    assert!(bell.web_pushes().is_empty());
    assert!(emergencies(&bell).is_empty());
    let not_sent = bell.until_lines("push not sent", 2);
    for why in [
        "no Web Push endpoint is configured",
        "no Pushover endpoint is configured",
    ] {
        assert!(not_sent.iter().any(|l| l.contains(why)), "{not_sent:?}");
    }
    bell.assert_secret_kept();
}
