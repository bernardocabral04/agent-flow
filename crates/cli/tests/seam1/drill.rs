//! `agent-flow drill <effort>` through the binary (ticket 53; ADR 0016,
//! 0017, 0019; VRB-5, VRB-6, VRB-11, VRB-14, DRL-5): the report's lines and
//! their order, the four THEN wordings, the three result codes and the runs
//! that cannot answer, the RECORD block only on a change (run back through a
//! shell, it records), main's order of the ACT rows, the WARN naming the
//! answer wait, that the verb only reads, and the two carried bugs (spec
//! "The drill verb's two bugs"). Every world is an effort written through
//! the store as main writes it, on the test clock; T3 is the fake T3 behind
//! the daemon when a case needs liveness, and git is a fake answering per
//! worktree (EXE-6), so the rows are the compiler's drill over the facts a
//! case sets. The rows themselves are ticket 54's (`drill_rows.rs`), the
//! ladder `drill_ladder.rs`'s.
//!
//! Ported from matt-board's `test/seam1/43-drill-verb.test.ts`. Not ported:
//! the Mod's WARN lines (no linked Mod, a Mod that does not send a named
//! report, a Claude Code version outside the verified range: the T3 reach
//! replaced the Mod, ADR 0030) and `TICK-MISSING` in main's order (retired,
//! DRL-4).

use std::cell::Cell;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, Writer};
use agent_flow_store::journal_write::append_status_write;
use serde_json::{Value, json};

