//! `agent-flow whoami` through the binary (ticket 66; ADR 0037; VRB-11):
//! the Re-read rule's verb. It finds the caller's Record by
//! `T3CODE_THREAD_ID` and prints one line per fact: the role, the effort, its
//! Environment, the ticket (none for main), the Role skill to re-read (main
//! during the build, and an Orch, name `build` too), the brief (main's
//! notebook, `<SCRATCH>/INDEX.md`) and the Harness file. A thread no Record
//! names now (no Record at all, a detached Sub-session, the old main once
//! `main-thread` moves) is refused with one line, exit 1, as is a shell with
//! no `T3CODE_THREAD_ID`; and when an effort's Records cannot be read, the
//! refusal says so rather than calling the thread no one. An `Instance`
//! refused is exit 2. The skills and the Harness file are named under the
//! current Release's plugin tree.
//!
//! New in agent-flow (ticket 66): matt-board had no `whoami`. The effort is
//! the world of `agent_marks.rs`, on its fixture tickets
//! (`fixtures/records/32-agent-marks/`).

use crate::fixture::{Outcome, T3_ENVIRONMENT};
use crate::status_record::{MAIN_THREAD, World};
use crate::support::clock::T0;

/// A Sub-session's provider, model and Harness.
const CODEX: [&str; 6] = [
    "--provider",
    "openai",
    "--model",
    "gpt-6.2-sol",
    "--harness",
    "codex-t3",
];

/// A Sub-session's provider, model and Harness, on Claude.
const CLAUDE: [&str; 6] = [
    "--provider",
    "anthropic",
    "--model",
    "claude-opus-5-5",
    "--harness",
    "claude-t3",
];

/// An opened effort with decision ticket 01 recorded.
struct Effort {
    w: World,
    effort: String,
    build_issue: String,
}

impl Effort {
    /// Opens the effort and records decision ticket 01 (no build ticket yet).
    fn new() -> Effort {
        let w = World::new();
        let files = w.place("32-agent-marks");
        let effort = w.open(&[]);
        let e = Effort {
            w,
            effort,
            build_issue: files["build-issues/01-ledger-store.md"].clone(),
        };
        e.at(1);
        e.w.record(
            &e.effort,
            "main",
            &["ticket", &files["issues/01-storage.md"]],
        );
        e
    }

    /// Sets the test clock to `T0 + k` seconds.
    fn at(&self, k: u64) {
        self.w.clock().set(T0 + 1000 * k);
    }

    /// Records build ticket B1 in alpha's Group: the build has begun.
    fn build(&self) {
        self.at(2);
        self.w.record(
            &self.effort,
            "main",
            &["ticket", &self.build_issue, "--group", "alpha"],
        );
    }

    /// A brief at `<SCRATCH>/briefs/<name>.md`; returns its path.
    fn brief(&self, name: &str) -> String {
        self.w.write(&format!("briefs/{name}.md"), "# Brief\n")
    }

    /// `attach` by `writer`, landing.
    fn attach(&self, writer: &str, args: &[&str], model: &[&str]) {
        let all: Vec<&str> = std::iter::once("attach")
            .chain(args.iter().copied())
            .chain(model.iter().copied())
            .collect();
        self.w.record(&self.effort, writer, &all);
    }

    /// The lines whoami prints for `thread`: exit 0, nothing on stderr.
    fn named(&self, thread: &str) -> Vec<String> {
        let out = whoami(&self.w, Some(thread));
        assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
        out.out
    }

    /// The one line whoami refuses `thread` with (none: no
    /// `T3CODE_THREAD_ID`): exit 1, nothing on stdout.
    fn refused(&self, thread: Option<&str>) -> String {
        let out = whoami(&self.w, thread);
        assert_eq!(out.code, 1, "{out:?}");
        assert!(out.out.is_empty(), "{out:?}");
        assert_eq!(out.err.len(), 1, "{out:?}");
        out.err[0].clone()
    }

    /// The current Release's plugin tree, as `scripts/release.ts` lays it
    /// out under the install directory.
    fn plugin_root(&self) -> String {
        let root = self.w.instance().install_dir().join("current/plugin");
        root.display().to_string()
    }

    /// The Harness file's line, for `claude-t3` or `codex-t3`.
    fn harness(&self, harness: &str) -> String {
        let words = match harness {
            "claude-t3" => "Claude in T3",
            _ => "Codex in T3",
        };
        format!(
            "harness: {words} ({}/harness/{harness}.md)",
            self.plugin_root()
        )
    }

    /// Main's lines, naming these Role skills.
    fn main_lines(&self, skills: &[&str]) -> Vec<String> {
        let notebook = format!("{}/INDEX.md", self.w.scratch());
        self.lines("main", "none", skills, &notebook, "codex-t3")
    }

