//! The Status Record through the binary (ticket 45; OP-5, OP-10, OP-11,
//! VRB-7, VRB-11): `agent-flow open` mints an effort and stamps main's
//! address and the Environment; `agent-flow status <op>` appends one write
//! per op, prints its confirmation and folds into the `effort` model; every
//! refusal is one line and leaves every journal byte-for-byte unchanged.
//!
//! The top of this file is the effort world the ticket-45 areas share
//! (`effort_graph.rs`, `revalidate.rs`, `agent_marks.rs`): a fixture on the
//! test clock with its daemon, a repo in the temp dir, and the commands run
//! from a T3 thread.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_schema::vocab::{ClaudeSessionId, EnvironmentId, ThreadId};
use agent_flow_store::instance::Instance;
use serde_json::{Value, json};

use crate::fixture::{Fixture, Outcome, Spawned};
use crate::support::clock::{self, T0, TestClock};

// ---------------------------------------------------------------------------
// The effort world (shared by the ticket-45 areas)

/// Main's thread: the `T3CODE_THREAD_ID` main's commands run with.
pub const MAIN_THREAD: &str = "t-main-0001";

/// The scratch dir the effort's tickets sit in, relative to the repo.
pub const SCRATCH: &str = ".scratch/limiter";

/// The repo's folder name, so a minted id is `repo-<date>`.
pub const REPO: &str = "repo";

/// The date [`T0`] falls on, in UTC: every effort opened at `T0` is
/// `repo-2025-12-12`.
pub const T0_DATE: &str = "2025-12-12";

/// The path of a ticket-45 fixture file, `fixtures/records/<rel>`.
pub fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/records")
        .join(rel)
}

/// A fixture on the test clock (at [`T0`]) with its daemon running, and a
/// repo at `<root>/repo`.
pub struct World {
    pub fixture: Fixture,
    pub daemon: Spawned,
    pub repo: PathBuf,
}

impl World {
    /// A fresh world.
    pub fn new() -> World {
        World::with(Fixture::builder())
    }

    /// A fresh world from this builder (the test clock is added to it).
    pub fn with(builder: crate::fixture::Builder) -> World {
        let fixture = builder.with(clock::install).build();
        let repo = fixture.root().join(REPO);
        std::fs::create_dir_all(repo.join(SCRATCH)).expect("the repo");
        let daemon = fixture.daemon();
        World {
            fixture,
            daemon,
            repo,
        }
    }

    /// The test clock.
    pub fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// The test instance.
    pub fn instance(&self) -> Instance {
        self.fixture.instance()
    }

    /// The repo root, as a string.
    pub fn root(&self) -> String {
        self.repo.display().to_string()
    }

    /// The scratch dir, absolute.
    pub fn scratch(&self) -> String {
        self.repo.join(SCRATCH).display().to_string()
    }

    /// Writes `text` at `<repo>/<SCRATCH>/<rel>`, making its folders, and
    /// returns its absolute path.
    pub fn write(&self, rel: &str, text: &str) -> String {
        let path = self.repo.join(SCRATCH).join(rel);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(&path, text).expect("the file");
        path.display().to_string()
    }

    /// Copies every file under `fixtures/records/<dir>` into the scratch dir,
    /// keeping its relative path; returns their absolute paths by that path.
    pub fn place(&self, dir: &str) -> BTreeMap<String, String> {
        let root = fixture_path(dir);
        let mut out = BTreeMap::new();
        let mut stack = vec![root.clone()];
        while let Some(folder) = stack.pop() {
            for entry in std::fs::read_dir(&folder).expect("a fixture folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let rel = path
                    .strip_prefix(&root)
                    .expect("under the fixture folder")
                    .display()
                    .to_string();
                let text = std::fs::read_to_string(&path).expect("a fixture file");
                out.insert(rel.clone(), self.write(&rel, &text));
            }
        }
        out
    }

    /// The binary run from thread `thread` (none: no `T3CODE_THREAD_ID`),
    /// with `stdin` when given.
    pub fn run_from(&self, thread: Option<&str>, args: &[&str], stdin: Option<&str>) -> Outcome {
        let mut command = self.fixture.command(args);
        if let Some(thread) = thread {
            command.env("T3CODE_THREAD_ID", thread);
        }
        if let Some(stdin) = stdin {
            command.write_stdin(stdin);
        }
        Outcome::of(&command.output().expect("the binary runs"))
    }

    /// `agent-flow open` from main's thread; asserts it prints the id alone.
    pub fn open(&self, extra: &[&str]) -> String {
        let (root, scratch) = (self.root(), self.scratch());
        let mut args = vec!["open", "--repo", &root, "--scratch", &scratch];
        args.extend_from_slice(extra);
        let out = self.run_from(Some(MAIN_THREAD), &args, None);
        assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
        assert_eq!(out.out.len(), 1, "{out:?}");
        out.out[0].clone()
    }

    /// `agent-flow status --effort <effort> --as <writer> <args…>`, from the
    /// writer's own thread (main's, or `t-<orch name>`).
    pub fn status(&self, effort: &str, writer: &str, args: &[&str]) -> Outcome {
        self.status_in(effort, writer, args, None)
    }

    /// [`World::status`] with `stdin`.
    pub fn status_in(
        &self,
        effort: &str,
        writer: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> Outcome {
        let thread = writer_thread(writer);
        let mut all = vec!["status", "--effort", effort, "--as", writer];
        all.extend_from_slice(args);
        self.run_from(Some(&thread), &all, stdin)
    }

    /// A write that must land: exit 0, nothing on stderr, one line out,
    /// which it returns.
    pub fn record(&self, effort: &str, writer: &str, args: &[&str]) -> String {
        self.record_in(effort, writer, args, None)
    }

    /// [`World::record`] with `stdin`.
    pub fn record_in(
        &self,
        effort: &str,
        writer: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> String {
        let out = self.status_in(effort, writer, args, stdin);
        assert_eq!(
            (out.code, out.err.as_slice()),
            (0, &[][..]),
            "{args:?}: {out:?}"
        );
        assert_eq!(out.out.len(), 1, "{args:?}: {out:?}");
        out.out[0].clone()
    }

    /// A write that must be refused: exit 1, one `agent-flow status:` line
    /// on stderr, nothing on stdout, and the efforts directory byte-for-byte
    /// unchanged. Returns the line.
    pub fn refused(&self, effort: &str, writer: &str, args: &[&str]) -> String {
        self.refused_in(effort, writer, args, None)
    }

    /// [`World::refused`] with `stdin`.
    pub fn refused_in(
        &self,
        effort: &str,
        writer: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> String {
        let before = self.snapshot();
        let out = self.status_in(effort, writer, args, stdin);
        assert_eq!(out.code, 1, "{args:?}: {out:?}");
        assert!(out.out.is_empty(), "{args:?}: {out:?}");
        assert_eq!(out.err.len(), 1, "{args:?}: {out:?}");
        assert!(out.err[0].starts_with("agent-flow status: "), "{out:?}");
        assert_eq!(self.snapshot(), before, "{args:?}: the efforts changed");
        out.err[0].clone()
    }

    /// Every file under the efforts directory and its bytes.
    pub fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        snapshot(&self.instance().efforts_dir())
    }

    /// Main's journal in `effort`.
    pub fn journal(&self, effort: &str) -> PathBuf {
        self.instance()
            .status_journal(effort)
            .expect("a journal path")
    }

    /// An Orch's journal in `effort`.
    pub fn orch_journal(&self, effort: &str, orch: &str) -> PathBuf {
        self.instance()
            .orch_status_journal(effort, orch)
            .expect("a journal path")
    }

    /// The `effort` route's model, live or at `at`; asserts a 200.
    pub fn model(&self, effort: &str, at: Option<u64>) -> Value {
        let path = match at {
            None => format!("/api/efforts/{effort}"),
            Some(at) => format!("/api/efforts/{effort}?at={at}"),
        };
        let answer = self.fixture.http().get(&path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        answer.body
    }
}

/// The thread a writer's commands run from: main's, or `t-<orch name>`.
pub fn writer_thread(writer: &str) -> String {
    match writer.strip_prefix("orch:") {
        Some(name) => format!("t-{name}"),
        None => MAIN_THREAD.to_owned(),
    }
}

/// Every file under `root` and its bytes (none when it does not exist).
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(folder) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                stack.push(path.clone());
                out.insert(path, Vec::new());
            } else {
                let bytes = std::fs::read(&path).unwrap_or_default();
                out.insert(path, bytes);
            }
        }
    }
    out
}

/// A journal's lines, each parsed (a line that is not JSON is `Null`).
pub fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .expect("the journal")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or(Value::Null))
        .collect()
}

/// A journal's ops, in order.
pub fn ops(path: &Path) -> Vec<Value> {
    lines(path).into_iter().map(|l| l["op"].clone()).collect()
}

/// The model's node `id` (`decision:01`, `build:02`, `main`, `spec`, `pr`).
pub fn node<'a>(model: &'a Value, id: &str) -> &'a Value {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|n| node_id(n) == id)
        .unwrap_or_else(|| panic!("no node {id} in {}", model["nodes"]))
}

/// A node's id, as an edge names it.
pub fn node_id(node: &Value) -> String {
    match node["type"].as_str() {
        Some("ticket" | "placeholder") => node["id"].as_str().unwrap_or_default().to_owned(),
        Some(other) => other.to_owned(),
        None => String::new(),
    }
}