use crate::fixture::{ARRIVAL, BINARY, Fixture, Outcome, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::frames;
use crate::support::programs::{self, Answer, Fake};

/// The effort every world drills.
pub const EFFORT: &str = "drill-2025-12-12";

/// Main's thread.
pub const MAIN_THREAD: &str = "t-main";

/// A minute, in milliseconds.
pub const MIN: u64 = 60_000;

/// The four closing lines.
pub const THEN_ACT: &str = "THEN do every RECORD and ACT line above, top to bottom, this turn; do what every ASK row says; then run the drill again.";
pub const THEN_ASK: &str = "THEN run the RECORD block if there is one and do what every ASK row says; this drill is not clean.";
pub const THEN_RECORD: &str =
    "THEN run the RECORD block; drill again after every merge and before you end any turn.";
pub const THEN_CLEAN: &str =
    "THEN nothing to do; drill again after every merge and before you end any turn.";

/// The WARN a drill with no daemon answer prints, naming the wait it had.
pub fn no_answer_warn(wait: &str) -> String {
    format!(
        "WARN no answer from the daemon within {wait}: no T3 facts, so no thread's liveness is read"
    )
}

// ---------------------------------------------------------------------------
// The world

/// One effort on a test instance: its writes go through the store as main's
/// do, at the test clock; git is a fake that answers a clean worktree unless
/// a case says otherwise.
pub struct World {
    pub fixture: Fixture,
    daemon: Option<Spawned>,
    /// The next write's offset past the clock, so writes keep their order.
    tick: Cell<u64>,
}

impl World {
    /// A world with no daemon: every drill prints the no-answer WARN.
    pub fn quiet() -> World {
        World::quiet_with(&[])
    }

    /// [`World::quiet`] with more variables for every command.
    pub fn quiet_with(env: &[(&str, &str)]) -> World {
        let mut builder = Fixture::builder();
        for (key, value) in env {
            builder = builder.env(key, *value);
        }
        World::built(builder, false)
    }

    /// A world whose daemon's reach follows the fake T3, main's thread idle.
    pub fn live() -> World {
        World::live_with(&[])
    }

    /// [`World::live`] with more variables for the daemon and every command.
    pub fn live_with(env: &[(&str, &str)]) -> World {
        let mut builder = Fixture::builder()
            .t3_scenes(&["shell-subscribe"])
            .with(frames::reach);
        for (key, value) in env {
            builder = builder.env(key, *value);
        }
        World::built(builder, true)
    }

    fn built(builder: crate::fixture::Builder, live: bool) -> World {
        let fixture = builder.with(clock::install).env("TZ", "UTC").build();
        programs::write_wrapper(fixture.bin(), "git");
        let world = World {
            fixture,
            daemon: None,
            tick: Cell::new(0),
        };
        world.git().answer(Answer::new(&["**"]));
        world.main(json!({
            "verb": "open", "repoRoot": "/home/b/drill", "scratchDir": "/home/b/drill/.scratch/e",
            "title": "drill", "environment": crate::fixture::T3_ENVIRONMENT,
            "main": { "harness": "claude-t3", "threadId": MAIN_THREAD }
        }));
        if !live {
            return world;
        }
        let daemon = world.fixture.daemon();
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr().contains("t3 reach answers")
        });
        world.show(MAIN_THREAD, "dispatch");
        World {
            daemon: Some(daemon),
            ..world
        }
    }

    pub fn clock(&self) -> &TestClock {
        self.fixture.get()
    }

    /// The git fake.
    pub fn git(&self) -> Fake {
        self.fixture.programs().program("git")
    }

    /// Answers git's calls whose argv starts `-C <worktree> --no-optional-locks <words…>`,
    /// before every answer scripted so far.
    pub fn git_answers(&self, worktree: &str, words: &[&str], answer: Answer) {
        let mut argv = vec!["-C", worktree, "--no-optional-locks"];
        argv.extend_from_slice(words);
        argv.push("**");
        let fake = self.git();
        let mut script = fake.current();
        script.answers.insert(
            0,
            Answer {
                argv: argv.iter().map(|a| (*a).to_owned()).collect(),
                ..answer
            },
        );
        fake.script(&script);
    }

    /// T3 shows `thread` as the last row of `scene`.
    pub fn show(&self, thread: &str, scene: &str) {
        self.fixture.t3().set_thread(&frames::with(
            frames::thread_row(scene, None),
            &[("id", json!(thread))],
        ));
    }

    /// Appends one op to main's Status Record, one millisecond after the last.
    pub fn main(&self, op: Value) {
        self.write("main", op);
    }

    /// Appends one op to `writer`'s Status Record.
    pub fn write(&self, writer: &str, op: Value) {
        let clock = self.clock();
        let at = clock.now().max(T0 + self.tick.get());
        clock.set(at);
        self.tick.set(at - T0 + 1);
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        append_status_write(
            &self.fixture.instance(),
            &EffortId::try_from(EFFORT).expect("an effort id"),
            &Writer::try_from(writer).expect("a writer"),
            op,
        )
        .expect("the write lands");
    }

    /// Records build ticket `n`, owning `owns`, blocked by `blockers`.
    pub fn build(&self, n: u32, owns: &[&str], blockers: &[u32]) {
        let blockers: Vec<String> = blockers.iter().map(|b| format!("build:{b:02}")).collect();
        self.main(json!({
            "verb": "ticket", "path": format!("/home/b/drill/.scratch/e/build-issues/{n:02}-t.md"),
            "id": format!("build:{n:02}"), "title": format!("Ticket {n}"), "type": null,
            "blockers": blockers, "owns": owns
        }));
    }

    /// Records build ticket `n`, owning `owns`, in the Group of Orch `group`.
    pub fn build_in(&self, n: u32, owns: &[&str], group: &str) {
        self.main(json!({
            "verb": "ticket", "path": format!("/home/b/drill/.scratch/e/build-issues/{n:02}-t.md"),
            "id": format!("build:{n:02}"), "title": format!("Ticket {n}"), "type": null,
            "blockers": [], "owns": owns, "group": group
        }));
    }

    /// The worktree of build ticket `n`'s lane.
    pub fn worktree(n: u32) -> String {
        format!("/home/b/drill/.worktrees/{n:02}")
    }

    /// Build ticket `n` owning `src/<n>.rs`, a lane attached on it (thread
    /// `t-lane-<n>`, with its address), and its state `working`.
    pub fn lane(&self, n: u32) {
        self.build(n, &[&format!("src/{n}.rs")], &[]);
        self.main(json!({
            "verb": "attach", "name": format!("Lane-{n:02}"), "role": "lane",
            "ticket": format!("build:{n:02}"), "thread": format!("t-lane-{n}"),
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "harness": "claude-t3", "brief": format!("/home/b/drill/.scratch/e/LANE-{n:02}-BRIEF.md"),
            "worktree": World::worktree(n), "branch": format!("feat/{n:02}"), "base": "feat/e"
        }));
        self.state(&format!("build:{n:02}"), "working");
    }

    /// A ticket's state; `ready`, `accepted` and `merged` carry a SHA.
    pub fn state(&self, ticket: &str, state: &str) {
        let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
        if ["ready", "accepted", "merged"].contains(&state) {
            op["sha"] = json!("abc1234");
        }
        self.main(op);
    }

    /// Main's NEXT.
    pub fn next(&self, text: &str) {
        self.main(json!({ "verb": "next", "line": text }));
    }

    /// Moves the test clock on.
    pub fn advance(&self, by: u64) {
        let clock = self.clock();
        clock.set(clock.now() + by);
    }

    /// `agent-flow drill <effort>`, read by the report's grammar.
    pub fn drill(&self) -> Report {
        self.drill_with(&[])
    }

    /// Drills until `ok` holds on the report: T3's push reaches the daemon's
    /// facts on its own time. Fails the test after [`ARRIVAL`].
    pub fn drill_until(&self, what: &str, ok: impl Fn(&Report) -> bool) -> Report {
        let started = std::time::Instant::now();
        loop {
            let report = self.drill();
            if ok(&report) {
                return report;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "no {what}: {:?}",
                report.outcome.out
            );
            std::thread::sleep(crate::fixture::POLL);
        }
    }

    /// [`World::drill`] with more variables (`T3CODE_THREAD_ID`).
    pub fn drill_with(&self, env: &[(&str, &str)]) -> Report {
        let mut command = self.fixture.command(&["drill", EFFORT]);
        for (key, value) in env {
            command.env(key, value);
        }
        Report::of(Outcome::of(&command.output().expect("the binary runs")))
    }

    /// Runs the report's RECORD block through a shell, exactly as printed,
    /// with `agent-flow` on the PATH; its outcome.
    pub fn record(&self, report: &Report) -> Outcome {
        let block = report.record.as_ref().expect("a RECORD block");
        let text = block.join("\n");
        let script = text
            .strip_prefix("RECORD ")
            .expect("RECORD opens the block");
        self.shell(&format!("{script}\n"))
    }

    /// `script` run by `/bin/sh`, with `agent-flow` first on the fixture's PATH.
    pub fn shell(&self, script: &str) -> Outcome {
        Outcome::of(
            &self
                .shell_command("/bin/sh", &["-c", script])
                .output()
                .expect("the shell runs"),
        )
    }

    /// `program args…` with the fixture's environment, `agent-flow` first on
    /// its PATH, run from the fixture home.
    pub fn shell_command(&self, program: &str, args: &[&str]) -> Command {
        let bin = self.shell_bin();
        let mut env = self.fixture.env();
        let path = format!("{}:{}", bin.display(), env["PATH"]);
        env.insert("PATH".to_owned(), path);
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .envs(env)
            .current_dir(self.fixture.home());
        command
    }

    /// A folder holding `agent-flow`, the binary under test.
    fn shell_bin(&self) -> PathBuf {
        let bin = self.fixture.root().join("shell-bin");
        if !bin.exists() {
            std::fs::create_dir_all(&bin).expect("the shell's bin");
            symlink(BINARY, bin.join("agent-flow")).expect("agent-flow on the shell's PATH");
        }
        bin
    }

    /// Stops the daemon: a drill then gets no answer.
    pub fn stop_daemon(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            daemon.stop(Duration::from_secs(5));
        }
    }
}

