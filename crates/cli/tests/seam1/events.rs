//! The event stream and the lazy compile (ticket 44; API-6, RS-8; spec
//! "Crate: daemon"): one SSE stream per page and Environment, on a ticket
//! from `events-ticket`, saying `ready`, then one `change` per topic that
//! changed, then heartbeats on the daemon's clock; an effort's model
//! compiled only while a browser subscribes to it.
//!
//! The stream is read over a raw socket, as an `EventSource` would, so a
//! test can close it. No assertion waits on a wall-clock window: a
//! heartbeat comes from the test clock, and "nothing else came" is read up
//! to a sentinel change written after the action.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, Writer};
use agent_flow_store::journal_write::append_status_write;
use serde_json::{Value, json};

use crate::api::{ACME, WRITE, load_effort};
use crate::fixture::{ARRIVAL, Fixture, HttpAnswer, POLL, Setup, Spawned};
use crate::fixture_worlds::{BARRIER, Board, GRACE, IDLE, TURN};
use crate::support::clock::{self, TestClock};
use crate::support::frames;
use crate::support::whois::{ALLOWED_DEVICE, BERNARDO_LOGIN, FORWARDED_FOR, LOGIN_HEADER};

/// The daemon's heartbeat (`events::HEARTBEAT`).
const HEARTBEAT: Duration = Duration::from_secs(15);

/// How long a stopped daemon may drain before it is killed: past its own
/// 5 s shutdown grace. Killed or not, its streams end.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// The effort whose writes mark "everything before this has arrived".
const SENTINEL: &str = "zz-sentinel-2026-12-12";

/// One server-sent event: its name and its data as JSON.
#[derive(Debug, Clone, PartialEq)]
struct Sse {
    event: String,
    data: Value,
}

/// One open event stream, read into a list as events arrive; a refusal's
/// status, headers and body otherwise.
pub struct Stream {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    events: Arc<Mutex<Vec<Sse>>>,
    ended: Arc<Mutex<bool>>,
    socket: Option<TcpStream>,
    reader: Option<JoinHandle<()>>,
    since: usize,
}

/// A ticket for the event stream, minted by the fixture's signed device.
fn events_ticket(fixture: &Fixture) -> String {
    let minted = fixture.http().post("/api/events-ticket", &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    minted.body["ticket"].as_str().expect("a ticket").to_owned()
}

/// Opens the stream on a fresh ticket.
pub fn open(fixture: &Fixture) -> Stream {
    open_with(fixture, &events_ticket(fixture))
}

/// Opens `GET /api/events?ticket=…` as an `EventSource` does: through
/// serve, unsigned.
pub fn open_with(fixture: &Fixture, ticket: &str) -> Stream {
    let port = fixture.instance().api_port();
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("the daemon's API");
    write!(
        socket,
        "GET /api/events?ticket={ticket} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\n\
         {LOGIN_HEADER}: {BERNARDO_LOGIN}\r\n{FORWARDED_FOR}: {}\r\n\
         accept: text/event-stream\r\n\r\n",
        ALLOWED_DEVICE.ip
    )
    .expect("the request is sent");
    let mut reader = BufReader::new(socket.try_clone().expect("the socket"));
    let mut line = String::new();
    reader.read_line(&mut line).expect("a status line");
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("a status");
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).expect("a header line");
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').expect("a header");
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let events = Arc::new(Mutex::new(Vec::new()));
    let ended = Arc::new(Mutex::new(false));
    let mut stream = Stream {
        status,
        headers,
        body: String::new(),
        events: Arc::clone(&events),
        ended: Arc::clone(&ended),
        socket: Some(socket),
        reader: None,
        since: 0,
    };
    if status != 200 {
        stream.body = read_body(&mut reader, &stream.headers);
        return stream;
    }
    stream.reader = Some(std::thread::spawn(move || {
        read_events(reader, &events);
        *ended.lock().expect("the end flag") = true;
    }));
    stream
}

/// A refusal's body: chunked or with a length.
fn read_body(reader: &mut BufReader<TcpStream>, headers: &[(String, String)]) -> String {
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.contains("chunked"));
    if chunked {
        let mut text = String::new();
        while let Some(chunk) = read_chunk(reader) {
            text.push_str(&chunk);
        }
        return text;
    }
    let length: usize = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).expect("the body");
    String::from_utf8_lossy(&body).into_owned()
}

/// One chunk of a chunked body; `None` at its end or the socket's.
fn read_chunk(reader: &mut BufReader<TcpStream>) -> Option<String> {
    let mut size = String::new();
    if reader.read_line(&mut size).ok()? == 0 {
        return None;
    }
    let size = usize::from_str_radix(size.trim(), 16).ok()?;
    if size == 0 {
        return None;
    }
    let mut chunk = vec![0; size + 2];
    reader.read_exact(&mut chunk).ok()?;
    chunk.truncate(size);
    Some(String::from_utf8_lossy(&chunk).into_owned())
}

/// Reads the stream's events until it ends.
fn read_events(mut reader: BufReader<TcpStream>, events: &Mutex<Vec<Sse>>) {
    let mut buffer = String::new();
    while let Some(chunk) = read_chunk(&mut reader) {
        buffer.push_str(&chunk);
        while let Some(end) = buffer.find("\n\n") {
            let block: String = buffer.drain(..end + 2).collect();
            let mut event = "message".to_owned();
            let mut data = Vec::new();
            for line in block.lines() {
                if let Some(name) = line.strip_prefix("event:") {
                    event = name.trim().to_owned();
                }
                if let Some(text) = line.strip_prefix("data:") {
                    data.push(text.trim_start().to_owned());
                }
            }
            if data.is_empty() {
                continue;
            }
            let data = serde_json::from_str(&data.join("\n")).expect("JSON data");
            events.lock().expect("the events").push(Sse { event, data });
        }
    }
}

