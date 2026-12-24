//! Fixture worlds: the board the watch suites share (`watch_model.rs`,
//! `live_watch.rs`), proven on its own (ticket 63; RS-12).
//!
//! A [`Board`] is a fixture on the test clock whose daemon's reach follows
//! the fake T3 (one connection per daemon start), with a git fake that
//! answers a clean worktree changing only what each lane owns. A world is
//! one effort's Records, laid through the store at the test clock: written
//! op by op ([`Board::write`]), or from a world file under
//! `fixtures/worlds/` ([`Board::lay`]), one `{"as": <writer>, "op": <op>}`
//! per line (`main`, or `room:<NN>` for a room's Record), with `{effort}`,
//! `{main}` (main's thread) and `{environment}` replaced. Every thread an
//! `attach` names is shown idle on the fake T3.
//!
//! - `lanes.jsonl`: a build. build:01's lane is `ready`
//!   (`READY-UNREVIEWED`), build:02's `blocked` (`BLOCKED`), build:03 has no
//!   lane (`DISPATCHABLE`), and decision:04's room resolved before main
//!   recorded it (`AWAITING-MAIN`). Every row asks main.
//!
//! The daemon's work is read from its watchdog's debug line, `watchdog:
//! passed`, counted; a check that something did not pass counts up to a
//! barrier pass of a later-sorting effort ([`Board::barrier`]), never a
//! timer. The model is read where Bernardo reads it, the `effort` route.
//!
//! Ported from matt-board's `test/seam1/40-fixture-worlds.test.ts`, whose
//! helpers built the Board's harness world. Its git worktree builder became
//! this board's git fake, since the daemon reads a worktree only through
//! `git` (EXE-3).
//!
//! Not ported:
//! - the harness-world builder's transcripts, task output files and team
//!   roster, and a live process holding an output file: transcripts (T3's
//!   thread state replaced them, ADR 0030).
//! - the watch-file writer and its schema: the test-mode watch file was a
//!   stand-in for the watch; the watchdog computes the rows now (ticket 62),
//!   so no behaviour is left.
//! - the stub of Claupit's frame API: the Claupit block is not ported (spec
//!   "Not ported").
//! - the Pushover stub: ticket 64 owns `support/push_fakes.rs` and asserts
//!   every push its fakes receive.

use std::any::Any;
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use agent_flow_schema::room_record::RoomOp;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
use agent_flow_store::journal_write::{append_room_write, append_status_write};
use serde_json::{Value, json};

use crate::fake_t3::Verify;
use crate::fixture::{ARRIVAL, Builder, Fixture, Outcome, POLL, Setup, Spawned};
use crate::support::clock::{self, TestClock};
use crate::support::frames;
use crate::support::programs::{Answer, Fake, write_wrapper};

/// A minute, in milliseconds.
pub const MIN: u64 = 60_000;

/// The daemon start grace (spec "Named defaults").
pub const GRACE: Duration = Duration::from_secs(3 * 60);

/// The scene whose last row is a thread idle after its turn.
pub const IDLE: &str = "dispatch";

/// The scene whose last row is a thread in a turn.
pub const TURN: &str = "launch-thread";

/// A grace for the daemon to stop and let go of its socket.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// What the daemon logs: the watchdog's passes, the reach's facts (each
/// with its thread count) and each push plan.
const LOG: &str = "info,agent_flow_daemon::watchdog=debug,agent_flow_daemon::reach=debug,agent_flow_daemon::push=debug";

/// A test instance and its daemon, on the test clock, over the fake T3.
pub struct Board {
    pub fixture: Fixture,
    daemon: Option<Spawned>,
    /// How many barrier passes were asked for.
    barriers: Cell<u32>,
}

/// The barrier effort: its id sorts after every effort a test lays.
pub const BARRIER: &str = "zz-barrier-2026-12-13";

/// The barrier effort's main thread.
const BARRIER_MAIN: &str = "t-zz-barrier-main";

impl Board {
    /// A board for `starts` daemon starts, its daemon not started.
    pub fn new(starts: usize) -> Board {
        Board::built(starts, |builder| builder)
    }

    /// A board for `starts` daemon starts whose T3 also shows
    /// `synthetic-projects`' five Projects, one of each mark, Atlas's root
    /// holding an image (ticket 25), its daemon not started.
    pub fn with_project_icons(starts: usize) -> Board {
        let scenes = ["shell-subscribe", "synthetic-projects"].repeat(starts);
        Board::from_scenes(&scenes, |builder| builder)
    }