// ---------------------------------------------------------------------------
// The report's grammar

/// One drill's output, read line by line.
#[derive(Debug, Clone)]
pub struct Report {
    pub outcome: Outcome,
    pub header: String,
    pub warns: Vec<String>,
    /// The RECORD block's lines, `RECORD …` first.
    pub record: Option<Vec<String>>,
    pub rows: Vec<Row>,
    pub then: String,
}

/// One row: `ACT|ASK|ok <subject> <kind> <DIAGNOSIS>[ rung <n>] — <reason>[ → <action>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub tag: String,
    pub subject: String,
    pub kind: String,
    pub diagnosis: String,
    pub rung: Option<u8>,
    pub reason: String,
    pub action: Option<String>,
}

impl Row {
    fn parse(line: &str) -> Row {
        let (head, tail) = line.split_once(" — ").expect("a row's ` — `");
        let words: Vec<&str> = head.split(' ').collect();
        assert!(
            matches!(words.len(), 4 | 6),
            "a row's head is four words, or six with a rung: {line}"
        );
        let rung = (words.len() == 6).then(|| {
            assert_eq!(words[4], "rung", "{line}");
            words[5].parse().expect("a rung")
        });
        let (reason, action) = match words[0] {
            "ok" => (tail.to_owned(), None),
            "ACT" | "ASK" => {
                let (reason, action) = tail.split_once(" → ").expect("an action");
                (reason.to_owned(), Some(action.to_owned()))
            }
            other => panic!("a row's tag is ACT, ASK or ok, not {other}: {line}"),
        };
        Row {
            tag: words[0].to_owned(),
            subject: words[1].to_owned(),
            kind: words[2].to_owned(),
            diagnosis: words[3].to_owned(),
            rung,
            reason,
            action,
        }
    }
}