    /// A thread's lines: its role, ticket, Role skills, brief and Harness.
    fn lines(
        &self,
        role: &str,
        ticket: &str,
        skills: &[&str],
        brief: &str,
        harness: &str,
    ) -> Vec<String> {
        let root = self.plugin_root();
        let mut lines = vec![
            format!("role: {role}"),
            format!("effort: {}", self.effort),
            format!("environment: {T3_ENVIRONMENT}"),
            format!("ticket: {ticket}"),
        ];
        lines.extend(
            skills
                .iter()
                .map(|s| format!("skill: agent-flow:{s} ({root}/skills/{s}/SKILL.md)")),
        );
        lines.push(format!("brief: {brief}"));
        lines.push(self.harness(harness));
        lines
    }
}

/// `agent-flow whoami` from `thread`.
fn whoami(w: &World, thread: Option<&str>) -> Outcome {
    w.run_from(thread, &["whoami"], None)
}

#[test]
fn an_mcp_main_opens_an_effort_and_attaches_a_delegated_room() {
    let main = "mcp:37ab7f37-f79e-4e39-92d2-2030381fb2ed";
    let room = "thread:delegated-task:command%3Amcp%3A0c1d2e3f-1a2b-4c3d-8e4f-5a6b7c8d9e0f%3Adelegate-task%3Agreenhouse-1a2b3c4d-reviewer-room-03";
    let w = World::new();
    let files = w.place("32-agent-marks");
    let brief = w.write("briefs/Room-01.md", "# Brief\n");
    let run = |thread, args: &[&str]| {
        let out = w.run_from(Some(thread), args, None);
        assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
        out.out
    };
    let opened = run(
        main,
        &["open", "--repo", &w.root(), "--scratch", &w.scratch()],
    );
    let status = ["status", "--effort", &opened[0], "--as", "main"];
    run(
        main,
        &[&status[..], &["ticket", &files["issues/01-storage.md"]]].concat(),
    );
    run(
        main,
        &[
            &status[..],
            &[
                "attach", "Room-01", "room", "01", "--thread", room, "--brief", &brief,
            ],
            &CODEX,
        ]
        .concat(),
    );
    for (thread, role) in [(main, "main"), (room, "room")] {
        let lines = run(thread, &["whoami"]);
        assert_eq!(lines[0], format!("role: {role}"));
        assert_eq!(lines[1], format!("effort: {}", opened[0]));
    }
}

/// Main names `init` alone before the build, `init` and `build` once a
/// build ticket is recorded, and `init` alone again once the PR is open;
/// its brief is always the notebook, `<SCRATCH>/INDEX.md`.
#[test]
fn main_names_init_and_during_the_build_build_too() {
    let e = Effort::new();
    assert_eq!(e.named(MAIN_THREAD), e.main_lines(&["init"]));

    e.build();
    assert_eq!(e.named(MAIN_THREAD), e.main_lines(&["init", "build"]));

    e.at(3);
    e.w.record(
        &e.effort,
        "main",
        &["pr-open", "https://github.com/acme/repo/pull/7"],
    );
    assert_eq!(e.named(MAIN_THREAD), e.main_lines(&["init"]));
}

/// A room, an Orch, a lane and a Reviewer each print their role, ticket,
/// Role skill (an Orch's `orch`, then `build`), brief and Harness file.
#[test]
fn each_sub_session_prints_its_role_ticket_skill_brief_and_harness() {
    let e = Effort::new();
    e.build();
    let (room, orch, lane, reviewer) = (
        e.brief("Room-01"),
        e.brief("alpha"),
        e.brief("Lane-B1"),
        e.brief("Reviewer-B1"),
    );
    e.at(3);
    e.w.record(&e.effort, "orch:alpha", &["group", "Ledger"]);
    e.at(4);
    e.w.record(&e.effort, "main", &["delegate", "B1", "alpha"]);
    e.at(5);
    e.attach(
        "main",
        &[
            "Room-01",
            "room",
            "01",
            "--thread",
            "t-room-01",
            "--brief",
            &room,
        ],
        &CLAUDE,
    );
    e.attach(
        "main",
        &[
            "alpha", "orch", "B1", "--thread", "t-alpha", "--brief", &orch,
        ],
        &CODEX,
    );
    let worktree = e.w.repo.join(".worktrees/01").display().to_string();
    e.attach(
        "orch:alpha",
        &[
            "Lane-B1",
            "lane",
            "B1",
            "--thread",
            "t-lane-b1",
            "--brief",
            &lane,
            "--worktree",
            &worktree,
            "--branch",
            "feat/01",
            "--base",
            "group/alpha",
        ],
        &CODEX,
    );
    e.attach(
        "orch:alpha",
        &[
            "Reviewer-B1",
            "reviewer",
            "B1",
            "--thread",
            "t-reviewer-b1",
            "--brief",
            &reviewer,
        ],
        &CLAUDE,
    );
    let table = [
        (
            "t-room-01",
            e.lines("room", "01", &["room"], &room, "claude-t3"),
        ),
        (
            "t-alpha",
            e.lines("Orch", "B1", &["orch", "build"], &orch, "codex-t3"),
        ),
        (
            "t-lane-b1",
            e.lines("lane", "B1", &["lane"], &lane, "codex-t3"),
        ),
        (
            "t-reviewer-b1",
            e.lines("Reviewer", "B1", &["review"], &reviewer, "claude-t3"),
        ),
    ];
    for (thread, lines) in table {
        assert_eq!(e.named(thread), lines, "{thread}");
    }
    // Main is still main.
    assert_eq!(e.named(MAIN_THREAD), e.main_lines(&["init", "build"]));
}

