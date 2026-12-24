//! The fake T3 (RCH-7): a WebSocket server on loopback that replays frames
//! recorded from a real T3 0.1.15 (`crates/t3/fixtures/t3-0.1.15/`), and
//! records every frame it receives for tests to assert.
//!
//! **The tape.** The fake is started with scenes, whose frames join into one
//! tape it plays in order:
//! - an `in` frame (T3's) is sent to the client, its `requestId` rewritten to
//!   the id the client used; a frame of a stream the client never opened is
//!   skipped;
//! - an `out` Request (the recorded client's) waits for the client's own
//!   Request with the same `tag`, and binds the recorded id to the client's;
//!   an `out` Interrupt waits for the client's Interrupt of that stream.
//!
//! **Acks.** T3 holds a stream's next chunk until the client acks the last
//! one, so after each Chunk the tape waits for the client's
//! `{"_tag":"Ack","requestId"}` (the recordings hold no Acks). A client
//! `{"_tag":"Ping"}` gets a `{"_tag":"Pong"}`; a client Pong is recorded and
//! ignored.
//!
//! One client at a time; a client that reconnects resumes the tape with new
//! ids.
//!
//! **The scripting API** (frozen by ticket 50, ownership decision C12; a
//! later ticket only calls it, and a missing control is a QUESTION to main):
//! - [`FakeT3::stop_answering`] and [`FakeT3::answer_again`]: T3 down. The
//!   client's socket is dropped and every new connection is closed before
//!   its handshake, until T3 answers again (Main down, ADR 0030).
//! - [`FakeT3::drop_client`]: the client's socket drops once; the next
//!   connection is answered and resumes the tape (reconnect and resync).
//! - [`FakeT3::set_thread`], [`FakeT3::set_archived_thread`] and
//!   [`FakeT3::remove_thread`]: a thread's state, pushed on the client's
//!   shell stream as `thread.updated` (active or archived) or
//!   `thread.removed`. A thread row comes from a recorded scene through
//!   `support/frames.rs` (`frames::thread_row`), changed as a test needs.
//!   Pushed before the client subscribed, it is held until the client's
//!   `subscribeShell` arrives, then sent at once, ahead of the shell's
//!   recorded snapshot, which replaces the whole shell and so drops it: a
//!   test that needs a thread on the shell pushes it once the reach has
//!   answered.
//! - [`FakeT3::set_project`] and [`FakeT3::remove_project`] (ticket 15,
//!   ADR 0043): a project's row, pushed on the client's shell stream as
//!   `project.updated` (added or changed: its title, its explicit icon) or
//!   `project.removed`, as the thread controls push threads. A row comes
//!   from [`project_row`], changed as a test needs (`frames::with`). The
//!   shell's five projects, one of each Project mark (an image, a Lucide
//!   icon, an emoji, a monogram, none), are the synthetic scene
//!   `synthetic-projects`, played after `shell-subscribe`.
//! - [`FakeT3::replay`]: a frame file's frames join the end of the tape
//!   (`frames::load`).
//! - [`FakeT3::script_verify`]: from then on the fake answers create,
//!   dispatch, read and archive itself, as a verification run needs
//!   ([`Verify`]): `projects.mutate` and `launchThread` succeed with the
//!   client's own ids, a launched thread shows on the shell, every
//!   `dispatchCommand` succeeds (unless [`FakeT3::refuse_dispatches`] has
//!   it refused with T3's recorded failure), and `getThreadProjection` of a launched
//!   thread returns its user messages (the launch's first message, then
//!   each dispatched text), then the scripted replies as the model's, and
//!   the scripted children as its subagents' threads. A thread it never
//!   launched is T3's recorded "no such thread" failure.
//! - [`FakeT3::hold_dispatches`] (ticket 55): with a verify outcome
//!   scripted, a `dispatchCommand` to a held thread waits unanswered until
//!   it is released, while every other request is answered.
//! - [`FakeT3::environment`] (ticket 51): the fake answers T3's
//!   unauthenticated `GET /.well-known/t3/environment` with this Environment
//!   id (a 404 until it is set), on the same port, between WebSocket clients.
//!   A descriptor GET counts as a connection; while T3 does not answer it is
//!   closed like any other.
//! - [`FakeT3::hold_project`] (ticket 108, granted by main): with a verify
//!   outcome scripted, T3 holds a project at a workspace root that the
//!   client's shell never showed. A `project.create` there is refused as T3
//!   0.1.15 and later refuse it (a `ProjectMutationError` whose cause is the
//!   `ProjectConflictError`), and a second `subscribeShell` on the same
//!   connection (a re-read) is answered with T3's whole shell: a snapshot
//!   of the held projects ([`whole_snapshot`]), then the marker.
//! - [`FakeT3::set_asset`] (ticket 25, ADR 0043): the icon T3 finds in a
//!   Project's workspace root. The fake always answers `assets.createUrl`
//!   on the resource `project-favicon` itself, from the synthetic scenes
//!   `synthetic-asset-url` (an icon: `/api/assets/<token>/v<hash>-<name>`)
//!   and `synthetic-asset-missing` (none: T3's missing marker), and serves
//!   `GET /api/assets/<token>/<name>` on the same port, between WebSocket
//!   clients: the bytes, a 500, or no answer for [`ASSET_HANG`].
//!   [`FakeT3::asset_gets`] lists each GET it took.
//!   [`FakeT3::refuse_asset`] (ticket 35) makes `assets.createUrl` fail
//!   for a root, as T3 refuses one it cannot normalise. Atlas's root holds
//!   [`ATLAS_ICON`] from the start; every other root holds none.
//! - [`FakeT3::set_platform_machine`] and [`FakeT3::set_environment_icon`]
//!   (ticket 27, ADR 0050): the Machine kind of T3's machine. The fake
//!   always answers `subscribeServerConfig` itself with a `snapshot` from
//!   the synthetic scene `synthetic-server-config`, carrying the platform's
//!   machine T3 detected and the Icon set in its Settings as they are now
//!   (neither, from the start). The Settings icon is also pushed on the
//!   open config stream as `settingsUpdated` (`synthetic-settings-updated`)
//!   when it changes, as T3 pushes a Settings change; the platform's
//!   machine is T3's from its start, so a change shows at the next
//!   connection's snapshot.
//! - [`FakeT3::set_scratch_root`] (ticket 39): T3's scratch root, the
//!   `scratchWorkspaceRoot` of its `ServerConfig`, by which T3 tells its
//!   scratch "No project" Project apart (a Project whose workspace root
//!   resolves to it). None from the start, as an older T3 sends; setting it
//!   pushes a whole config `snapshot` on the open config stream, as T3 does
//!   once its scratch root resolves, and every later snapshot carries it.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::{Message, WebSocket};

use crate::fixture::{ARRIVAL, POLL};

/// The recorded frames of T3 0.1.15.
pub fn frames_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../t3/fixtures/t3-0.1.15")
}