impl Report {
    /// The report of a drill that answered (stdout ends in a THEN line).
    pub fn of(outcome: Outcome) -> Report {
        assert!(
            outcome.err.is_empty() && !outcome.out.is_empty(),
            "a drill that answered: {outcome:?}"
        );
        let mut lines = outcome.out.iter().cloned().peekable();
        let header = lines.next().expect("the DRILL header");
        assert!(header.starts_with("DRILL "), "{header}");
        let mut warns = Vec::new();
        while let Some(line) = lines.next_if(|l| l.starts_with("WARN ")) {
            warns.push(line);
        }
        let record = lines.next_if(|l| l.starts_with("RECORD ")).map(|first| {
            let mut block = vec![first.clone()];
            if first.ends_with(" <<'JSON'") {
                block.push(lines.next().expect("the rows' JSON"));
                block.push(lines.next().expect("the here-document's end"));
                assert_eq!(block[2], "JSON", "{block:?}");
            }
            block
        });
        let mut rows = Vec::new();
        let mut then = None;
        for line in lines {
            if line.starts_with("THEN ") {
                then = Some(line);
            } else {
                assert!(then.is_none(), "nothing follows the THEN line: {line}");
                rows.push(Row::parse(&line));
            }
        }
        Report {
            outcome,
            header,
            warns,
            record,
            rows,
            then: then.expect("a THEN line"),
        }
    }

    pub fn code(&self) -> i32 {
        self.outcome.code
    }

    /// The row of `subject`.
    pub fn row(&self, subject: &str) -> &Row {
        self.find(subject)
            .unwrap_or_else(|| panic!("no row for {subject}: {:?}", self.outcome.out))
    }

    pub fn find(&self, subject: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.subject == subject)
    }

    /// Each row as `<tag> <subject> <DIAGNOSIS>`.
    pub fn subjects(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|r| format!("{} {} {}", r.tag, r.subject, r.diagnosis))
            .collect()
    }

    /// The RECORD block's rows, parsed.
    pub fn record_rows(&self) -> Value {
        let block = self.record.as_ref().expect("a RECORD block");
        serde_json::from_str(&block[1]).expect("the rows' JSON")
    }
}

/// The RECORD block's first line for `code`, with rows on stdin or none.
fn record_line(code: u8, rows: bool) -> String {
    let heredoc = if rows { " <<'JSON'" } else { "" };
    format!("RECORD agent-flow status --effort {EFFORT} --as main drill {code}{heredoc}")
}

// ---------------------------------------------------------------------------
// The report

#[test]
fn a_clean_drill_prints_its_header_one_ok_row_per_subject_and_then_nothing_to_do() {
    // from test/seam1/43-drill-verb.test.ts ("a clean first drill: the
    // header, one ok row per subject, THEN nothing to do, result 0, no
    // RECORD line"), with the fake T3 (DRL-5): lane 1 in a turn, its
    // worktree clean.
    let w = World::live();
    w.lane(1);
    w.show("t-lane-1", "launch-thread");
    let r = w.drill_until("lane 1 seen in its turn", |r| {
        r.find("B1").is_some_and(|b1| b1.diagnosis != "STARTING")
    });
    assert_eq!(r.code(), 0, "{:?}", r.outcome);
    assert_eq!(
        r.header,
        format!("DRILL {EFFORT} result 0: 0 to act, 0 unknown, 2 fine")
    );
    assert_eq!(r.warns, Vec::<String>::new());
    assert_eq!(r.record, None);
    assert_eq!(r.subjects(), ["ok main OK", "ok B1 OK"]);
    assert_eq!(r.row("main").kind, "effort");
    assert_eq!(r.row("B1").kind, "lane");
    assert_eq!(r.then, THEN_CLEAN);
    // git was asked about the lane's worktree, and only it.
    let calls = w.git().calls();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|c| c[..2] == ["-C", &World::worktree(1)]),
        "{calls:?}"
    );
}

#[test]
fn result_1_prints_act_rows_with_the_record_block_before_them_and_then_do_every_line() {
    // from test/seam1/43-drill-verb.test.ts ("result 1: ACT rows, a RECORD
    // line before them, every other subject an ok row, THEN do every line").
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    w.build(4, &["src/four.rs"], &[3]); // only waits on a blocker: no row
    let r = w.drill();
    assert_eq!(r.code(), 1);
    assert_eq!(r.subjects(), ["ACT B3 DISPATCHABLE", "ok main OK"]);
    assert!(r.find("B4").is_none());
    assert_eq!(r.row("B3").kind, "ticket");
    assert_eq!(
        r.row("B3").action.as_deref(),
        Some("dispatch it off the current head")
    );
    let block = r.record.clone().expect("a RECORD block");
    assert_eq!(block[0], record_line(1, true));
    assert_eq!(
        r.record_rows(),
        json!([{ "subject": "B3", "diagnosis": "DISPATCHABLE", "reason": r.row("B3").reason }])
    );
    assert_eq!(r.then, THEN_ACT);
}