impl Stream {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header == name)
            .map(|(_, value)| value.as_str())
    }

    /// Every event since the mark.
    fn since_mark(&self) -> Vec<Sse> {
        self.events.lock().expect("the events")[self.since..].to_vec()
    }

    /// From now on, look only at what comes next.
    fn mark(&mut self) {
        self.since = self.events.lock().expect("the events").len();
    }

    fn ended(&self) -> bool {
        *self.ended.lock().expect("the end flag")
    }

    /// Waits until an event since the mark satisfies `ok`.
    fn wait_for(&self, what: &str, ok: impl Fn(&Sse) -> bool) -> Sse {
        let started = Instant::now();
        loop {
            if let Some(found) = self.since_mark().into_iter().find(|event| ok(event)) {
                return found;
            }
            assert!(
                !self.ended() && started.elapsed() < ARRIVAL,
                "no {what}; got {:?}",
                self.since_mark()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The topics of the `change` events since the mark, in order.
    fn topics(&self) -> Vec<Value> {
        self.since_mark()
            .into_iter()
            .filter(|event| event.event == "change")
            .map(|event| event.data["topic"].clone())
            .collect()
    }

    /// Waits until every topic was named since the mark.
    fn expect_topics(&self, wanted: &[Value]) {
        let started = Instant::now();
        while !wanted.iter().all(|topic| self.topics().contains(topic)) {
            assert!(
                !self.ended() && started.elapsed() < ARRIVAL,
                "not every topic of {wanted:?} came; got {:?}",
                self.topics()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Closes the stream from this side and waits for the reader.
    pub fn close(mut self) {
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

// --- Topics -------------------------------------------------------------------

fn home() -> Value {
    json!({ "kind": "home" })
}

fn environment() -> Value {
    json!({ "kind": "environment" })
}

fn effort(id: &str) -> Value {
    json!({ "kind": "effort", "effort": id })
}

fn room(id: &str, room: &str) -> Value {
    json!({ "kind": "room", "effort": id, "room": room })
}

fn staged(id: &str, room: &str) -> Value {
    json!({ "kind": "staged", "effort": id, "room": room })
}

// --- Writes -------------------------------------------------------------------

/// A Status Record write through the store, as a verb makes it.
fn status(fixture: &Fixture, id: &str, writer: &str, op: Value) {
    let op: StatusOp = serde_json::from_value(op).expect("a status op");
    append_status_write(
        &fixture.instance(),
        &EffortId::try_from(id).expect("an effort id"),
        &Writer::try_from(writer).expect("a writer"),
        op,
    )
    .expect("the write lands");
}

/// Main's `next`.
fn next(fixture: &Fixture, id: &str, line: &str) {
    status(fixture, id, "main", json!({ "verb": "next", "line": line }));
}

/// Opens the sentinel effort (before the daemon starts, so it is quiet).
fn open_sentinel(fixture: &Fixture) {
    open_bare(fixture, SENTINEL, "t-s");
}

/// Opens effort `id`, with no rooms, its main on T3 thread `thread`.
fn open_bare(fixture: &Fixture, id: &str, thread: &str) {
    status(
        fixture,
        id,
        "main",
        json!({
            "verb": "open", "repoRoot": "/home/b/s", "scratchDir": "/home/b/s/.scratch/e",
            "environment": "env-af-seam1", "main": { "harness": "claude-t3", "threadId": thread }
        }),
    );
}

/// Writes to the sentinel and waits for that write's own topic: every change
/// written before it has reached `stream` by then. An earlier sentinel's
/// topic is not it: taken for it, what the batches before this write still
/// publish lands after a mark set here.
fn up_to_sentinel(fixture: &Fixture, stream: &Stream) {
    let heard = || {
        let events = stream.events.lock().expect("the events");
        let topics = events.iter().map(|event| &event.data["topic"]);
        topics.filter(|topic| **topic == effort(SENTINEL)).count()
    };
    let before = heard();
    next(fixture, SENTINEL, "a sentinel");
    let started = Instant::now();
    while heard() == before {
        assert!(
            !stream.ended() && started.elapsed() < ARRIVAL,
            "the sentinel's write never came; got {:?}",
            stream.topics()
        );
        std::thread::sleep(POLL);
    }
}

/// Opens `id`, an effort no test opened yet, sorting last, and waits for
/// the watchdog to pass it: it makes the passes one at a time, in the order
/// they were asked, so every pass asked before has logged its line by then.
/// A topic that reached the stream says nothing of the pass it asks for.
fn up_to_pass_of(fixture: &Fixture, daemon: &Spawned, id: &str) {
    open_bare(fixture, id, &format!("t-{id}"));
    daemon.wait_for("the last pass asked", ARRIVAL, |d| {
        lines(d, "watchdog: passed", id) > 0
    });
}

/// Two efforts for [`up_to_pass_of`].
const PASSED: [&str; 2] = ["zzz-pass-a-2026-12-12", "zzz-pass-b-2026-12-12"];

/// Waits for the watchdog's first pass of `acme` and of the sentinel, which
/// its start makes. Each writes the watchdog's kept state, synced to the
/// disk, then logs its line, and that write touches every effort: landing
/// mid-test, as it does on a slow disk, it compiles again and publishes an
/// effort no write of the test touched. Once both are logged, a sentinel's
/// write ([`up_to_sentinel`]) comes after them. A later pass of these two
/// writes in the start grace only for a drill row, which an effort has once
/// a lane is attached and T3 shows its main: no case here does both.
fn first_passes(daemon: &Spawned) {
    daemon.wait_for("the first passes", ARRIVAL, |d| {
        [ACME, SENTINEL]
            .iter()
            .all(|id| lines(d, "watchdog: passed", id) > 0)
    });
}

/// A fixture on the test clock with `acme` and the sentinel, logging at
/// debug, and its daemon, once T3's first facts have reached the events and
/// the watchdog has passed both efforts ([`first_passes`]).
fn started() -> (Fixture, Spawned) {
    started_with(&[])
}

/// [`started`], with more of the test instance's environment.
fn started_with(env: &[(&str, &str)]) -> (Fixture, Spawned) {
    let mut builder = Fixture::builder()
        .env("AGENT_FLOW_LOG", "debug")
        .with(clock::install);
    for (name, value) in env {
        builder = builder.env(name, *value);
    }
    let fixture = builder.build();
    load_effort(&fixture, "acme.jsonl", ACME);
    open_sentinel(&fixture);
    let daemon = fixture.daemon();
    // The reach's first answer (here, T3 not answering: the `t3` fake has no
    // script) moves T3's facts, which touch every effort. Left to land
    // mid-test, it compiles and publishes an effort no write touched.
    daemon.wait_for("T3's first facts", ARRIVAL, |d| {
        d.stderr().contains("events: t3 facts moved")
    });
    first_passes(&daemon);
    (fixture, daemon)
}

/// The daemon's debug lines that name `effort` and hold `what`.
fn lines(daemon: &Spawned, what: &str, effort: &str) -> usize {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains(what) && line.contains(effort))
        .count()
}

// --- The stream ---------------------------------------------------------------

#[test]
fn the_stream_opens_on_a_ticket_and_says_ready_first() {
    // from test/seam1/11-events.test.ts
    let (fixture, _daemon) = started();
    let stream = open(&fixture);
    assert_eq!(stream.status, 200, "{}", stream.body);
    assert!(
        stream
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/event-stream")),
        "{:?}",
        stream.headers
    );
    assert_eq!(stream.header("cache-control"), Some("no-store"));
    let first = stream.wait_for("a first event", |_| true);
    assert_eq!(
        first,
        Sse {
            event: "ready".into(),
            data: json!({})
        }
    );
    stream.close();
}

#[test]
fn a_stale_or_reused_ticket_is_refused() {
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    let ticket = events_ticket(&fixture);
    let first = open_with(&fixture, &ticket);
    assert_eq!(first.status, 200);
    let again = open_with(&fixture, &ticket);
    assert_eq!(again.status, 403);
    let body: Value = serde_json::from_str(&again.body).expect("a refusal");
    assert_eq!(
        body,
        json!({ "code": "ticket", "error": "the ticket is unknown or already used" })
    );
    let ticket = events_ticket(&fixture);
    clock.advance(Duration::from_secs(60));
    let stale = open_with(&fixture, &ticket);
    assert_eq!(stale.status, 403);
    let body: Value = serde_json::from_str(&stale.body).expect("a refusal");
    assert_eq!(
        body,
        json!({ "code": "ticket", "error": "the ticket expired" })
    );
    first.close();
}

#[test]
fn a_status_record_write_names_its_effort_and_home() {
    // from test/seam1/11-events.test.ts
    let (fixture, _daemon) = started();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    next(&fixture, ACME, "wire the event stream");
    stream.expect_topics(&[effort(ACME), home()]);
    stream.close();
}

#[test]
fn a_room_record_write_names_that_room_its_effort_and_home_and_no_other_room() {
    // from test/seam1/11-events.test.ts
    let (fixture, _daemon) = started();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    let instance = fixture.instance();
    let journal = instance.room_journal(ACME, "04").expect("a path");
    let line = std::fs::read_to_string(&journal).expect("room 04's Record");
    std::fs::OpenOptions::new()
        .append(true)
        .open(&journal)
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .expect("an append");
    stream.expect_topics(&[room(ACME, "04"), effort(ACME), home()]);
    up_to_sentinel(&fixture, &stream);
    assert!(!stream.topics().contains(&room(ACME, "05")));
    stream.close();
}

#[test]
fn every_open_page_gets_its_own_stream_and_each_hears_every_change() {
    // from test/seam1/11-events.test.ts
    let (fixture, _daemon) = started();
    let mut one = open(&fixture);
    let mut two = open(&fixture);
    one.wait_for("ready", |event| event.event == "ready");
    two.wait_for("ready", |event| event.event == "ready");
    one.mark();
    two.mark();
    next(&fixture, ACME, "two pages");
    one.expect_topics(&[effort(ACME), home()]);
    two.expect_topics(&[effort(ACME), home()]);
    one.close();
    two.close();
}

#[test]
fn an_idle_stream_hears_heartbeats_on_the_daemons_clock() {
    // from test/seam1/11-events.test.ts
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    clock.advance_and_wake(&fixture, HEARTBEAT - Duration::from_millis(1));
    up_to_sentinel(&fixture, &stream);
    assert!(
        stream
            .since_mark()
            .iter()
            .all(|event| event.event != "heartbeat"),
        "a heartbeat before its time: {:?}",
        stream.since_mark()
    );
    clock.advance_and_wake(&fixture, Duration::from_millis(1));
    let beat = stream.wait_for("a heartbeat", |event| event.event == "heartbeat");
    assert_eq!(beat.data, json!({}));
    stream.mark();
    clock.advance_and_wake(&fixture, HEARTBEAT);
    stream.wait_for("a second heartbeat", |event| event.event == "heartbeat");
    // A heartbeat names no effort. The reach, retrying an absent T3 on this
    // clock, may move T3's facts meanwhile: home and the Environment.
    assert!(
        stream
            .topics()
            .iter()
            .all(|topic| *topic == home() || *topic == environment()),
        "{:?}",
        stream.topics()
    );
    stream.close();
}

#[test]
fn after_a_restart_the_old_stream_ends_and_a_new_one_hears_the_next_change() {
    // from test/seam1/11-events.test.ts
    let (fixture, daemon) = started();
    let old = open(&fixture);
    old.wait_for("ready", |event| event.event == "ready");
    daemon.stop(STOP_GRACE);
    let started = Instant::now();
    while !old.ended() {
        assert!(started.elapsed() < ARRIVAL, "the old stream did not end");
        std::thread::sleep(POLL);
    }
    old.close();
    let _daemon = fixture.daemon();
    let mut fresh = open(&fixture);
    let first = fresh.wait_for("a first event", |_| true);
    assert_eq!(first.event, "ready");
    fresh.mark();
    next(&fixture, ACME, "after the restart");
    fresh.expect_topics(&[effort(ACME), home()]);
    fresh.close();
}

/// Waits until `stream` ends, then asserts it named no topic of [`ACME`]
/// since the mark.
fn ends_before_acme(stream: Stream, what: &str) {
    let started = Instant::now();
    while !stream.ended() {
        assert!(
            started.elapsed() < ARRIVAL,
            "the stream did not end {what}: {:?}",
            stream.since_mark()
        );
        std::thread::sleep(POLL);
    }
    assert!(
        !stream.topics().contains(&effort(ACME)),
        "{:?}",
        stream.since_mark()
    );
    stream.close();
}

#[test]
fn a_revoked_devices_open_stream_ends_and_hears_no_more_changes() {
    // review S1.6 (story 82: exclude a lost phone)
    let (fixture, _daemon) = started();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    let revoked = fixture.run(&[
        "pair",
        "revoke",
        crate::support::device_key::FIXTURE_DEVICE_NAME,
    ]);
    assert_eq!(revoked.code, 0, "{revoked:?}");
    next(&fixture, ACME, "after the revoke");
    ends_before_acme(stream, "on the revoke");
}

#[test]
fn a_lapsed_devices_open_stream_ends_at_its_next_heartbeat() {
    // review S1.6: a session lapses 30 days after its last use
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    clock.advance_and_wake(&fixture, Duration::from_secs(30 * 24 * 60 * 60 + 1));
    next(&fixture, ACME, "after the lapse");
    ends_before_acme(stream, "on the lapse");
}

// --- Every state-file kind ------------------------------------------------------

/// One state-file kind: its name, a write of it, and the topics it names.
type Case<'a> = (&'a str, Box<dyn Fn() + 'a>, Vec<Value>);

#[test]
fn every_state_file_kind_names_its_topic() {
    // The watcher's table (store/src/watcher.rs; ownership decision O11).
    let (fixture, _daemon) = started();
    let instance = fixture.instance();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    let touch = |path: std::path::PathBuf| {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        let text = std::fs::read(&path).unwrap_or_else(|_| b"{}\n".to_vec());
        std::fs::write(&path, text).expect("the write");
    };
    let cases: Vec<Case<'_>> = vec![
        (
            "main's Status Record",
            Box::new(|| next(&fixture, ACME, "main writes")),
            vec![home(), effort(ACME)],
        ),
        (
            "an Orch's Status Record",
            Box::new(|| {
                status(
                    &fixture,
                    ACME,
                    "orch:alpha",
                    json!({ "verb": "group", "title": "Alpha" }),
                );
            }),
            vec![home(), effort(ACME)],
        ),
        (
            "a room Record",
            Box::new(|| touch(instance.room_journal(ACME, "04").expect("a path"))),
            vec![home(), effort(ACME), room(ACME, "04")],
        ),
        (
            "a room's Send log",
            Box::new(|| touch(instance.send_log(ACME, "04").expect("a path"))),
            vec![home(), effort(ACME), room(ACME, "04")],
        ),
        (
            "a room's staged items",
            Box::new(|| touch(instance.staged_items(ACME, "04").expect("a path"))),
            vec![staged(ACME, "04"), room(ACME, "04")],
        ),
        (
            "the ask log",
            Box::new(|| touch(instance.ask_log(ACME).expect("a path"))),
            vec![home(), effort(ACME)],
        ),
        (
            "the PR fact",
            Box::new(|| touch(instance.pr_fact(ACME).expect("a path"))),
            vec![home(), effort(ACME)],
        ),
        (
            "the settled fact",
            Box::new(|| touch(instance.settled_fact(ACME).expect("a path"))),
            vec![home(), effort(ACME)],
        ),
        (
            "the settled fact's former file",
            Box::new(|| touch(instance.former_settled_fact(ACME).expect("a path"))),
            vec![home(), effort(ACME)],
        ),
        (
            "the display state",
            Box::new(|| touch(instance.display_state())),
            vec![home()],
        ),
        (
            "the watch state",
            Box::new(|| touch(instance.watchdog_state())),
            vec![home()],
        ),
        (
            "the Harness result",
            Box::new(|| touch(instance.harness_result())),
            vec![environment()],
        ),
        (
            "the pairing sessions",
            Box::new(|| touch(instance.pairing_sessions())),
            vec![environment()],
        ),
        (
            "the push settings",
            Box::new(|| touch(instance.push_settings())),
            vec![environment()],
        ),
    ];
    for (what, write, wanted) in cases {
        eprintln!("the state file: {what}");
        up_to_sentinel(&fixture, &stream);
        stream.mark();
        write();
        stream.expect_topics(&wanted);
    }
    stream.close();
}

// --- The lazy compile -----------------------------------------------------------

#[test]
fn an_effort_is_compiled_only_while_a_browser_subscribes_to_it() {
    // RS-8; new in agent-flow (matt-board compiled every effort it watched).
    let (fixture, daemon) = started();
    let compiled = "events: compiled";

    // No subscriber: a journal change names the effort, and compiles nothing.
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    stream.mark();
    next(&fixture, ACME, "nobody watches");
    stream.expect_topics(&[effort(ACME)]);
    up_to_sentinel(&fixture, &stream);
    assert_eq!(lines(&daemon, compiled, ACME), 0, "{}", daemon.stderr());

    // The page opens the effort: it is compiled on subscribe, and the
    // effort's open calls the PR watch and the push acknowledgement.
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    assert_eq!(
        lines(&daemon, "why=\"subscribe\"", ACME),
        1,
        "{}",
        daemon.stderr()
    );
    assert_eq!(lines(&daemon, "hook=\"pr_watch::on_open\"", ACME), 1);
    assert_eq!(lines(&daemon, "hook=\"push::acknowledge\"", ACME), 1);

    // Subscribed: a change compiles it again (once per batch of file
    // events, and one append may reach the watcher as more than one).
    stream.mark();
    next(&fixture, ACME, "the page watches");
    stream.expect_topics(&[effort(ACME)]);
    up_to_sentinel(&fixture, &stream);
    assert!(
        lines(&daemon, "why=\"change\"", ACME) >= 1,
        "{}",
        daemon.stderr()
    );

    // The last subscriber leaves: the watchdog is asked (its stub answers
    // false), and the model is dropped.
    stream.close();
    daemon.wait_for("the drop", ARRIVAL, |d| {
        lines(d, "events: model dropped", ACME) == 1
    });
    let needs = daemon
        .stderr()
        .lines()
        .filter(|line| line.contains("hook=\"watchdog::needs_compile\"") && line.contains(ACME))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(needs.len(), 1, "{}", daemon.stderr());
    assert!(needs[0].contains("answer=false"), "{needs:?}");

    // Dropped: a change compiles nothing again.
    let before = lines(&daemon, compiled, ACME);
    let stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    next(&fixture, ACME, "nobody watches again");
    stream.expect_topics(&[effort(ACME)]);
    up_to_sentinel(&fixture, &stream);
    assert_eq!(
        lines(&daemon, compiled, ACME),
        before,
        "{}",
        daemon.stderr()
    );
    stream.close();
}

#[test]
fn an_open_with_no_stream_subscribes_nothing_and_the_open_after_ready_does() {
    let (fixture, daemon) = started();
    let at = fixture
        .http()
        .get(&format!("/api/efforts/{ACME}?at={}", clock::T0), &[]);
    assert_eq!(at.status, 200, "{at:?}");
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    // A moment's read is no open; the live read is, but nothing streams yet.
    assert_eq!(lines(&daemon, "hook=\"pr_watch::on_open\"", ACME), 1);
    let stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    assert_eq!(
        lines(&daemon, "events: compiled", ACME),
        0,
        "{}",
        daemon.stderr()
    );
    // On `ready` the page opens what it shows again: now it subscribes.
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    assert_eq!(
        lines(&daemon, "why=\"subscribe\"", ACME),
        1,
        "{}",
        daemon.stderr()
    );
    stream.close();
}

#[test]
fn a_room_read_subscribes_its_effort_and_is_no_open() {
    let (fixture, daemon) = started();
    let stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let read = fixture
        .http()
        .get(&format!("/api/efforts/{ACME}/rooms/04"), &[]);
    assert_eq!(read.status, 200, "{read:?}");
    assert_eq!(
        lines(&daemon, "why=\"subscribe\"", ACME),
        1,
        "{}",
        daemon.stderr()
    );
    assert_eq!(lines(&daemon, "hook=\"pr_watch::on_open\"", ACME), 0);
    assert_eq!(lines(&daemon, "hook=\"push::acknowledge\"", ACME), 0);
    stream.close();
    daemon.wait_for("the drop", ARRIVAL, |d| {
        lines(d, "events: model dropped", ACME) == 1
    });
}

#[test]
fn each_open_calls_each_hook_once_for_its_effort() {
    let (fixture, daemon) = started();
    for _ in 0..2 {
        let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
        assert_eq!(opened.status, 200, "{opened:?}");
    }
    assert_eq!(
        lines(&daemon, "hook=\"pr_watch::on_open\"", ACME),
        2,
        "{}",
        daemon.stderr()
    );
    assert_eq!(lines(&daemon, "hook=\"push::acknowledge\"", ACME), 2);
    assert_eq!(lines(&daemon, "hook=\"pr_watch::on_open\"", SENTINEL), 0);
}

// --- T3's facts -----------------------------------------------------------------

/// A fixture whose daemon's reach follows the fake T3's recorded shell, on
/// the test clock, with `acme` and the sentinel; its daemon, once the reach
/// answers and the watchdog has passed both efforts ([`first_passes`]).
fn reaching() -> (Fixture, Spawned) {
    reaching_with(&[], &[])
}

/// [`reaching`], with more of the test instance's environment, and with each
/// of `held` opened too, its main on `t-h<n>`: before the daemon starts, so
/// its start passes them, in id order, before the sentinel.
fn reaching_with(env: &[(&str, &str)], held: &[&str]) -> (Fixture, Spawned) {
    let mut builder = Fixture::builder()
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .with(clock::install)
        .env("AGENT_FLOW_LOG", "debug");
    for (name, value) in env {
        builder = builder.env(name, *value);
    }
    let fixture = builder.build();
    load_effort(&fixture, "acme.jsonl", ACME);
    open_sentinel(&fixture);
    for (n, id) in held.iter().enumerate() {
        open_bare(&fixture, id, &format!("t-h{n}"));
    }
    let daemon = fixture.daemon();
    daemon.wait_for("the reach's answer", ARRIVAL, |d| {
        d.stderr().contains("t3 reach answers")
    });
    first_passes(&daemon);
    (fixture, daemon)
}

#[test]
fn a_silent_reach_moves_the_environment_and_home() {
    // New in agent-flow (ADR 0030): the reach going silent is a T3 fact
    // every page shows.
    let (fixture, _daemon) = reaching();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    fixture.t3().stop_answering();
    stream.expect_topics(&[environment(), home()]);
    stream.close();
}

#[test]
fn a_thread_state_t3_pushes_reaches_an_open_effort_as_a_change() {
    // New in agent-flow (ADR 0030): main's thread starts waiting on a
    // permission prompt, so its held effort's model changes (ticket 51's
    // liveness reads it): the effort, its rooms and home.
    let (fixture, _daemon) = reaching();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    stream.mark();
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("permission-prompt", None),
        &[("id", json!("t-main"))],
    ));
    stream.expect_topics(&[effort(ACME), room(ACME, "04"), home()]);
    stream.close();
}

#[test]
fn a_thread_state_t3_pushes_changes_home_and_no_unmoved_effort() {
    // A pushed thread state no Record of `acme` names, the sentinel's
    // main's, moves the facts, so home changes; the held effort's model
    // does not, so it is not published. (A thread no effort names moves
    // nothing: ticket 43.)
    let (fixture, _daemon) = reaching();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    stream.mark();
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("permission-prompt", None),
        &[("id", json!("t-s"))],
    ));
    stream.expect_topics(&[home()]);
    up_to_sentinel(&fixture, &stream);
    assert!(
        !stream.topics().contains(&effort(ACME)),
        "{:?}",
        stream.topics()
    );
    stream.close();
}

// --- A change while an effort's first compile runs ----------------------------
//
// API-6: one change per topic that changed. A test instance's slow compile
// waits, after its read, for a named deadline on the test clock, so a change
// lands between a compile's read and its result.

/// How long a slowed compile takes on the test clock.
const SLOW: Duration = Duration::from_secs(1);

/// The test instance's environment that slows every compile by [`SLOW`].
const SLOWED: &[(&str, &str)] = &[("AGENT_FLOW_TEST_SLOW_COMPILE", "1000")];

/// Waits until `n` compiles of `what` for `acme` have read their sources
/// and wait on the clock.
fn slowed(daemon: &Spawned, what: &str, n: usize) {
    slowed_for(daemon, what, ACME, n);
}

/// Waits until `n` compiles of `what` naming `effort` (`""`: any effort)
/// have read their sources and wait on the clock.
fn slowed_for(daemon: &Spawned, what: &str, effort: &str, n: usize) {
    let what = format!("what=\"{what}\"");
    daemon.wait_for(&format!("{n} slowed {what} {effort}"), ARRIVAL, |d| {
        d.stderr()
            .lines()
            .filter(|line| {
                line.contains("events: slow compile")
                    && line.contains(&what)
                    && line.contains(effort)
            })
            .count()
            >= n
    });
}

/// How many times T3's facts moved for the events.
fn facts_moved(daemon: &Spawned) -> usize {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains("events: t3 facts moved"))
        .count()
}