/// Who sent a recorded frame: the recorded client (`out`) or T3 (`in`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Out,
    In,
}

/// One scene's frames, in order, from `<frames_dir>/<name>.jsonl`.
pub fn scene(name: &str) -> Vec<(Dir, Value)> {
    let path = frames_dir().join(format!("{name}.jsonl"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("scene {}: {err}", path.display()));
    parse_frames(&text, name)
}

/// Frames in the recorded format, one `{"dir","frame"}` row per line.
pub fn parse_frames(text: &str, name: &str) -> Vec<(Dir, Value)> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut row: Value = serde_json::from_str(line).expect("a recorded frame is JSON");
            let dir = match row["dir"].as_str() {
                Some("out") => Dir::Out,
                Some("in") => Dir::In,
                other => panic!("scene {name}: a frame's dir is {other:?}"),
            };
            (dir, row["frame"].take())
        })
        .collect()
}

/// What a client's opening handshake carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    /// The request's path and query, `/ws?orchestrationProtocol=2`.
    pub path: String,
    /// The `Authorization` header, when sent.
    pub authorization: Option<String>,
}

/// A verification run's outcome, for [`FakeT3::script_verify`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verify {
    /// The model's replies in every thread the fake launches, in order,
    /// after the thread's user messages.
    pub replies: Vec<String>,
    /// Thread ids each launched thread shows as its subagents' threads.
    pub children: Vec<String>,
}

/// An icon T3 finds in a Project's workspace root ([`FakeT3::set_asset`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// The file's own name (`favicon.png`).
    pub name: String,
    /// The hash T3 puts in the URL's file name, `v<hash>-<name>`: the
    /// bytes' sha256 hex in T3, any 64 hex digits here.
    pub hash: String,
    /// The bytes.
    pub bytes: Vec<u8>,
    /// How `GET /api/assets/…` answers.
    pub serve: Serve,
}

/// How the fake answers an asset's GET.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Serve {
    /// 200 with the bytes.
    Bytes,
    /// 500, as T3 answers a file it cannot read.
    Fail,
    /// No answer for [`ASSET_HANG`], then the connection closes.
    Hang,
}

impl Asset {
    /// An icon served whole.
    pub fn new(name: &str, hash: &str, bytes: &[u8]) -> Asset {
        Asset {
            name: name.to_owned(),
            hash: hash.to_owned(),
            bytes: bytes.to_vec(),
            serve: Serve::Bytes,
        }
    }

    /// The same icon, answered as `serve` says.
    pub fn served(mut self, serve: Serve) -> Asset {
        self.serve = serve;
        self
    }
}

/// One `GET /api/assets/…` the fake took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetGet {
    /// The request's path.
    pub path: String,
    /// Its `Authorization` header, when sent.
    pub authorization: Option<String>,
}

/// How long an asset GET scripted to hang waits before it closes: past
/// the daemon's outbound timeout (10 s).
pub const ASSET_HANG: Duration = Duration::from_secs(20);

/// `synthetic-projects`' Atlas: no explicit icon, and an image T3 finds in
/// its root.
pub const ATLAS_ROOT: &str = "/srv/t3-fixture/atlas";

/// The first bytes of a PNG, then a body: the icon Atlas's root holds.
pub const PNG_ICON: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR atlas favicon";

/// Atlas's icon's hash, in T3's form (64 hex digits; invented, not the
/// bytes' sha256).
pub const ATLAS_HASH: &str = "3f1d7c0a9b8e6f5d4c3b2a1908f7e6d5c4b3a29180f7e6d5c4b3a2918f7e6d5c";

/// The icon Atlas's root holds from the start.
pub fn atlas_icon() -> Asset {
    Asset::new("favicon.png", ATLAS_HASH, PNG_ICON)
}

#[derive(Debug, Default)]
struct Shared {
    received: Vec<Value>,
    sent: Vec<Value>,
    handshakes: Vec<Handshake>,
    connections: Vec<Instant>,
    tape: Vec<(Dir, Value)>,
    answering: bool,
    drop_client: bool,
    /// Shell items waiting to be pushed on the client's shell stream.
    pushes: VecDeque<Value>,
    verify: Option<Verify>,
    /// Whether the responder refuses every `dispatchCommand`, with T3's
    /// recorded failure ([`FakeT3::refuse_dispatches`]).
    refuse_dispatches: bool,
    /// Threads whose `dispatchCommand` the responder holds unanswered
    /// ([`FakeT3::hold_dispatches`], ticket 55).
    held: BTreeSet<String>,
    /// The Environment id the descriptor GET answers ([`FakeT3::environment`]).
    environment: Option<String>,
    /// Threads the verify responder launched: their user messages, in order.
    launched: BTreeMap<String, Vec<String>>,
    /// Projects T3 holds that the client's shell never showed: workspace
    /// root to project id ([`FakeT3::hold_project`], ticket 108).
    projects: BTreeMap<String, String>,
    /// The icon T3 finds in each workspace root ([`FakeT3::set_asset`]).
    assets: BTreeMap<String, Asset>,
    /// The workspace roots whose `assets.createUrl` T3 refuses
    /// ([`FakeT3::refuse_asset`]).
    refused_assets: BTreeSet<String>,
    /// Each token `assets.createUrl` minted, and the root it names.
    tokens: BTreeMap<String, String>,
    /// Each `GET /api/assets/…` taken, in order.
    asset_gets: Vec<AssetGet>,
    /// The machine T3 detected for its platform ([`FakeT3::set_platform_machine`]).
    platform_machine: Option<String>,
    /// The Icon set in T3's Settings ([`FakeT3::set_environment_icon`]).
    environment_icon: Option<String>,
    /// T3's scratch root ([`FakeT3::set_scratch_root`]).
    scratch_root: Option<String>,
    /// Config items waiting to be pushed on the client's config stream.
    config_pushes: VecDeque<Value>,
    sequence: u64,
}

impl Shared {
    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        900_000 + self.sequence
    }
}