#[test]
fn result_2_has_only_ask_rows_and_says_the_drill_is_not_clean() {
    // from test/seam1/43-drill-verb.test.ts ("result 2: only ASK rows; THEN
    // says the drill is not clean"): a working lane whose liveness no fact
    // gives.
    let w = World::quiet();
    w.lane(6);
    let r = w.drill();
    assert_eq!(r.code(), 2);
    let b6 = r.row("B6");
    assert_eq!(
        (b6.tag.as_str(), b6.kind.as_str(), b6.diagnosis.as_str()),
        ("ASK", "lane", "UNKNOWN")
    );
    assert_eq!(
        r.record.as_ref().map(|b| b[0].clone()),
        Some(record_line(2, true))
    );
    assert_eq!(r.then, THEN_ASK);
}

#[test]
fn result_0_with_a_record_block_once_the_listed_rows_are_gone_then_clean() {
    // from test/seam1/43-drill-verb.test.ts ("result 0 with a RECORD line:
    // the record listed rows, the drill is clean now"); the effort handed
    // back stands for "nothing to act on".
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    let first = w.drill();
    assert_eq!(first.code(), 1);
    assert_eq!(w.record(&first).out, ["recorded drill 1"]);
    w.next("RELIEVED: handed back to init");
    let r = w.drill();
    assert_eq!(r.code(), 0);
    assert_eq!(r.record, Some(vec![record_line(0, false)]));
    assert_eq!(r.then, THEN_RECORD);
    assert_eq!(w.record(&r).out, ["recorded drill 0"]);
    let again = w.drill();
    assert_eq!(again.record, None);
    assert_eq!(again.then, THEN_CLEAN);
}

// ---------------------------------------------------------------------------
// Runs that cannot answer

#[test]
fn a_run_that_cannot_answer_prints_one_stderr_line_nothing_on_stdout_and_exits_2() {
    // from test/seam1/43-drill-verb.test.ts ("runs that cannot answer: one
    // stderr line, nothing on stdout, exit 2"): usage errors (VRB-4, VRB-14),
    // no such effort, an effort that cannot be read.
    let w = World::quiet();
    let broken = "broken-2025-12-12";
    let journal = w
        .fixture
        .instance()
        .status_journal(broken)
        .expect("a journal path");
    std::fs::create_dir_all(journal.parent().expect("its folder")).expect("its folder");
    std::fs::write(&journal, "{ not json\n").expect("a broken journal");
    let cases: [(&[&str], Option<&str>); 6] = [
        (&["drill"], None),
        (&["drill", "a-2026-01-01", "b-2026-01-01"], None),
        (&["drill", "a-2026-01-01", "--watch"], None),
        (&["drill", "../x"], None),
        (
            &["drill", "nope-2026-01-01"],
            Some("agent-flow drill: no effort nope-2026-01-01"),
        ),
        (&["drill", broken], None),
    ];
    for (args, line) in cases {
        let out = w.fixture.run(args);
        assert_eq!(out.code, 2, "{args:?}: {out:?}");
        assert_eq!(out.out, Vec::<String>::new(), "{args:?}");
        assert_eq!(out.err.len(), 1, "{args:?}: {out:?}");
        assert!(out.err[0].starts_with("agent-flow drill: "), "{out:?}");
        if let Some(line) = line {
            assert_eq!(out.err[0], line);
        }
    }
    let unreadable = w.fixture.run(&["drill", broken]);
    assert!(
        unreadable.err[0].starts_with(&format!("agent-flow drill: effort {broken} ")),
        "{unreadable:?}"
    );
}

// ---------------------------------------------------------------------------
// The RECORD block

#[test]
fn the_record_block_run_as_printed_lands_and_the_next_drill_prints_none_nor_for_a_row_that_only_ages()
 {
    // from test/seam1/43-drill-verb.test.ts ("run as printed it lands, and
    // the next drill prints none; a row that only ages prints none").
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    let first = w.drill();
    assert_eq!(w.record(&first).out, ["recorded drill 1"]);
    assert_eq!(w.drill().record, None);
    w.advance(20 * MIN);
    let aged = w.drill();
    assert_eq!(aged.row("B3").diagnosis, "DISPATCHABLE");
    assert_eq!(aged.record, None);
}

#[test]
fn a_changed_row_prints_the_record_block_again_and_the_reasons_text_alone_never_does() {
    // from test/seam1/43-drill-verb.test.ts ("a changed row prints it
    // again; the reason's text alone never does").
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    w.build(4, &[], &[]);
    let first = w.drill();
    assert_eq!(
        first.subjects()[..2],
        ["ACT B4 OWNS-MISSING", "ACT B3 DISPATCHABLE"]
    );
    assert_eq!(w.record(&first).out, ["recorded drill 1"]);
    // B4's owned files recorded: B4 is dispatchable too, so the set changed.
    w.build(4, &["src/four.rs"], &[]);
    let second = w.drill();
    assert_eq!(
        second.subjects()[..2],
        ["ACT B3 DISPATCHABLE", "ACT B4 DISPATCHABLE"]
    );
    assert!(second.record.is_some());
    assert_eq!(w.record(&second).out, ["recorded drill 1"]);
    // Another path changes no row's subject, diagnosis, rung or strays.
    w.build(4, &["src/four-b.rs"], &[]);
    assert_eq!(w.drill().record, None);
}