    /// A board for `starts` daemon starts, `hook` one more helper of its
    /// fixture's, its daemon not started.
    pub fn new_with<T: Any>(
        starts: usize,
        hook: impl FnOnce(&mut Setup<'_>) -> T + 'static,
    ) -> Board {
        Board::built(starts, |builder| builder.with(hook))
    }

    /// A started daemon past its start grace, `hook` one more helper of
    /// its fixture's (`push_fakes::install`), applied after the board's
    /// own, its value reached by `board.fixture.get()`.
    pub fn running_with<T: Any>(hook: impl FnOnce(&mut Setup<'_>) -> T + 'static) -> Board {
        let mut board = Board::new_with(1, hook);
        board.start();
        board.advance(GRACE);
        board
    }

    /// A board for `starts` daemon starts, `extra` applied to its
    /// fixture's builder last.
    fn built(starts: usize, extra: impl FnOnce(Builder) -> Builder) -> Board {
        Board::from_scenes(&vec!["shell-subscribe"; starts], extra)
    }

    /// A board whose fake T3 plays `scenes`, `extra` applied to its
    /// fixture's builder last.
    fn from_scenes(scenes: &[&str], extra: impl FnOnce(Builder) -> Builder) -> Board {
        let builder = Fixture::builder()
            .t3_scenes(scenes)
            .with(frames::reach)
            .with(clock::install)
            .env("TZ", "UTC")
            .env(agent_flow_daemon::LOG_VAR, LOG);
        let fixture = extra(builder).build();
        write_wrapper(fixture.bin(), "git");
        let board = Board {
            fixture,
            daemon: None,
            barriers: Cell::new(0),
        };
        board.git_clean();
        board
    }

    /// A started daemon, past its start grace.
    pub fn running() -> Board {
        let mut board = Board::new(1);
        board.start();
        board.advance(GRACE);
        board
    }

    /// Starts the daemon, waits for its reach's answer, then shows the
    /// barrier's main idle and waits for the daemon's facts to hold it: no
    /// pass of [`BARRIER`] can read its main down. (Shown before the reach
    /// synchronizes, the fake T3's snapshot would replace it.)
    pub fn start(&mut self) {
        let daemon = self.fixture.daemon();
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr().contains("t3 reach answers")
        });
        self.show(BARRIER_MAIN, IDLE);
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
    pub fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            daemon.stop(STOP_GRACE);
        }
    }

    pub fn daemon(&self) -> &Spawned {
        self.daemon.as_ref().expect("the daemon runs")
    }

    pub fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// Now, on the test clock.
    pub fn now(&self) -> u64 {
        self.clock().now()
    }

    /// Moves the clock on by `by` and waits for every deadline then due.
    pub fn advance(&self, by: Duration) {
        self.clock().advance_and_wake(&self.fixture, by);
    }

    /// Sets the clock to `at` and waits for every deadline then due.
    pub fn at(&self, at: u64) {
        self.clock().set(at);
        clock::wake(&self.fixture);
    }

    // -- Worlds --------------------------------------------------------------

    /// Writes `op` to `effort` as `writer` (`room:<NN>` for a room's
    /// Record), at the clock.
    pub fn write(&self, effort: &str, writer: &str, op: Value) {
        let instance = self.fixture.instance();
        let id = EffortId::try_from(effort).expect("an effort id");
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

    /// Opens `effort`, main on `main`.
    pub fn open(&self, effort: &str, main: &str) {
        self.write(
            effort,
            "main",
            json!({
                "verb": "open", "repoRoot": format!("/home/b/{effort}"),
                "scratchDir": format!("/home/b/{effort}/.scratch/e"), "title": effort,
                "environment": self.environment(),
                "main": { "harness": "claude-t3", "threadId": main }
            }),
        );
    }

    /// This instance's Environment id.
    pub fn environment(&self) -> String {
        self.fixture
            .instance()
            .environment_id()
            .expect("the Environment id")
            .as_str()
            .to_owned()
    }

    /// Lays the world file `fixtures/worlds/<name>.jsonl` down as `effort`,
    /// main on `main`, and shows every thread it attaches idle.
    pub fn lay(&self, name: &str, effort: &str, main: &str) {
        let path = world_file(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("world {}: {err}", path.display()))
            .replace("{effort}", effort)
            .replace("{main}", main)
            .replace("{environment}", &self.environment());
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let write: Value = serde_json::from_str(line)
                .unwrap_or_else(|err| panic!("world {name}: {err}: {line}"));
            let writer = write["as"].as_str().expect("a writer");
            let op = write["op"].clone();
            if op["verb"] == "attach" {
                self.show(op["thread"].as_str().expect("a thread"), IDLE);
            }
            self.write(effort, writer, op);
        }
    }

    /// T3 shows `thread` as the last row of `scene`: [`TURN`] is in a turn,
    /// [`IDLE`] idle.
    pub fn show(&self, thread: &str, scene: &str) {
        self.fixture.t3().set_thread(&frames::with(
            frames::thread_row(scene, None),
            &[("id", json!(thread))],
        ));
    }

    /// T3 shows `thread` archived: main down, when it is main's.
    pub fn archive(&self, thread: &str) {
        self.fixture.t3().set_archived_thread(&frames::with(
            frames::thread_row(IDLE, None),
            &[("id", json!(thread))],
        ));
    }

    // -- The git fake ----------------------------------------------------------

    /// The git fake.
    pub fn git(&self) -> Fake {
        self.fixture.programs().program("git")
    }

    /// The git fake answers every worktree clean: one commit, no change
    /// against its base, nothing uncommitted.
    pub fn git_clean(&self) {
        self.git_answers("");
    }

    /// The git fake answers every worktree with `status` as its
    /// `git status --porcelain -z`.
    pub fn git_answers(&self, status: &str) {
        let git = self.git();
        let mut script = git.current();
        script.answers.clear();
        git.script(&script);
        git.answer(
            Answer::new(&["-C", "*", "--no-optional-locks", "log", "**"]).stdout("1765500000\n"),
        )
        .answer(
            Answer::new(&["-C", "*", "--no-optional-locks", "merge-base", "**"])
                .stdout("abc1234\n"),
        )
        .answer(Answer::new(&[
            "-C",
            "*",
            "--no-optional-locks",
            "diff",
            "**",
        ]))
        .answer(Answer::new(&["-C", "*", "--no-optional-locks", "status", "**"]).stdout(status));
    }

    /// The git fake fails every read of `worktree` with `line`, and
    /// answers every other worktree clean.
    pub fn git_fails(&self, worktree: &str, line: &str) {
        self.git_clean();
        let git = self.git();
        let mut script = git.current();
        script
            .answers
            .insert(0, Answer::new(&["-C", worktree, "**"]).fail(line));
        git.script(&script);
    }

    /// The worktrees the git fake was asked about, one per `git log` (the
    /// first of a lane's reads), in order.
    pub fn git_reads(&self) -> Vec<String> {
        self.git()
            .calls()
            .into_iter()
            .filter(|argv| argv.get(3).is_some_and(|a| a == "log"))
            .map(|argv| argv[1].clone())
            .collect()
    }

    // -- The daemon's passes ---------------------------------------------------

    /// The lines of every pass of `effort`, this daemon's.
    pub fn passes(&self, effort: &str) -> Vec<String> {
        let effort = format!("effort={effort} ");
        self.daemon()
            .stderr()
            .lines()
            .filter(|l| l.contains("watchdog: passed") && l.contains(&effort))
            .map(str::to_owned)
            .collect()
    }

    /// A barrier: one Record written to [`BARRIER`] (opened, the first
    /// time, its main shown idle since the daemon's start), and its pass
    /// awaited. The watchdog runs
    /// one pass at a time and takes the store's change events and its
    /// deadlines in order, an effort's passes in id order, so every pass an
    /// earlier store event or deadline asked for has logged its line by the
    /// time the barrier's has: a check that nothing passed counts lines up
    /// to a barrier, never waits on a timer. It does not order T3's socket
    /// pushes ([`Board::show`], [`Board::archive`]): await a pass that read
    /// the push for those. A barrier adds exactly one pass line, its own,
    /// but for the first, whose open may add two: the watchdog can pass a
    /// new effort before its journal is listed or its threads are named
    /// (`facts::named`), and passes it again once they are.
    pub fn barrier(&self) {
        let n = self.barriers.get();
        self.barriers.set(n + 1);
        let before = self.mark(BARRIER);
        if n == 0 {
            self.open(BARRIER, BARRIER_MAIN);
            // Its main is in the facts since the start: the open's own pass
            // reads it linked.
            self.next_pass(BARRIER, before, "main=idle");
        } else {
            self.write(
                BARRIER,
                "main",
                json!({ "verb": "next", "line": format!("barrier {n}") }),
            );
            self.next_pass(BARRIER, before, "");
        }
    }

    /// Every pass line of this daemon's, any effort.
    pub fn all_passes(&self) -> usize {
        self.daemon()
            .stderr()
            .lines()
            .filter(|l| l.contains("watchdog: passed"))
            .count()
    }

    /// How many passes of `effort` this daemon made so far.
    pub fn mark(&self, effort: &str) -> usize {
        self.passes(effort).len()
    }

    /// Runs `act`, then waits for a pass of `effort` after it whose line
    /// holds every one of `fields` (space-separated); its line.
    pub fn after(&self, effort: &str, fields: &str, act: impl FnOnce()) -> String {
        let before = self.mark(effort);
        act();
        self.next_pass(effort, before, fields)
    }

    /// Waits for a pass of `effort` after the first `before`, holding
    /// `fields`.
    pub fn next_pass(&self, effort: &str, before: usize, fields: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(line) = self.passes(effort).into_iter().skip(before).find(|line| {
                fields
                    .split_whitespace()
                    .all(|field| line.split_whitespace().any(|w| w == field))
            }) {
                return line;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "no pass of {effort} with {fields}: {}",
                self.daemon().stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    // -- What Bernardo and main read -------------------------------------------

    /// The live model of `effort`.
    pub fn model(&self, effort: &str) -> Value {
        self.get(&format!("/api/efforts/{effort}"))
    }

    /// The model of `effort` replayed at `at`.
    pub fn model_at(&self, effort: &str, at: u64) -> Value {
        self.get(&format!("/api/efforts/{effort}?at={at}"))
    }

    /// Home.
    pub fn home(&self) -> Value {
        self.get("/api/home")
    }

    fn get(&self, path: &str) -> Value {
        let answer = self.fixture.http().get(path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }

    /// The model of `effort` once `ok` holds on it.
    pub fn until(&self, effort: &str, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let model = self.model(effort);
            if ok(&model) {
                return model;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{effort}: no {what}; alarm {}, nodes {}; the daemon: {}",
                model["alarm"],
                model["nodes"],
                self.daemon
                    .as_ref()
                    .map(Spawned::stderr)
                    .unwrap_or_default()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The model of `effort`, laid as `lanes.jsonl`, once every row of the
    /// whole world shows (a pass may run mid-way through the laying).
    pub fn until_laid(&self, effort: &str) -> Value {
        self.until(effort, "the lanes world's rows", |m| {
            diagnoses(m) == lanes_rows()
        })
    }

    /// Runs the binary.
    pub fn run(&self, args: &[&str]) -> Outcome {
        self.fixture.run(args)
    }
}

/// The world file `name`.
pub fn world_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/worlds")
        .join(format!("{name}.jsonl"))
}

/// The node `id` (`main`, `build:01`, `decision:04`).
pub fn node<'a>(model: &'a Value, id: &str) -> &'a Value {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|n| {
            if id == "main" {
                n["type"] == "main"
            } else {
                n["type"] == "ticket" && n["id"] == id
            }
        })
        .unwrap_or_else(|| panic!("no node {id}: {}", model["nodes"]))
}