/// A running fake T3. Stops when dropped.
#[derive(Debug)]
pub struct FakeT3 {
    addr: SocketAddr,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeT3 {
    /// Starts a fake T3 on a free loopback port, its tape these scenes in order.
    pub fn start(scenes: &[&str]) -> FakeT3 {
        let tape: Vec<(Dir, Value)> = scenes.iter().flat_map(|name| scene(name)).collect();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port for the fake T3");
        listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");
        let addr = listener.local_addr().expect("the fake T3's address");
        let shared = Arc::new(Mutex::new(Shared {
            tape,
            answering: true,
            assets: BTreeMap::from([(ATLAS_ROOT.to_owned(), atlas_icon())]),
            ..Shared::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop) = (shared.clone(), stop.clone());
            std::thread::spawn(move || serve(&listener, &shared, &stop))
        };
        FakeT3 {
            addr,
            shared,
            stop,
            thread: Some(thread),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("the fake T3's state")
    }

    /// The address a test instance's config names as `t3_address`.
    pub fn url(&self) -> String {
        format!("ws://{}/ws", self.addr)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Every frame received from clients, in order, Acks and Pings included.
    pub fn received(&self) -> Vec<Value> {
        self.lock().received.clone()
    }

    /// The received frames whose `_tag` is `Request`.
    pub fn requests(&self) -> Vec<Value> {
        self.received()
            .into_iter()
            .filter(|frame| frame["_tag"] == "Request")
            .collect()
    }

    /// The received Requests of one RPC method (`tag`), in order.
    pub fn requests_of(&self, tag: &str) -> Vec<Value> {
        self.requests()
            .into_iter()
            .filter(|frame| frame["tag"] == tag)
            .collect()
    }

    /// Every frame sent to clients, in order, ids as the client saw them.
    pub fn sent(&self) -> Vec<Value> {
        self.lock().sent.clone()
    }

    /// Every client's opening handshake, in order.
    pub fn handshakes(&self) -> Vec<Handshake> {
        self.lock().handshakes.clone()
    }

    /// When each connection reached the fake, answered or not, in order.
    pub fn connections(&self) -> Vec<Instant> {
        self.lock().connections.clone()
    }

    /// Waits until the received frames satisfy `done`, or fails the test.
    /// It waits `timeout`, never less than [`ARRIVAL`]: a shorter deadline
    /// is one sized for a quiet box, which a loaded one outruns.
    pub fn wait_for(&self, what: &str, timeout: Duration, done: impl Fn(&[Value]) -> bool) {
        let timeout = timeout.max(ARRIVAL);
        let started = Instant::now();
        while !done(&self.received()) {
            assert!(
                started.elapsed() < timeout,
                "the fake T3 never saw {what} within {timeout:?}"
            );
            std::thread::sleep(POLL);
        }
    }

    /// Waits until the frames sent satisfy `done`, or fails the test, as
    /// [`FakeT3::wait_for`] does.
    pub fn wait_for_sent(&self, what: &str, timeout: Duration, done: impl Fn(&[Value]) -> bool) {
        let timeout = timeout.max(ARRIVAL);
        let started = Instant::now();
        while !done(&self.sent()) {
            assert!(
                started.elapsed() < timeout,
                "the fake T3 never sent {what} within {timeout:?}"
            );
            std::thread::sleep(POLL);
        }
    }

    /// T3 stops answering: the client's socket drops, and every new
    /// connection is closed before its handshake, until [`FakeT3::answer_again`].
    pub fn stop_answering(&self) {
        self.lock().answering = false;
    }

    /// T3 answers again: the next connection is served and resumes the tape.
    pub fn answer_again(&self) {
        self.lock().answering = true;
    }

    /// With a verify outcome scripted, the responder refuses every
    /// `dispatchCommand` from now on (`true`) with T3's recorded failure, or
    /// takes them again (`false`). Each is still received.
    pub fn refuse_dispatches(&self, refuse: bool) {
        self.lock().refuse_dispatches = refuse;
    }

    /// With a verify outcome scripted, the responder holds every
    /// `dispatchCommand` to `thread` unanswered from now on (`true`): it is
    /// received and waits, as on a T3 that does not answer that thread, while
    /// every other request is answered. Released (`false`), each held one is
    /// answered as any other. Added by ticket 55 (granted by main).
    pub fn hold_dispatches(&self, thread: &str, hold: bool) {
        let mut shared = self.lock();
        if hold {
            shared.held.insert(thread.to_owned());
        } else {
            shared.held.remove(thread);
        }
    }

    /// From now on, `GET /.well-known/t3/environment` answers this
    /// Environment id, label `fake-t3`, server version `0.1.15`.
    pub fn environment(&self, id: &str) {
        self.lock().environment = Some(id.to_owned());
    }

    /// The client's socket drops once; the next connection is answered.
    pub fn drop_client(&self) {
        self.lock().drop_client = true;
    }

    /// Pushes `thread` (a thread row, `frames::thread_row`) on the client's
    /// shell stream as `thread.updated`, location `active`.
    pub fn set_thread(&self, thread: &Value) {
        self.push_thread("active", thread);
    }

    /// Pushes `thread` on the client's shell stream as `thread.updated`,
    /// location `archive`.
    pub fn set_archived_thread(&self, thread: &Value) {
        self.push_thread("archive", thread);
    }

    /// Pushes `thread.removed` of the active thread `thread` on the client's
    /// shell stream: the thread is missing.
    pub fn remove_thread(&self, thread: &str) {
        let mut shared = self.lock();
        let sequence = shared.next_sequence();
        shared.pushes.push_back(json!({
            "kind": "thread.removed",
            "sequence": sequence,
            "location": "active",
            "threadId": thread,
        }));
    }

    /// Pushes `project` (a project row, [`project_row`]) on the client's
    /// shell stream as `project.updated`: T3 added or changed it.
    pub fn set_project(&self, project: &Value) {
        let mut shared = self.lock();
        let sequence = shared.next_sequence();
        let mut item = project_updated(project.clone());
        item["sequence"] = json!(sequence);
        shared.pushes.push_back(item);
    }

    /// Pushes `project.removed` of project `id` on the client's shell
    /// stream: T3 deleted it.
    pub fn remove_project(&self, id: &str) {
        let mut shared = self.lock();
        let sequence = shared.next_sequence();
        let mut item = project_removed(id);
        item["sequence"] = json!(sequence);
        shared.pushes.push_back(item);
    }

    fn push_thread(&self, location: &str, thread: &Value) {
        let mut shared = self.lock();
        let sequence = shared.next_sequence();
        shared.pushes.push_back(json!({
            "kind": "thread.updated",
            "sequence": sequence,
            "location": location,
            "thread": thread,
        }));
    }

    /// Appends these frames (a frame file, `frames::load`) to the tape.
    pub fn replay(&self, frames: &[(Dir, Value)]) {
        self.lock().tape.extend(frames.iter().cloned());
    }

    /// From now on, answers create, dispatch, read and archive itself, with
    /// this outcome (see the module's doc).
    pub fn script_verify(&self, verify: Verify) {
        self.lock().verify = Some(verify);
    }

    /// T3 holds project `id` at `root`, which the client's shell never
    /// showed: with a verify outcome scripted, a `project.create` at `root`
    /// is refused with T3's workspace conflict, and a shell re-read shows
    /// the project (see the module's doc). Added by ticket 108.
    pub fn hold_project(&self, id: &str, root: &str) {
        self.lock().projects.insert(root.to_owned(), id.to_owned());
    }

    /// T3 finds `asset` in `root` from now on (`None`: no icon there).
    /// `assets.createUrl` answers it at once; a GET of a URL minted before
    /// is answered as the root's asset is now. Added by ticket 25.
    pub fn set_asset(&self, root: &str, asset: Option<Asset>) {
        let mut shared = self.lock();
        match asset {
            Some(asset) => shared.assets.insert(root.to_owned(), asset),
            None => shared.assets.remove(root),
        };
    }

    /// T3 refuses `assets.createUrl` for `root` from now on, as T3 0.1.16
    /// refuses a root it cannot normalise (a worktree that is gone): a
    /// failure whose error is `AssetWorkspaceRootNormalizationError`, with
    /// no message. Synthetic: shaped as the recorded `rpc-error` failure,
    /// its tag the one the live daemon logged (ticket 35).
    pub fn refuse_asset(&self, root: &str) {
        self.lock().refused_assets.insert(root.to_owned());
    }

    /// Every `GET /api/assets/…` taken, in order.
    pub fn asset_gets(&self) -> Vec<AssetGet> {
        self.lock().asset_gets.clone()
    }

    /// The machine T3 detected for its platform (`laptop`, `mac-mini`, …),
    /// or none: what every later config `snapshot` carries. Added by
    /// ticket 27.
    pub fn set_platform_machine(&self, kind: Option<&str>) {
        self.lock().platform_machine = kind.map(str::to_owned);
    }

    /// The Icon set in T3's Settings, or none: pushed on the client's open
    /// config stream as `settingsUpdated`, and carried by every later config
    /// `snapshot`. Added by ticket 27.
    pub fn set_environment_icon(&self, kind: Option<&str>) {
        let mut shared = self.lock();
        shared.environment_icon = kind.map(str::to_owned);
        let item = settings_updated(kind);
        shared.config_pushes.push_back(item);
    }

    /// T3's scratch root, or none: pushed on the client's open config
    /// stream as a whole `snapshot`, and carried by every later one. Added
    /// by ticket 39.
    pub fn set_scratch_root(&self, root: Option<&str>) {
        let mut shared = self.lock();
        shared.scratch_root = root.map(str::to_owned);
        let item = shared.config_now();
        shared.config_pushes.push_back(item);
    }
}

impl Shared {
    /// A config `snapshot` of T3's Settings, machine and scratch root as
    /// they are now.
    fn config_now(&self) -> Value {
        let mut item = config_snapshot(
            self.platform_machine.as_deref(),
            self.environment_icon.as_deref(),
        );
        if let Some(root) = &self.scratch_root {
            item["config"]["scratchWorkspaceRoot"] = json!(root);
        }
        item
    }
}

/// The value of the first recorded shell item of `kind` in scene `name`.
fn recorded_item(name: &str, kind: &str) -> Value {
    scene(name)
        .into_iter()
        .filter(|(dir, frame)| *dir == Dir::In && frame["_tag"] == "Chunk")
        .flat_map(|(_, frame)| frame["values"].as_array().cloned().unwrap_or_default())
        .find(|item| item["kind"] == kind)
        .unwrap_or_else(|| panic!("scene {name} holds a {kind} item"))
}

/// A project row of T3's shell: the recorded one (`project-create`'s
/// snapshot), its id and workspace root replaced, titled by the root's
/// folder.
pub fn project_row(id: &str, root: &str) -> Value {
    let mut row = recorded_item("project-create", "snapshot")["snapshot"]["projects"][0].clone();
    row["id"] = json!(id);
    row["workspaceRoot"] = json!(root);
    row["title"] = json!(root.rsplit('/').next().unwrap_or(root));
    row
}

/// T3's whole shell as one `snapshot` item: the recorded first one
/// (`shell-subscribe`, which carries no `resolvedRepositoryIdentityRoots`),
/// holding these project rows and active thread rows.
pub fn whole_snapshot(projects: Vec<Value>, threads: Vec<Value>) -> Value {
    let mut item = recorded_item("shell-subscribe", "snapshot");
    item["snapshot"]["projects"] = json!(projects);
    item["snapshot"]["threads"] = json!(threads);
    item
}

/// A `project.updated` item: the recorded one (`launch-thread`), its
/// project this row.
pub fn project_updated(row: Value) -> Value {
    let mut item = recorded_item("launch-thread", "project.updated");
    item["project"] = row;
    item
}

/// The first item of a scene's first chunk.
fn first_item(name: &str) -> Value {
    scene(name)
        .into_iter()
        .find(|(dir, frame)| *dir == Dir::In && frame["_tag"] == "Chunk")
        .map(|(_, frame)| frame["values"][0].clone())
        .unwrap_or_else(|| panic!("scene {name} holds a chunk"))
}

/// A config `snapshot`: the synthetic one (`synthetic-server-config`), its
/// platform's machine and its Settings icon these.
pub fn config_snapshot(machine: Option<&str>, icon: Option<&str>) -> Value {
    let mut item = first_item("synthetic-server-config");
    let config = &mut item["config"];
    match machine {
        Some(kind) => config["environment"]["platform"]["machine"] = json!(kind),
        None => {
            if let Some(platform) = config["environment"]["platform"].as_object_mut() {
                platform.remove("machine");
            }
        }
    }
    config["settings"]["environmentIcon"] = json!(icon);
    item
}

/// A `settingsUpdated` item: the synthetic one
/// (`synthetic-settings-updated`), its Settings icon this.
pub fn settings_updated(icon: Option<&str>) -> Value {
    let mut item = first_item("synthetic-settings-updated");
    item["payload"]["settings"]["environmentIcon"] = json!(icon);
    item
}

/// A `project.removed` item: the recorded one (`cleanup`), of project `id`.
pub fn project_removed(id: &str) -> Value {
    let mut item = recorded_item("cleanup", "project.removed");
    item["projectId"] = json!(id);
    item
}

/// A project enrichment as one `snapshot` item: the recorded one
/// (`project-create`'s), holding only these project rows, each root named in
/// its `resolvedRepositoryIdentityRoots`, and no threads. T3 0.1.15 and later send one
/// whenever repository identities resolve (`shellStreamItemFromEnrichmentRefresh`).
pub fn enrichment(projects: Vec<Value>) -> Value {
    let mut item = recorded_item("project-create", "snapshot");
    let roots: Vec<Value> = projects
        .iter()
        .map(|project| project["workspaceRoot"].clone())
        .collect();
    item["snapshot"]["projects"] = json!(projects);
    item["snapshot"]["threads"] = json!([]);
    item["snapshot"]["archivedThreads"] = json!([]);
    item["resolvedRepositoryIdentityRoots"] = json!(roots);
    item
}

impl Drop for FakeT3 {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How long one look for a client frame waits.
const READ_SLICE: Duration = Duration::from_millis(10);

/// How long the fake waits for a client's opening handshake once it has
/// connected: [`ARRIVAL`], since a loaded box can stall the client between
/// its connect and its request.
const HANDSHAKE_WAIT: Duration = ARRIVAL;

fn serve(listener: &TcpListener, shared: &Arc<Mutex<Shared>>, stop: &AtomicBool) {
    let mut cursor = 0;
    let mut pending = VecDeque::new();
    while !stop.load(Ordering::SeqCst) {
        let next = match pending.pop_front() {
            Some(stream) => Ok(stream),
            None => listener
                .accept()
                .map(|(stream, _)| stream)
                .and_then(|stream| {
                    take_asset(stream, shared).ok_or(std::io::ErrorKind::Other.into())
                }),
        };
        match next {
            Ok(stream) => {
                let answering = shared.lock().is_ok_and(|mut shared| {
                    shared.connections.push(Instant::now());
                    shared.answering
                });
                if !answering {
                    // Closed before the handshake: the client sees no T3.
                    drop(stream);
                    continue;
                }
                if describe(&stream, shared) {
                    continue;
                }
                if let Some(socket) = accept(stream, shared) {
                    if let Ok(mut shared) = shared.lock() {
                        shared.drop_client = false;
                    }
                    play(socket, &mut cursor, shared, stop, listener, &mut pending);
                }
            }
            Err(_) => std::thread::sleep(READ_SLICE),
        }
    }
}

/// The descriptor's request line.
const DESCRIPTOR_GET: &[u8] = b"GET /.well-known/t3/environment ";

/// Answers T3's Environment descriptor when `stream` asks for it (its
/// request line, peeked, so a WebSocket handshake is left whole); `true`
/// when it did.
fn describe(stream: &TcpStream, shared: &Mutex<Shared>) -> bool {
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(HANDSHAKE_WAIT)).is_err()
    {
        return false;
    }
    let mut head = [0_u8; 64];
    let started = Instant::now();
    loop {
        match stream.peek(&mut head) {
            Ok(n) if n >= DESCRIPTOR_GET.len() || head[..n].contains(&b'\n') => break,
            Ok(0) | Err(_) => return false,
            Ok(_) if started.elapsed() >= HANDSHAKE_WAIT => return false,
            Ok(_) => std::thread::sleep(READ_SLICE),
        }
    }
    if !head.starts_with(DESCRIPTOR_GET) {
        return false;
    }
    let mut request = Vec::new();
    let mut byte = [0_u8; 1];
    let mut reader = stream;
    while !request.ends_with(b"\r\n\r\n") {
        match std::io::Read::read(&mut reader, &mut byte) {
            Ok(1) => request.push(byte[0]),
            _ => return true,
        }
    }
    let environment = shared
        .lock()
        .ok()
        .and_then(|shared| shared.environment.clone());
    let answer = match environment {
        Some(id) => {
            let body = json!({
                "environmentId": id, "label": "fake-t3", "serverVersion": "0.1.15"
            })
            .to_string();
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        None => {
            "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nConnection: close\r\n\r\n".to_owned()
        }
    };
    let _ = std::io::Write::write_all(&mut reader, answer.as_bytes());
    true
}

/// `text` as JavaScript's `encodeURIComponent` writes it, as T3 writes an
/// asset URL's file name.
fn encode_uri_component(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => (byte as char).to_string(),
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// An asset GET's request line.
const ASSET_GET: &[u8] = b"GET /api/assets/";

/// Serves `stream` on a thread of its own when it is an asset GET, at any
/// time, a WebSocket client connected or not, and counted as no
/// connection; any other stream is handed back whole. While T3 does not
/// answer, an asset GET is closed unanswered.
fn take_asset(stream: TcpStream, shared: &Arc<Mutex<Shared>>) -> Option<TcpStream> {
    let Some(head) = asset_get(&stream) else {
        return Some(stream);
    };
    if shared.lock().is_ok_and(|shared| shared.answering) {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || serve_asset(stream, &head, &shared));
    }
    None
}

/// The whole request head of an asset GET, read from `stream`, when its
/// request line (peeked) is one; `None` leaves the stream whole.
fn asset_get(stream: &TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(HANDSHAKE_WAIT)).ok()?;
    let mut head = [0_u8; 16];
    let started = Instant::now();
    let n = loop {
        match stream.peek(&mut head) {
            Ok(n) if n >= ASSET_GET.len() || head[..n].contains(&b'\n') => break n,
            Ok(0) | Err(_) => return None,
            Ok(_) if started.elapsed() >= HANDSHAKE_WAIT => return None,
            Ok(_) => std::thread::sleep(READ_SLICE),
        }
    };
    if !head[..n].starts_with(ASSET_GET) {
        return None;
    }
    let mut request = Vec::new();
    let mut byte = [0_u8; 1];
    let mut reader = stream;
    while !request.ends_with(b"\r\n\r\n") {
        match std::io::Read::read(&mut reader, &mut byte) {
            Ok(1) => request.push(byte[0]),
            _ => break,
        }
    }
    Some(String::from_utf8_lossy(&request).into_owned())
}

/// Answers one asset GET whose head is `head`, on its own thread, so a
/// hanging one holds no other client.
fn serve_asset(mut stream: TcpStream, head: &str, shared: &Mutex<Shared>) {
    let path = head
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or_default()
        .to_owned();
    let authorization = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("authorization")
            .then(|| value.trim().to_owned())
    });
    let asset = shared.lock().ok().and_then(|mut shared| {
        shared.asset_gets.push(AssetGet {
            path: path.clone(),
            authorization,
        });
        let token = path.strip_prefix("/api/assets/")?.split('/').next()?;
        let root = shared.tokens.get(token)?.clone();
        shared.assets.get(&root).cloned()
    });
    let write = |stream: &mut TcpStream, head: String, body: &[u8]| {
        let _ = std::io::Write::write_all(stream, head.as_bytes());
        let _ = std::io::Write::write_all(stream, body);
    };
    match asset {
        Some(asset) if asset.serve == Serve::Bytes => write(
            &mut stream,
            format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nConnection: close\r\n\r\n",
                asset.bytes.len()
            ),
            &asset.bytes,
        ),
        Some(asset) if asset.serve == Serve::Hang => std::thread::sleep(ASSET_HANG),
        Some(_) => write(
            &mut stream,
            "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nConnection: close\r\n\r\n"
                .to_owned(),
            b"",
        ),
        None => write(
            &mut stream,
            "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nConnection: close\r\n\r\n".to_owned(),
            b"",
        ),
    }
}

fn accept(stream: TcpStream, shared: &Mutex<Shared>) -> Option<WebSocket<TcpStream>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(HANDSHAKE_WAIT)).ok()?;
    let mut handshake = None;
    let socket = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
        handshake = Some(Handshake {
            path: request.uri().to_string(),
            authorization: request
                .headers()
                .get("authorization")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
        });
        Ok(response)
    })
    .ok()?;
    if let Some(handshake) = handshake {
        shared.lock().ok()?.handshakes.push(handshake);
    }
    socket.get_ref().set_read_timeout(Some(READ_SLICE)).ok()?;
    Some(socket)
}