#[test]
fn a_new_code_and_a_new_row_print_the_record_block() {
    // from test/seam1/43-drill-verb.test.ts ("a new code and a new row print it").
    let w = World::quiet();
    w.lane(6);
    let first = w.drill();
    assert_eq!(first.code(), 2);
    assert_eq!(w.record(&first).out, ["recorded drill 2"]);
    assert_eq!(w.drill().record, None);
    w.build(3, &["src/three.rs"], &[]);
    let second = w.drill();
    assert_eq!(second.code(), 1);
    assert_eq!(
        second.record.as_ref().map(|b| b[0].clone()),
        Some(record_line(1, true))
    );
}

#[test]
fn an_orchs_drill_is_its_groups_and_records_into_its_own_record() {
    // New in agent-flow (spec user story 140; the Orch skill): an Orch drills
    // its Group: its RECORD block lists only its Group's rows and writes its
    // own Record, compared with its own last drill record.
    let w = World::quiet();
    w.build_in(3, &["src/three.rs"], "alpha");
    w.build(4, &["src/four.rs"], &[]);
    w.main(json!({
        "verb": "attach", "name": "alpha", "role": "orch", "ticket": "build:03",
        "thread": "t-orch-alpha", "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
        "harness": "claude-t3", "brief": "/home/b/drill/.scratch/e/ORCH-ALPHA-BRIEF.md"
    }));
    w.write("orch:alpha", json!({ "verb": "group", "title": "Alpha" }));
    let orch = [("T3CODE_THREAD_ID", "t-orch-alpha")];
    let r = w.drill_with(&orch);
    assert_eq!(r.subjects(), ["ACT B3 DISPATCHABLE"], "{:?}", r.outcome);
    let block = r.record.clone().expect("a RECORD block");
    assert_eq!(
        block[0],
        format!("RECORD agent-flow status --effort {EFFORT} --as orch:alpha drill 1 <<'JSON'")
    );
    assert_eq!(r.record_rows()[0]["subject"], "B3");
    assert_eq!(r.record_rows().as_array().map(Vec::len), Some(1));
    assert_eq!(w.record(&r).out, ["recorded drill 1"]);
    assert_eq!(w.drill_with(&orch).record, None);
    // Main's drill is the whole effort's, and main's last record is still none.
    let main = w.drill();
    assert_eq!(
        main.subjects()[..2],
        ["ACT B3 DISPATCHABLE", "ACT B4 DISPATCHABLE"]
    );
    assert_eq!(
        main.record.map(|b| b[0].clone()),
        Some(record_line(1, true))
    );
}

// ---------------------------------------------------------------------------
// Main's order

#[test]
fn the_act_rows_print_in_mains_order_and_two_accepted_tickets_in_acceptance_order() {
    // from test/seam1/43-drill-verb.test.ts ("one world with a row of every
    // class prints them in the ten classes; two accepted tickets in
    // acceptance order"), with the classes a world without the ladder
    // reaches (the ladder's are `drill_ladder.rs`'s): a re-spawn, a reply,
    // owned files missing, a dispatch, two merges, a review.
    let w = World::live();
    // 1: a lane whose thread T3 does not show, past the spawn grace.
    w.lane(12);
    // 3: a lane blocked on main.
    w.lane(13);
    w.state("build:13", "blocked");
    // 5, 6: a ticket with no owned files, one dispatchable.
    w.build(5, &[], &[]);
    w.build(6, &["src/six.rs"], &[]);
    // 7: two accepted tickets, the higher number accepted first.
    w.lane(15);
    w.state("build:15", "ready");
    w.state("build:15", "accepted");
    w.advance(MIN);
    w.lane(14);
    w.state("build:14", "ready");
    w.state("build:14", "accepted");
    // 8: a ready ticket.
    w.lane(16);
    w.state("build:16", "ready");
    for n in [13, 14, 15, 16] {
        w.show(&format!("t-lane-{n}"), "dispatch");
    }
    w.advance(3 * MIN);
    let r = w.drill_until("lanes 13 to 16 seen in T3", |r| {
        ["B13", "B14", "B15", "B16"].iter().all(|s| {
            r.find(s)
                .is_some_and(|row| !["OFFLINE", "STARTING"].contains(&row.diagnosis.as_str()))
        })
    });
    let act: Vec<String> = r
        .rows
        .iter()
        .filter(|row| row.tag == "ACT")
        .map(|row| format!("{} {}", row.subject, row.diagnosis))
        .collect();
    assert_eq!(
        act,
        [
            "B12 OFFLINE",
            "B13 BLOCKED",
            "B5 OWNS-MISSING",
            "B6 DISPATCHABLE",
            "B15 ACCEPTED-UNMERGED",
            "B14 ACCEPTED-UNMERGED",
            "B16 READY-UNREVIEWED",
        ],
        "{:?}",
        r.outcome.out
    );
    // ASK rows, then ok rows, the effort's first, follow every ACT row.
    let tags: Vec<&str> = r.rows.iter().map(|row| row.tag.as_str()).collect();
    let mut sorted = tags.clone();
    sorted.sort_by_key(|t| match *t {
        "ACT" => 0,
        "ASK" => 1,
        _ => 2,
    });
    assert_eq!(tags, sorted);
}