/// The drill row on node `id`; `null` for none.
pub fn row<'a>(model: &'a Value, id: &str) -> &'a Value {
    &node(model, id)["drill"]
}

/// Each node's drill diagnosis, by node id (`main` for the effort's own),
/// the nodes without a row left out.
pub fn diagnoses(model: &Value) -> Vec<(String, String)> {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["type"] == "main" || n["type"] == "ticket")
        .filter(|n| !n["drill"].is_null())
        .map(|n| {
            let id = if n["type"] == "main" {
                "main".to_owned()
            } else {
                n["id"].as_str().expect("an id").to_owned()
            };
            (
                id,
                n["drill"]["diagnosis"]
                    .as_str()
                    .expect("a diagnosis")
                    .to_owned(),
            )
        })
        .collect()
}

/// The rows of the `lanes.jsonl` world, by node.
pub fn lanes_rows() -> Vec<(String, String)> {
    [
        ("main", "OK"),
        ("decision:04", "AWAITING-MAIN"),
        ("build:01", "READY-UNREVIEWED"),
        ("build:02", "BLOCKED"),
        ("build:03", "DISPATCHABLE"),
    ]
    .map(|(id, d)| (id.to_owned(), d.to_owned()))
    .to_vec()
}

#[test]
fn a_world_file_lays_an_effort_whose_rows_the_daemon_serves() {
    // from test/seam1/40-fixture-worlds.test.ts: "lays a replay set down in
    // the fake profile ... cut at a moment", its replay set now a world file
    // of Records and its harness files T3's thread rows.
    let board = Board::running();
    let (effort, main) = ("lanes-2026-12-13", "t-lanes-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    // Every row of the world, each on its node, in the model's node order.
    let model = board.until_laid(effort);
    let kinds: Vec<&Value> = ["main", "decision:04", "build:01", "build:02", "build:03"]
        .iter()
        .map(|id| &row(&model, id)["kind"])
        .collect();
    assert_eq!(kinds, ["effort", "room", "lane", "lane", "ticket"]);
    // Each thread the world attached is shown idle on the fake T3.
    let agents = &node(&model, "build:01")["agents"][0];
    assert_eq!(agents["thread"], format!("{main}-lane-1"));
    assert_eq!(agents["liveness"], "idle");
}

#[test]
fn the_git_fake_answers_a_lanes_worktree_on_its_branch_off_its_base() {
    // from test/seam1/40-fixture-worlds.test.ts: "gives a real repository
    // with a worktree on a branch off a base", the repository now the git
    // fake the daemon reads each lane's worktree through (EXE-3).
    let board = Board::running();
    let (effort, main) = ("git-2026-12-13", "t-git-main");
    board.show(main, IDLE);
    board.lay("lanes", effort, main);
    board.until(effort, "build:01's row", |m| !row(m, "build:01").is_null());
    let calls = board.git().calls();
    let wt = format!("/home/b/wt/{effort}-lane-1");
    let of_lane: Vec<&Vec<String>> = calls.iter().filter(|argv| argv[1] == wt).collect();
    assert!(
        of_lane
            .iter()
            .any(|argv| argv[3..] == ["merge-base", "main", &format!("feat/{effort}-01")]),
        "{calls:?}"
    );
    assert!(of_lane.iter().any(|argv| argv[3] == "status"), "{calls:?}");

    // An uncommitted file a blocked lane does not own rides on its row,
    // once its worktree is read again (a read is reused for a minute).
    board.git_answers("?? src/z.rs\0");
    board.advance(Duration::from_secs(61));
    board.after(effort, "", || board.show(main, TURN));
    let model = board.until(effort, "the stray on build:02", |m| {
        row(m, "build:02")["strays"] == json!(["src/z.rs"])
    });
    assert_eq!(
        row(&model, "build:02")["reason"],
        "blocked on main, stray: src/z.rs"
    );
}

#[test]
fn the_barrier_reads_its_main_linked_from_the_first_pass_and_after_a_restart() {
    // New in agent-flow (ticket 93): the barrier's main is in the daemon's
    // facts from its start, so every pass of its first barrier (one or two,
    // see `Board::barrier`; ticket 54) reads main linked, and no barrier
    // effort ever raises Main down, even after a restart (the fake T3's
    // snapshot holds no thread), on a board whose pushes would carry the
    // alarm.
    let mut board = Board::new_with(2, crate::support::push_fakes::install);
    board.start();
    board.advance(GRACE);
    board.barrier();
    let first = board.passes(BARRIER);
    assert!(!first.is_empty(), "the barrier's pass");
    assert!(
        first
            .iter()
            .all(|pass| pass.split_whitespace().any(|w| w == "main=idle")),
        "{first:?}"
    );

    board.stop();
    board.start();
    board.advance(GRACE);
    board.advance(Duration::from_secs(5 * 60));
    board.barrier();
    let last = board.passes(BARRIER).pop().expect("a pass");
    assert!(last.split_whitespace().any(|w| w == "main=idle"), "{last}");
    assert!(
        !board
            .daemon()
            .stderr()
            .contains("alarm raised effort=zz-barrier"),
        "{}",
        board.daemon().stderr()
    );
    assert!(board.model(BARRIER)["alarm"].is_null());
}