/// Moves T3's facts: thread `thread` waits on a permission prompt. Waits
/// until the events have heard it.
fn move_facts(fixture: &Fixture, daemon: &Spawned, thread: &str) {
    let before = facts_moved(daemon);
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("permission-prompt", None),
        &[("id", json!(thread))],
    ));
    daemon.wait_for("the facts moving", ARRIVAL, |d| facts_moved(d) > before);
}

/// `path`, read on its own thread: it waits on the slowed compiles.
fn read_on_the_side(fixture: &Fixture, path: String) -> JoinHandle<HttpAnswer> {
    let http = fixture.http();
    std::thread::spawn(move || http.get(&path, &[]))
}

#[test]
fn a_change_while_the_held_model_first_compiles_reaches_the_page() {
    let (fixture, daemon) = started_with(SLOWED);
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    slowed(&daemon, "open", 1);
    clock.advance_and_wake(&fixture, SLOW);
    // The held model's first compile has read the journal: a change lands.
    slowed(&daemon, "held", 1);
    next(&fixture, ACME, "while the held model compiles");
    stream.expect_topics(&[effort(ACME), home()]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    clock.advance_and_wake(&fixture, SLOW);
    // It compiles again, and the model it holds is the changed one: its
    // effort and rooms go out.
    slowed(&daemon, "held", 2);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    stream.expect_topics(&[effort(ACME), room(ACME, "04")]);
    stream.close();
}

#[test]
fn a_change_while_the_open_reads_reaches_the_page() {
    let (fixture, daemon) = started_with(SLOWED);
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    // The open's own compile has read the journal: a change lands before
    // the effort is subscribed.
    slowed(&daemon, "open", 1);
    next(&fixture, ACME, "while the open reads");
    stream.expect_topics(&[effort(ACME), home()]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    assert!(
        !read.body["next"]
            .to_string()
            .contains("while the open reads"),
        "the open answered from its read, before the change: {:?}",
        read.body["next"]
    );
    stream.expect_topics(&[effort(ACME), room(ACME, "04")]);
    stream.close();
}

#[test]
fn a_change_while_a_room_page_reads_reaches_that_room() {
    let (fixture, daemon) = started_with(SLOWED);
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}/rooms/04"));
    slowed(&daemon, "room", 1);
    next(&fixture, ACME, "while the room reads");
    stream.expect_topics(&[effort(ACME), home()]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    stream.expect_topics(&[room(ACME, "04")]);
    stream.close();
}

#[test]
fn t3_facts_moving_while_the_held_model_first_compiles_compile_it_again() {
    // Every change kind marks a compile in flight: here T3's facts.
    let (fixture, daemon) = reaching_with(SLOWED, &[]);
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    slowed(&daemon, "open", 1);
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    stream.mark();
    move_facts(&fixture, &daemon, "t-main");
    stream.expect_topics(&[home()]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 2);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    daemon.wait_for("the second compile", ARRIVAL, |d| {
        lines(d, "why=\"subscribe\"", ACME) == 2
    });
    // The page read before the facts moved: it reads its effort again.
    stream.expect_topics(&[effort(ACME), room(ACME, "04")]);
    stream.close();
}

#[test]
fn another_efforts_change_while_the_open_reads_leaves_this_effort_alone() {
    // API-6: one change per topic that changed. The change is the
    // sentinel's: no compile of acme runs again, and acme is not published.
    let (fixture, daemon) = started_with(SLOWED);
    let clock: &TestClock = fixture.get();
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    // The reach's first facts and the watchdog's first writes touch every
    // effort when their batches run, which may be after `started_with` saw
    // them. The inbox runs its batches in order: once the sentinel's later
    // write is out, theirs ran, so none can land while acme is read.
    up_to_sentinel(&fixture, &stream);
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    slowed(&daemon, "open", 1);
    stream.mark();
    up_to_sentinel(&fixture, &stream);
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    up_to_sentinel(&fixture, &stream);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    up_to_sentinel(&fixture, &stream);
    assert!(
        !stream.topics().contains(&effort(ACME)),
        "{:?}",
        stream.topics()
    );
    assert_eq!(lines(&daemon, "why=\"subscribe\"", ACME), 1);
    stream.close();
}

/// Efforts held while a facts batch compiles each in turn, one slowed
/// compile apiece: the batch outlasts a read of `acme`.
const HELD: [&str; 3] = [
    "zz-held-a-2026-12-12",
    "zz-held-b-2026-12-12",
    "zz-held-c-2026-12-12",
];

#[test]
fn t3_facts_moving_while_the_open_reads_behind_a_running_batch_reach_the_page() {
    // The facts' own batch waits behind an earlier one, so the read is
    // touched when the facts move, not when their batch runs.
    let (fixture, daemon) = reaching_with(SLOWED, &HELD);
    let clock: &TestClock = fixture.get();
    let half = SLOW / 2;
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let reads: Vec<_> = HELD
        .iter()
        .map(|id| read_on_the_side(&fixture, format!("/api/efforts/{id}")))
        .collect();
    slowed_for(&daemon, "open", "zz-held", 3);
    clock.advance_and_wake(&fixture, SLOW);
    slowed_for(&daemon, "held", "zz-held", 3);
    clock.advance_and_wake(&fixture, SLOW);
    for read in reads {
        let read = read.join().expect("the read");
        assert_eq!(read.status, 200, "{read:?}");
    }

    // A first facts batch compiles the three held models in turn (t+0).
    move_facts(&fixture, &daemon, "t-h0");
    slowed_for(&daemon, "held", "zz-held", 4);
    clock.advance_and_wake(&fixture, half);
    // acme is read while it runs (t+S/2), and T3 moves again.
    stream.mark();
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    slowed(&daemon, "open", 1);
    move_facts(&fixture, &daemon, "t-main");
    clock.advance_and_wake(&fixture, half);
    slowed_for(&daemon, "held", "zz-held", 5);
    // acme's read ends (t+1.5S); its own compile reads the new facts.
    clock.advance_and_wake(&fixture, half);
    slowed(&daemon, "held", 1);
    clock.advance_and_wake(&fixture, half);
    slowed_for(&daemon, "held", "zz-held", 6);
    // acme's compile ends (t+2.5S) while the first batch still runs: the
    // second has not begun, and the page hears acme all the same.
    clock.advance_and_wake(&fixture, half);
    stream.expect_topics(&[effort(ACME)]);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    assert!(
        !stream.topics().contains(&home()),
        "the facts' batch ran first: {:?}",
        stream.topics()
    );
    stream.close();
}

#[test]
fn t3_facts_moving_while_a_file_batch_recompiles_still_reach_the_effort_s_rooms() {
    // A Facts batch tells a changed model by the models held when the facts
    // first moved (`facts_baseline`): a file batch that recompiled the held
    // effort with the new facts in between does not hide the change, so the
    // effort's rooms, which no ask-log write names, still go out.
    let (fixture, daemon) = reaching_with(SLOWED, &[]);
    let clock: &TestClock = fixture.get();
    let asks = fixture
        .instance()
        .ask_log(ACME)
        .expect("the ask log's path");
    std::fs::write(&asks, "").expect("an empty ask log");
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let read = read_on_the_side(&fixture, format!("/api/efforts/{ACME}"));
    slowed(&daemon, "open", 1);
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    up_to_sentinel(&fixture, &stream);
    stream.mark();

    // A file batch recompiles acme; while its compile runs, main's thread
    // starts waiting on a permission prompt.
    std::fs::OpenOptions::new()
        .append(true)
        .open(&asks)
        .and_then(|mut file| file.write_all(b"\n"))
        .expect("an append");
    slowed(&daemon, "held", 2);
    move_facts(&fixture, &daemon, "t-main");
    // Every slowed compile runs out, the file batch's (which compiles again
    // on the new facts) and the Facts batch's alike.
    let started = Instant::now();
    while !stream.topics().contains(&room(ACME, "04")) {
        assert!(
            started.elapsed() < ARRIVAL,
            "room 04 never went out; got {:?}",
            stream.topics()
        );
        clock.advance_and_wake(&fixture, SLOW);
        std::thread::sleep(POLL);
    }
    stream.expect_topics(&[effort(ACME), home()]);
    stream.close();
}

// --- A room read stays cheap (ticket 40) ------------------------------------------

/// A second effort, a hard stop of its main's waiting on Bernardo.
const OTHER: &str = "other-2026-12-12";

/// How many reads compiled `effort`, by the daemon's debug lines.
fn read_compiles(daemon: &Spawned, effort: &str) -> usize {
    lines(daemon, "events: read compiles", effort)
}

#[test]
fn a_room_read_compiles_its_own_effort_only_and_its_strip_counts_the_others() {
    // New in agent-flow (ticket 40): a room's read compiled every effort for
    // its "you are here" strip. Now it compiles its own effort only: the
    // strip counts the other efforts' items as the last home read kept them.
    // Before the daemon's first home read, the room's read reads home once.
    let fixture = Fixture::builder()
        .env("AGENT_FLOW_LOG", "debug")
        .with(clock::install)
        .build();
    load_effort(&fixture, "acme.jsonl", ACME);
    open_bare(&fixture, OTHER, "t-other");
    status(
        &fixture,
        OTHER,
        "main",
        json!({ "verb": "ask-open", "kind": "hard-stop", "card": {
            "title": "Stop?", "body": "Pick one.",
            "options": [{ "letter": "A", "text": "Yes" }, { "letter": "B", "text": "No" }] } }),
    );
    open_sentinel(&fixture);
    open_bare(&fixture, HELD[0], "t-h0");
    let daemon = fixture.daemon();
    let path = format!("/api/efforts/{ACME}/rooms/04");
    let first = fixture.http().get(&path, &[]);
    assert_eq!(first.status, 200, "{first:?}");
    for effort in [ACME, OTHER, SENTINEL, HELD[0]] {
        assert_eq!(
            read_compiles(&daemon, effort),
            usize::from(effort == ACME) + 1,
            "{}",
            daemon.stderr()
        );
    }
    let home = fixture.http().get("/api/home", &[]);
    assert_eq!(home.status, 200, "{home:?}");
    let room = fixture.http().get(&path, &[]);
    assert_eq!(room.status, 200, "{room:?}");
    assert_eq!(
        lines(&daemon, "why=\"room\"", ACME),
        2,
        "{}",
        daemon.stderr()
    );
    for effort in [OTHER, SENTINEL, HELD[0]] {
        assert_eq!(read_compiles(&daemon, effort), 2, "{}", daemon.stderr());
    }
    // Every item home shows but this room's own is in the strip's count.
    let items: Vec<String> = home.body["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .flat_map(|card| card["waiting"].as_array().cloned().unwrap_or_default())
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    assert!(
        items.iter().any(|id| id.starts_with(OTHER)),
        "the other effort waits on Bernardo: {items:?}"
    );
    let others = items
        .iter()
        .filter(|id| **id != format!("{ACME}/room/04"))
        .count();
    for read in [&first, &room] {
        assert_eq!(
            read.body["strip"]["attentionCount"],
            json!(others),
            "{}",
            read.body
        );
    }
}

#[test]
fn t3_facts_moving_while_a_held_effort_s_room_reads_publish_no_room_when_no_model_changed() {
    // New in agent-flow (ticket 40): a room read overtaken by T3's facts
    // republished its effort and every room of it, so a busy T3 kept the
    // page reading in a loop. The effort was held before the read: the
    // facts batch compiles it again and publishes it only when it changed.
    let (fixture, daemon) = reaching_with(SLOWED, &[]);
    let clock: &TestClock = fixture.get();
    // acme's main is on T3, idle: no Main down counts from the compile's
    // moment, so the clock moving changes nothing of acme's.
    let before = facts_moved(&daemon);
    fixture.t3().set_thread(&frames::with(
        frames::thread_row("synthetic-idle-status", None),
        &[("id", json!("t-main"))],
    ));
    daemon.wait_for("main on T3", ARRIVAL, |d| facts_moved(d) > before);
    let mut stream = open(&fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    up_to_sentinel(&fixture, &stream);
    let path = format!("/api/efforts/{ACME}/rooms/04");
    let read = read_on_the_side(&fixture, path.clone());
    slowed(&daemon, "room", 1);
    clock.advance_and_wake(&fixture, SLOW);
    slowed(&daemon, "held", 1);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    up_to_sentinel(&fixture, &stream);
    stream.mark();

    // acme is held. Its room is read again, and while it reads, a thread no
    // Record of acme names (the sentinel's main) moves T3's facts: acme's
    // model does not change.
    let read = read_on_the_side(&fixture, path);
    slowed(&daemon, "room", 2);
    move_facts(&fixture, &daemon, "t-s");
    slowed(&daemon, "held", 2);
    clock.advance_and_wake(&fixture, SLOW);
    let read = read.join().expect("the read");
    assert_eq!(read.status, 200, "{read:?}");
    stream.expect_topics(&[home()]);
    up_to_sentinel(&fixture, &stream);
    let topics = stream.topics();
    assert!(
        !topics.contains(&effort(ACME)) && !topics.contains(&room(ACME, "04")),
        "{topics:?}\n{}",
        daemon.stderr()
    );
    stream.close();
}

// --- Whose facts move (ticket 43) ---------------------------------------------
//
// T3's facts move only when a field some reader reads changes, of a thread
// some effort names, or of the shell-wide facts (the Projects, the
// connection). A thread of T3's that no effort names moves nothing.

/// How many shell views the reach folded.
fn folds(daemon: &Spawned) -> usize {
    daemon
        .stderr()
        .lines()
        .filter(|line| line.contains("t3 facts") && line.contains("synchronized="))
        .count()
}

/// Pushes `row` on T3's shell and waits until the reach folded it.
fn push_thread(fixture: &Fixture, daemon: &Spawned, row: &Value) {
    let before = folds(daemon);
    fixture.t3().set_thread(row);
    daemon.wait_for("the reach's fold", ARRIVAL, |d| folds(d) > before);
}

/// A thread no effort names, `t-foreign`, idle after a reply, with `items`
/// items and its last assistant message written at `at`.
fn foreign_row(items: u32, at: &str) -> Value {
    let mut row = frames::with(
        frames::thread_row("synthetic-assistant-reply", None),
        &[("id", json!("t-foreign")), ("itemCount", json!(items))],
    );
    row["latestVisibleMessage"]["updatedAt"] = json!(at);
    row["updatedAt"] = json!(at);
    row
}

/// `acme` opened by a page with a stream, its model held; the stream past
/// the sentinel.
fn acme_held(fixture: &Fixture) -> Stream {
    let stream = open(fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    let opened = fixture.http().get(&format!("/api/efforts/{ACME}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    up_to_sentinel(fixture, &stream);
    stream
}

#[test]
fn a_foreign_thread_s_item_count_and_last_reply_moving_publish_nothing_and_compile_nothing() {
    // New in agent-flow (ticket 43): every tool call in any T3 thread on
    // the machine moved T3's facts, recompiled every held model and
    // published home. A thread no effort names now moves nothing.
    let (fixture, daemon) = reaching();
    let mut stream = acme_held(&fixture);
    push_thread(
        &fixture,
        &daemon,
        &foreign_row(9, "2026-12-12T00:56:12.534Z"),
    );
    up_to_pass_of(&fixture, &daemon, PASSED[0]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    let moved = facts_moved(&daemon);
    let compiled = lines(&daemon, "events: compiled", ACME);
    let passed = lines(&daemon, "watchdog: passed", ACME);

    // The foreign thread works: a tool call, then a reply.
    push_thread(
        &fixture,
        &daemon,
        &foreign_row(10, "2026-12-12T00:56:12.534Z"),
    );
    push_thread(
        &fixture,
        &daemon,
        &foreign_row(12, "2026-12-12T00:57:30.000Z"),
    );
    up_to_sentinel(&fixture, &stream);

    // Only the sentinel's writes published: each batch of them names the
    // sentinel and home (a Status Record write does), and nothing else came.
    let topics = stream.topics();
    let count = |topic: &Value| topics.iter().filter(|t| *t == topic).count();
    assert!(
        topics
            .iter()
            .all(|t| *t == home() || *t == effort(SENTINEL))
            && count(&home()) == count(&effort(SENTINEL)),
        "{topics:?}\n{}",
        daemon.stderr()
    );
    assert_eq!(facts_moved(&daemon), moved, "{}", daemon.stderr());
    assert_eq!(
        lines(&daemon, "events: compiled", ACME),
        compiled,
        "{}",
        daemon.stderr()
    );
    up_to_pass_of(&fixture, &daemon, PASSED[1]);
    assert_eq!(
        lines(&daemon, "watchdog: passed", ACME),
        passed,
        "{}",
        daemon.stderr()
    );
    stream.close();
}

#[test]
fn a_named_thread_moving_passes_only_the_effort_that_names_it() {
    // New in agent-flow (ticket 43): any move of T3's facts passed every
    // effort. A move of the sentinel's main passes the sentinel; acme,
    // whose threads did not move, stops after a stat.
    let (fixture, daemon) = reaching();
    let mut stream = acme_held(&fixture);
    // T3's view holds a thread before the sentinel's main shows: the first
    // thread seen is a shell-wide fact (a thread never seen counts its
    // missing time from it), which passes every effort.
    push_thread(
        &fixture,
        &daemon,
        &foreign_row(9, "2026-12-12T00:56:12.534Z"),
    );
    up_to_pass_of(&fixture, &daemon, PASSED[0]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();
    let acme = lines(&daemon, "watchdog: passed", ACME);
    let sentinel = lines(&daemon, "watchdog: passed", SENTINEL);

    fixture.t3().set_thread(&frames::with(
        frames::thread_row("permission-prompt", None),
        &[("id", json!("t-s"))],
    ));
    stream.expect_topics(&[home()]);
    daemon.wait_for("the sentinel's pass", ARRIVAL, |d| {
        lines(d, "watchdog: passed", SENTINEL) > sentinel
    });
    up_to_sentinel(&fixture, &stream);
    up_to_pass_of(&fixture, &daemon, PASSED[1]);
    assert_eq!(
        lines(&daemon, "watchdog: passed", ACME),
        acme,
        "{}",
        daemon.stderr()
    );
    stream.close();
}

#[test]
fn a_lane_s_thread_moving_still_publishes_its_effort() {
    // Ticket 43: a thread an effort names moves its facts as before, a lane
    // attached after the daemon started included.
    let (fixture, _daemon) = reaching();
    let mut stream = acme_held(&fixture);
    status(
        &fixture,
        ACME,
        "main",
        json!({
            "verb": "ticket", "path": "/home/b/acme/.scratch/e/build-issues/01-t.md",
            "id": "build:01", "title": "Ticket 1", "type": null, "blockers": [], "owns": ["src/1.rs"]
        }),
    );
    status(
        &fixture,
        ACME,
        "main",
        json!({
            "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
            "thread": "t-lane-1", "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "brief": "/home/b/acme/.scratch/e/LANE-01-BRIEF.md",
            "worktree": "/home/b/acme/.worktrees/01", "branch": "feat/01", "base": "main"
        }),
    );
    stream.expect_topics(&[effort(ACME)]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();

    fixture.t3().set_thread(&frames::with(
        frames::thread_row("permission-prompt", None),
        &[("id", json!("t-lane-1"))],
    ));
    stream.expect_topics(&[effort(ACME), home()]);
    stream.close();
}

#[test]
fn a_project_rename_still_publishes_home() {
    // Ticket 43: the Projects are shell-wide facts every effort's name reads.
    let (fixture, _daemon) = reaching();
    let mut stream = acme_held(&fixture);
    let row = crate::fake_t3::project_row("p-acme", "/home/b/acme");
    fixture.t3().set_project(&row);
    stream.expect_topics(&[home()]);
    up_to_sentinel(&fixture, &stream);
    stream.mark();

    fixture
        .t3()
        .set_project(&frames::with(row, &[("title", json!("Acme renamed"))]));
    stream.expect_topics(&[home()]);
    stream.close();
}

// --- What moved is all that compiles (ticket 53) --------------------------------
//
// While a stream is open, a reader shows an effort again from what an earlier
// read compiled, as long as nothing that compile read changed. Neither an
// alarm, an attention row nor a state word may come later for it, the ones
// time alone raises included.

/// A board whose daemon logs the event stream's compiles too, its daemon not
/// started.
fn logging_board() -> Board {
    Board::new_with(1, |setup: &mut Setup<'_>| {
        setup.env(agent_flow_daemon::LOG_VAR, "info,agent_flow_daemon=debug");
    })
}

/// `effort` opened on `board`, its main idle, with a lane at work
/// ([`put_to_work`]).
fn working_effort(board: &Board, effort: &str, main: &str) {
    board.show(main, IDLE);
    board.open(effort, main);
    put_to_work(board, effort, main);
}

/// Gives `effort` one build ticket with a lane at work on its own thread,
/// `<main>-lane`.
fn put_to_work(board: &Board, effort: &str, main: &str) {
    let lane = format!("{main}-lane");
    board.show(&lane, TURN);
    let agent = json!({ "provider": "anthropic", "model": "claude-opus-5-5" });
    board.write(
        effort,
        "main",
        json!({
            "verb": "ticket", "path": format!("/home/b/{effort}/.scratch/e/build-issues/01-t.md"),
            "id": "build:01", "title": "Ticket 1", "type": null, "blockers": [], "owns": ["src/1.rs"]
        }),
    );
    board.write(
        effort,
        "main",
        json!({
            "verb": "attach", "name": "Lane-01", "role": "lane", "ticket": "build:01",
            "thread": lane, "agent": agent, "harness": "claude-t3",
            "brief": "/home/b/LANE-01-BRIEF.md", "worktree": "/home/b/wt/01",
            "branch": "feat/01", "base": "main"
        }),
    );
    board.write(
        effort,
        "main",
        json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
    );
}

/// `thread` as T3 pushes it after a tool call: in a turn, with `items` items.
fn tool_call(board: &Board, thread: &str, items: u32) {
    board.fixture.t3().set_thread(&frames::with(
        frames::thread_row(TURN, None),
        &[("id", json!(thread)), ("itemCount", json!(items))],
    ));
}

#[test]
fn a_lane_s_thread_moving_compiles_no_model_of_another_effort() {
    // Each facts batch compiled every held model again, and each home read
    // every effort, whoever's thread moved.
    let mut board = logging_board();
    board.start();
    board.advance(GRACE);
    let (x, y) = ("x-2026-12-13", "y-2026-12-13");
    board.after(x, "main=idle", || working_effort(&board, x, "t-x"));
    board.after(y, "main=idle", || working_effort(&board, y, "t-y"));
    board.barrier();
    let mut stream = open(&board.fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    board.model(y);
    board.home();
    // The passes above wrote the watchdog's kept state, which touches every
    // effort held: past that write, only what x does can publish y.
    stream.mark();
    board.barrier();
    stream.expect_topics(&[effort(BARRIER)]);
    stream.mark();
    let compiles = |effort: &str| {
        lines(board.daemon(), "events: compiled", effort)
            + lines(board.daemon(), "events: read compiles", effort)
    };
    let of_y = compiles(y);
    // Moves x's lane as `act` does, then reads what the page does on it.
    let page = |act: &dyn Fn()| {
        let homes = || stream.topics().iter().filter(|t| **t == home()).count();
        let before = homes();
        board.after(x, "main=idle", act);
        let started = Instant::now();
        while homes() == before {
            assert!(started.elapsed() < ARRIVAL, "home was not published");
            std::thread::sleep(POLL);
        }
        let read = compiles(x);
        board.home();
        board.model(y);
        compiles(x) - read
    };

    // A tool call is no part of a model: the page reads what stands.
    for items in 1..=3 {
        let compiled = page(&|| tool_call(&board, "t-x-lane", 100 + items));
        assert_eq!(compiled, 0, "{}", board.daemon().stderr());
    }
    assert!(
        !stream.topics().contains(&effort(y)),
        "{:?}",
        stream.topics()
    );
    // Its state is: x is compiled, and only x.
    let compiled = page(&|| board.show("t-x-lane", IDLE));
    assert_eq!(compiled, 1, "{}", board.daemon().stderr());
    let log = board.daemon().stderr();
    assert_eq!(compiles(y), of_y, "{log}");

    // y's own lane's thread changes state: it is compiled again.
    board.show("t-y-lane", IDLE);
    board
        .daemon()
        .wait_for("y's compile", ARRIVAL, |_| compiles(y) > of_y);
    stream.close();
}

/// Every page of `board` a reader shows from what an earlier read compiled:
/// home, then each of `efforts`' model.
fn pages(board: &Board, efforts: &[&str]) -> Vec<Value> {
    let models = efforts.iter().map(|effort| board.model(effort));
    std::iter::once(board.home()).chain(models).collect()
}

/// Reads [`pages`] with `stream` open since an earlier read, then with it
/// closed, when nothing is kept and every effort compiles: the two are the
/// same, whatever moved or whatever time passed since. Returns the first with
/// a new stream, every page read and kept under it, and how many compiles
/// the first took.
fn same_as_compiled_now(
    board: &Board,
    stream: Stream,
    efforts: &[&str],
) -> (Vec<Value>, usize, Stream) {
    let compiles = || lines(board.daemon(), "events: read compiles", "");
    let before = compiles();
    let kept = pages(board, efforts);
    let took = compiles() - before;
    let dropped = lines(board.daemon(), "events: model dropped", "");
    stream.close();
    board.daemon().wait_for("the models' drop", ARRIVAL, |d| {
        lines(d, "events: model dropped", "") >= dropped + efforts.len()
    });
    let before = compiles();
    let fresh = pages(board, efforts);
    assert!(compiles() - before >= efforts.len(), "nothing was kept");
    assert_eq!(kept, fresh);
    let stream = open(&board.fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    pages(board, efforts);
    (kept, took, stream)
}

/// The card of `effort` on `home`.
fn card<'a>(home: &'a Value, effort: &str) -> &'a Value {
    home["efforts"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|card| card["effort"] == effort)
        .unwrap_or_else(|| panic!("no card of {effort}: {home}"))
}

/// The kinds of the items that wait on Bernardo on a card.
fn waits(card: &Value) -> Vec<&str> {
    card["waiting"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["subject"]["kind"].as_str())
        .collect()
}

#[test]
fn a_kept_row_shows_an_alarm_time_alone_raises_when_a_compile_would() {
    let minute = Duration::from_secs(60);
    let mut board = logging_board();
    board.start();
    // Main down from before the grace ends, the row kept meanwhile.
    let (down, late, busy) = ("down-2026-12-13", "late-2026-12-13", "busy-2026-12-13");
    let quiet = "quiet-2026-12-13";
    let efforts = [down, late, busy, quiet];
    board.after(down, "main=down", || board.open(down, "t-never-shown"));
    board.after(late, "main=idle", || {
        board.show("t-late", IDLE);
        board.open(late, "t-late");
    });
    board.after(busy, "main=idle", || working_effort(&board, busy, "t-busy"));
    board.after(quiet, "main=idle", || {
        board.show("t-quiet", IDLE);
        board.open(quiet, "t-quiet");
        board.write(
            quiet,
            "main",
            json!({ "verb": "ticket", "path": "/home/b/issues/01.md", "id": "decision:01",
                "title": "Which?", "type": null, "blockers": [] }),
        );
    });
    board.barrier();
    let stream = open(&board.fixture);
    stream.wait_for("ready", |event| event.event == "ready");
    pages(&board, &efforts);
    let (read, took, stream) = same_as_compiled_now(&board, stream, &efforts);
    assert_eq!(took, 0, "every page from what was kept");
    assert_eq!(card(&read[0], down)["mainLive"], false);
    assert!(
        read[1]["alarm"].is_null(),
        "in the grace: {}",
        read[1]["alarm"]
    );

    // The grace ends, and nothing else happens: Main down stands.
    board.advance(GRACE);
    let (read, _, stream) = same_as_compiled_now(&board, stream, &efforts);
    assert_eq!(
        read[1]["alarm"]["kind"], "main-down",
        "{}",
        read[1]["alarm"]
    );
    assert_eq!(waits(card(&read[0], down)), ["down"]);
    assert_eq!(read[0]["efforts"][0]["effort"], down, "it leads home");

    // A ticket asks, main is rung and takes no turn: Drill late, by the clock
    // alone, while another effort's lane works. Main is in a turn while the
    // ticket is written, so one ring is for the row it ends with.
    board.after(late, "main=busy", || board.show("t-late", TURN));
    let state = json!({ "verb": "state", "ticket": "build:01", "state": "blocked" });
    board.after(late, "main=busy asking=1", || {
        put_to_work(&board, late, "t-late");
        board.show("t-late-lane", IDLE);
        board.write(late, "main", state);
    });
    board.barrier();
    let rung = board.now();
    board.after(late, "rung=1", || board.show("t-late", IDLE));
    let (_, _, mut stream) = same_as_compiled_now(&board, stream, &efforts);
    for step in 1..=4 {
        board.advance(minute);
        board.after(busy, "main=idle", || {
            tool_call(&board, "t-busy-lane", 100 + step)
        });
        let (read, _, next) = same_as_compiled_now(&board, stream, &efforts);
        assert!(
            read[2]["alarm"].is_null(),
            "{step} min: {}",
            read[2]["alarm"]
        );
        stream = next;
    }
    board.advance(minute);
    let (read, _, stream) = same_as_compiled_now(&board, stream, &efforts);
    let alarm = &read[2]["alarm"];
    assert_eq!(
        alarm["kind"],
        "drill-late",
        "{alarm}; the daemon: {}",
        board.daemon().stderr()
    );
    assert_eq!(alarm["since"], rung + 5 * 60_000);
    assert_eq!(waits(card(&read[0], late)), ["late"]);

    // Nothing is written to an effort for hours: the ETA of its kept row,
    // worked out at each read, says so.
    let eta = |home: &Value| card(home, quiet)["eta"]["text"].to_string();
    assert!(!eta(&read[0]).contains("parked"), "{}", eta(&read[0]));
    board.advance(minute * 60 * 4);
    let (read, _, stream) = same_as_compiled_now(&board, stream, &efforts);
    assert!(
        eta(&read[0]).contains("parked: nothing written for 4h"),
        "{}",
        eta(&read[0])
    );
    stream.close();
}

#[test]
fn a_lane_moving_still_has_the_watchdog_look_at_every_effort() {
    // The watchdog looks at every watched effort when a named thread moves.
    // One whose own threads did not move is passed when a file of it did,
    // though no topic said so (the kernel may drop a file event), and an
    // alarm due by the clock comes at its time, whoever's threads move.
    let mut board = logging_board();
    board.start();
    board.advance(GRACE);
    let (x, y) = ("x-2026-12-13", "y-2026-12-13");
    board.after(x, "main=idle", || working_effort(&board, x, "t-x"));
    board.after(y, "main=idle", || {
        board.show("t-y", IDLE);
        board.open(y, "t-y");
    });
    board.barrier();
    let before = board.mark(y);
    board.after(x, "main=idle", || tool_call(&board, "t-x-lane", 101));
    board.barrier();
    assert_eq!(board.mark(y), before, "nothing of it moved");

    // A file the watcher names no topic for.
    let folder = board.fixture.instance().effort_dir(y).expect("its folder");
    std::fs::write(folder.join("unwatched"), "x").expect("the file");
    board.barrier();
    assert_eq!(board.mark(y), before, "no topic named it");
    tool_call(&board, "t-x-lane", 102);
    board.next_pass(y, before, "main=idle");

    // Main down, and in a third effort an Orch T3 never showed, whose row
    // asks for a new one once its spawn grace passes: both by the clock.
    let z = "z-2026-12-13";
    board.after(z, "main=idle", || {
        board.show("t-z", IDLE);
        board.open(z, "t-z");
        board.write(
            z,
            "main",
            json!({ "verb": "ticket", "path": "/home/b/issues/01.md", "id": "build:01",
                "title": "Ticket 1", "type": null, "blockers": [], "owns": ["src/1.rs"] }),
        );
        board.write(
            z,
            "main",
            json!({ "verb": "delegate", "ticket": "build:01", "orch": "orch-z" }),
        );
        board.write(
            z,
            "main",
            json!({ "verb": "attach", "name": "orch-z", "role": "orch", "ticket": "build:01",
                "thread": "t-z-orch", "harness": "claude-t3", "brief": "/home/b/ORCH-Z.md",
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" } }),
        );
    });
    board.barrier();
    let down = board.now();
    board.after(y, "main=down", || board.archive("t-y"));
    for step in 1..=2 {
        board.at(down + step * 60_000);
        let items = 200 + u32::try_from(step).expect("a count");
        board.after(x, "main=idle", || tool_call(&board, "t-x-lane", items));
        assert!(board.model(y)["alarm"].is_null(), "{step} min");
        let rung = lines(board.daemon(), "ring dispatched", z);
        assert_eq!(rung, usize::from(step == 2), "{step} min: the Orch's row");
    }
    board.at(down + 3 * 60_000);
    let alarm = board.model(y)["alarm"].clone();
    assert_eq!(alarm["kind"], "main-down", "{alarm}");
    assert_eq!(alarm["since"], down + 3 * 60_000);
}

#[test]
fn a_read_that_never_returns_holds_no_alarm_up() {
    // One compile runs at a time, but what an alarm waits for waits for its
    // turn no longer than `events::TURN_WAIT`: here `home` reads a Settled
    // effort, which the watchdog never does, whose room's Record is a pipe
    // nobody writes to.
    let mut board = logging_board();
    board.start();
    board.advance(GRACE);
    let (y, stuck) = ("y-2026-12-13", "stuck-2026-12-13");
    board.after(y, "main=idle", || {
        board.show("t-y", IDLE);
        board.open(y, "t-y");
    });
    let instance = board.fixture.instance();
    board.after(stuck, "main=down", || board.open(stuck, "t-stuck"));
    let settled = instance.settled_fact(stuck).expect("its path");
    std::fs::write(
        settled,
        json!({ "settled": { "at": board.now() } }).to_string(),
    )
    .expect("the settled fact");
    board.barrier();
    let pipe = instance.room_journal(stuck, "04").expect("its path");
    std::fs::create_dir_all(pipe.parent().expect("the room")).expect("the room");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo runs").success());
    let home = read_on_the_side(&board.fixture, "/api/home".to_owned());
    // Whoever opens the pipe to write finds the daemon reading it.
    let writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&pipe)
        .expect("the daemon reads the pipe");

    let down = board.now();
    board.after(y, "main=down", || board.archive("t-y"));
    board.at(down + 3 * 60_000);
    let raised = board.passes(y).pop().expect("a pass");
    assert!(raised.contains("alarm=main-down"), "{raised}");
    assert!(!home.is_finished(), "home still reads");
    drop(writer);
    assert_eq!(home.join().expect("home").status, 200);
}