#[test]
fn parked_comes_alone_when_nothing_else_asks_for_an_action() {
    // from test/seam1/43-drill-verb.test.ts ("PARKED comes after every other
    // class, alone: nothing else asks for action").
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    w.state("build:03", "cancelled");
    let r = w.drill();
    assert_eq!(r.subjects(), ["ACT main PARKED"]);
    assert_eq!(
        r.row("main").action.as_deref(),
        Some("do the NEXT: line now")
    );
    assert_eq!(r.code(), 1);
}

// ---------------------------------------------------------------------------
// The answer wait, and only reading

#[test]
fn with_no_daemon_answer_the_drill_compiles_with_no_facts_and_its_warn_names_the_wait() {
    // from test/seam1/43-drill-verb.test.ts ("the Board did not answer
    // within the instance's wait"), and VRB-6: the default wait (1 s), then
    // a test instance's own wait, each named; no row is guessed.
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    w.lane(6);
    let r = w.drill();
    assert_eq!(r.warns, [no_answer_warn("1 s")]);
    assert_eq!(r.row("B3").diagnosis, "DISPATCHABLE");
    assert_eq!(
        (r.row("B6").tag.as_str(), r.row("B6").diagnosis.as_str()),
        ("ASK", "UNKNOWN")
    );
    assert_eq!(r.code(), 1);

    let waits = World::quiet_with(&[(agent_flow_store::instance::var::TEST_ANSWER_WAIT, "300")]);
    assert_eq!(waits.drill().warns, [no_answer_warn("300 ms")]);

    // A daemon that stops answering: the same WARN, the same rows.
    let mut live = World::live();
    live.build(3, &["src/three.rs"], &[]);
    assert_eq!(live.drill().warns, Vec::<String>::new());
    live.stop_daemon();
    let stopped = live.drill();
    assert_eq!(stopped.warns, [no_answer_warn("1 s")]);
    assert_eq!(stopped.row("B3").diagnosis, "DISPATCHABLE");
}

#[test]
fn the_verb_writes_no_record_and_no_file() {
    // from test/seam1/43-drill-verb.test.ts ("the verb writes no Record and
    // no file, and sends nothing").
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    w.lane(6);
    let before = snapshot(w.fixture.home());
    w.drill();
    w.drill();
    assert_eq!(snapshot(w.fixture.home()), before);
}