/// The ids of the model's ticket nodes, in order.
pub fn ticket_ids(model: &Value) -> Vec<String> {
    model["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["type"] == "ticket")
        .map(node_id)
        .collect()
}

/// The model's edges as `from>to`, sorted; `tickets_only` keeps those
/// between two ticket nodes.
pub fn edges(model: &Value, tickets_only: bool) -> Vec<String> {
    let mut out: Vec<String> = model["edges"]
        .as_array()
        .expect("edges")
        .iter()
        .map(|e| {
            (
                e["from"].as_str().unwrap_or_default(),
                e["to"].as_str().unwrap_or_default(),
            )
        })
        .filter(|(from, to)| !tickets_only || (from.contains(':') && to.contains(':')))
        .map(|(from, to)| format!("{from}>{to}"))
        .collect();
    out.sort();
    out
}

/// The names of a node's attached agents, in order.
pub fn agent_names(node: &Value) -> Vec<String> {
    node["agents"]
        .as_array()
        .expect("agents")
        .iter()
        .map(|a| a["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

// ---------------------------------------------------------------------------
// `open`

#[test]
fn open_without_a_t3_thread_fails_with_one_line_and_writes_nothing() {
    // from test/seam1/03-effort-graph.test.ts ("open prints a minted id …"),
    // the session check now the thread check (ADR 0030)
    let w = World::new();
    let (root, scratch) = (w.root(), w.scratch());
    let out = w.run_from(
        None,
        &["open", "--repo", &root, "--scratch", &scratch],
        None,
    );
    assert_eq!(out.code, 1, "{out:?}");
    assert!(out.out.is_empty(), "{out:?}");
    assert_eq!(
        out.err,
        ["agent-flow open: run it from a T3 thread (T3CODE_THREAD_ID is not set)"]
    );
    assert!(w.snapshot().is_empty(), "{:?}", w.snapshot().keys());
}

#[test]
fn open_mints_an_id_stamps_main_and_the_environment_and_a_second_takes_a_suffix() {
    // from test/seam1/03-effort-graph.test.ts ("open prints a minted id; a
    // second open for the same repo and date gets a suffix; both appear on home")
    let w = World::new();
    let first = w.open(&["--title", "rate limiter"]);
    assert_eq!(first, format!("{REPO}-{T0_DATE}"));
    let second = w.open(&[]);
    assert_eq!(second, format!("{REPO}-{T0_DATE}-2"));

    let got = lines(&w.journal(&first));
    assert_eq!(
        got,
        [json!({
            "v": agent_flow_schema::version::CURRENT_VERSION,
            "at": T0,
            "effort": first,
            "writer": "main",
            "op": {
                "verb": "open",
                "repoRoot": w.root(),
                "scratchDir": w.scratch(),
                "title": "rate limiter",
                "environment": crate::fixture::T3_ENVIRONMENT,
                "main": { "harness": "codex-t3", "threadId": MAIN_THREAD },
            },
        })]
    );
    // Both are efforts the `effort` route serves (home's cards are its own
    // area's, from the home compiler).
    for id in [&first, &second] {
        assert_eq!(w.model(id, None)["effort"], json!(id));
    }
}

#[test]
fn open_on_claude_stamps_the_claude_harness_and_session() {
    // new in agent-flow (ADR 0030): on Claude the address carries the session
    let w = World::new();
    let (root, scratch) = (w.root(), w.scratch());
    let mut command = w
        .fixture
        .command(&["open", "--repo", &root, "--scratch", &scratch]);
    command
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .env("CLAUDECODE", "1")
        .env(
            "CLAUDE_CODE_SESSION_ID",
            "9f998988-34c7-4a67-a897-5ad68572aec3",
        );
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!((out.code, out.err.len()), (0, 0), "{out:?}");
    let op = &ops(&w.journal(&out.out[0]))[0];
    assert_eq!(
        op["main"],
        json!({ "harness": "claude-t3", "threadId": MAIN_THREAD,
                "claudeSessionId": "9f998988-34c7-4a67-a897-5ad68572aec3" })
    );
    // Claude Code without the session id is still Claude.
    let mut command = w
        .fixture
        .command(&["open", "--repo", &root, "--scratch", &scratch]);
    command
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .env("CLAUDECODE", "1");
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!((out.code, out.err.len()), (0, 0), "{out:?}");
    let op = &ops(&w.journal(&out.out[0]))[0];
    assert_eq!(
        op["main"],
        json!({ "harness": "claude-t3", "threadId": MAIN_THREAD })
    );
    // The session id alone is Claude too.
    let mut command = w
        .fixture
        .command(&["open", "--repo", &root, "--scratch", &scratch]);
    command
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .env("CLAUDE_CODE_SESSION_ID", "session-2");
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!((out.code, out.err.len()), (0, 0), "{out:?}");
    let effort = out.out[0].clone();
    let op = &ops(&w.journal(&effort))[0];
    assert_eq!(
        op["main"],
        json!({ "harness": "claude-t3", "threadId": MAIN_THREAD, "claudeSessionId": "session-2" })
    );
    // A main-thread write from Claude stamps the same address.
    let mut command = w.fixture.command(&[
        "status",
        "--effort",
        &effort,
        "--as",
        "main",
        "main-thread",
        MAIN_THREAD,
    ]);
    command
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .env("CLAUDECODE", "1")
        .env("CLAUDE_CODE_SESSION_ID", "session-3");
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!(
        (out.code, out.err.as_slice(), out.out.as_slice()),
        (0, &[][..], &["recorded main-thread".to_owned()][..]),
        "{out:?}"
    );
    let op = ops(&w.journal(&effort))
        .pop()
        .expect("the main-thread line");
    assert_eq!(
        op,
        json!({ "verb": "main-thread",
                "main": { "harness": "claude-t3", "threadId": MAIN_THREAD, "claudeSessionId": "session-3" } })
    );
}

/// What the vocabulary says of `value` as the id `var` names.
fn invalid(var: &str, value: &str) -> String {
    match var {
        "T3CODE_THREAD_ID" => ThreadId::try_from(value)
            .expect_err("an invalid thread id")
            .to_string(),
        _ => ClaudeSessionId::try_from(value)
            .expect_err("an invalid session id")
            .to_string(),
    }
}

#[test]
fn open_refuses_a_thread_or_session_id_the_shell_names_badly() {
    // VRB-2: one line, exit 1, no effort
    let w = World::new();
    let (root, scratch) = (w.root(), w.scratch());
    for (thread, session, var, value) in [
        ("bad thread!", None, "T3CODE_THREAD_ID", "bad thread!"),
        (
            MAIN_THREAD,
            Some("short"),
            "CLAUDE_CODE_SESSION_ID",
            "short",
        ),
        (
            MAIN_THREAD,
            Some("has space s"),
            "CLAUDE_CODE_SESSION_ID",
            "has space s",
        ),
    ] {
        let before = w.snapshot();
        let mut command = w
            .fixture
            .command(&["open", "--repo", &root, "--scratch", &scratch]);
        command.env("T3CODE_THREAD_ID", thread);
        if let Some(session) = session {
            command.env("CLAUDE_CODE_SESSION_ID", session);
        }
        let out = Outcome::of(&command.output().expect("the binary runs"));
        assert_eq!((out.code, out.out.len()), (1, 0), "{out:?}");
        assert_eq!(
            out.err,
            [format!("agent-flow open: {var}: {}", invalid(var, value))]
        );
        assert_eq!(w.snapshot(), before);
    }
}

#[test]
fn an_unreadable_environment_id_is_exit_2_for_open_and_status_and_writes_nothing() {
    // VRB-5, ADR 0031: the Environment id is the Instance's; missing or
    // corrupt, it refuses as an instance error does
    let w = World::new();
    let effort = w.open(&[]);
    let id_file = w.instance().t3_environment_id_file();
    let path = id_file.display().to_string();
    let corrupt = "not an id/";
    let cases = [
        (None, "is missing".to_owned()),
        (
            Some(corrupt),
            EnvironmentId::try_from(corrupt)
                .expect_err("a corrupt id")
                .to_string(),
        ),
    ];
    let (root, scratch) = (w.root(), w.scratch());
    for (text, reason) in cases {
        match text {
            None => std::fs::remove_file(&id_file).expect("the id file goes"),
            Some(text) => std::fs::write(&id_file, format!("{text}\n")).expect("a corrupt id"),
        }
        let line = |verb: &str| {
            format!(
                "agent-flow {verb}: T3's Environment id {path}: {reason}; start T3 once in this Environment"
            )
        };
        let before = w.snapshot();
        let out = w.run_from(
            Some(MAIN_THREAD),
            &["open", "--repo", &root, "--scratch", &scratch],
            None,
        );
        assert_eq!((out.code, out.out.len()), (2, 0), "{out:?}");
        assert_eq!(out.err, [line("open")]);
        let out = w.status(&effort, "main", &["next", "there"]);
        assert_eq!((out.code, out.out.len()), (2, 0), "{out:?}");
        assert_eq!(out.err, [line("status")]);
        assert_eq!(w.snapshot(), before);
    }
}

#[test]
fn an_unreadable_clock_is_exit_2_and_one_past_the_calendar_refuses_open() {
    // VRB-5: the Instance's clock unreadable is an instance error, exit 2;
    // a clock past what a date can say refuses `open`'s id, exit 1
    let w = World::new();
    let effort = w.open(&[]);
    let (root, scratch) = (w.root(), w.scratch());
    let clock = w.clock().path().to_path_buf();
    let open = [
        "open",
        "--repo",
        root.as_str(),
        "--scratch",
        scratch.as_str(),
    ];
    std::fs::write(&clock, "soon").expect("a clock that says no time");
    let line = |verb: &str| {
        format!(
            "agent-flow {verb}: test clock {}: must hold epoch milliseconds",
            clock.display()
        )
    };
    let before = w.snapshot();
    let out = w.run_from(Some(MAIN_THREAD), &open, None);
    assert_eq!(
        (out.code, out.out.len(), out.err.clone()),
        (2, 0, vec![line("open")]),
        "{out:?}"
    );
    let out = w.status(&effort, "main", &["next", "there"]);
    assert_eq!(
        (out.code, out.out.len(), out.err.clone()),
        (2, 0, vec![line("status")]),
        "{out:?}"
    );
    assert_eq!(w.snapshot(), before);
    for millis in [u64::MAX, 300_000_000_000_000] {
        w.clock().set(millis);
        let out = w.run_from(Some(MAIN_THREAD), &open, None);
        assert_eq!(
            (out.code, out.out.len(), out.err.len()),
            (1, 0, 1),
            "{out:?}"
        );
        assert!(
            out.err[0].starts_with("agent-flow open: the clock is out of range"),
            "{out:?}"
        );
        assert_eq!(w.snapshot(), before);
    }
}

#[test]
fn open_refuses_a_bad_repo_or_scratch_and_leaves_no_effort() {
    // from test/seam1/03-effort-graph.test.ts ("open refuses an explicit time
    // too, and leaves no effort behind") and matt-board's `open` checks
    let w = World::new();
    let root = w.root();
    let outside = w.fixture.root().join("elsewhere").display().to_string();
    let missing = w.fixture.root().join("missing").display().to_string();
    let cases: [(Vec<&str>, i32, String); 5] = [
        (
            vec!["--repo", &root, "--scratch", &outside],
            1,
            format!("agent-flow open: --scratch {outside} is outside --repo {root}"),
        ),
        (
            vec!["--repo", &missing, "--scratch", &root],
            1,
            format!("agent-flow open: --repo {missing} is not a directory"),
        ),
        (
            vec!["--repo", "/", "--scratch", "/tmp"],
            1,
            "agent-flow open: --repo / is the root directory, not a repo".to_owned(),
        ),
        (vec!["--repo", "repo", "--scratch", &root], 2, String::new()),
        (
            vec!["--repo", &root, "--scratch", &root, "--at", "5"],
            2,
            "agent-flow open: unknown argument --at".to_owned(),
        ),
    ];
    for (extra, code, line) in cases {
        let mut args = vec!["open"];
        args.extend(extra);
        let out = w.run_from(Some(MAIN_THREAD), &args, None);
        assert_eq!(out.code, code, "{args:?}: {out:?}");
        assert!(out.out.is_empty(), "{out:?}");
        assert_eq!(out.err.len(), 1, "{out:?}");
        if !line.is_empty() {
            assert_eq!(out.err[0], line);
        }
    }
    assert!(w.snapshot().is_empty(), "{:?}", w.snapshot().keys());
}

#[test]
fn a_write_from_another_environment_is_refused() {
    // new in agent-flow (ADR 0031): an effort lives in its Environment for life
    let w = World::new();
    let effort = w.open(&[]);
    w.record(&effort, "main", &["next", "here"]);
    let id_file = w.instance().t3_environment_id_file();
    std::fs::write(&id_file, "env-other\n").expect("another Environment");
    let line = w.refused(&effort, "main", &["next", "there"]);
    assert_eq!(
        line,
        format!(
            "agent-flow status: effort {effort} lives in Environment {}, and this is Environment env-other; nothing was written",
            crate::fixture::T3_ENVIRONMENT
        )
    );
}

// ---------------------------------------------------------------------------
// Every op: it writes, confirms, folds; each refusal changes nothing (OP-11)

/// A decision ticket and a build ticket, written into the world's scratch dir.
fn two_tickets(w: &World) -> (String, String) {
    let decision = w.write(
        "issues/01-where.md",
        "# Where the data lives\n\nType: research\nBlocked by: none\n\n## Question\n\nWhere?\n",
    );
    let build = w.write(
        "build-issues/01-store.md",
        "# 01: Token bucket store\n\n**Blocked by:** none\n**Owns:** crates/store/src/bucket.rs\n**Owns:** crates/store/tests/\n**Follows:** RS-5, VRB-7\n\n## What to build\n\nIt.\n",
    );
    (decision, build)
}

#[test]
fn a_ticket_header_keeps_matt_boards_edge_titles() {
    // matt-board's `ticket-header.ts`: `# 03:` alone is a whole title, numbered
    // from the file name; `# ##` keeps `##` as its title.
    let w = World::new();
    let effort = w.open(&[]);
    let bare = w.write("build-issues/03-bare.md", "# 03:\n\n**Blocked by:** none\n");
    let hashes = w.write(
        "issues/04-hashes.md",
        "# ##\n\nType: research\nBlocked by: none\n",
    );
    assert_eq!(
        w.record(&effort, "main", &["ticket", &bare]),
        "recorded ticket B3"
    );
    assert_eq!(
        w.record(&effort, "main", &["ticket", &hashes]),
        "recorded ticket 04"
    );
    let titles: Vec<(Value, Value)> = ops(&w.journal(&effort))[1..]
        .iter()
        .map(|op| (op["id"].clone(), op["title"].clone()))
        .collect();
    assert_eq!(
        titles,
        [
            (json!("build:03"), json!("03:")),
            (json!("decision:04"), json!("##"))
        ]
    );
}

#[test]
fn every_op_writes_confirms_and_folds_into_the_model() {
    // from test/seam1/04-status-record.test.ts (the ops end to end), each
    // confirmation from matt-board's `command/src/verbs/status.ts`
    let w = World::new();
    let effort = w.open(&[]);
    let (decision, build) = two_tickets(&w);
    let card = r#"{"title":"Ship it?","body":"B1 is **ready**.","options":[{"letter":"A","text":"Ship"},{"letter":"B","text":"Wait"}]}"#;
    let rows = r#"[{"subject":"B1","diagnosis":"OFFLINE","rung":1,"reason":"the lane's thread failed; it isn't coming back"}]"#;
    let adr = w.write("docs/adr/0001-sync.md", "# Sync\n");
    let brief = w.write("LANE-01-BRIEF.md", "# Lane 01\n");
    let worktree = w.repo.join(".worktrees/01").display().to_string();
    let table: Vec<(&str, Vec<&str>, Option<&str>, String)> = vec![
        (
            "main",
            vec!["ticket", &decision],
            None,
            "recorded ticket 01".into(),
        ),
        (
            "main",
            vec![
                "ticket",
                &build,
                "--size",
                "S",
                "--stage",
                "Stage 1",
                "--group",
                "alpha",
                "--pin-provider",
                "anthropic",
                "--pin-model",
                "claude-opus-5-5",
            ],
            None,
            "recorded ticket B1".into(),
        ),
        (
            "main",
            vec!["delegate", "B1", "alpha"],
            None,
            "delegated B1 to alpha".into(),
        ),
        (
            "orch:alpha",
            vec!["group", "Exporters"],
            None,
            "recorded group".into(),
        ),
        (
            "orch:alpha",
            vec![
                "state",
                "B1",
                "working",
                "--note",
                "lane up",
                "--other-provider-unavailable",
                "codex quota out",
            ],
            None,
            "recorded B1 working".into(),
        ),
        (
            "orch:alpha",
            vec![
                "attach",
                "Lane-B1",
                "lane",
                "B1",
                "--thread",
                "t-lane-b1",
                "--provider",
                "openai",
                "--model",
                "gpt-6.2-sol",
                "--harness",
                "codex-t3",
                "--brief",
                &brief,
                "--worktree",
                &worktree,
                "--branch",
                "feat/01",
                "--base",
                "feat/limiter",
            ],
            None,
            "attached Lane-B1 to B1".into(),
        ),
        (
            "orch:alpha",
            vec!["detach", "Lane-B1"],
            None,
            "detached Lane-B1".into(),
        ),
        (
            "orch:alpha",
            vec!["next", "review B1"],
            None,
            "recorded next".into(),
        ),
        (
            "main",
            vec!["state", "01", "resolved", "--adr", &adr],
            None,
            "recorded 01 resolved".into(),
        ),
        (
            "main",
            vec!["ask-open", "hard-stop", "--ticket", "B1"],
            Some(card),
            "recorded ask 1: hard-stop B1".into(),
        ),
        (
            "main",
            vec!["ask-open", "fyi"],
            Some(card),
            "recorded ask 2: fyi".into(),
        ),
        (
            "main",
            vec!["ask-closed", "1", "--conversation", "--option", "A"],
            None,
            "recorded ask 1 closed".into(),
        ),
        (
            "main",
            vec!["ask-closed", "2", "--log", "3"],
            None,
            "recorded ask 2 closed".into(),
        ),
        (
            "main",
            vec!["pr-open", "https://github.com/example/repo/pull/7"],
            None,
            "recorded pr-open".into(),
        ),
        (
            "main",
            vec!["documents", &decision, &adr],
            None,
            "recorded 2 documents".into(),
        ),
        (
            "main",
            vec!["drill", "1"],
            Some(rows),
            "recorded drill 1".into(),
        ),
        ("main", vec!["drill", "0"], None, "recorded drill 0".into()),
        (
            "main",
            vec!["main-thread", MAIN_THREAD],
            None,
            "recorded main-thread".into(),
        ),
        (
            "main",
            vec!["next", "ship it"],
            None,
            "recorded next".into(),
        ),
    ];
    for (k, (writer, args, stdin, line)) in table.iter().enumerate() {
        w.clock().set(T0 + 1000 * (k as u64 + 1));
        assert_eq!(
            &w.record_in(&effort, writer, args, *stdin),
            line,
            "{args:?}"
        );
    }
    let main_ops: Vec<String> = ops(&w.journal(&effort))
        .iter()
        .map(|op| op["verb"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        main_ops,
        [
            "open",
            "ticket",
            "ticket",
            "delegate",
            "state",
            "ask-open",
            "ask-open",
            "ask-closed",
            "ask-closed",
            "pr-open",
            "documents",
            "drill",
            "drill",
            "main-thread",
            "next"
        ]
    );
    let orch_ops: Vec<String> = ops(&w.orch_journal(&effort, "alpha"))
        .iter()
        .map(|op| op["verb"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(orch_ops, ["group", "state", "attach", "detach", "next"]);

    // The header the command parsed, as journalled.
    let ticket = &ops(&w.journal(&effort))[2];
    assert_eq!(
        ticket,
        &json!({ "verb": "ticket", "path": build, "size": "S", "stage": "Stage 1", "group": "alpha",
            "id": "build:01", "title": "Token bucket store", "type": null, "blockers": [],
            "owns": ["crates/store/src/bucket.rs", "crates/store/tests/"], "follows": ["RS-5", "VRB-7"],
            "pin": { "provider": "anthropic", "model": "claude-opus-5-5" } })
    );
    // A Card and drill rows read on stdin are recorded unchanged.
    let main = ops(&w.journal(&effort));
    assert_eq!(
        main[5]["card"],
        serde_json::from_str::<Value>(card).expect("the Card")
    );
    assert_eq!(main[8]["via"], json!({ "kind": "log", "n": 3 }));
    assert_eq!(
        main[11]["rows"],
        json!([{ "subject": "build:01", "diagnosis": "OFFLINE", "rung": 1,
                 "reason": "the lane's thread failed; it isn't coming back" }])
    );

    // Folded into the model.
    let m = w.model(&effort, None);
    let b1 = node(&m, "build:01");
    assert_eq!(b1["owner"], "orch:alpha", "{b1}");
    assert_eq!(b1["recorded"]["state"], "working");
    assert_eq!(b1["recorded"]["note"], "lane up");
    assert_eq!(
        b1["recorded"]["otherProviderUnavailable"],
        "codex quota out"
    );
    assert_eq!(
        b1["pin"],
        json!({ "provider": "anthropic", "model": "claude-opus-5-5" })
    );
    assert_eq!(b1["group"], "alpha");
    assert_eq!(b1["stage"], "Stage 1");
    assert_eq!(b1["size"], "S");
    assert_eq!(
        b1["owns"],
        json!(["crates/store/src/bucket.rs", "crates/store/tests/"])
    );
    assert_eq!(b1["follows"], json!(["RS-5", "VRB-7"]));
    assert_eq!(b1["agents"], json!([]));
    assert_eq!(b1["pastAgents"][0]["name"], "Lane-B1");
    assert_eq!(b1["asks"], json!([]));
    let d1 = node(&m, "decision:01");
    assert_eq!(d1["recorded"]["state"], "resolved");
    assert_eq!(
        d1["recorded"]["resolution"],
        json!({ "kind": "adr", "path": adr })
    );
    let main_node = node(&m, "main");
    assert_eq!(
        main_node["pr"]["url"],
        "https://github.com/example/repo/pull/7"
    );
    assert_eq!(
        main_node["address"],
        json!({ "harness": "codex-t3", "threadId": MAIN_THREAD })
    );
    assert_eq!(main_node["threads"].as_array().map(Vec::len), Some(2));
    let next: Vec<(&str, &str)> = m["next"]
        .as_array()
        .expect("next")
        .iter()
        .map(|n| {
            (
                n["writer"].as_str().unwrap_or_default(),
                n["line"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        next,
        [("main", "ship it"), ("orch:alpha", "review B1")],
        "{}",
        m["next"]
    );
    let asks: Vec<(u64, &str, &str)> = m["asks"]
        .as_array()
        .expect("asks")
        .iter()
        .map(|a| {
            (
                a["ask"].as_u64().unwrap_or_default(),
                a["kind"].as_str().unwrap_or_default(),
                a["status"]["kind"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        asks,
        [(1, "hard-stop", "closed"), (2, "fyi", "closed")],
        "{}",
        m["asks"]
    );
}

#[test]
fn each_refusal_is_one_line_and_leaves_every_journal_unchanged() {
    // from test/seam1/03-effort-graph.test.ts ("a refused write prints one
    // line and leaves the journal byte-for-byte unchanged") and
    // test/seam1/04-status-record.test.ts (`refused`)
    let w = World::new();
    let effort = w.open(&[]);
    let (decision, build) = two_tickets(&w);
    w.record(&effort, "main", &["ticket", &decision]);
    w.record(&effort, "main", &["ticket", &build]);
    // The bad tickets of 03's fixtures, the build ticket numbered zero included.
    let bad = w.place("03-effort-graph/bad");
    let (no_title, bad_blocker, build_zero) = (
        &bad["05-no-title.md"],
        &bad["06-bad-blocker.md"],
        &bad["00-nothing.md"],
    );
    let zero = w.write("bad/00-zero.md", "# Nothing\n\nType: grilling\n");
    let big = w.write(
        "bad/10-big.md",
        "# 1234567890: Big\n\n**Blocked by:** none\n",
    );
    let big_blocker = w.write(
        "bad/11-big.md",
        "# 11: Big blocker\n\n**Blocked by:** 1234567890\n",
    );
    let plain = w.write("bad/15-plain.md", "# Plain\n\nJust prose.\n");
    let two_blocked = w.write(
        "bad/13-two.md",
        "# 13: Two\n\n**Blocked by:** none\n**Blocked by:** 01\n",
    );
    let two_types = w.write("bad/14-types.md", "# Two types\n\nType: a\nType: b\n");
    let empty_type = w.write(
        "bad/16-empty-type.md",
        "# Empty type\n\nType:\nBlocked by: none\n",
    );
    let long_title = w.write(
        "bad/17-long.md",
        &format!("# {}\n\nType: research\n", "x".repeat(501)),
    );
    let two_follows = w.write(
        "bad/18-follows.md",
        "# 18: Follows\n\n**Blocked by:** none\n**Follows:** RS-1\n**Follows:** RS-2\n",
    );
    let numberless = w.write(
        "bad/numberless.md",
        "# Numberless\n\n**Blocked by:** none\n",
    );
    let nameless = w.write("bad/question.md", "# Question\n\nType: research\n");
    let long_type = w.write(
        "bad/19-type.md",
        &format!("# Long type\n\nType: {}\n", "t".repeat(501)),
    );
    let empty_rule = w.write(
        "bad/12-rule.md",
        "# 12: Rule\n\n**Blocked by:** none\n**Follows:** RS-1, , RS-2\n",
    );
    let missing = w
        .repo
        .join(SCRATCH)
        .join("issues/99-missing.md")
        .display()
        .to_string();
    let bad_owns = w.write(
        "bad/07-owns.md",
        "# 07: Owns\n\n**Blocked by:** none\n**Owns:** /abs/path.rs\n",
    );
    let twice = w.write(
        "bad/08-twice.md",
        "# 08: Twice\n\n**Blocked by:** none\n**Owns:** a.rs\n**Owns:** a.rs\n",
    );
    let bad_rule = w.write(
        "bad/09-rule.md",
        "# 09: Rule\n\n**Blocked by:** none\n**Follows:** RS-1, nope\n",
    );
    let cases: Vec<(&str, Vec<&str>, Option<&str>, &str)> = vec![
        (
            "main",
            vec!["ticket", no_title],
            None,
            "the header has no `# <title>` line first",
        ),
        (
            "main",
            vec!["ticket", bad_blocker],
            None,
            "blocker \"seven\" is not a ticket number",
        ),
        ("main", vec!["ticket", &missing], None, "cannot read ticket"),
        (
            "main",
            vec!["ticket", &zero],
            None,
            "a ticket number starts at 1",
        ),
        (
            "main",
            vec!["ticket", build_zero],
            None,
            "a ticket number starts at 1",
        ),
        (
            "main",
            vec!["ticket", &big],
            None,
            "ticket number 1234567890 has more than 9 digits",
        ),
        (
            "main",
            vec!["ticket", &big_blocker],
            None,
            "blocker \"1234567890\" is not a ticket number",
        ),
        ("main", vec!["ticket", &empty_rule], None, "**Follows:**"),
        (
            "main",
            vec!["ticket", &numberless],
            None,
            "no ticket number: neither the title (`# NN: …`) nor the file name (`NN-….md`) gives one",
        ),
        (
            "main",
            vec!["ticket", &nameless],
            None,
            "no ticket number: the file name does not start with one (`NN-….md`)",
        ),
        ("main", vec!["ticket", &long_type], None, "the Type line: "),
        (
            "main",
            vec!["ticket", &plain],
            None,
            "the header is neither a decision ticket's (Type: line) nor a build ticket's (**Blocked by:** line)",
        ),
        (
            "main",
            vec!["ticket", &two_blocked],
            None,
            "the header has more than one Blocked by line",
        ),
        (
            "main",
            vec!["ticket", &two_types],
            None,
            "the header has more than one Type line",
        ),
        (
            "main",
            vec!["ticket", &empty_type],
            None,
            "the header's Type line is empty",
        ),
        ("main", vec!["ticket", &long_title], None, "the title: "),
        (
            "main",
            vec!["ticket", &two_follows],
            None,
            "the header has more than one Follows line",
        ),
        (
            "main",
            vec!["ticket", &bad_owns],
            None,
            "**Owns:** entry \"/abs/path.rs\"",
        ),
        ("main", vec!["ticket", &twice], None, "is listed twice"),
        ("main", vec!["ticket", &bad_rule], None, "**Follows:**"),
        (
            "main",
            vec!["state", "01", "merged", "--sha", "a41c9e2"],
            None,
            "state",
        ),
        ("main", vec!["state", "B1", "merged"], None, "sha"),
        ("main", vec!["state", "01", "resolved"], None, "resolved"),
        ("main", vec!["state", "07", "claimed"], None, "not recorded"),
        ("main", vec!["delegate", "B9", "alpha"], None, "B9"),
        ("orch:alpha", vec!["next", "starting"], None, "group"),
        ("orch:alpha", vec!["delegate", "B1", "alpha"], None, "main"),
        ("main", vec!["detach", "nobody"], None, "nobody"),
        (
            "main",
            vec![
                "attach",
                "Helper-9",
                "helper",
                "09",
                "--agent-id",
                "a9",
                "--provider",
                "openai",
                "--model",
                "gpt-6-luna",
                "--harness",
                "codex-t3",
            ],
            None,
            "09",
        ),
        (
            "main",
            vec!["ask-closed", "4", "--conversation", "--text", "yes"],
            None,
            "4",
        ),
        ("main", vec!["ask-open", "fyi"], None, "nothing on stdin"),
        (
            "main",
            vec!["ask-open", "fyi"],
            Some("{ not json"),
            "the Card on stdin",
        ),
        ("main", vec!["drill", "1"], Some("[]"), "drill 1"),
        (
            "main",
            vec!["main-thread", "t-somebody-else"],
            None,
            "is not this thread",
        ),
        (
            "main",
            vec!["pr-open", "https://github.com/x/y/pull/1?token=s"],
            None,
            "no query",
        ),
    ];
    for (writer, args, stdin, part) in cases {
        let line = w.refused_in(&effort, writer, &args, stdin);
        assert!(line.contains(part), "{args:?}: {line}");
    }
    // Stdin that is not text: one line, nothing written.
    let before = w.snapshot();
    let mut command = w.fixture.command(&[
        "status", "--effort", &effort, "--as", "main", "ask-open", "fyi",
    ]);
    command
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .write_stdin(vec![0xff, 0xfe, 0xfd]);
    let out = Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!(
        (out.code, out.err.len(), out.out.len()),
        (1, 1, 0),
        "{out:?}"
    );
    assert_eq!(
        out.err[0],
        "agent-flow status: cannot read stdin: stream did not contain valid UTF-8"
    );
    assert_eq!(w.snapshot(), before);
    // A main-thread write from a thread or session the shell names badly.
    for (thread, session, var, value) in [
        ("bad thread!", None, "T3CODE_THREAD_ID", "bad thread!"),
        (
            MAIN_THREAD,
            Some("short"),
            "CLAUDE_CODE_SESSION_ID",
            "short",
        ),
    ] {
        let before = w.snapshot();
        let mut command = w.fixture.command(&[
            "status",
            "--effort",
            &effort,
            "--as",
            "main",
            "main-thread",
            MAIN_THREAD,
        ]);
        command.env("T3CODE_THREAD_ID", thread);
        if let Some(session) = session {
            command.env("CLAUDE_CODE_SESSION_ID", session);
        }
        let out = Outcome::of(&command.output().expect("the binary runs"));
        assert_eq!((out.code, out.out.len()), (1, 0), "{out:?}");
        assert_eq!(
            out.err,
            [format!("agent-flow status: {var}: {}", invalid(var, value))]
        );
        assert_eq!(w.snapshot(), before);
    }
    // A usage error is exit 2, one line, and changes nothing either.
    for args in [
        vec!["state", "B1", "done"],
        vec!["next", "ship", "--at", "1790000000000"],
        vec!["state", "01", "claimed", "--time=1790000000000"],
        vec!["ticket", "relative/path.md"],
        vec!["ticket", &build, "--size", "XL"],
    ] {
        let before = w.snapshot();
        let out = w.status(&effort, "main", &args);
        assert_eq!(
            (out.code, out.err.len(), out.out.len()),
            (2, 1, 0),
            "{args:?}: {out:?}"
        );
        assert_eq!(w.snapshot(), before);
    }
    // A write naming an effort that does not exist.
    let before = w.snapshot();
    let out = w.status("repo-2025-01-01", "main", &["next", "hello"]);
    assert_eq!(
        (out.code, out.err.as_slice()),
        (1, &["agent-flow status: effort repo-2025-01-01 is not open: it has no readable open line".to_owned()][..])
    );
    assert_eq!(w.snapshot(), before);
    // The journal holds exactly the accepted writes.
    let verbs: Vec<Value> = ops(&w.journal(&effort))
        .into_iter()
        .map(|op| op["verb"].clone())
        .collect();
    assert_eq!(verbs, ["open", "ticket", "ticket"]);
}

#[test]
fn a_drill_record_from_a_quoted_here_document_records_its_rows_unchanged() {
    // the carried bug (spec "Testing Decisions"): a reason holding a `'`,
    // run back through a shell as a quoted here-document, records
    let w = World::new();
    let effort = w.open(&[]);
    let (_, build) = two_tickets(&w);
    w.record(&effort, "main", &["ticket", &build]);
    let script = format!(
        "agent-flow status --effort {effort} --as main drill 1 <<'JSON'\n[{{\"subject\":\"B1\",\"diagnosis\":\"OFFLINE\",\"rung\":2,\"reason\":\"the lane's thread failed; it isn't coming back\"}}]\nJSON\n"
    );
    let mut command = std::process::Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(&script)
        .env_clear()
        .envs(w.fixture.env())
        .env("PATH", format!("{}:/usr/bin:/bin", bin_dir().display()))
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .current_dir(w.fixture.home());
    let out = Outcome::of(&command.output().expect("the shell runs"));
    assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
    assert_eq!(out.out, ["recorded drill 1"]);
    let last = ops(&w.journal(&effort)).pop().expect("a line");
    assert_eq!(
        last["rows"],
        json!([{ "subject": "build:01", "diagnosis": "OFFLINE", "rung": 2,
                 "reason": "the lane's thread failed; it isn't coming back" }])
    );
}

/// The folder holding the built binary.
fn bin_dir() -> PathBuf {
    Path::new(crate::fixture::BINARY)
        .parent()
        .expect("the binary's folder")
        .to_path_buf()
}

#[test]
fn attach_takes_agent_id_only_for_a_helper_and_thread_for_every_other_role() {
    // from test/seam1/32-agent-marks.test.ts (attached agents), now with a
    // thread for every Sub-session and an agent id only for a helper (ADR 0033)
    let w = World::new();
    let effort = w.open(&[]);
    let (decision, _) = two_tickets(&w);
    w.record(&effort, "main", &["ticket", &decision]);
    let brief = w.write("ROOM-01-BRIEF.md", "# Room 01\n");
    let model = [
        "--provider",
        "anthropic",
        "--model",
        "claude-opus-5-5",
        "--harness",
        "claude-t3",
    ];
    let with = |args: &[&str]| -> Vec<String> {
        args.iter()
            .chain(model.iter())
            .map(|a| (*a).to_owned())
            .collect()
    };
    let helper = with(&[
        "attach",
        "Helper-1",
        "helper",
        "01",
        "--agent-id",
        "a1b2-c3",
    ]);
    let helper: Vec<&str> = helper.iter().map(String::as_str).collect();
    assert_eq!(
        w.record(&effort, "main", &helper),
        "attached Helper-1 to 01"
    );
    let room = with(&[
        "attach",
        "Room-01",
        "room",
        "01",
        "--thread",
        "t-room-01",
        "--brief",
        &brief,
    ]);
    let room: Vec<&str> = room.iter().map(String::as_str).collect();
    assert_eq!(w.record(&effort, "main", &room), "attached Room-01 to 01");
    let refusals: [(Vec<String>, &str); 5] = [
        (
            with(&[
                "attach",
                "Room-02",
                "room",
                "01",
                "--thread",
                "t-r2",
                "--brief",
                &brief,
                "--agent-id",
                "a1b2-c4",
            ]),
            "agentId: --agent-id is only for a helper, not a room",
        ),
        (
            with(&["attach", "Helper-2", "helper", "01", "--thread", "t-helper"]),
            "thread: a helper has no thread of its own: give --agent-id",
        ),
        (
            with(&["attach", "Room-03", "room", "01", "--brief", &brief]),
            "thread: a room is attached with --thread",
        ),
        (
            vec![
                "attach".into(),
                "Helper-3".into(),
                "helper".into(),
                "01".into(),
                "--agent-id".into(),
                "x1".into(),
            ],
            "agent: an agent is attached with its provider and model",
        ),
        (
            with(&["attach", "Room-04", "room", "01", "--thread", "t-r4"]),
            "brief: a room is attached with its brief",
        ),
    ];
    for (args, line) in refusals {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(
            w.refused(&effort, "main", &args),
            format!("agent-flow status: {line}")
        );
    }
    // The graph draws each agent's provider, model and Harness.
    let m = w.model(&effort, None);
    let agents = &node(&m, "decision:01")["agents"];
    assert_eq!(agents[0]["name"], "Helper-1");
    assert_eq!(agents[0]["agentId"], "a1b2-c3");
    assert_eq!(agents[0]["thread"], Value::Null);
    assert_eq!(agents[0]["subSession"], false);
    assert_eq!(agents[1]["name"], "Room-01");
    assert_eq!(agents[1]["thread"], "t-room-01");
    assert_eq!(agents[1]["subSession"], true);
    for agent in agents.as_array().expect("agents") {
        assert_eq!(
            agent["agent"],
            json!({ "provider": "anthropic", "model": "claude-opus-5-5" })
        );
        assert_eq!(agent["harness"], "claude-t3");
    }
}

// ---------------------------------------------------------------------------
// The efforts' lock

/// Holds the efforts' lock as another writer would: an exclusive `flock` on
/// the efforts directory, until dropped.
fn hold_lock(w: &World) -> std::fs::File {
    let dir = w.instance().efforts_dir();
    let lock = std::fs::File::open(&dir).expect("the efforts directory");
    lock.lock().expect("the lock");
    lock
}

/// The `next` lines of main's journal, in order.
fn next_lines(w: &World, effort: &str) -> Vec<String> {
    ops(&w.journal(effort))
        .iter()
        .filter(|op| op["verb"] == "next")
        .map(|op| op["line"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_held_lock_delays_the_write_until_it_is_released() {
    // from test/seam1/03-effort-graph.test.ts ("a held lock delays the write
    // until it is released"), the lock directory now a `flock`
    let w = World::new();
    let effort = w.open(&[]);
    let lock = hold_lock(&w);
    let thread = writer_thread("main");
    let mut command = std::process::Command::new(crate::fixture::BINARY);
    command
        .args([
            "status",
            "--effort",
            &effort,
            "--as",
            "main",
            "next",
            "after the lock",
        ])
        .env_clear()
        .envs(w.fixture.env())
        .env("T3CODE_THREAD_ID", &thread)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = command.spawn().expect("the binary starts");
    // The clock does not move: the write waits for the lock, however slow the box.
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(next_lines(&w, &effort), Vec::<String>::new());
    drop(lock);
    let out = Outcome::of(&child.wait_with_output().expect("the write ends"));
    assert_eq!(
        (out.code, out.out.as_slice()),
        (0, &["recorded next".to_owned()][..]),
        "{out:?}"
    );
    assert_eq!(next_lines(&w, &effort), ["after the lock"]);
}

#[test]
fn a_lock_held_past_the_wait_on_the_instance_clock_refuses_the_write() {
    // new in agent-flow (ticket 45): the lock wait runs on the Instance's
    // clock, so only the test moves it past LOCK_WAIT
    let w = World::new();
    let effort = w.open(&[]);
    let before = w.snapshot();
    let lock = hold_lock(&w);
    let mut command = std::process::Command::new(crate::fixture::BINARY);
    command
        .args([
            "status", "--effort", &effort, "--as", "main", "next", "never",
        ])
        .env_clear()
        .envs(w.fixture.env())
        .env("T3CODE_THREAD_ID", MAIN_THREAD)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn().expect("the binary starts");
    // The write starts its wait whenever the box lets it: move the clock past
    // LOCK_WAIT again until it gives up, within a bound that fails the test.
    let bound = std::time::Instant::now() + crate::fixture::COMMAND_TIMEOUT;
    while child.try_wait().expect("the write runs").is_none() {
        assert!(std::time::Instant::now() < bound, "the write never gave up");
        w.clock()
            .advance(agent_flow_store::journal_write::LOCK_WAIT + Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = Outcome::of(&child.wait_with_output().expect("the write ends"));
    drop(lock);
    assert_eq!(out.code, 1, "{out:?}");
    assert_eq!(
        out.err,
        ["agent-flow status: another write holds the Records' lock; nothing was written"]
    );
    assert_eq!(w.snapshot(), before);
}

#[test]
fn two_concurrent_status_writes_never_interleave_a_line() {
    // from test/seam1/03-effort-graph.test.ts ("concurrent writes all land,
    // one line each")
    let w = World::new();
    let effort = w.open(&[]);
    let long = "x".repeat(450);
    let children: Vec<_> = (0..8)
        .map(|k| {
            let line = format!("writer {k} {long}");
            let mut command = std::process::Command::new(crate::fixture::BINARY);
            command
                .args(["status", "--effort", &effort, "--as", "main", "next", &line])
                .env_clear()
                .envs(w.fixture.env())
                .env("T3CODE_THREAD_ID", MAIN_THREAD)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            command.spawn().expect("the binary starts")
        })
        .collect();
    for child in children {
        let out = Outcome::of(&child.wait_with_output().expect("the write ends"));
        assert_eq!((out.code, out.err.len()), (0, 0), "{out:?}");
    }
    let text = std::fs::read_to_string(w.journal(&effort)).expect("the journal");
    assert!(text.ends_with('\n'));
    let mut seen: Vec<String> = text
        .lines()
        .skip(1)
        .map(|l| {
            let v: Value = serde_json::from_str(l).expect("every line whole");
            let line = v["op"]["line"].as_str().unwrap_or_default().to_owned();
            assert!(line.ends_with(&long));
            line[..8].to_owned()
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        (0..8).map(|k| format!("writer {k}")).collect::<Vec<_>>()
    );
}

#[test]
fn the_command_stamps_every_write_with_the_clock_never_before_the_last() {
    // from test/seam1/03-effort-graph.test.ts ("the command stamps every
    // write with the test clock", "a clock stepped back never stamps a write
    // before the Record's last one")
    let w = World::new();
    let effort = w.open(&[]);
    w.clock().set(T0 + 50_000);
    w.record(&effort, "main", &["next", "ahead"]);
    w.clock().set(T0 + 20_000);
    w.record(&effort, "main", &["next", "behind"]);
    let stamps: Vec<Value> = lines(&w.journal(&effort))
        .into_iter()
        .map(|l| l["at"].clone())
        .collect();
    assert_eq!(stamps, [json!(T0), json!(T0 + 50_000), json!(T0 + 50_000)]);
}

// ---------------------------------------------------------------------------
// The rest of the Status Record (from test/seam1/04-status-record.test.ts)
//
// Main and Orchs write through the binary: Groups, delegation, Stages,
// sizes, attached agents, main's asks and PR, and the Documents each Record
// points at. Two Records claiming one ticket's state, and headers written by
// non-owners, are persisted-source fixtures: the command refuses those
// writes, so their journal lines are written straight into the Records.
//
// Adapted or dropped from matt-board, and why:
// - "after a write, every pointed-at Document has a copy in the effort
//   folder" and "editing the live file and writing again refreshes the
//   copy": dropped. agent-flow copies a Document lazily, when it is read
//   (store/documents.rs, ticket 59, decision C10), never on a write; the
//   copy-for-alpha check in the header-owner case goes with them.
// - "a documents write naming a file that cannot be read is refused":
//   dropped. agent-flow has no such rule; a Record may point at a file that
//   is not there yet.
// - main's asks: matt-board's "only one ask at a time" and "no content"
//   refusals are dropped, since agent-flow reversed both (ADR 0023: several
//   asks open at once, each with its Card on stdin). Ported instead: closing
//   an unknown or an already-closed ask is refused.
// - Merging a ticket no longer detaches the Orch main attached to it: an
//   Orch serves its whole Group (crates/compiler/src/ownership.rs, "Agents"),
//   so the Group stays working until main detaches it, and a ticket node
//   lists no Orch (main's node does).
// - A Lane's `orch` is the Orch's attachment, not its name; an ask's view
//   lives in the model's `asks` (main's `askFlag` for one naming no ticket,
//   a ticket's `asks` for one naming it).

/// The commit SHA the fixtures merge with.
const SHA: &str = "0123abc";

/// A Card for an ask, on stdin.
const CARD: &str = r#"{"title":"Ship it?","body":"B1 is **ready**.","options":[{"letter":"A","text":"Ship"},{"letter":"B","text":"Wait"}]}"#;

/// Borrows each argument.
fn strs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// `attach <name> <role> <ticket>` with every flag its role needs: a thread
/// and a brief for a Sub-session, an agent id for a helper, a worktree,
/// branch and base for a lane, and always the provider, model and Harness.
fn attach_args(w: &World, name: &str, role: &str, ticket: &str) -> Vec<String> {
    let mut args: Vec<String> = ["attach", name, role, ticket].map(str::to_owned).to_vec();
    if role == "helper" {
        args.extend(["--agent-id".to_owned(), format!("a-{name}")]);
    } else {
        let brief = w.write(&format!("briefs/{name}.md"), "# Brief\n");
        args.extend([
            "--thread".to_owned(),
            format!("t-{name}"),
            "--brief".to_owned(),
            brief,
        ]);
    }
    if role == "lane" {
        let worktree = w.repo.join(".worktrees").join(name).display().to_string();
        args.extend([
            "--worktree".to_owned(),
            worktree,
            "--branch".to_owned(),
            format!("feat/{name}"),
            "--base".to_owned(),
            "feat/exports".to_owned(),
        ]);
    }
    args.extend(
        [
            "--provider",
            "anthropic",
            "--model",
            "claude-opus-5-5",
            "--harness",
            "claude-t3",
        ]
        .map(str::to_owned),
    );
    args
}

/// An attach that must land.
fn attach(w: &World, effort: &str, writer: &str, name: &str, role: &str, ticket: &str) -> String {
    w.record(effort, writer, &strs(&attach_args(w, name, role, ticket)))
}

/// An attach that must be refused; its line.
fn attach_refused(
    w: &World,
    effort: &str,
    writer: &str,
    name: &str,
    role: &str,
    ticket: &str,
) -> String {
    w.refused(effort, writer, &strs(&attach_args(w, name, role, ticket)))
}

/// A usage error: exit 2, one line on stderr, nothing on stdout, and the
/// efforts directory byte-for-byte unchanged.
fn usage_refused(w: &World, effort: &str, writer: &str, args: &[&str]) {
    let before = w.snapshot();
    let out = w.status(effort, writer, args);
    assert_eq!(
        (out.code, out.err.len(), out.out.len()),
        (2, 1, 0),
        "{args:?}: {out:?}"
    );
    assert_eq!(w.snapshot(), before, "{args:?}: the efforts changed");
}

/// The model's `key` list as `key` → item.
fn keyed<'a>(model: &'a Value, list: &str, key: &str) -> &'a Value {
    model[list]
        .as_array()
        .expect("a list")
        .iter()
        .find(|item| item["key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {}", model[list]))
}

/// The ops of a journal whose verb is one of `verbs`.
fn ops_of(path: &Path, verbs: &[&str]) -> Vec<Value> {
    ops(path)
        .into_iter()
        .filter(|op| verbs.iter().any(|v| op["verb"] == *v))
        .collect()
}

/// The writers of the model's moments, in order.
fn moment_writers(model: &Value, keep: impl Fn(u64) -> bool) -> Vec<String> {
    model["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .filter(|m| keep(m["at"].as_u64().unwrap_or_default()))
        .map(|m| m["writer"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// A Record line as the command journals it.
fn envelope(effort: &str, at: u64, writer: &str, op: Value) -> Value {
    json!({ "v": agent_flow_schema::version::CURRENT_VERSION, "at": at, "effort": effort,
            "writer": writer, "op": op })
}

/// The `open` line of a persisted effort in `w`'s repo.
fn open_op(w: &World) -> Value {
    json!({ "verb": "open", "repoRoot": w.root(), "scratchDir": w.scratch(),
            "environment": crate::fixture::T3_ENVIRONMENT,
            "main": { "harness": "codex-t3", "threadId": MAIN_THREAD } })
}

/// Writes a journal's lines, each a JSON value or (a string) a raw line.
fn write_journal(path: &Path, lines: &[Value]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    let text: String = lines
        .iter()
        .map(|line| match line {
            Value::String(raw) => format!("{raw}\n"),
            other => format!("{other}\n"),
        })
        .collect();
    std::fs::write(path, text).expect("the journal");
}

/// The world with its daemon stopped and started again.
fn restart(w: World) -> World {
    let World {
        fixture,
        daemon,
        repo,
    } = w;
    daemon.stop(Duration::from_secs(10));
    let daemon = fixture.daemon();
    World {
        fixture,
        daemon,
        repo,
    }
}

/// A placed fixture file's absolute path.
fn file(files: &BTreeMap<String, String>, name: &str) -> String {
    files
        .get(name)
        .unwrap_or_else(|| panic!("no fixture file {name}"))
        .clone()
}

// -- A master build: Groups, delegation and Stages

/// The master build's effort and its placed files.
struct Master {
    effort: String,
    files: BTreeMap<String, String>,
}

impl Master {
    /// Build ticket `n`'s path.
    fn b(&self, n: u32) -> String {
        let prefix = format!("build-issues/0{n}-");
        self.files
            .iter()
            .find(|(k, _)| k.starts_with(&prefix))
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("no build ticket {n}"))
    }
}

/// Stage one: the effort, and each Orch's Group.
fn master_groups(w: &World) -> Master {
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    w.record(&effort, "orch:alpha", &["group", "Exporters and queue"]);
    w.record(&effort, "orch:beta", &["group", "Pages"]);
    Master { effort, files }
}

/// Stage two: build tickets with Groups, Stages and sizes, delegated.
fn master_tickets(w: &World, m: &Master) {
    let e = &m.effort;
    let (b1, b2, b3, b4, b5) = (m.b(1), m.b(2), m.b(3), m.b(4), m.b(5));
    w.record(
        e,
        "main",
        &[
            "ticket", &b1, "--group", "alpha", "--stage", "Stage 1", "--size", "S",
        ],
    );
    w.record(
        e,
        "main",
        &["ticket", &b2, "--group", "alpha", "--size", "L"],
    );
    w.record(e, "main", &["ticket", &b3, "--group", "beta"]);
    w.record(e, "main", &["ticket", &b4, "--stage", "Stage 2"]);
    w.record(e, "main", &["ticket", &b5, "--stage", "Stage 2"]);
    w.record(e, "main", &["delegate", "B1", "alpha"]);
    w.record(e, "main", &["delegate", "B2", "alpha"]);
    w.record(e, "main", &["delegate", "B3", "beta"]);
}

/// Stage three: the owners write their tickets' states.
fn master_states(w: &World, m: &Master) {
    let e = &m.effort;
    w.record(e, "orch:alpha", &["state", "B1", "working"]);
    w.record(e, "main", &["state", "B4", "working"]);
    w.record(
        e,
        "orch:alpha",
        &["ticket", &m.b(1), "--stage", "Stage 1", "--size", "S"],
    );
}

#[test]
fn an_orchs_first_write_names_its_group_in_its_own_status_record() {
    // from test/seam1/04-status-record.test.ts ("an Orch's first write names
    // its Group, in its own Status Record")
    let w = World::new();
    w.place("04-status-record");
    let effort = w.open(&[]);
    let line = w.refused(&effort, "orch:alpha", &["next", "starting"]);
    assert!(line.contains("group"), "{line}");
    assert!(!w.orch_journal(&effort, "alpha").exists());
    assert_eq!(
        w.record(&effort, "orch:alpha", &["group", "Exporters and queue"]),
        "recorded group"
    );
    w.record(&effort, "orch:beta", &["group", "Pages"]);
    assert_eq!(
        ops(&w.orch_journal(&effort, "alpha")),
        [json!({ "verb": "group", "title": "Exporters and queue" })]
    );
    // An Orch never writes main's verbs.
    let line = w.refused_in(&effort, "orch:alpha", &["ask-open", "fyi"], Some(CARD));
    assert_eq!(line, "agent-flow status: ask-open is written only by main");
    let line = w.refused(&effort, "orch:alpha", &["delegate", "B1", "alpha"]);
    assert_eq!(line, "agent-flow status: delegate is written only by main");
}

#[test]
fn main_records_build_tickets_with_a_group_a_stage_and_a_size_then_delegates_them() {
    // from test/seam1/04-status-record.test.ts ("main records build tickets
    // with a Group, a Stage and a size, then delegates them")
    let w = World::new();
    let m = master_groups(&w);
    master_tickets(&w, &m);
    // A ticket in one Orch's Group is never delegated to another; an
    // unrecorded ticket is never delegated.
    let line = w.refused(&m.effort, "main", &["delegate", "B1", "beta"]);
    assert_eq!(
        line,
        "agent-flow status: B1 is in alpha's Group, not beta's"
    );
    let line = w.refused(&m.effort, "main", &["delegate", "B9", "alpha"]);
    assert!(line.contains("B9"), "{line}");
    let delegations = ops_of(&w.journal(&m.effort), &["delegate"]);
    assert_eq!(
        delegations,
        [
            json!({ "verb": "delegate", "ticket": "build:01", "orch": "alpha" }),
            json!({ "verb": "delegate", "ticket": "build:02", "orch": "alpha" }),
            json!({ "verb": "delegate", "ticket": "build:03", "orch": "beta" }),
        ]
    );
}

#[test]
fn after_delegation_only_that_orchs_status_record_writes_the_tickets_state() {
    // from test/seam1/04-status-record.test.ts ("after delegation only that
    // Orch's Status Record writes the ticket's state")
    let w = World::new();
    let m = master_groups(&w);
    master_tickets(&w, &m);
    let e = &m.effort;
    let line = w.refused(e, "main", &["state", "B1", "working"]);
    assert!(line.contains("orch:alpha"), "{line}");
    w.refused(e, "orch:beta", &["state", "B1", "working"]);
    w.record(e, "orch:alpha", &["state", "B1", "working"]);
    // Undelegated tickets stay main's.
    w.record(e, "main", &["state", "B4", "working"]);
    w.refused(e, "orch:alpha", &["state", "B4", "working"]);
    // An Orch may record a ticket delegated to it, and only such a ticket;
    // its header replaces main's whole.
    w.record(
        e,
        "orch:alpha",
        &["ticket", &m.b(1), "--stage", "Stage 1", "--size", "S"],
    );
    let line = w.refused(e, "orch:alpha", &["ticket", &m.b(4)]);
    assert!(line.contains("B4 is owned by main"), "{line}");

    let model = w.model(e, None);
    let b1 = node(&model, "build:01");
    assert_eq!(b1["owner"], "orch:alpha");
    assert_eq!(b1["recorded"]["state"], "working");
    assert_eq!(b1["recorded"]["writer"], "orch:alpha");
    assert_eq!(b1["phase"], "working");
    assert_eq!(b1["broken"], Value::Null);
    assert_eq!(node(&model, "build:04")["owner"], "main");
    assert_eq!(node(&model, "build:05")["owner"], "main");
}

#[test]
fn the_group_carries_its_orchs_title_and_attachment_and_stages_group_tickets() {
    // from test/seam1/04-status-record.test.ts ("the Group carries its Orch's
    // title and the Orch in its label; Stages group tickets")
    let w = World::new();
    let m = master_groups(&w);
    master_tickets(&w, &m);
    master_states(&w, &m);
    attach(&w, &m.effort, "main", "alpha", "orch", "B1");
    let model = w.model(&m.effort, None);
    let groups: Vec<Value> = model["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .map(|g| json!([g["key"], g["orch"], g["title"], g["tickets"]]))
        .collect();
    assert_eq!(
        groups,
        [
            json!([
                "group:alpha",
                "alpha",
                "Exporters and queue",
                ["build:01", "build:02"]
            ]),
            json!(["group:beta", "beta", "Pages", ["build:03"]]),
        ]
    );
    let alpha = &model["groups"][0]["orchAgent"];
    assert_eq!(
        (&alpha["name"], &alpha["role"], &alpha["writer"]),
        (&json!("alpha"), &json!("orch"), &json!("main"))
    );
    assert_eq!(model["groups"][1]["orchAgent"], Value::Null);
    // The Orch shows in its lane's label, with its attachment.
    let lane = keyed(&model, "lanes", "group:alpha");
    assert_eq!(lane["title"], "Exporters and queue");
    assert_eq!(lane["orch"], *alpha);
    assert_eq!(keyed(&model, "lanes", "group:beta")["orch"], Value::Null);
    let lanes: Vec<&str> = model["lanes"]
        .as_array()
        .expect("lanes")
        .iter()
        .map(|l| l["key"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        lanes,
        ["main", "spec", "group:alpha", "group:beta", "stage:Stage 2"]
    );
    let stages: Vec<Value> = model["stages"]
        .as_array()
        .expect("stages")
        .iter()
        .map(|s| json!([s["key"], s["name"], s["tickets"]]))
        .collect();
    assert_eq!(
        stages,
        [
            json!(["stage:Stage 1", "Stage 1", ["build:01"]]),
            json!(["stage:Stage 2", "Stage 2", ["build:04", "build:05"]]),
        ]
    );
    let b1 = node(&model, "build:01");
    assert_eq!(
        json!([b1["lane"], b1["group"], b1["stage"], b1["size"]]),
        json!(["group:alpha", "alpha", "Stage 1", "S"])
    );
    assert_eq!(node(&model, "build:02")["size"], "L");
    assert_eq!(node(&model, "build:05")["size"], Value::Null);
    assert_eq!(node(&model, "build:04")["lane"], "stage:Stage 2");
    // Membership is never an edge: the Orch shows only in its lane's label
    // (and among main's agents).
    assert!(
        !edges(&model, false)
            .iter()
            .any(|e| e.starts_with("main>build:")),
        "{:?}",
        edges(&model, false)
    );
    assert_eq!(agent_names(node(&model, "main")), ["alpha"]);
    // The Orchs' writes are moments on the scrubber, and the range reaches them.
    let alpha_moments = moment_writers(&model, |_| true)
        .into_iter()
        .filter(|writer| writer == "orch:alpha")
        .count();
    assert_eq!(alpha_moments, 3);
    let ats: Vec<u64> = model["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .map(|x| x["at"].as_u64().unwrap_or_default())
        .collect();
    let mut sorted = ats.clone();
    sorted.sort_unstable();
    assert_eq!(ats, sorted);
    assert!(
        model["range"]["end"].as_u64() >= ats.last().copied(),
        "{}",
        model["range"]
    );
}

#[test]
fn a_group_or_stage_with_nothing_live_is_collapsed_by_default_and_one_working_is_open() {
    // from test/seam1/04-status-record.test.ts ("a Group or Stage with
    // nothing live is collapsed by default; one with a working lane is
    // open"), the Orch now detached by main: merging its tickets keeps it
    let w = World::new();
    let m = master_groups(&w);
    master_tickets(&w, &m);
    master_states(&w, &m);
    attach(&w, &m.effort, "main", "alpha", "orch", "B1");
    let e = &m.effort;
    let before = w.clock().now();
    w.clock().advance(Duration::from_secs(60));
    w.record(e, "orch:alpha", &["state", "B1", "merged", "--sha", SHA]);
    w.record(e, "orch:alpha", &["state", "B2", "merged", "--sha", SHA]);
    // beta's Group has a working lane.
    attach(&w, e, "orch:beta", "lane-b3", "lane", "B3");
    w.record(e, "orch:beta", &["state", "B3", "working"]);
    // alpha's tickets are merged, but its Orch serves the whole Group until
    // main detaches it: the Group is still working.
    let model = w.model(e, None);
    let alpha = keyed(&model, "groups", "group:alpha");
    assert_eq!(alpha["orchAgent"]["name"], "alpha", "{alpha}");
    assert_eq!(
        (&alpha["state"], &alpha["collapsedByDefault"]),
        (&json!("working"), &json!(false))
    );
    w.record(e, "main", &["detach", "alpha"]);

    let model = w.model(e, None);
    let block = |list: &str, key: &str| {
        let b = keyed(&model, list, key);
        json!({ "state": b["state"], "collapsedByDefault": b["collapsedByDefault"], "collapsed": b["collapsed"] })
    };
    let done = json!({ "state": "done", "collapsedByDefault": true, "collapsed": true });
    let working = json!({ "state": "working", "collapsedByDefault": false, "collapsed": false });
    assert_eq!(block("groups", "group:alpha"), done);
    assert_eq!(
        keyed(&model, "groups", "group:alpha")["orchAgent"],
        Value::Null
    );
    assert_eq!(block("groups", "group:beta"), working);
    assert_eq!(block("stages", "stage:Stage 1"), done);
    assert_eq!(block("stages", "stage:Stage 2"), working);

    // Scrubbed to before the merges, alpha's Group was still working; its
    // default comes from the end of the effort.
    let then = w.model(e, Some(before));
    let alpha = keyed(&then, "groups", "group:alpha");
    assert_eq!(
        json!({ "state": alpha["state"], "collapsedByDefault": alpha["collapsedByDefault"], "collapsed": alpha["collapsed"] }),
        json!({ "state": "working", "collapsedByDefault": true, "collapsed": true })
    );
}

// -- Attached agents, implicit detach, and the command checking owners

/// The effort with two decision tickets and two build tickets, B1 delegated
/// to alpha, which has written its Group.
fn agents_world(w: &World) -> String {
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    w.record(
        &effort,
        "main",
        &["ticket", &file(&files, "issues/01-transport.md")],
    );
    w.record(
        &effort,
        "main",
        &["ticket", &file(&files, "issues/02-api-shape.md")],
    );
    w.record(
        &effort,
        "main",
        &[
            "ticket",
            &file(&files, "build-issues/01-exporters.md"),
            "--group",
            "alpha",
        ],
    );
    w.record(
        &effort,
        "main",
        &["ticket", &file(&files, "build-issues/03-download-page.md")],
    );
    w.record(&effort, "main", &["delegate", "B1", "alpha"]);
    w.record(&effort, "orch:alpha", &["group", "Exporters"]);
    effort
}

/// The agents of the first test, attached (and helper-1 detached a second
/// later); returns when they were attached.
fn agents_attached(w: &World, effort: &str) -> u64 {
    attach(w, effort, "main", "room-02", "room", "02");
    attach(w, effort, "main", "helper-1", "helper", "02");
    attach(w, effort, "orch:alpha", "lane-b1", "lane", "B1");
    let at = w.clock().now();
    w.clock().advance(Duration::from_secs(1));
    w.record(effort, "main", &["detach", "helper-1"]);
    at
}

/// A node's agents as `[name, role, writer]`.
fn agent_rows(node: &Value) -> Vec<Value> {
    node["agents"]
        .as_array()
        .expect("agents")
        .iter()
        .map(|a| json!([a["name"], a["role"], a["writer"]]))
        .collect()
}

#[test]
fn attach_and_detach_show_and_remove_agents_on_their_tickets() {
    // from test/seam1/04-status-record.test.ts ("attach and detach show and
    // remove agents on their tickets")
    let w = World::new();
    let effort = agents_world(&w);
    assert_eq!(
        attach(&w, &effort, "main", "room-02", "room", "02"),
        "attached room-02 to 02"
    );
    attach(&w, &effort, "main", "helper-1", "helper", "02");
    assert_eq!(
        attach(&w, &effort, "orch:alpha", "lane-b1", "lane", "B1"),
        "attached lane-b1 to B1"
    );
    let m = w.model(&effort, None);
    assert_eq!(
        agent_rows(node(&m, "decision:02")),
        [
            json!(["room-02", "room", "main"]),
            json!(["helper-1", "helper", "main"])
        ]
    );
    assert_eq!(
        agent_rows(node(&m, "build:01")),
        [json!(["lane-b1", "lane", "orch:alpha"])]
    );
    // An agent on an open ticket whose blockers are done is working, not
    // ready to start.
    assert_eq!(node(&m, "build:01")["phase"], "working");

    let attached_at = w.clock().now();
    w.clock().advance(Duration::from_secs(1));
    assert_eq!(
        w.record(&effort, "main", &["detach", "helper-1"]),
        "detached helper-1"
    );
    let m = w.model(&effort, None);
    assert_eq!(agent_names(node(&m, "decision:02")), ["room-02"]);
    assert_eq!(
        node(&m, "decision:02")["pastAgents"],
        json!([{ "name": "helper-1", "role": "helper",
                 "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                 "harness": "claude-t3", "writer": "main",
                 "since": attached_at, "until": attached_at + 1000 }])
    );
}

#[test]
fn the_command_checks_the_writer_against_the_records() {
    // from test/seam1/04-status-record.test.ts ("the command checks the
    // writer against the Records")
    let w = World::new();
    let effort = agents_world(&w);
    agents_attached(&w, &effort);
    // Only the owner attaches: B1 is alpha's now, so main may attach only its
    // Orch to it.
    let line = attach_refused(&w, &effort, "main", "lane-x", "lane", "B1");
    assert_eq!(
        line,
        "agent-flow status: B1 is owned by orch:alpha: only its owner attaches agents to it"
    );
    assert_eq!(
        attach(&w, &effort, "main", "alpha", "orch", "B1"),
        "attached alpha to B1"
    );
    let line = attach_refused(&w, &effort, "orch:alpha", "room-x", "room", "02");
    assert!(line.contains("owned by main"), "{line}");
    // A name is attached once per Record; only an attached name detaches.
    let line = attach_refused(&w, &effort, "main", "room-02", "room", "01");
    assert_eq!(
        line,
        "agent-flow status: room-02 is already attached to 02; detach it first"
    );
    let line = w.refused(&effort, "main", &["detach", "nobody"]);
    assert!(line.contains("nobody"), "{line}");
    let line = w.refused(&effort, "orch:alpha", &["detach", "room-02"]);
    assert_eq!(
        line,
        "agent-flow status: no agent named room-02 is attached in orch:alpha's Status Record"
    );
    // An agent is attached to a recorded ticket.
    let line = attach_refused(&w, &effort, "main", "room-09", "room", "09");
    assert_eq!(
        line,
        "agent-flow status: ticket 09 is not recorded in any Status Record"
    );
}

#[test]
fn recording_resolved_merged_or_cancelled_detaches_the_tickets_agents_with_no_detach_write() {
    // from test/seam1/04-status-record.test.ts ("recording resolved, merged or
    // cancelled detaches the ticket's agents with no detach write"), the
    // Orch now kept: it serves its whole Group
    let w = World::new();
    let effort = agents_world(&w);
    agents_attached(&w, &effort);
    attach(&w, &effort, "main", "alpha", "orch", "B1");
    let before_resolve = w.clock().now();
    w.clock().advance(Duration::from_secs(1));
    w.record(
        &effort,
        "main",
        &["state", "02", "resolved", "--terms-only"],
    );
    w.record(
        &effort,
        "orch:alpha",
        &["state", "B1", "merged", "--sha", SHA],
    );
    attach(&w, &effort, "main", "helper-3", "helper", "B3");
    w.record(&effort, "main", &["state", "B3", "cancelled"]);
    let m = w.model(&effort, None);
    for id in ["decision:02", "build:01", "build:03"] {
        assert_eq!(node(&m, id)["agents"], json!([]), "{id}");
    }
    let past: Vec<Value> = node(&m, "decision:02")["pastAgents"]
        .as_array()
        .expect("past agents")
        .iter()
        .map(|a| json!([a["name"], a["until"]]))
        .collect();
    assert_eq!(
        past,
        [
            json!(["helper-1", before_resolve]),
            json!(["room-02", before_resolve + 1000])
        ]
    );
    // Merging B1 in alpha's Record detached its lane; the Orch main attached
    // stays, on main's node.
    let past: Vec<Value> = node(&m, "build:01")["pastAgents"]
        .as_array()
        .expect("past agents")
        .iter()
        .map(|a| json!([a["name"], a["writer"]]))
        .collect();
    assert_eq!(past, [json!(["lane-b1", "orch:alpha"])]);
    assert_eq!(agent_names(node(&m, "main")), ["alpha"]);
    assert_eq!(agent_names(node(&m, "build:03")), Vec::<String>::new());
    let mut detaches: Vec<Value> = ops_of(&w.journal(&effort), &["detach"]);
    detaches.extend(ops_of(&w.orch_journal(&effort, "alpha"), &["detach"]));
    assert_eq!(detaches, [json!({ "verb": "detach", "name": "helper-1" })]);
    // Scrubbed to before the resolve, the room was still attached.
    let then = w.model(&effort, Some(before_resolve));
    assert_eq!(agent_names(node(&then, "decision:02")), ["room-02"]);
}

// -- Main's asks and PR

#[test]
fn ask_open_flags_main_or_its_ticket_and_ask_closed_clears_it() {
    // from test/seam1/04-status-record.test.ts ("ask open hard-stop flags
    // main's node and ask closed removes it; nothing records ask content"),
    // with several asks open at once and each with its Card (ADR 0023)
    let w = World::new();
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    w.record(
        &effort,
        "main",
        &["ticket", &file(&files, "build-issues/01-exporters.md")],
    );
    let opened = w.clock().now();
    let line = w.record_in(&effort, "main", &["ask-open", "hard-stop"], Some(CARD));
    assert_eq!(line, "recorded ask 1: hard-stop");
    let m = w.model(&effort, None);
    let main = node(&m, "main");
    assert_eq!(
        (&main["askFlag"], &main["phase"]),
        (&json!(true), &json!("waiting"))
    );
    assert_eq!(m["asks"].as_array().map(Vec::len), Some(1), "{}", m["asks"]);
    let ask = &m["asks"][0];
    assert_eq!(
        json!([
            ask["ask"],
            ask["kind"],
            ask["ticket"],
            ask["since"],
            ask["status"]
        ]),
        json!([1, "hard-stop", null, opened, { "kind": "open" }])
    );
    assert_eq!(
        ask["card"],
        serde_json::from_str::<Value>(CARD).expect("the Card")
    );

    // A second ask opens beside it, naming the ticket it stops.
    w.clock().advance(Duration::from_secs(1));
    let line = w.record_in(
        &effort,
        "main",
        &["ask-open", "hard-stop", "--ticket", "B1"],
        Some(CARD),
    );
    assert_eq!(line, "recorded ask 2: hard-stop B1");
    let m = w.model(&effort, None);
    assert_eq!(node(&m, "build:01")["asks"], json!([2]));
    assert_eq!(node(&m, "main")["askFlag"], true);

    // Closing an ask that was never opened, or one already closed, is refused.
    let line = w.refused(
        &effort,
        "main",
        &["ask-closed", "9", "--conversation", "--option", "A"],
    );
    assert_eq!(line, "agent-flow status: no ask 9: main has opened 2 asks");
    w.clock().advance(Duration::from_secs(1));
    let closed_at = w.clock().now();
    let line = w.record(
        &effort,
        "main",
        &["ask-closed", "1", "--conversation", "--option", "A"],
    );
    assert_eq!(line, "recorded ask 1 closed");
    let line = w.refused(
        &effort,
        "main",
        &["ask-closed", "1", "--conversation", "--option", "B"],
    );
    assert_eq!(line, "agent-flow status: ask 1 is already closed");
    let m = w.model(&effort, None);
    let main = node(&m, "main");
    assert_eq!(
        (&main["askFlag"], &main["phase"]),
        (&json!(false), &json!("working"))
    );
    assert_eq!(node(&m, "build:01")["asks"], json!([2]));
    let status: Vec<Value> = m["asks"]
        .as_array()
        .expect("asks")
        .iter()
        .map(|a| json!([a["ask"], a["status"]]))
        .collect();
    assert_eq!(
        status,
        [
            json!([2, { "kind": "open" }]),
            json!([1, { "kind": "closed", "at": closed_at,
                        "answer": { "kind": "option", "option": "A" },
                        "via": { "kind": "conversation" } }]),
        ]
    );
    w.record(
        &effort,
        "main",
        &["ask-closed", "2", "--conversation", "--text", "wait"],
    );
    assert_eq!(node(&w.model(&effort, None), "build:01")["asks"], json!([]));

    let card: Value = serde_json::from_str(CARD).expect("the Card");
    assert_eq!(
        ops_of(&w.journal(&effort), &["ask-open", "ask-closed"]),
        [
            json!({ "verb": "ask-open", "kind": "hard-stop", "card": card }),
            json!({ "verb": "ask-open", "kind": "hard-stop", "ticket": "build:01", "card": card }),
            json!({ "verb": "ask-closed", "ask": 1, "answer": { "kind": "option", "option": "A" },
                    "via": { "kind": "conversation" } }),
            json!({ "verb": "ask-closed", "ask": 2, "answer": { "kind": "text", "text": "wait" },
                    "via": { "kind": "conversation" } }),
        ]
    );
    // Scrubbed to while each was open, its flag shows.
    assert_eq!(
        node(&w.model(&effort, Some(opened)), "main")["askFlag"],
        true
    );
    let then = w.model(&effort, Some(opened + 1000));
    assert_eq!(node(&then, "build:01")["asks"], json!([2]));
}

#[test]
fn pr_open_links_the_pr_on_mains_node_and_the_pr_node_is_a_ghost_before_it() {
    // from test/seam1/04-status-record.test.ts ("pr open links the PR on
    // main's node, and the PR node is a ghost before it")
    let w = World::new();
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    w.record(
        &effort,
        "main",
        &["ticket", &file(&files, "build-issues/01-exporters.md")],
    );
    let before = w.clock().now();
    w.clock().advance(Duration::from_secs(1));
    let url = "https://github.com/example/exports/pull/7";
    assert_eq!(
        w.record(&effort, "main", &["pr-open", url]),
        "recorded pr-open"
    );
    // An http URL is not an https one: a usage error.
    usage_refused(
        &w,
        &effort,
        "main",
        &["pr-open", "http://github.com/example/exports/pull/7"],
    );
    // Its usage line quotes none of the URL, which may hold a token
    // (HttpsUrl).
    let secret = "http://github.com/example/exports/pull/7?token=a-secret-token";
    let refused = w.status(&effort, "main", &["pr-open", secret]);
    assert_eq!(refused.code, 2, "{refused:?}");
    let said = format!("{:?}{:?}", refused.out, refused.err);
    assert!(
        !said.contains("a-secret-token") && !said.contains("github.com"),
        "{said}"
    );
    let m = w.model(&effort, None);
    let pr = json!({ "url": url, "since": before + 1000, "merged": null, "checkFailed": null });
    assert_eq!(node(&m, "main")["pr"], pr);
    let pr_node = node(&m, "pr");
    assert_eq!(
        json!([pr_node["pr"], pr_node["ghost"], pr_node["lane"]]),
        json!([pr, false, "ship"])
    );
    assert!(
        edges(&m, false).contains(&"build:01>pr".to_owned()),
        "{:?}",
        edges(&m, false)
    );
    let then = w.model(&effort, Some(before));
    assert_eq!(node(&then, "main")["pr"], Value::Null);
    let ghost = node(&then, "pr");
    assert_eq!(
        json!([ghost["pr"], ghost["ghost"], ghost["lane"], ghost["depth"]]),
        json!([null, true, "ship", pr_node["depth"]])
    );
}

// -- Two Status Records claiming one ticket's state (persisted-source fixture)

#[test]
fn a_node_is_broken_with_both_claims_from_the_conflicting_writes_time_and_not_before() {
    // from test/seam1/04-status-record.test.ts ("the node is broken with both
    // claims from the conflicting write's time, and not before")
    const EFFORT: &str = "exports-2025-12-11";
    let t = T0 - 100_000;
    let w = World::new();
    let files = w.place("04-status-record");
    let line = |at: u64, writer: &str, op: Value| envelope(EFFORT, at, writer, op);
    let ticket = |name: &str, id: &str, title: &str, blockers: Value| {
        json!({ "verb": "ticket", "path": file(&files, name), "id": id, "title": title,
                "type": null, "blockers": blockers })
    };
    // B1: never delegated; main records working, then alpha records ready at
    // T+10 (the command would refuse it). B2: delegated to alpha at T+4;
    // alpha records working at T+6, then main records blocked at T+8.
    let instance = w.instance();
    write_journal(
        &instance.status_journal(EFFORT).expect("a journal path"),
        &[
            line(t, "main", open_op(&w)),
            line(
                t + 1,
                "main",
                ticket(
                    "build-issues/01-exporters.md",
                    "build:01",
                    "Exporters",
                    json!([]),
                ),
            ),
            line(
                t + 1,
                "main",
                ticket(
                    "build-issues/02-export-queue.md",
                    "build:02",
                    "Export queue",
                    json!(["build:01"]),
                ),
            ),
            line(
                t + 2,
                "main",
                json!({ "verb": "state", "ticket": "build:01", "state": "working" }),
            ),
            line(
                t + 4,
                "main",
                json!({ "verb": "delegate", "ticket": "build:02", "orch": "alpha" }),
            ),
            line(
                t + 8,
                "main",
                json!({ "verb": "state", "ticket": "build:02", "state": "blocked" }),
            ),
        ],
    );
    write_journal(
        &instance
            .orch_status_journal(EFFORT, "alpha")
            .expect("a journal path"),
        &[
            line(
                t + 3,
                "orch:alpha",
                json!({ "verb": "group", "title": "Exporters" }),
            ),
            line(
                t + 6,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:02", "state": "working" }),
            ),
            line(
                t + 10,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:01", "state": "ready", "sha": SHA }),
            ),
            line(
                t + 11,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:09", "state": "working" }),
            ),
            line(
                t + 12,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:09", "state": "blocked" }),
            ),
            json!("{ not json"),
        ],
    );
    let w = restart(w);
    let before = w.snapshot();
    let m = w.model(EFFORT, None);
    let b1 = node(&m, "build:01");
    assert_eq!(b1["broken"]["since"], t + 10, "{b1}");
    assert_eq!(
        b1["broken"]["claims"],
        json!([
            { "writer": "main", "state": "working", "sha": null, "at": t + 2 },
            { "writer": "orch:alpha", "state": "ready", "sha": SHA, "at": t + 10 },
        ])
    );
    let error = b1["broken"]["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("main") && error.contains("orch:alpha"),
        "{error}"
    );
    // No source has priority: a broken node shows no recorded state.
    assert_eq!(b1["recorded"], Value::Null);
    let b2 = node(&m, "build:02");
    assert_eq!(b2["owner"], "orch:alpha");
    assert_eq!(b2["broken"]["since"], t + 8, "{b2}");
    let claims: Vec<Value> = b2["broken"]["claims"]
        .as_array()
        .expect("claims")
        .iter()
        .map(|c| json!([c["writer"], c["state"]]))
        .collect();
    assert_eq!(
        claims,
        [json!(["orch:alpha", "working"]), json!(["main", "blocked"])]
    );

    // Scrubbed to before each conflicting write, the node is not broken.
    let at9 = w.model(EFFORT, Some(t + 9));
    let b1 = node(&at9, "build:01");
    assert_eq!(b1["broken"], Value::Null, "{b1}");
    assert_eq!(
        json!([b1["recorded"]["state"], b1["recorded"]["writer"]]),
        json!(["working", "main"])
    );
    assert_eq!(node(&at9, "build:02")["broken"]["since"], t + 8);
    let at7 = w.model(EFFORT, Some(t + 7));
    let b2 = node(&at7, "build:02");
    assert_eq!(b2["broken"], Value::Null, "{b2}");
    assert_eq!(
        json!([b2["recorded"]["state"], b2["recorded"]["writer"]]),
        json!(["working", "orch:alpha"])
    );

    // The Orch's Record is folded into the effort: its moments, its range
    // and its broken line.
    assert!(moment_writers(&m, |_| true).contains(&"orch:alpha".to_owned()));
    let broken = m["broken"].as_array().expect("broken");
    assert_eq!(broken.len(), 2, "{}", m["broken"]);
    let first = broken[0]["error"].as_str().unwrap_or_default();
    assert!(
        first.starts_with("orch:alpha's Status Record, line 6: "),
        "{first}"
    );
    // A state written for a ticket no Record records belongs to no node: its
    // standing claim, since its first write.
    assert_eq!(
        broken[1],
        json!({ "error": "orch:alpha's Status Record writes B9's state, but no Status Record records the ticket",
                "since": t + 11,
                "claims": [{ "writer": "orch:alpha", "state": "blocked", "sha": null, "at": t + 12 }] })
    );

    // Reads, a restart and a later write to another Record leave every
    // journal byte-for-byte unchanged.
    let w = restart(w);
    w.model(EFFORT, None);
    w.record(EFFORT, "orch:beta", &["group", "Pages"]);
    w.model(EFFORT, None);
    let after = w.snapshot();
    for (path, bytes) in &before {
        assert_eq!(after.get(path), Some(bytes), "{} changed", path.display());
    }
}

// -- Only a ticket's owner records its header, and one write order across Records

#[test]
fn the_command_refuses_a_header_write_from_anyone_but_the_tickets_owner() {
    // from test/seam1/04-status-record.test.ts ("the command refuses a header
    // write from anyone but the ticket's owner")
    let w = World::new();
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    let (b1, b2) = (
        file(&files, "build-issues/01-exporters.md"),
        file(&files, "build-issues/02-export-queue.md"),
    );
    w.record(&effort, "main", &["ticket", &b1, "--group", "alpha"]);
    w.record(&effort, "main", &["ticket", &b2]);
    w.record(&effort, "orch:alpha", &["group", "Exporters"]);
    w.record(&effort, "orch:beta", &["group", "Pages"]);
    w.record(&effort, "main", &["delegate", "B1", "alpha"]);
    w.record(&effort, "main", &["delegate", "B2", "alpha"]);
    w.record(&effort, "main", &["delegate", "B2", "beta"]);
    // Main no longer owns B1: it cannot move it to another Group, nor record
    // it again at all.
    let line = w.refused(&effort, "main", &["ticket", &b1, "--group", "beta"]);
    assert_eq!(
        line,
        "agent-flow status: B1 is owned by orch:alpha: only its owner records it again"
    );
    w.refused(&effort, "main", &["ticket", &b1]);
    // alpha lost B2 to beta: its header write is refused.
    let line = w.refused(&effort, "orch:alpha", &["ticket", &b2]);
    assert!(line.contains("orch:beta"), "{line}");
    w.record(&effort, "orch:beta", &["ticket", &b2, "--stage", "Stage 1"]);
    let m = w.model(&effort, None);
    let b1 = node(&m, "build:01");
    assert_eq!(
        json!([b1["group"], b1["lane"]]),
        json!(["alpha", "group:alpha"])
    );
    let b2 = node(&m, "build:02");
    assert_eq!(
        json!([b2["group"], b2["lane"], b2["stage"]]),
        json!(["beta", "group:beta", "Stage 1"])
    );
}

/// The persisted effort of the header-owner cases: every write the command
/// would refuse, and writes at the same instant.
const HEADERS: &str = "exports-2025-12-10";

/// [`HEADERS`]'s first write.
const HEADERS_T: u64 = T0 - 200_000;

/// A world holding [`HEADERS`], its daemon started after.
fn headers_world() -> World {
    let t = HEADERS_T;
    let w = World::new();
    let line = |at: u64, writer: &str, op: Value| envelope(HEADERS, at, writer, op);
    let header = |n: u32, title: &str, extra: Value| {
        let mut op = json!({ "verb": "ticket", "path": format!("/nowhere/build-issues/0{n}.md"),
                             "id": format!("build:0{n}"), "title": title, "type": null, "blockers": [] });
        if let (Some(op), Some(extra)) = (op.as_object_mut(), extra.as_object()) {
            op.extend(extra.clone());
        }
        op
    };
    let instance = w.instance();
    write_journal(
        &instance.status_journal(HEADERS).expect("a journal path"),
        &[
            line(t, "main", open_op(&w)),
            line(t + 1, "main", header(1, "Exporters", json!({}))),
            line(t + 1, "main", header(2, "Export queue", json!({}))),
            line(
                t + 2,
                "main",
                json!({ "verb": "delegate", "ticket": "build:01", "orch": "alpha" }),
            ),
            line(
                t + 3,
                "main",
                json!({ "verb": "delegate", "ticket": "build:01", "orch": "beta" }),
            ),
            // B1 belongs to beta now: main's header naming alpha's Group does not count.
            line(
                t + 5,
                "main",
                header(1, "Exporters, renamed by main", json!({ "group": "alpha" })),
            ),
            line(
                t + 10,
                "main",
                json!({ "verb": "state", "ticket": "build:02", "state": "working" }),
            ),
        ],
    );
    write_journal(
        &instance
            .orch_status_journal(HEADERS, "alpha")
            .expect("a journal path"),
        &[
            line(
                t + 1,
                "orch:alpha",
                json!({ "verb": "group", "title": "Exporters" }),
            ),
            // alpha owned B1 only from T+2 to T+3: its later header does not count.
            line(
                t + 4,
                "orch:alpha",
                header(1, "Exporters, renamed by alpha", json!({ "stage": "Old" })),
            ),
            line(
                t + 6,
                "orch:alpha",
                header(3, "Retention (alpha)", json!({})),
            ),
            // The same instant as main's claim on B2, which main owns.
            line(
                t + 10,
                "orch:alpha",
                json!({ "verb": "state", "ticket": "build:02", "state": "ready", "sha": SHA }),
            ),
        ],
    );
    write_journal(
        &instance
            .orch_status_journal(HEADERS, "beta")
            .expect("a journal path"),
        &[
            line(
                t + 1,
                "orch:beta",
                json!({ "verb": "group", "title": "Pages" }),
            ),
            // The same instant as alpha's header for B3, which no owner recorded.
            line(t + 6, "orch:beta", header(3, "Retention (beta)", json!({}))),
        ],
    );
    restart(w)
}

#[test]
fn on_read_a_header_its_writer_did_not_own_when_it_wrote_it_does_not_move_the_ticket_or_its_group()
{
    // from test/seam1/04-status-record.test.ts ("on read, a header its writer
    // did not own when it wrote it does not move the ticket or its Group")
    let w = headers_world();
    let before = w.snapshot();
    let m = w.model(HEADERS, None);
    let b1 = node(&m, "build:01");
    assert_eq!(
        json!([
            b1["title"],
            b1["group"],
            b1["lane"],
            b1["stage"],
            b1["owner"]
        ]),
        json!(["Exporters", "beta", "group:beta", null, "orch:beta"])
    );
    // Recorded only by non-owners: still shown (nothing disappears), in no Group.
    let b3 = node(&m, "build:03");
    assert_eq!(json!([b3["group"], b3["lane"]]), json!([null, "build"]));
    assert_eq!(w.snapshot(), before);
}

#[test]
fn writes_at_the_same_instant_order_by_time_then_main_then_the_orchs_by_name_then_each_records_order()
 {
    // from test/seam1/04-status-record.test.ts ("writes at the same instant
    // order by time, then main before the Orchs by name, then each Record's
    // order")
    let t = HEADERS_T;
    let w = headers_world();
    let m = w.model(HEADERS, None);
    // The header: of two written at T+6, beta's comes after alpha's and stands.
    assert_eq!(node(&m, "build:03")["title"], "Retention (beta)");
    // The claims: main's and alpha's at T+10, main's first.
    let broken = &node(&m, "build:02")["broken"];
    assert_eq!(broken["since"], t + 10, "{broken}");
    let claims: Vec<Value> = broken["claims"]
        .as_array()
        .expect("claims")
        .iter()
        .map(|c| json!([c["writer"], c["state"], c["at"]]))
        .collect();
    assert_eq!(
        claims,
        [
            json!(["main", "working", t + 10]),
            json!(["orch:alpha", "ready", t + 10])
        ]
    );
    assert_eq!(
        moment_writers(&m, |at| at == t + 6 || at == t + 10),
        ["orch:alpha", "orch:beta", "main", "orch:alpha"]
    );
}

// -- The Documents a Record points at

#[test]
fn the_model_lists_each_nodes_documents_one_per_basename() {
    // from test/seam1/04-status-record.test.ts ("the model lists each node's
    // Documents, one per basename"), with the writes of "after a write, every
    // pointed-at Document has a copy in the effort folder" (its copies are
    // agent-flow's lazy ones, ticket 59)
    let w = World::new();
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    let f = |name: &str| file(&files, name);
    w.record(&effort, "main", &["ticket", &f("issues/01-transport.md")]);
    w.record(
        &effort,
        "main",
        &[
            "ticket",
            &f("build-issues/01-exporters.md"),
            "--group",
            "alpha",
        ],
    );
    let line = w.record(
        &effort,
        "main",
        &[
            "documents",
            &f("docs/CONTEXT.md"),
            &f("docs/spec.md"),
            &f("docs/notes.md"),
            &f("build-issues/01-exporters.md"),
        ],
    );
    assert_eq!(line, "recorded 4 documents");
    w.record(&effort, "main", &["delegate", "B1", "alpha"]);
    w.record(&effort, "orch:alpha", &["group", "Exporters"]);
    w.record(
        &effort,
        "orch:alpha",
        &["documents", &f("build-issues/01-exporters.md")],
    );
    // A research path named in a resolved state counts too.
    w.record(
        &effort,
        "main",
        &[
            "state",
            "01",
            "resolved",
            "--research",
            &f("docs/findings.md"),
        ],
    );

    let docs = |n: &Value| -> Vec<Value> {
        n["documents"]
            .as_array()
            .expect("documents")
            .iter()
            .map(|d| json!([d["kind"], d["ticket"], d["document"]]))
            .collect()
    };
    let m = w.model(&effort, None);
    assert_eq!(
        docs(node(&m, "main")),
        [
            json!(["context", "main", "CONTEXT.md"]),
            json!(["other", "main", "notes.md"])
        ]
    );
    assert_eq!(docs(node(&m, "spec")), [json!(["spec", "main", "spec.md"])]);
    assert_eq!(node(&m, "spec")["documents"][0]["path"], f("docs/spec.md"));
    assert_eq!(
        docs(node(&m, "build:01")),
        [json!(["ticket", "B1", "01-exporters.md"])]
    );
    assert_eq!(
        docs(node(&m, "decision:01")),
        [
            json!(["ticket", "01", "01-transport.md"]),
            json!(["research", "01", "findings.md"])
        ]
    );
    // A later documents write replaces the list; research findings it names
    // stay on their ticket.
    w.record(
        &effort,
        "main",
        &["documents", &f("docs/CONTEXT.md"), &f("docs/findings.md")],
    );
    let after = w.model(&effort, None);
    assert_eq!(
        docs(node(&after, "main")),
        [json!(["context", "main", "CONTEXT.md"])]
    );
    assert_eq!(node(&after, "spec")["documents"], json!([]));
    assert_eq!(
        docs(node(&after, "decision:01")),
        [
            json!(["ticket", "01", "01-transport.md"]),
            json!(["research", "01", "findings.md"])
        ]
    );
}

// -- Ticket sizes

#[test]
fn s_m_and_l_are_accepted_and_any_other_size_is_refused_with_one_line_and_an_unchanged_journal() {
    // from test/seam1/04-status-record.test.ts ("S, M and L are accepted; any
    // other value is refused with one line and an unchanged journal")
    let w = World::new();
    let files = w.place("04-status-record");
    let effort = w.open(&[]);
    let f = |name: &str| file(&files, name);
    w.record(
        &effort,
        "main",
        &["ticket", &f("build-issues/01-exporters.md"), "--size", "S"],
    );
    w.record(
        &effort,
        "main",
        &[
            "ticket",
            &f("build-issues/02-export-queue.md"),
            "--size",
            "M",
        ],
    );
    w.record(
        &effort,
        "main",
        &[
            "ticket",
            &f("build-issues/03-download-page.md"),
            "--size",
            "L",
        ],
    );
    let b4 = f("build-issues/04-retention.md");
    for bad in ["XL", "s", "medium", ""] {
        usage_refused(&w, &effort, "main", &["ticket", &b4, "--size", bad]);
    }
    let m = w.model(&effort, None);
    let sizes: Vec<&Value> = ["build:01", "build:02", "build:03"]
        .iter()
        .map(|id| &node(&m, id)["size"])
        .collect();
    assert_eq!(sizes, [&json!("S"), &json!("M"), &json!("L")]);
    assert!(
        !ticket_ids(&m).contains(&"build:04".to_owned()),
        "{:?}",
        ticket_ids(&m)
    );
}