/// One client's connection, while it lasts.
struct Client {
    socket: WebSocket<TcpStream>,
    /// Recorded request id -> the client's id for the same request.
    ids: HashMap<String, String>,
    /// Client frames the tape has not reached yet.
    inbox: VecDeque<Value>,
    /// The stream whose last chunk the client has not acked.
    awaiting_ack: Option<String>,
    /// The client's shell stream, once it subscribed.
    shell: Option<String>,
    /// The client's config stream, once it subscribed.
    config: Option<String>,
    /// Further shell streams the client opened on this connection while a
    /// verify outcome was scripted: re-reads the responder answers.
    rereads: BTreeSet<String>,
}

/// Plays the tape to one client from `cursor`, until it leaves, the fake
/// stops, or a control drops it.
fn play(
    socket: WebSocket<TcpStream>,
    cursor: &mut usize,
    shared: &Arc<Mutex<Shared>>,
    stop: &AtomicBool,
    listener: &TcpListener,
    pending: &mut VecDeque<TcpStream>,
) {
    let mut client = Client {
        socket,
        ids: HashMap::new(),
        inbox: VecDeque::new(),
        awaiting_ack: None,
        shell: None,
        config: None,
        rereads: BTreeSet::new(),
    };

    while !stop.load(Ordering::SeqCst) {
        // An asset GET is served while the client stays; any other
        // connection waits for the client to leave.
        if let Ok((stream, _)) = listener.accept()
            && let Some(stream) = take_asset(stream, shared)
        {
            pending.push_back(stream);
        }
        let dropped = shared
            .lock()
            .map_or(true, |shared| !shared.answering || shared.drop_client);
        if dropped {
            if let Ok(mut shared) = shared.lock() {
                shared.drop_client = false;
            }
            return;
        }
        match client.socket.read() {
            Ok(Message::Text(text)) => {
                let Ok(frame) = serde_json::from_str::<Value>(text.as_str()) else {
                    continue;
                };
                if let Ok(mut shared) = shared.lock() {
                    shared.received.push(frame.clone());
                }
                match frame["_tag"].as_str() {
                    Some("Ping") => {
                        if !send(&mut client.socket, json!({ "_tag": "Pong" }), shared) {
                            return;
                        }
                    }
                    Some("Pong") => {}
                    Some("Ack") => {
                        if client.awaiting_ack.as_deref() == frame["requestId"].as_str() {
                            client.awaiting_ack = None;
                        }
                    }
                    _ => {
                        if frame["_tag"] == "Request"
                            && frame["tag"] == "orchestration.subscribeShell"
                        {
                            let id = frame["id"].as_str().map(str::to_owned);
                            let scripted =
                                shared.lock().is_ok_and(|shared| shared.verify.is_some());
                            match id {
                                Some(id) if client.shell.is_some() && scripted => {
                                    client.rereads.insert(id);
                                }
                                id => client.shell = id,
                            }
                        }
                        client.inbox.push_back(frame);
                    }
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(err))
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }

        if !respond(&mut client, shared) || !push(&mut client, shared) {
            return;
        }
        if !advance(&mut client, cursor, shared) {
            return;
        }
    }
}

/// Plays the tape from `cursor` as far as the client's frames allow.
fn advance(client: &mut Client, cursor: &mut usize, shared: &Mutex<Shared>) -> bool {
    while client.awaiting_ack.is_none() {
        let Some((dir, frame)) = shared
            .lock()
            .ok()
            .and_then(|shared| shared.tape.get(*cursor).cloned())
        else {
            break;
        };
        match dir {
            Dir::In => {
                *cursor += 1;
                let Some(frame) = rewrite(&frame, &client.ids) else {
                    continue;
                };
                let chunk_of = (frame["_tag"] == "Chunk")
                    .then(|| frame["requestId"].as_str().map(str::to_owned));
                if !send(&mut client.socket, frame, shared) {
                    return false;
                }
                client.awaiting_ack = chunk_of.flatten();
            }
            Dir::Out => match frame["_tag"].as_str() {
                Some("Request") => {
                    let Some(at) = client
                        .inbox
                        .iter()
                        .position(|sent| sent["_tag"] == "Request" && sent["tag"] == frame["tag"])
                    else {
                        break;
                    };
                    let mine = client.inbox.remove(at).unwrap_or_default();
                    if let (Some(recorded), Some(id)) = (frame["id"].as_str(), mine["id"].as_str())
                    {
                        client.ids.insert(recorded.to_owned(), id.to_owned());
                    }
                    *cursor += 1;
                }
                Some("Interrupt") => {
                    let stream = frame["requestId"]
                        .as_str()
                        .and_then(|recorded| client.ids.get(recorded))
                        .cloned();
                    let Some(at) = client.inbox.iter().position(|sent| {
                        sent["_tag"] == "Interrupt"
                            && sent["requestId"].as_str() == stream.as_deref()
                    }) else {
                        break;
                    };
                    client.inbox.remove(at);
                    *cursor += 1;
                }
                _ => *cursor += 1,
            },
        }
    }
    true
}

/// Sends the shell items a control pushed, once the client subscribed,
/// and the config items, once it subscribed to the config.
fn push(client: &mut Client, shared: &Mutex<Shared>) -> bool {
    if let Some(config) = client.config.clone() {
        while let Some(item) = shared
            .lock()
            .ok()
            .and_then(|mut shared| shared.config_pushes.pop_front())
        {
            let chunk = json!({ "_tag": "Chunk", "requestId": config, "values": [item] });
            if !send(&mut client.socket, chunk, shared) {
                return false;
            }
        }
    }
    let Some(shell) = client.shell.clone() else {
        return true;
    };
    loop {
        let Some(item) = shared
            .lock()
            .ok()
            .and_then(|mut shared| shared.pushes.pop_front())
        else {
            return true;
        };
        let chunk = json!({ "_tag": "Chunk", "requestId": shell, "values": [item] });
        if !send(&mut client.socket, chunk, shared) {
            return false;
        }
    }
}

/// The RPC methods the verify responder answers.
const RESPONDED: [&str; 4] = [
    "projects.mutate",
    "orchestration.launchThread",
    "orchestration.dispatchCommand",
    "orchestration.getThreadProjection",
];

/// With a verify outcome scripted, answers the client's create, dispatch,
/// read and archive requests itself.
fn respond(client: &mut Client, shared: &Mutex<Shared>) -> bool {
    if !answer_assets(client, shared) || !answer_config(client, shared) {
        return false;
    }
    let scripted = shared.lock().is_ok_and(|shared| shared.verify.is_some());
    if !scripted {
        return true;
    }
    // The client interrupts a re-read once it has read the snapshot; the
    // stream ends there, and the tape never waits for that Interrupt.
    let rereads = client.rereads.clone();
    client.inbox.retain(|frame| {
        !(frame["_tag"] == "Interrupt"
            && frame["requestId"]
                .as_str()
                .is_some_and(|id| rereads.contains(id)))
    });
    loop {
        let held = shared
            .lock()
            .map(|shared| shared.held.clone())
            .unwrap_or_default();
        let Some(at) = client.inbox.iter().position(|frame| {
            frame["_tag"] == "Request"
                && (RESPONDED
                    .iter()
                    .any(|tag| frame["tag"].as_str() == Some(tag))
                    || frame["id"]
                        .as_str()
                        .is_some_and(|id| client.rereads.contains(id)))
                && !(frame["tag"] == "orchestration.dispatchCommand"
                    && frame["payload"]["threadId"]
                        .as_str()
                        .is_some_and(|thread| held.contains(thread)))
        }) else {
            break;
        };
        let request = client.inbox.remove(at).unwrap_or_default();
        if request["tag"] == "orchestration.subscribeShell" {
            if !reread(client, &request, shared) {
                return false;
            }
            continue;
        }
        let (exit, pushed) = answer(&request, shared);
        let id = request["id"].clone();
        let frame = json!({ "_tag": "Exit", "requestId": id, "exit": exit });
        if !send(&mut client.socket, frame, shared) {
            return false;
        }
        if let (Some(item), Some(shell)) = (pushed, client.shell.clone()) {
            let chunk = json!({ "_tag": "Chunk", "requestId": shell, "values": [item] });
            if !send(&mut client.socket, chunk, shared) {
                return false;
            }
        }
    }
    true
}

/// Answers every `assets.createUrl` the client sent, whatever else is
/// scripted: the root's icon, T3's missing marker, or its refusal.
fn answer_assets(client: &mut Client, shared: &Mutex<Shared>) -> bool {
    while let Some(at) = client
        .inbox
        .iter()
        .position(|frame| frame["_tag"] == "Request" && frame["tag"] == "assets.createUrl")
    {
        let request = client.inbox.remove(at).unwrap_or_default();
        let root = request["payload"]["resource"]["cwd"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let refused = shared
            .lock()
            .expect("the fake T3's state")
            .refused_assets
            .contains(&root);
        if refused {
            let frame = json!({ "_tag": "Exit", "requestId": request["id"],
                                "exit": { "_tag": "Failure", "cause": [{
                                    "_tag": "Fail",
                                    "error": { "_tag": "AssetWorkspaceRootNormalizationError" },
                                }] } });
            if !send(&mut client.socket, frame, shared) {
                return false;
            }
            continue;
        }
        let value = {
            let mut shared = shared.lock().expect("the fake T3's state");
            let token = format!("tok{}", shared.next_sequence());
            match shared.assets.get(&root).cloned() {
                Some(asset) => {
                    shared.tokens.insert(token.clone(), root);
                    let mut value = recorded_value("synthetic-asset-url");
                    let name = encode_uri_component(&format!("v{}-{}", asset.hash, asset.name));
                    value["relativeUrl"] = json!(format!("/api/assets/{token}/{name}"));
                    value
                }
                None => {
                    let mut value = recorded_value("synthetic-asset-missing");
                    value["relativeUrl"] =
                        json!(format!("/api/assets/{token}/project-favicon-missing"));
                    value
                }
            }
        };
        let frame = json!({ "_tag": "Exit", "requestId": request["id"],
                            "exit": { "_tag": "Success", "value": value } });
        if !send(&mut client.socket, frame, shared) {
            return false;
        }
    }
    true
}

/// Answers every `subscribeServerConfig` the client sent, whatever else is
/// scripted: a `snapshot` of the Machine kind as it is now, on the stream
/// the client opened, which later `settingsUpdated` pushes then take.
fn answer_config(client: &mut Client, shared: &Mutex<Shared>) -> bool {
    while let Some(at) = client
        .inbox
        .iter()
        .position(|frame| frame["_tag"] == "Request" && frame["tag"] == "subscribeServerConfig")
    {
        let request = client.inbox.remove(at).unwrap_or_default();
        let snapshot = {
            let mut shared = shared.lock().expect("the fake T3's state");
            // The snapshot holds the Settings as they are: no push is owed.
            shared.config_pushes.clear();
            shared.config_now()
        };
        client.config = request["id"].as_str().map(str::to_owned);
        let chunk = json!({ "_tag": "Chunk", "requestId": request["id"], "values": [snapshot] });
        if !send(&mut client.socket, chunk, shared) {
            return false;
        }
    }
    true
}

/// Answers a shell re-read: T3's whole shell, the projects it holds (and
/// no thread), then the completion marker.
fn reread(client: &mut Client, request: &Value, shared: &Mutex<Shared>) -> bool {
    let projects: Vec<Value> = shared
        .lock()
        .map(|shared| {
            shared
                .projects
                .iter()
                .map(|(root, id)| project_row(id, root))
                .collect()
        })
        .unwrap_or_default();
    let items = [
        whole_snapshot(projects, Vec::new()),
        json!({ "kind": "synchronized" }),
    ];
    items.into_iter().all(|item| {
        let chunk = json!({ "_tag": "Chunk", "requestId": request["id"], "values": [item] });
        send(&mut client.socket, chunk, shared)
    })
}

/// The recorded `Exit` value of a scene's first answer.
fn recorded_value(name: &str) -> Value {
    scene(name)
        .into_iter()
        .find(|(dir, frame)| *dir == Dir::In && frame["_tag"] == "Exit")
        .map(|(_, frame)| frame["exit"]["value"].clone())
        .unwrap_or_else(|| panic!("scene {name} holds an answer"))
}

/// The responder's answer to one request, and a shell item to push after it.
fn answer(request: &Value, shared: &Mutex<Shared>) -> (Value, Option<Value>) {
    let payload = &request["payload"];
    let success = |value: Value| json!({ "_tag": "Success", "value": value });
    let mut shared = shared.lock().expect("the fake T3's state");
    let sequence = shared.next_sequence();
    match request["tag"].as_str() {
        Some("projects.mutate") => {
            let root = payload["workspaceRoot"].as_str().unwrap_or_default();
            if payload["type"] == "project.create"
                && let Some(held) = shared.projects.get(root)
            {
                return (workspace_conflict(payload, held), None);
            }
            let mut project = recorded_value("project-create");
            project["id"] = payload["projectId"].clone();
            project["title"] = payload["title"].clone();
            project["workspaceRoot"] = payload["workspaceRoot"].clone();
            (success(project), None)
        }
        Some("orchestration.launchThread") => {
            let thread = payload["threadId"].as_str().unwrap_or_default().to_owned();
            let first = payload["initialMessage"]["text"]
                .as_str()
                .map(str::to_owned);
            shared
                .launched
                .insert(thread.clone(), first.into_iter().collect());
            let mut launched = recorded_value("launch-thread");
            launched["threadId"] = json!(thread);
            launched["projection"]["thread"]["id"] = json!(thread);
            launched["sequence"] = json!(sequence);
            let mut row = crate::support::frames::thread_row("launch-thread", None);
            row["id"] = json!(thread);
            row["title"] = payload["title"].clone();
            let item = json!({ "kind": "thread.updated", "sequence": sequence, "location": "active", "thread": row });
            (success(launched), Some(item))
        }
        Some("orchestration.dispatchCommand") => {
            let thread = payload["threadId"].as_str().unwrap_or_default().to_owned();
            if shared.refuse_dispatches {
                return (no_such_thread(&thread), None);
            }
            if payload["type"] == "message.dispatch"
                && let Some(text) = payload["text"].as_str()
            {
                shared
                    .launched
                    .entry(thread)
                    .or_default()
                    .push(text.to_owned());
            }
            (success(json!({ "sequence": sequence })), None)
        }
        _ => {
            let thread = payload["threadId"].as_str().unwrap_or_default().to_owned();
            let verify = shared.verify.clone().unwrap_or_default();
            match shared.launched.get(&thread) {
                Some(users) => (success(projection(&thread, users, &verify)), None),
                None => (no_such_thread(&thread), None),
            }
        }
    }
}

/// A thread's projection: the recorded one, its id, messages and subagents
/// replaced.
fn projection(thread: &str, users: &[String], verify: &Verify) -> Value {
    let mut projection = recorded_value("projection");
    let recorded = projection["messages"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let template = |role: &str| {
        recorded
            .iter()
            .find(|message| message["role"] == role)
            .cloned()
            .unwrap_or_else(|| panic!("the recorded projection holds a {role} message"))
    };
    let (user, assistant) = (template("user"), template("assistant"));
    let message = |template: &Value, index: usize, text: &str| {
        let mut message = template.clone();
        message["id"] = json!(format!("message:fake:{thread}:{index}"));
        message["threadId"] = json!(thread);
        message["text"] = json!(text);
        message
    };
    let mut messages = Vec::new();
    for text in users {
        messages.push(message(&user, messages.len(), text));
    }
    for text in &verify.replies {
        messages.push(message(&assistant, messages.len(), text));
    }
    projection["thread"]["id"] = json!(thread);
    projection["messages"] = json!(messages);
    projection["turnItems"] = json!([]);
    projection["visibleTurnItems"] = json!([]);
    projection["subagents"] = json!(
        verify
            .children
            .iter()
            .enumerate()
            .map(|(index, child)| subagent(thread, index, child))
            .collect::<Vec<_>>()
    );
    projection
}

/// A subagent of `thread` whose thread is `child`.
fn subagent(thread: &str, index: usize, child: &str) -> Value {
    json!({
        "id": format!("subagent:fake:{thread}:{index}"),
        "threadId": thread,
        "childThreadId": child,
        "createdBy": "agent",
        "driver": "delegate_task",
        "origin": "app_owned",
        "parentNodeId": format!("node:fake:{thread}"),
        "prompt": "",
        "providerInstanceId": "claude-personal",
        "status": "completed",
        "title": null,
        "model": null,
        "nativeTaskRef": null,
        "providerThreadId": null,
        "runId": null,
        "result": null,
        "startedAt": null,
        "completedAt": null,
        "updatedAt": "2026-12-12T00:56:14.853Z",
    })
}

/// T3's refusal (0.1.15 and later) of a `project.create` at a root project `held`
/// already holds. The error is the schema's `ProjectMutationErrorEncoded`
/// (`crates/t3/src/wire/generated.rs`) with the message T3's
/// `projects.mutate` handler gives; its cause carries T3's
/// `ProjectConflictError` fields (`projectId`, `workspaceRoot`,
/// `conflictingProjectId`), read from the 0.1.15 and 0.1.16 builds; no recording holds
/// one. The `Failure` wrapping has the recorded shape (`rpc-error`).
fn workspace_conflict(payload: &Value, held: &str) -> Value {
    json!({
        "_tag": "Failure",
        "cause": [{
            "_tag": "Fail",
            "error": {
                "_tag": "ProjectMutationError",
                "commandId": payload["commandId"],
                "message": "Failed to mutate project.",
                "cause": {
                    "_tag": "ProjectConflictError",
                    "projectId": payload["projectId"],
                    "workspaceRoot": payload["workspaceRoot"],
                    "conflictingProjectId": held,
                },
            },
        }],
    })
}

/// T3's recorded failure for a thread it does not hold, naming `thread`.
fn no_such_thread(thread: &str) -> Value {
    let recorded = scene("rpc-error")
        .into_iter()
        .find(|(dir, frame)| *dir == Dir::In && frame["_tag"] == "Exit")
        .map(|(_, frame)| frame["exit"].to_string())
        .expect("the rpc-error scene holds its failure");
    let unknown = scene("rpc-error")
        .into_iter()
        .find(|(dir, _)| *dir == Dir::Out)
        .and_then(|(_, frame)| frame["payload"]["threadId"].as_str().map(str::to_owned))
        .expect("the rpc-error scene asks for a thread");
    serde_json::from_str(&recorded.replace(&unknown, thread)).expect("the failure is JSON")
}

/// A recorded T3 frame with its `requestId` as the client knows it, or `None`
/// for a frame of a request this client never made.
fn rewrite(frame: &Value, ids: &HashMap<String, String>) -> Option<Value> {
    let mut frame = frame.clone();
    if let Some(recorded) = frame["requestId"].as_str() {
        let client = ids.get(recorded)?.clone();
        frame["requestId"] = Value::String(client);
    }
    Some(frame)
}

fn send(socket: &mut WebSocket<TcpStream>, frame: Value, shared: &Mutex<Shared>) -> bool {
    let sent = socket.send(Message::text(frame.to_string())).is_ok();
    if sent && let Ok(mut shared) = shared.lock() {
        shared.sent.push(frame);
    }
    sent
}

/// The fake's own case: a frame that never comes fails the wait after
/// [`ARRIVAL`] and not before it, even under a shorter deadline (ticket 88).
mod arrival_wait {
    use std::time::{Duration, Instant};

    use super::FakeT3;
    use crate::fixture::{ARRIVAL, SLACK};

    /// A caller's deadline below [`ARRIVAL`], as one sized for a quiet box.
    const SHORT_DEADLINE: Duration = Duration::from_secs(1);

    #[test]
    fn a_frame_that_never_comes_fails_the_wait_after_arrival() {
        let t3 = FakeT3::start(&[]);
        let started = Instant::now();
        let failed = std::thread::spawn(move || {
            t3.wait_for("a frame never sent", SHORT_DEADLINE, |_| false);
        })
        .join()
        .expect_err("a wait for what never comes fails");
        let waited = started.elapsed();
        let why = failed
            .downcast_ref::<String>()
            .map(String::as_str)
            .unwrap_or_default();
        assert!(
            why.contains("never saw a frame never sent"),
            "it failed with {why}"
        );
        assert!(
            waited >= ARRIVAL,
            "it gave up after {waited:?}, before {ARRIVAL:?}"
        );
        assert!(
            waited < ARRIVAL + SLACK,
            "it waited {waited:?}, past {ARRIVAL:?}"
        );
    }
}