/// Every file under `dir` with its bytes, sorted by path; Bun's own cache
/// (the git fake runs on Bun, with the fixture's `HOME`) is not the drill's.
pub fn snapshot(dir: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == ".bun") {
                    continue;
                }
                stack.push(path);
            } else if path.is_file() {
                out.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------
// The two carried bugs

#[test]
fn piped_to_head_the_drill_exits_with_its_own_code_and_writes_nothing_to_stderr() {
    // New in agent-flow (spec "The drill verb's two bugs", carry-forward):
    // matt-board's drill crashed with an unhandled EPIPE under `| head`.
    let w = World::quiet();
    for n in 3..=20 {
        w.build(n, &[&format!("src/{n}.rs")], &[]);
    }
    let script = format!("agent-flow drill {EFFORT} | /usr/bin/head -1");
    let piped = Outcome::of(
        &w.shell_command("/bin/bash", &["-o", "pipefail", "-c", &script])
            .output()
            .expect("bash runs"),
    );
    assert_eq!(piped.code, 1, "{piped:?}");
    assert_eq!(
        piped.out,
        // 10 dispatchable at the Sub-session cap, 8 queued behind it, and the effort.
        [format!(
            "DRILL {EFFORT} result 1: 10 to act, 0 unknown, 9 fine"
        )]
    );
    assert_eq!(piped.err, Vec::<String>::new());

    // The report above fits a pipe's buffer, so `head` may close it only
    // after the drill wrote everything. A stdout closed before the drill
    // writes a line makes every write fail (EPIPE): still its code, no stderr.
    let (reader, writer) = nix::unistd::pipe().expect("a pipe");
    drop(reader);
    let output = w
        .shell_command(BINARY, &["drill", EFFORT])
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn the_record_block_with_a_reason_holding_a_quote_runs_back_through_a_shell_and_records() {
    // New in agent-flow (spec "The drill verb's two bugs", carry-forward):
    // matt-board printed a RECORD line whose `--rows` JSON escaped `'`
    // inside single quotes, which the same command refused. A ready lane's
    // stray path holds a `'`, and its row's reason names it.
    let w = World::quiet();
    w.lane(7);
    w.state("build:07", "ready");
    w.git_answers(
        &World::worktree(7),
        &["status"],
        Answer::new(&[]).stdout("?? docs/it's-stray.md\u{0}"),
    );
    let r = w.drill();
    let b7 = r.row("B7");
    assert_eq!(b7.diagnosis, "READY-UNREVIEWED", "{:?}", r.outcome);
    assert!(b7.reason.contains("docs/it's-stray.md"), "{b7:?}");
    let block = r.record.clone().expect("a RECORD block");
    assert!(block[1].contains('\''), "{block:?}");
    let landed = w.record(&r);
    assert_eq!(landed.err, Vec::<String>::new());
    assert_eq!(landed.out, ["recorded drill 1"]);
    assert_eq!(landed.code, 0);
    // Recorded as printed: the next drill matches it.
    assert_eq!(w.drill().record, None);
    let journal = std::fs::read_to_string(
        w.fixture
            .instance()
            .status_journal(EFFORT)
            .expect("main's journal"),
    )
    .expect("main's journal");
    let last: Value =
        serde_json::from_str(journal.lines().last().expect("a line")).expect("a journal line");
    assert_eq!(
        last["op"]["rows"][0]["reason"].as_str(),
        Some(b7.reason.as_str())
    );
    assert_eq!(
        last["op"]["rows"][0]["strays"],
        json!(["docs/it's-stray.md"])
    );
}

#[test]
fn a_rename_on_the_lanes_branch_counts_under_both_names() {
    // from matt-board's `server/src/liveness/drill/git-files.ts` (a rename
    // or copy under both names; the branch read against its merge base
    // with its base): the lane renamed its owned file out of its owned
    // files, so the new name is stray.
    let w = World::quiet();
    w.lane(8);
    w.state("build:08", "ready");
    w.git_answers(
        &World::worktree(8),
        &["diff"],
        Answer::new(&[]).stdout("R100\u{0}src/8.rs\u{0}docs/moved.md\u{0}"),
    );
    let r = w.drill();
    let b8 = r.row("B8");
    assert_eq!(b8.diagnosis, "READY-UNREVIEWED", "{:?}", r.outcome);
    assert!(b8.reason.contains("docs/moved.md"), "{b8:?}");
    assert!(!b8.reason.contains("src/8.rs"), "{b8:?}");
    assert_eq!(r.record_rows()[0]["strays"], json!(["docs/moved.md"]));
    let diff = w
        .git()
        .calls()
        .into_iter()
        .find(|c| c.get(3).is_some_and(|w| w == "diff"))
        .expect("a diff call");
    assert_eq!(
        diff,
        [
            "-C",
            &World::worktree(8),
            "--no-optional-locks",
            "diff",
            "--name-status",
            "-z",
            "-M",
            "feat/e...feat/08",
            "--"
        ]
    );
}

#[test]
fn a_drill_that_panics_exits_2_with_one_stderr_line_and_nothing_on_stdout() {
    // New in agent-flow (VRB-14, RS-6): a panic of the drill is "could not
    // answer", never "act". The drill reads its lanes on threads of its own;
    // with no thread left to the user (`ulimit -u 1`), starting one panics,
    // and the panic reaches `main`. RLIMIT_NPROC caps every thread the user
    // runs, the drill's own included: at 1 a new thread fails however few
    // or many the user already runs (a CI runner's user runs many), unless
    // the user is root. Bash by name: `-u` is not POSIX, and dash, /bin/sh
    // on Debian and Ubuntu, rejects it.
    let w = World::quiet();
    w.lane(1);
    let script = format!("ulimit -u 1 && exec agent-flow drill {EFFORT}");
    let out = Outcome::of(
        &w.shell_command("/bin/bash", &["-c", &script])
            .output()
            .expect("bash runs"),
    );
    assert_eq!(out.code, 2, "{out:?}");
    assert_eq!(out.out, Vec::<String>::new());
    assert_eq!(out.err.len(), 1, "{out:?}");
    assert!(
        out.err[0].starts_with("agent-flow drill: internal error: "),
        "{out:?}"
    );
}