/// A detached Sub-session is no one, as is a room once the state write that
/// resolves its ticket detaches it, and the old main once `main-thread`
/// moves; a re-launched lane is named on its new thread alone.
#[test]
fn a_detached_sub_session_and_the_old_main_are_refused() {
    let e = Effort::new();
    e.build();
    let (room, lane) = (e.brief("Room-01"), e.brief("Lane-B1"));
    e.at(3);
    e.attach(
        "main",
        &[
            "Room-01",
            "room",
            "01",
            "--thread",
            "t-room-01",
            "--brief",
            &room,
        ],
        &CLAUDE,
    );
    let worktree = e.w.repo.join(".worktrees/01").display().to_string();
    let lane_on = |thread: &str| {
        e.attach(
            "main",
            &[
                "Lane-B1",
                "lane",
                "B1",
                "--thread",
                thread,
                "--brief",
                &lane,
                "--worktree",
                &worktree,
                "--branch",
                "feat/01",
                "--base",
                "feat/int",
            ],
            &CODEX,
        );
    };
    lane_on("t-lane-b1");
    assert_eq!(e.named("t-lane-b1")[0], "role: lane");
    assert_eq!(e.named("t-room-01")[0], "role: room");

    // A re-launch: detach, then attach on the new thread.
    e.at(4);
    e.w.record(&e.effort, "main", &["detach", "Lane-B1"]);
    assert_eq!(
        e.refused(Some("t-lane-b1")),
        "agent-flow whoami: thread t-lane-b1 is no effort's main, room, Orch, lane or Reviewer"
    );
    e.at(5);
    lane_on("t-lane-b2");
    assert_eq!(e.named("t-lane-b2")[0], "role: lane");
    assert!(
        e.refused(Some("t-lane-b1"))
            .contains("t-lane-b1 is no effort's")
    );

    // The state write that resolves the room's ticket is its detach.
    e.at(6);
    e.w.record(
        &e.effort,
        "main",
        &["state", "01", "resolved", "--terms-only"],
    );
    assert!(
        e.refused(Some("t-room-01"))
            .contains("t-room-01 is no effort's")
    );

    // A new main takes the effort over: the old main is no one.
    e.at(7);
    let out = e.w.run_from(
        Some("t-main-0002"),
        &[
            "status",
            "--effort",
            &e.effort,
            "--as",
            "main",
            "main-thread",
            "t-main-0002",
        ],
        None,
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(e.named("t-main-0002"), e.main_lines(&["init", "build"]));
    assert_eq!(
        e.refused(Some(MAIN_THREAD)),
        format!(
            "agent-flow whoami: thread {MAIN_THREAD} is no effort's main, room, Orch, lane or Reviewer"
        )
    );
}

/// A thread no Record names, and a shell with no `T3CODE_THREAD_ID`, are
/// each one line, exit 1; an effort whose Records cannot be read makes the
/// refusal say so, rather than call the thread no one, while a thread a
/// readable effort names is still named.
#[test]
fn an_unknown_thread_no_thread_and_an_unreadable_effort_are_one_line() {
    let e = Effort::new();
    assert_eq!(
        e.refused(Some("t-nobody")),
        "agent-flow whoami: thread t-nobody is no effort's main, room, Orch, lane or Reviewer"
    );
    assert_eq!(
        e.refused(None),
        "agent-flow whoami: run it from a T3 thread (T3CODE_THREAD_ID is not set)"
    );

    let broken =
        e.w.instance()
            .status_journal("broken-2025-12-12")
            .expect("a journal path");
    std::fs::create_dir_all(broken.parent().expect("its folder")).expect("the folder");
    std::fs::write(&broken, "not json\n").expect("the journal");
    assert_eq!(
        e.refused(Some("t-nobody")),
        "agent-flow whoami: effort broken-2025-12-12 is broken, so whether it names thread t-nobody cannot be read: main's Status Record, line 1: not JSON: expected ident at line 1 column 2"
    );
    assert_eq!(e.named(MAIN_THREAD), e.main_lines(&["init"]));
}

/// An `Instance` refused is one line, exit 2 (VRB-5).
#[test]
fn an_instance_refused_is_one_line_exit_2() {
    let e = Effort::new();
    let out =
        e.w.fixture
            .command(&["whoami"])
            .env("T3CODE_THREAD_ID", MAIN_THREAD)
            .env("AGENT_FLOW_MODE", "nonsense")
            .output()
            .expect("the binary runs");
    let out = Outcome::of(&out);
    assert_eq!(out.code, 2, "{out:?}");
    assert!(out.out.is_empty(), "{out:?}");
    assert_eq!(out.err.len(), 1, "{out:?}");
    assert!(out.err[0].starts_with("agent-flow whoami: "), "{out:?}");
}
