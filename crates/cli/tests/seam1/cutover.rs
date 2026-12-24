//! `agent-flow cutover` against the fixture home (ticket 67; CUT-1 to CUT-3,
//! EXE-3, EXE-4, EXE-6; spec "The Cutover", "The `cutover` verb's outside
//! reach"; ADR 0029, 0032, 0034, 0040).
//!
//! The home is `fixtures/cutover-home` copied over the Seam 1 fixture's
//! home: matt-board's install directory (two builds, `current`, the Mod
//! folder), its unit file, its shim, its state and config directories, the
//! `matt-*` skills of Claude and Codex beside one that stays (`ask-matt`),
//! and Claude's `settings.json` naming the Mod folder in
//! `CLAUDE_CODE_PLUGIN_DIRS` beside another folder. Its efforts are the
//! Legacy fixture's real matt-board journal (`fixtures/matt-board-journals`),
//! placed once Finished and once unfinished. Every program is a fake on the
//! fixture's PATH: a test scripts the world each step reads, runs one call,
//! and asserts its lines, its exit code and the argv each fake logged. No
//! test reaches the real unit, tailscale, gh, ssh or the Mac.

use std::path::{Path, PathBuf};

use crate::fixture::{Fixture, Outcome};
use crate::support::programs::{self, Answer, Fake, Script};

/// The Legacy fixture's finished matt-board effort.
const FINISHED: &str = "mod-int-2026-10-07";
/// The same journal placed without its board file: never finished.
const UNFINISHED: &str = "mod-int-2026-10-08";
/// When the open ticket was added: after the journal's last line.
const OPEN_TICKET_AT: u64 = 1_791_475_806_000;
/// The Mac's uid the `ssh` fake answers.
const MAC_UID: &str = "501";
/// The redirect agent's launchd target on the Mac.
const REDIRECT_TARGET: &str = "gui/501/com.bernardo.board-redirect";
/// The redirect agent's plist, relative to the Mac's home.
const REDIRECT_PLIST: &str = "Library/LaunchAgents/com.bernardo.board-redirect.plist";
/// The box's serve status while it serves matt-board: `svc:board`, and the
/// node's own 8446 and 8447 proxying to matt-board's 4470 and 4471, beside a
/// handler on 8443 that is not matt-board's.
const BOARD_SERVED: &str = r#"{
  "TCP": {"8443": {"HTTPS": true}, "8446": {"HTTPS": true}, "8447": {"HTTPS": true}},
  "Web": {
    "box.tailnet.test:8443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9000"}}},
    "box.tailnet.test:8446": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4470"}}},
    "box.tailnet.test:8447": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4471"}}}
  },
  "Services": {"svc:board": {"Web": {}}, "svc:agent-flow": {"Web": {}}}
}"#;
/// The same box once matt-board is no longer served: the 8443 handler stays.
const BOARD_NOT_SERVED: &str = r#"{
  "TCP": {"8443": {"HTTPS": true}},
  "Web": {"box.tailnet.test:8443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9000"}}}},
  "Services": {"svc:agent-flow": {"Web": {}}}
}"#;
/// The matt-board repo on GitHub.
const REPO: &str = "bernardocabral04/matt-board";
/// The INDEX notebooks at the matt-board checkout's root.
const NOTEBOOKS: [&str; 2] = ["INDEX-matt-board-v1.md", "INDEX-mod-delivery.md"];
/// The name the list gives the fixture's effort: its repo's name, then its
/// `open` line's few words.
const EFFORT_NAME: &str = "repo · Placehold";

/// Every step line of the list, in order, after its state word.
const STEP_LINES: [&str; 10] = [
    "release run the box's first Release",
    "stop-service stop and disable matt-board.service",
    "move-state move matt-board's state and config into the Agent Flow directories",
    "legacy read every moved effort as a Legacy effort",
    "remove-old remove the old builds, the unit file, the shim, matt-board's skills and the Mod folder",
    "rename-pass rename every memory and skill that runs matt-board or a matt-* skill to Agent Flow",
    "stop-board stop serving svc:board and matt-board's ports 8446 and 8447, and remove the Mac's board.tail redirect agent",
    "move-scratch move this effort's scratch folder into the agent-flow repo",
    "rewrite-citations point the ADRs' scratch-folder citations at the matt-board repo on GitHub",
    "archive-repo archive the matt-board repo",
];

/// The fixture home's template.
fn template() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/seam1/fixtures/cutover-home")
}

/// The Legacy fixture's matt-board journal.
fn journal() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/matt-board-journals")
        .join(FINISHED)
}

/// Copies `from` into `to`, each file's text through `edit`.
fn copy_tree(from: &Path, to: &Path, edit: &dyn Fn(&Path, String) -> Option<String>) {
    for entry in std::fs::read_dir(from).expect("a fixture folder") {
        let entry = entry.expect("an entry");
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            std::fs::create_dir_all(&target).expect("a folder");
            copy_tree(&source, &target, edit);
        } else {
            let text = std::fs::read_to_string(&source).expect("a fixture file");
            if let Some(text) = edit(&source, text) {
                std::fs::write(&target, text).expect("a file");
                let mode = std::fs::metadata(&source).expect("its mode").permissions();
                std::fs::set_permissions(&target, mode).expect("the same mode");
            }
        }
    }
}

/// The fixture with matt-board's world in its home.
struct Cutover {
    fixture: Fixture,
}

impl Cutover {
    fn new() -> Cutover {
        Cutover::with_fixture(Fixture::new())
    }

    fn with_fixture(fixture: Fixture) -> Cutover {
        let home = fixture.home().to_path_buf();
        let home_text = home.display().to_string();
        copy_tree(&template(), &home, &|_, text| {
            Some(text.replace("@HOME@", &home_text))
        });
        let cutover = Cutover { fixture };
        std::os::unix::fs::symlink("0.1.0-0000000000a2", cutover.install_dir().join("current"))
            .expect("current");
        cutover.place_effort(FINISHED, true);
        cutover.place_effort(UNFINISHED, false);
        cutover.add_open_ticket(UNFINISHED);
        cutover
    }

    fn home(&self) -> &Path {
        self.fixture.home()
    }

    fn install_dir(&self) -> PathBuf {
        self.fixture.instance().matt_board_install_dir()
    }

    /// Places the journal as matt-board's effort `id`, Finished or not.
    fn place_effort(&self, id: &str, finished: bool) {
        let dir = self.home().join(".local/state/matt-board/efforts").join(id);
        std::fs::create_dir_all(&dir).expect("the effort's folder");
        copy_tree(&journal(), &dir, &|source, text| {
            (finished || source.file_name() != Some("board.json".as_ref()))
                .then(|| text.replace(FINISHED, id))
        });
    }

    /// Adds a build ticket nobody started to matt-board's effort `id`, after
    /// its last line.
    fn add_open_ticket(&self, id: &str) {
        let journal = self
            .home()
            .join(".local/state/matt-board/efforts")
            .join(id)
            .join("status/main.jsonl");
        let line = serde_json::json!({
            "v": 1,
            "at": OPEN_TICKET_AT,
            "effort": id,
            "writer": "main",
            "op": {
                "verb": "ticket",
                "path": "/home/u/repo/.scratch/mod-delivery/build-issues/99-placeholder.md",
                "size": "S",
                "id": "build:99",
                "title": "Placeholder text of the same shape",
                "type": null,
                "blockers": [],
            },
        });
        let mut text = std::fs::read_to_string(&journal).expect("main's journal");
        text.push_str(&format!("{line}\n"));
        std::fs::write(&journal, text).expect("main's journal");
    }

    /// Runs `agent-flow cutover <args>` in the fixture home.
    fn run(&self, args: &[&str]) -> Outcome {
        let mut argv = vec!["cutover"];
        argv.extend_from_slice(args);
        self.fixture.run(&argv)
    }

    /// Runs `agent-flow cutover <args>` in `dir`.
    fn run_in(&self, dir: &Path, args: &[&str]) -> Outcome {
        let mut argv = vec!["cutover"];
        argv.extend_from_slice(args);
        Outcome::of(
            &self
                .fixture
                .command(&argv)
                .current_dir(dir)
                .output()
                .expect("the binary runs"),
        )
    }

    fn fake(&self, name: &str) -> Fake {
        self.fixture.programs().program(name)
    }

    /// Replaces a fake's script with these answers.
    fn answers(&self, name: &str, answers: Vec<Answer>) {
        self.fake(name).script(&Script {
            answers,
            ..Script::default()
        });
    }

    /// Makes the fake `name` run `snippet` (a shell line, its programs named
    /// by absolute path: the PATH holds only the fakes) before it answers
    /// a call holding the argument `trigger`: the world a step changes
    /// changes when the step's own call is made.
    fn on_call(&self, name: &str, trigger: &str, snippet: &str) {
        use std::os::unix::fs::PermissionsExt;

        let wrapper = self.fixture.bin().join(name);
        let text = format!(
            "#!/bin/sh\nfor a in \"$@\"; do if [ \"$a\" = {} ]; then {snippet}; fi; done\nexec {} {} {name} \"$@\"\n",
            quote(trigger),
            quote(&programs::bun().display().to_string()),
            quote(&programs::fake_ts().display().to_string()),
        );
        std::fs::write(&wrapper, text).expect("a fake's wrapper");
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))
            .expect("an executable wrapper");
    }

    /// Makes the fake `name` answer from `after` from its call holding the
    /// argument `trigger` on.
    fn then(&self, name: &str, trigger: &str, after: Vec<Answer>) {
        let fakes = self.fixture.fakes();
        let after_path = fakes.join(format!("{name}.after.json"));
        let script = Script {
            answers: after,
            ..Script::default()
        };
        std::fs::write(
            &after_path,
            serde_json::to_string(&script).expect("a script"),
        )
        .expect("the after script");
        let snippet = format!(
            "/bin/cp {} {}",
            quote(&after_path.display().to_string()),
            quote(&fakes.join(format!("{name}.json")).display().to_string())
        );
        self.on_call(name, trigger, &snippet);
    }

    /// Forgets every argv the fakes logged so far.
    fn clear_logs(&self) {
        for name in ["bun", "systemctl", "tailscale", "ssh", "gh", "git"] {
            let _ = std::fs::remove_file(self.fixture.fakes().join(format!("{name}.log")));
        }
    }

    // --- The world each step reads, step by step ---------------------------

    /// The Release has verified an install.
    fn released(&self) {
        let install = self.fixture.instance().install_dir();
        std::fs::create_dir_all(install.join("0.1.0-abc")).expect("an install");
        std::os::unix::fs::symlink("0.1.0-abc", install.join("verified")).expect("verified");
    }

    /// `systemctl` reports matt-board.service in this state, its unit file
    /// still loaded.
    fn service(&self, active: &str, file: &str) {
        self.unit(active, file, "loaded");
    }

    /// `systemctl` reports matt-board.service in this state.
    fn unit(&self, active: &str, file: &str, load: &str) {
        self.answers("systemctl", unit_answers(active, file, load));
    }

    /// matt-board's state and config moved by the verb itself.
    fn moved(&self) {
        let ran = self.run(&["move-state"]);
        assert_eq!(ran.code, 0, "{ran:?}");
    }

    /// The user manager forgets the unit once it reloads.
    fn reload_forgets_the_unit(&self) {
        self.then(
            "systemctl",
            "daemon-reload",
            unit_answers("inactive", "", "not-found"),
        );
    }

    /// Everything `remove-old` removes is gone, by the verb itself.
    fn removed(&self) {
        self.reload_forgets_the_unit();
        let ran = self.run(&["remove-old"]);
        assert_eq!(ran.code, 0, "{ran:?}");
    }

    /// `tailscale` serves matt-board (`svc:board`, and the node's 8446 and
    /// 8447 proxying to matt-board's 4470 and 4471) or not; the node's 8443
    /// proxies elsewhere either way.
    fn board_served(&self, served: bool) {
        let status = if served {
            BOARD_SERVED
        } else {
            BOARD_NOT_SERVED
        };
        self.serve_status(status);
    }

    /// `tailscale serve status --json` answers `status`.
    fn serve_status(&self, status: &str) {
        self.answers("tailscale", serve_answers(status));
    }

    /// The Mac holds the redirect agent, loaded and on disk, or not.
    fn redirect_agent(&self, there: bool) {
        self.answers("ssh", redirect_answers(there));
    }

    /// The matt-board checkout's notebooks, as `git` reports them: tracked
    /// (`ls-files`), untracked, ignored or dirty (`status`), and the
    /// `rev-list` answer (`Ok` count, or `Err` git's failure line).
    fn notebooks(&self, tracked: &[&str], status: &[&str], ahead: Result<&str, &str>) {
        programs::write_wrapper(self.fixture.bin(), "git");
        let nul = |names: &[&str]| names.iter().map(|n| format!("{n}\0")).collect::<String>();
        let rev_list = Answer::new(&["-C", "*", "--no-optional-locks", "rev-list", "**"]);
        let rev_list = match ahead {
            Ok(count) => rev_list.stdout(&format!("{count}\n")),
            Err(line) => rev_list.stderr(line).exit(128),
        };
        self.answers(
            "git",
            vec![
                Answer::new(&["-C", "*", "--no-optional-locks", "ls-files", "**"])
                    .stdout(&nul(tracked)),
                Answer::new(&["-C", "*", "--no-optional-locks", "status", "**"])
                    .stdout(&nul(status)),
                rev_list,
            ],
        );
    }

    /// The matt-board checkout, its notebooks tracked, clean and pushed.
    fn notebooks_settled(&self) {
        self.notebooks(&NOTEBOOKS, &[], Ok("0"));
    }
}

/// `gh`'s answers while the matt-board repo is archived or not.
fn archived_answers(archived: bool) -> Vec<Answer> {
    vec![
        Answer::new(&["repo", "view", REPO, "--json", "isArchived"])
            .stdout(&format!(r#"{{"isArchived":{archived}}}"#)),
        Answer::new(&["repo", "archive", REPO, "--yes"]),
    ]
}

/// `tailscale`'s answers while `serve status --json` reads `status`.
fn serve_answers(status: &str) -> Vec<Answer> {
    vec![
        Answer::new(&["serve", "status", "--json"]).stdout(status),
        Answer::new(&["serve", "clear", "svc:board"]),
        Answer::new(&["serve", "--yes", "*", "off"]),
    ]
}

/// `systemctl`'s answers for matt-board.service in this state.
fn unit_answers(active: &str, file: &str, load: &str) -> Vec<Answer> {
    let show =
        |property: &str, word: &str| Answer::new(&show_argv(property)).stdout(&format!("{word}\n"));
    vec![
        show("ActiveState", active),
        show("UnitFileState", file),
        show("LoadState", load),
        Answer::new(&["--user", "--no-ask-password", "**"]),
    ]
}

/// `ssh`'s answers while the Mac holds the redirect agent, or once it does not.
fn redirect_answers(there: bool) -> Vec<Answer> {
    let exit = if there { 0 } else { 1 };
    let print = if there { 0 } else { 113 };
    vec![
        Answer::new(&["-o", "BatchMode=yes", "mac", "'id' '-u'"]).stdout(&format!("{MAC_UID}\n")),
        Answer::new(&[
            "-o",
            "BatchMode=yes",
            "mac",
            &format!("'launchctl' 'print' '{REDIRECT_TARGET}'"),
        ])
        .exit(print),
        Answer::new(&[
            "-o",
            "BatchMode=yes",
            "mac",
            &format!("'test' '-e' '{REDIRECT_PLIST}'"),
        ])
        .exit(exit),
        Answer::new(&["-o", "BatchMode=yes", "mac", "**"]),
    ]
}

impl Cutover {
    /// GitHub reports the matt-board repo archived or not.
    fn repo_archived(&self, archived: bool) {
        self.answers("gh", archived_answers(archived));
    }

    /// Every code step before `stop-board` done.
    fn through_remove_old(&self) {
        self.released();
        self.service("inactive", "disabled");
        self.moved();
        self.removed();
    }

    /// Every code step before `archive-repo` done.
    fn through_stop_board(&self) {
        self.through_remove_old();
        self.board_served(false);
        self.redirect_agent(false);
    }
}

/// One argument quoted for a POSIX shell.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// `argv` as a fake logs it.
fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// `systemctl --user --no-ask-password show -p <property> --value matt-board.service`.
fn show_argv(property: &str) -> [&str; 7] {
    [
        "--user",
        "--no-ask-password",
        "show",
        "-p",
        property,
        "--value",
        "matt-board.service",
    ]
}

/// [`show_argv`] as a fake logs it.
fn show(property: &str) -> Vec<String> {
    argv(&show_argv(property))
}

/// `ssh -o BatchMode=yes mac <command>`.
fn on_mac(command: &str) -> Vec<String> {
    argv(&["-o", "BatchMode=yes", "mac", command])
}

/// The one failure line of `agent-flow cutover`, exit 1, nothing on stdout.
fn assert_fails(outcome: &Outcome, line: &str) {
    assert_eq!(
        (outcome.code, outcome.out.as_slice(), outcome.err.as_slice()),
        (1, [].as_slice(), [line.to_owned()].as_slice()),
        "{outcome:?}"
    );
}

// --- The list (CUT-1) --------------------------------------------------------

#[test]
fn the_list_prints_the_live_efforts_then_one_line_per_step() {
    let cutover = Cutover::new();
    let listed = cutover.run(&[]);
    assert_eq!((listed.code, listed.err.len()), (0, 0), "{listed:?}");
    let mut expected = vec![format!("live {EFFORT_NAME} ({UNFINISHED}) ship open B99")];
    // Nothing is done yet: every program fake is unscripted, so a step it
    // reads is `to do`, and nothing has moved for `legacy` to read.
    let states = [
        "to do",
        "to do",
        "to do",
        "to do",
        "to do",
        "agent work",
        "to do",
        "agent work",
        "agent work",
        "to do",
    ];
    for (state, step) in states.iter().zip(STEP_LINES) {
        expected.push(format!("{state} {step}"));
    }
    assert_eq!(listed.out, expected);
}

#[test]
fn the_list_writes_nothing_and_says_when_no_effort_is_live() {
    let cutover = Cutover::new();
    std::fs::remove_dir_all(
        cutover
            .home()
            .join(".local/state/matt-board/efforts")
            .join(UNFINISHED),
    )
    .expect("the unfinished effort removed");
    // Everything a step would change (the fakes' own caches aside).
    let watched = [
        ".local/opt",
        ".local/state",
        ".local/bin",
        ".config",
        ".claude",
        ".codex",
    ];
    let before: Vec<_> = watched
        .iter()
        .map(|dir| crate::status_record::snapshot(&cutover.home().join(dir)))
        .collect();
    let listed = cutover.run(&[]);
    assert_eq!(listed.code, 0, "{listed:?}");
    assert_eq!(listed.out[0], "no live matt-board effort");
    assert_eq!(listed.out.len(), 1 + STEP_LINES.len());
    let after: Vec<_> = watched
        .iter()
        .map(|dir| crate::status_record::snapshot(&cutover.home().join(dir)))
        .collect();
    assert_eq!(after, before);
}

#[test]
fn the_list_shows_each_step_done_once_the_world_holds_it() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover.repo_archived(true);
    let listed = cutover.run(&[]);
    assert_eq!(listed.code, 0, "{listed:?}");
    let steps: Vec<&str> = listed.out.iter().skip(1).map(String::as_str).collect();
    let done: Vec<String> = STEP_LINES
        .iter()
        .map(|step| {
            let agent = ["rename-pass", "move-scratch", "rewrite-citations"]
                .iter()
                .any(|id| step.starts_with(&format!("{id} ")));
            format!("{} {step}", if agent { "agent work" } else { "done" })
        })
        .collect();
    assert_eq!(steps, done);
}

// --- release ----------------------------------------------------------------

#[test]
fn release_runs_the_release_in_the_repo_and_a_rerun_is_done() {
    let cutover = Cutover::new();
    let repo = cutover.fixture.root().join("agent-flow");
    std::fs::create_dir_all(repo.join("scripts")).expect("the repo");
    std::fs::write(repo.join("scripts/release.ts"), "// the Release\n").expect("release.ts");
    cutover.answers(
        "bun",
        vec![Answer::new(&["run", "release"]).stdout(
            "wrote /h/.local/opt/agent-flow/0.1.0-abc/bin/agent-flow\nhttps://pair.example/p#c\n",
        )],
    );
    // The Release verifies its install as it runs.
    let install = cutover.fixture.instance().install_dir();
    cutover.on_call(
        "bun",
        "release",
        &format!(
            "/bin/mkdir -p {dir}/0.1.0-abc && /bin/ln -s 0.1.0-abc {dir}/verified",
            dir = quote(&install.display().to_string())
        ),
    );

    let ran = cutover.run_in(&repo, &["release"]);
    assert_eq!((ran.code, ran.err.len()), (0, 0), "{ran:?}");
    assert_eq!(
        ran.out,
        [
            "wrote /h/.local/opt/agent-flow/0.1.0-abc/bin/agent-flow",
            "https://pair.example/p#c",
            "ran release",
        ]
    );
    assert_eq!(cutover.fake("bun").calls(), [argv(&["run", "release"])]);

    assert!(install.join("verified").exists());

    // The Release verified its install: a rerun changes nothing.
    cutover.clear_logs();
    let rerun = cutover.run_in(&repo, &["release"]);
    assert_eq!(
        (rerun.code, rerun.out.as_slice()),
        (0, ["done release".to_owned()].as_slice())
    );
    assert!(cutover.fake("bun").calls().is_empty());
}

#[test]
fn a_release_that_exits_0_without_a_verified_install_is_not_done() {
    let cutover = Cutover::new();
    let repo = cutover.fixture.root().join("agent-flow");
    std::fs::create_dir_all(repo.join("scripts")).expect("the repo");
    std::fs::write(repo.join("scripts/release.ts"), "// the Release\n").expect("release.ts");
    cutover.answers("bun", vec![Answer::new(&["run", "release"])]);
    let ran = cutover.run_in(&repo, &["release"]);
    assert_fails(
        &ran,
        "agent-flow cutover: release: ran, but it is still not done",
    );
}

#[test]
fn release_outside_the_agent_flow_repo_is_refused_and_runs_nothing() {
    let cutover = Cutover::new();
    let ran = cutover.run(&["release"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: release: run it in the agent-flow repo: {} holds no scripts/release.ts",
            cutover.home().display()
        ),
    );
    assert!(cutover.fake("bun").calls().is_empty());
}

#[test]
fn a_failing_release_is_one_line_and_exit_1() {
    let cutover = Cutover::new();
    let repo = cutover.fixture.root().join("agent-flow");
    std::fs::create_dir_all(repo.join("scripts")).expect("the repo");
    std::fs::write(repo.join("scripts/release.ts"), "// the Release\n").expect("release.ts");
    cutover
        .fake("bun")
        .fail("release: build: the tree is dirty");
    let ran = cutover.run_in(&repo, &["release"]);
    assert_fails(
        &ran,
        "agent-flow cutover: release: bun: exited 1: release: build: the tree is dirty",
    );
}

// --- stop-service -------------------------------------------------------------

#[test]
fn stop_service_stops_and_disables_the_unit_and_a_rerun_is_done() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("active", "enabled");
    cutover.then(
        "systemctl",
        "disable",
        unit_answers("inactive", "disabled", "loaded"),
    );
    let ran = cutover.run(&["stop-service"]);
    assert_eq!(ran.err.len(), 0, "{ran:?}");
    assert_eq!(
        (ran.code, ran.out),
        (
            0,
            vec![
                "stopped matt-board.service".to_owned(),
                "disabled matt-board.service".to_owned(),
                "ran stop-service".to_owned(),
            ]
        )
    );
    assert_eq!(
        cutover.fake("systemctl").calls(),
        [
            show("ActiveState"),
            show("UnitFileState"),
            argv(&["--user", "--no-ask-password", "stop", "matt-board.service"]),
            argv(&[
                "--user",
                "--no-ask-password",
                "disable",
                "matt-board.service"
            ]),
            show("ActiveState"),
            show("UnitFileState"),
        ]
    );

    cutover.clear_logs();
    let rerun = cutover.run(&["stop-service"]);
    assert_eq!(rerun.out, ["done stop-service"], "{rerun:?}");
    assert_eq!(
        cutover.fake("systemctl").calls(),
        [show("ActiveState"), show("UnitFileState")]
    );
}

#[test]
fn a_step_before_an_earlier_code_step_is_done_is_refused_and_runs_nothing() {
    let cutover = Cutover::new();
    cutover.service("active", "enabled");
    let ran = cutover.run(&["stop-service"]);
    assert_fails(
        &ran,
        "agent-flow cutover: stop-service: release is not done",
    );
    assert!(cutover.fake("systemctl").calls().is_empty());

    // Later steps name the first earlier step that is not done.
    cutover.released();
    let ran = cutover.run(&["archive-repo"]);
    assert_fails(
        &ran,
        "agent-flow cutover: archive-repo: stop-service is not done",
    );
    assert!(cutover.fake("gh").calls().is_empty());
}

#[test]
fn a_failing_systemctl_is_one_line_and_exit_1() {
    let cutover = Cutover::new();
    cutover.released();
    cutover
        .fake("systemctl")
        .fail("Failed to connect to bus: No medium found");
    let ran = cutover.run(&["stop-service"]);
    assert_fails(
        &ran,
        "agent-flow cutover: stop-service: systemctl: exited 1: Failed to connect to bus: No medium found",
    );
}

// --- move-state ----------------------------------------------------------------

#[test]
fn move_state_moves_matt_boards_state_and_config_once() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    let instance = cutover.fixture.instance();
    let old_state = cutover.home().join(".local/state/matt-board");
    let old_config = cutover.home().join(".config/matt-board");
    let new_state = instance.matt_board_moved_state_dir();
    let new_config = instance.matt_board_moved_config_dir();
    let state_before = crate::status_record::snapshot(&old_state);
    let config_before = crate::status_record::snapshot(&old_config);

    let ran = cutover.run(&["move-state"]);
    assert_eq!(ran.err.len(), 0, "{ran:?}");
    assert_eq!(
        ran.out,
        [
            format!("moved {} to {}", old_state.display(), new_state.display()),
            format!("moved {} to {}", old_config.display(), new_config.display()),
            "ran move-state".to_owned(),
        ]
    );
    assert!(!old_state.exists() && !old_config.exists());
    let moved = |before: std::collections::BTreeMap<PathBuf, Vec<u8>>, from: &Path, to: &Path| {
        before
            .into_iter()
            .map(|(path, bytes)| (to.join(path.strip_prefix(from).expect("under")), bytes))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    assert_eq!(
        crate::status_record::snapshot(&new_state),
        moved(state_before, &old_state, &new_state)
    );
    assert_eq!(
        crate::status_record::snapshot(&new_config),
        moved(config_before, &old_config, &new_config)
    );

    let rerun = cutover.run(&["move-state"]);
    assert_eq!(rerun.out, ["done move-state"], "{rerun:?}");
}

#[test]
fn move_state_checks_every_target_before_it_moves_anything() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    let instance = cutover.fixture.instance();
    let old_state = cutover.home().join(".local/state/matt-board");
    let old_config = cutover.home().join(".config/matt-board");
    // The config's target is taken: the state must not move either.
    let config_target = instance.matt_board_moved_config_dir();
    std::fs::create_dir_all(&config_target).expect("a folder in the way");
    let ran = cutover.run(&["move-state"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: move-state: both {} and {} exist; remove one by hand",
            old_config.display(),
            config_target.display()
        ),
    );
    assert!(old_state.is_dir(), "the state stays where it was");
    assert!(!instance.matt_board_moved_state_dir().exists());
}

#[test]
fn a_state_dir_recreated_after_the_move_names_both_to_remove_by_hand() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    // A matt-board still running writes its state again.
    let old_state = cutover.home().join(".local/state/matt-board");
    std::fs::create_dir_all(&old_state).expect("re-created");
    let both = format!(
        "both {} and {} exist; remove one by hand",
        old_state.display(),
        cutover
            .fixture
            .instance()
            .matt_board_moved_state_dir()
            .display()
    );
    assert_fails(
        &cutover.run(&["move-state"]),
        &format!("agent-flow cutover: move-state: {both}"),
    );
    assert_fails(
        &cutover.run(&["legacy"]),
        &format!("agent-flow cutover: legacy: {both}"),
    );
    // Removed by hand, every step goes on.
    std::fs::remove_dir(&old_state).expect("removed by hand");
    assert_eq!(cutover.run(&["move-state"]).out, ["done move-state"]);
}

// --- legacy ---------------------------------------------------------------------

#[test]
fn legacy_reads_every_moved_effort_as_a_legacy_effort() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    // The read writes nothing, so it holds as soon as every moved effort reads.
    let ran = cutover.run(&["legacy"]);
    assert_eq!(
        (ran.code, ran.out.as_slice()),
        (0, ["done legacy".to_owned()].as_slice()),
        "{ran:?}"
    );
    // The store reads them where they moved: the list still names the live one.
    let listed = cutover.run(&[]);
    assert_eq!(
        listed.out[0],
        format!("live {EFFORT_NAME} ({UNFINISHED}) ship open B99")
    );
    assert!(
        listed
            .out
            .contains(&"done legacy read every moved effort as a Legacy effort".to_owned()),
        "{listed:?}"
    );
}

#[test]
fn legacy_reading_nothing_is_never_done() {
    let cutover = Cutover::new();
    std::fs::remove_dir_all(cutover.home().join(".local/state/matt-board/efforts"))
        .expect("no efforts");
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let ran = cutover.run(&["legacy"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: legacy: no matt-board effort to read in {}",
            cutover
                .fixture
                .instance()
                .matt_board_moved_state_dir()
                .display()
        ),
    );
}

#[test]
fn legacy_names_a_moved_effort_that_does_not_read() {
    let cutover = Cutover::new();
    let broken = cutover
        .home()
        .join(".local/state/matt-board/efforts/broken-2026-10-09/status");
    std::fs::create_dir_all(&broken).expect("a broken effort");
    std::fs::write(broken.join("main.jsonl"), "not a record\n").expect("its journal");
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let ran = cutover.run(&["legacy"]);
    assert_fails(
        &ran,
        "agent-flow cutover: legacy: 1 moved effort does not read: broken-2026-10-09",
    );
    // `remove-old` waits for it.
    let ran = cutover.run(&["remove-old"]);
    assert_fails(&ran, "agent-flow cutover: remove-old: legacy is not done");
    assert!(cutover.install_dir().is_dir());
}

// --- remove-old ---------------------------------------------------------------------

#[test]
fn remove_old_removes_the_builds_the_unit_the_shim_the_skills_and_the_mod_folder() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let home = cutover.home().to_path_buf();
    // A linked skill: the link goes, never what it points at.
    let elsewhere = cutover.fixture.root().join("elsewhere/matt-room");
    std::fs::create_dir_all(&elsewhere).expect("a skill elsewhere");
    std::fs::write(elsewhere.join("SKILL.md"), "kept\n").expect("its file");
    std::os::unix::fs::symlink(&elsewhere, home.join(".claude/skills/matt-room"))
        .expect("the link");
    // A matt-* skill matt-board never shipped stays.
    let own = home.join(".claude/skills/matt-mine");
    std::fs::create_dir_all(&own).expect("a hand-made skill");
    std::fs::write(own.join("SKILL.md"), "mine\n").expect("its file");
    let settings = home.join(".claude/settings.json");
    let settings_before = std::fs::read_to_string(&settings).expect("settings");
    cutover.reload_forgets_the_unit();
    cutover.clear_logs();

    let ran = cutover.run(&["remove-old"]);
    assert_eq!(ran.err.len(), 0, "{ran:?}");
    let install = cutover.install_dir();
    let mod_dir = install.join("mod");
    let removed = [
        install.clone(),
        home.join(".config/systemd/user/matt-board.service"),
        home.join(".local/bin/matt-board"),
        home.join(".claude/skills/matt-flow"),
        home.join(".claude/skills/matt-lane"),
        home.join(".claude/skills/matt-room"),
        home.join(".codex/skills/matt-status"),
    ];
    // settings.json first: no setting ever names a folder that is gone.
    let mut lines = vec![format!(
        "took {} out of env.CLAUDE_CODE_PLUGIN_DIRS in {}",
        mod_dir.display(),
        settings.display()
    )];
    lines.extend(
        removed
            .iter()
            .map(|path| format!("removed {}", path.display())),
    );
    lines.push("reloaded the user manager".to_owned());
    lines.push("ran remove-old".to_owned());
    assert_eq!(ran.out, lines);
    for gone in &removed {
        assert!(
            std::fs::symlink_metadata(gone).is_err(),
            "{} is gone",
            gone.display()
        );
    }
    assert!(
        elsewhere.join("SKILL.md").is_file(),
        "the link's target stays"
    );
    assert!(
        home.join(".claude/skills/ask-matt/SKILL.md").is_file(),
        "ask-matt stays"
    );
    assert!(
        own.join("SKILL.md").is_file(),
        "a skill it does not name stays"
    );
    // Only the one string changed: every other folder and line kept as written.
    let claupit = format!("{}/.claupit/mod/claupit", home.display());
    assert_eq!(
        std::fs::read_to_string(&settings).expect("settings"),
        settings_before.replace(&format!("{}:{claupit}", mod_dir.display()), &claupit)
    );
    // The unit file gone, the user manager forgets it.
    let reload = argv(&["--user", "--no-ask-password", "daemon-reload"]);
    let calls = cutover.fake("systemctl").calls();
    assert_eq!(
        calls[calls.len() - 3..],
        [show("LoadState"), reload.clone(), show("LoadState")],
        "{calls:?}"
    );

    cutover.clear_logs();
    let rerun = cutover.run(&["remove-old"]);
    assert_eq!(rerun.out, ["done remove-old"], "{rerun:?}");
    assert!(!cutover.fake("systemctl").calls().contains(&reload));
}

#[test]
fn remove_old_reloads_the_user_manager_on_a_rerun_after_it_stopped_short() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    for path in [
        cutover.install_dir(),
        cutover
            .home()
            .join(".config/systemd/user/matt-board.service"),
        cutover.home().join(".local/bin/matt-board"),
        cutover.home().join(".claude/skills"),
        cutover.home().join(".codex/skills"),
        cutover.home().join(".claude/settings.json"),
    ] {
        let meta = std::fs::symlink_metadata(&path).expect("there");
        if meta.is_dir() {
            std::fs::remove_dir_all(&path).expect("removed");
        } else {
            std::fs::remove_file(&path).expect("removed");
        }
    }
    // Every file gone, but the user manager still loads the unit.
    cutover.reload_forgets_the_unit();
    let ran = cutover.run(&["remove-old"]);
    assert_eq!(
        ran.out,
        ["reloaded the user manager", "ran remove-old"],
        "{ran:?}"
    );
}

#[test]
fn remove_old_refuses_a_settings_file_it_cannot_edit_and_removes_nothing() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let settings = cutover.home().join(".claude/settings.json");
    let text = std::fs::read_to_string(&settings).expect("settings");
    // The value written with escaped slashes: valid JSON, but not the text
    // the edit looks for, so it cannot be edited in place.
    let dirs = format!(
        "{home}/.local/opt/matt-board/mod:{home}/.claupit/mod/claupit",
        home = cutover.home().display()
    );
    let escaped = text.replace(&dirs, &dirs.replace('/', "\\/"));
    assert_ne!(escaped, text);
    std::fs::write(&settings, &escaped).expect("settings");

    let ran = cutover.run(&["remove-old"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: remove-old: cannot edit {}: take {} out of env.CLAUDE_CODE_PLUGIN_DIRS by hand",
            settings.display(),
            cutover.install_dir().join("mod").display()
        ),
    );
    assert!(
        cutover.install_dir().join("mod").is_dir(),
        "nothing removed"
    );
    assert!(cutover.home().join(".claude/skills/matt-flow").is_dir());
    assert_eq!(
        std::fs::read_to_string(&settings).expect("settings"),
        escaped
    );
}

#[test]
fn remove_old_edits_only_the_plugin_dirs_member_when_its_value_is_written_twice() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let settings = cutover.home().join(".claude/settings.json");
    let text = std::fs::read_to_string(&settings).expect("settings");
    let dirs = format!(
        "{home}/.local/opt/matt-board/mod:{home}/.claupit/mod/claupit",
        home = cutover.home().display()
    );
    let twice = text.replace("\"OTHER\": \"kept\"", &format!("\"OTHER\": \"{dirs}\""));
    std::fs::write(&settings, &twice).expect("settings");
    cutover.reload_forgets_the_unit();
    let ran = cutover.run(&["remove-old"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let claupit = format!("{}/.claupit/mod/claupit", cutover.home().display());
    let after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).expect("settings")).expect("JSON");
    assert_eq!(after["env"]["CLAUDE_CODE_PLUGIN_DIRS"], claupit.as_str());
    assert_eq!(
        after["env"]["OTHER"],
        dirs.as_str(),
        "the other member as it was"
    );
}

#[test]
fn remove_old_refuses_an_unreadable_settings_file_and_removes_nothing() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let settings = cutover.home().join(".claude/settings.json");
    std::fs::write(&settings, "{ \"env\": ").expect("settings");
    let ran = cutover.run(&["remove-old"]);
    assert_eq!(
        (ran.code, ran.out.len(), ran.err.len()),
        (1, 0, 1),
        "{ran:?}"
    );
    assert!(
        ran.err[0].starts_with(&format!(
            "agent-flow cutover: remove-old: cannot read {}: ",
            settings.display()
        )),
        "{ran:?}"
    );
    assert!(
        cutover.install_dir().join("mod").is_dir(),
        "nothing removed"
    );
    assert!(cutover.home().join(".local/bin/matt-board").is_file());
}

#[test]
fn remove_old_drops_the_key_when_the_mod_was_its_only_folder() {
    let cutover = Cutover::new();
    cutover.released();
    cutover.service("inactive", "disabled");
    cutover.moved();
    let settings = cutover.home().join(".claude/settings.json");
    let mod_dir = cutover.install_dir().join("mod");
    let text = format!(
        "{{\n  \"env\": {{\n    \"OTHER\": \"kept\",\n    \"CLAUDE_CODE_PLUGIN_DIRS\": \"{}\"\n  }},\n  \"model\": \"placeholder\"\n}}\n",
        mod_dir.display()
    );
    std::fs::write(&settings, &text).expect("settings");
    cutover.reload_forgets_the_unit();
    let ran = cutover.run(&["remove-old"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(&settings).expect("settings"),
        "{\n  \"env\": {\n    \"OTHER\": \"kept\"\n  },\n  \"model\": \"placeholder\"\n}\n"
    );
}

// --- stop-board ---------------------------------------------------------------------

#[test]
fn stop_board_stops_serving_svc_board_and_removes_the_macs_redirect_agent() {
    let cutover = Cutover::new();
    cutover.through_remove_old();
    cutover.board_served(true);
    cutover.redirect_agent(true);
    cutover.then("tailscale", "clear", serve_answers(BOARD_NOT_SERVED));
    cutover.then(
        "ssh",
        &format!("'rm' '-f' '--' '{REDIRECT_PLIST}'"),
        redirect_answers(false),
    );
    cutover.clear_logs();

    let ran = cutover.run(&["stop-board"]);
    assert_eq!(ran.err.len(), 0, "{ran:?}");
    assert_eq!(
        ran.out,
        [
            "stopped serving svc:board".to_owned(),
            "stopped serving :8446 (http://127.0.0.1:4470)".to_owned(),
            "stopped serving :8447 (http://127.0.0.1:4471)".to_owned(),
            format!("booted out {REDIRECT_TARGET} on mac"),
            format!("removed {REDIRECT_PLIST} on mac"),
            "ran stop-board".to_owned(),
        ]
    );
    let status = argv(&["serve", "status", "--json"]);
    assert_eq!(
        cutover.fake("tailscale").calls(),
        [
            status.clone(),
            status.clone(),
            argv(&["serve", "clear", "svc:board"]),
            argv(&["serve", "--yes", "--https=8446", "off"]),
            argv(&["serve", "--yes", "--https=8447", "off"]),
            status,
        ]
    );
    assert_eq!(
        cutover.fake("ssh").calls(),
        [
            on_mac("'id' '-u'"),
            on_mac(&format!("'launchctl' 'print' '{REDIRECT_TARGET}'")),
            on_mac(&format!("'launchctl' 'bootout' '{REDIRECT_TARGET}'")),
            on_mac(&format!("'test' '-e' '{REDIRECT_PLIST}'")),
            on_mac(&format!("'rm' '-f' '--' '{REDIRECT_PLIST}'")),
            on_mac("'id' '-u'"),
            on_mac(&format!("'launchctl' 'print' '{REDIRECT_TARGET}'")),
            on_mac(&format!("'test' '-e' '{REDIRECT_PLIST}'")),
        ]
    );

    cutover.clear_logs();
    let rerun = cutover.run(&["stop-board"]);
    assert_eq!(rerun.out, ["done stop-board"], "{rerun:?}");
    assert_eq!(
        cutover.fake("tailscale").calls(),
        [argv(&["serve", "status", "--json"])]
    );
    assert_eq!(
        cutover.fake("ssh").calls(),
        [
            on_mac("'id' '-u'"),
            on_mac(&format!("'launchctl' 'print' '{REDIRECT_TARGET}'")),
            on_mac(&format!("'test' '-e' '{REDIRECT_PLIST}'")),
        ]
    );
}

#[test]
fn stop_board_leaves_a_node_port_that_does_not_proxy_to_matt_board() {
    let cutover = Cutover::new();
    cutover.through_remove_old();
    // 8447 now proxies to agent-flow's Prototype port, not matt-board's.
    cutover.serve_status(
        r#"{"Web": {"box.tailnet.test:8447": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4481"}}}}}"#,
    );
    cutover.redirect_agent(false);
    cutover.clear_logs();
    let ran = cutover.run(&["stop-board"]);
    assert_eq!(ran.out, ["done stop-board"], "{ran:?}");
    assert_eq!(
        cutover.fake("tailscale").calls(),
        [argv(&["serve", "status", "--json"])]
    );
}

#[test]
fn an_unreachable_mac_is_one_line_and_exit_1() {
    let cutover = Cutover::new();
    cutover.through_remove_old();
    cutover.board_served(false);
    cutover.answers(
        "ssh",
        vec![
            Answer::new(&["**"])
                .stderr("ssh: connect to host mac port 22: No route to host")
                .exit(255),
        ],
    );
    let ran = cutover.run(&["stop-board"]);
    assert_fails(
        &ran,
        "agent-flow cutover: stop-board: ssh: exited 255: ssh: connect to host mac port 22: No route to host",
    );
}

#[test]
fn stop_board_reads_a_null_serve_status_as_nothing_served() {
    let cutover = Cutover::new();
    cutover.through_remove_old();
    cutover.answers(
        "tailscale",
        vec![Answer::new(&["serve", "status", "--json"]).stdout("null")],
    );
    cutover.redirect_agent(false);
    let ran = cutover.run(&["stop-board"]);
    assert_eq!(ran.out, ["done stop-board"], "{ran:?}");
}

#[test]
fn a_mac_answer_that_is_not_yes_or_no_is_one_line_and_exit_1() {
    let cutover = Cutover::new();
    cutover.through_remove_old();
    cutover.board_served(false);
    cutover.answers(
        "ssh",
        vec![
            Answer::new(&["-o", "BatchMode=yes", "mac", "'id' '-u'"])
                .stdout(&format!("{MAC_UID}\n")),
            Answer::new(&["-o", "BatchMode=yes", "mac", "**"])
                .stderr("zsh: command not found: launchctl")
                .exit(127),
        ],
    );
    let ran = cutover.run(&["stop-board"]);
    assert_fails(
        &ran,
        "agent-flow cutover: stop-board: ssh: exited 127: zsh: command not found: launchctl",
    );
}

// --- archive-repo ---------------------------------------------------------------------

#[test]
fn archive_repo_archives_the_matt_board_repo_and_a_rerun_is_done() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover.repo_archived(false);
    cutover.then("gh", "archive", archived_answers(true));
    cutover.notebooks_settled();
    cutover.clear_logs();
    let ran = cutover.run(&["archive-repo"]);
    assert_eq!(ran.err.len(), 0, "{ran:?}");
    assert_eq!(
        ran.out,
        [format!("archived {REPO}"), "ran archive-repo".to_owned()]
    );
    let view = argv(&["repo", "view", REPO, "--json", "isArchived"]);
    assert_eq!(
        cutover.fake("gh").calls(),
        [
            view.clone(),
            argv(&["repo", "archive", REPO, "--yes"]),
            view.clone()
        ]
    );
    let repo = cutover
        .fixture
        .instance()
        .matt_board_repo()
        .display()
        .to_string();
    let git = |args: &[&str]| {
        let mut all = vec!["-C", repo.as_str(), "--no-optional-locks"];
        all.extend_from_slice(args);
        argv(&all)
    };
    assert_eq!(
        cutover.fake("git").calls(),
        [
            git(&["ls-files", "-z", "--", ":(glob)INDEX*.md"]),
            git(&[
                "status",
                "--porcelain=v1",
                "-z",
                "--ignored=matching",
                "-uall",
                "--",
                ":(glob)INDEX*.md"
            ]),
            git(&["rev-list", "--count", "@{u}..HEAD"]),
        ]
    );

    cutover.clear_logs();
    let rerun = cutover.run(&["archive-repo"]);
    assert_eq!(rerun.out, ["done archive-repo"], "{rerun:?}");
    assert_eq!(cutover.fake("gh").calls(), [view]);
    assert!(cutover.fake("git").calls().is_empty());
}

#[test]
fn archive_repo_is_refused_while_a_notebook_is_untracked_ignored_or_dirty() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover.repo_archived(false);
    cutover.notebooks(
        &[],
        &["!! INDEX-matt-board-v1.md", "?? INDEX-mod-delivery.md"],
        Ok("0"),
    );
    let ran = cutover.run(&["archive-repo"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: archive-repo: commit and push INDEX-matt-board-v1.md, INDEX-mod-delivery.md in {} first",
            cutover.fixture.instance().matt_board_repo().display()
        ),
    );
    // A dirty tracked one is refused too.
    cutover.notebooks(&NOTEBOOKS, &[" M INDEX-mod-delivery.md"], Ok("0"));
    let ran = cutover.run(&["archive-repo"]);
    assert_fails(
        &ran,
        &format!(
            "agent-flow cutover: archive-repo: commit and push INDEX-mod-delivery.md in {} first",
            cutover.fixture.instance().matt_board_repo().display()
        ),
    );
    assert!(
        !cutover
            .fake("gh")
            .calls()
            .contains(&argv(&["repo", "archive", REPO, "--yes"]))
    );
}

#[test]
fn archive_repo_is_refused_while_the_notebooks_are_unpushed_or_have_no_upstream() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover.repo_archived(false);
    let line = format!(
        "agent-flow cutover: archive-repo: commit and push INDEX-matt-board-v1.md, INDEX-mod-delivery.md in {} first",
        cutover.fixture.instance().matt_board_repo().display()
    );
    cutover.notebooks(&NOTEBOOKS, &[], Ok("1"));
    assert_fails(&cutover.run(&["archive-repo"]), &line);
    cutover.notebooks(
        &NOTEBOOKS,
        &[],
        Err("fatal: no upstream configured for branch 'main'"),
    );
    assert_fails(&cutover.run(&["archive-repo"]), &line);
    assert!(
        !cutover
            .fake("gh")
            .calls()
            .contains(&argv(&["repo", "archive", REPO, "--yes"]))
    );
}

#[test]
fn archive_repo_with_no_notebook_archives_and_never_asks_for_the_upstream() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover.repo_archived(false);
    cutover.then("gh", "archive", archived_answers(true));
    cutover.notebooks(
        &[],
        &[],
        Err("fatal: no upstream configured for branch 'main'"),
    );
    let ran = cutover.run(&["archive-repo"]);
    assert_eq!(
        ran.out.last().map(String::as_str),
        Some("ran archive-repo"),
        "{ran:?}"
    );
    assert!(
        !cutover
            .fake("git")
            .calls()
            .iter()
            .any(|call| call.contains(&"rev-list".to_owned()))
    );
}

#[test]
fn the_instance_config_names_another_matt_board_checkout() {
    let fixture = Fixture::builder()
        .with(|setup| {
            let repo = setup.home().join("src/matt-board");
            setup.config("matt_board_repo", repo.display().to_string());
        })
        .build();
    let cutover = Cutover::with_fixture(fixture);
    let repo = cutover.home().join("src/matt-board");
    assert_eq!(cutover.fixture.instance().matt_board_repo(), repo);
    cutover.through_stop_board();
    cutover.repo_archived(false);
    cutover.then("gh", "archive", archived_answers(true));
    cutover.notebooks_settled();
    let ran = cutover.run(&["archive-repo"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let calls = cutover.fake("git").calls();
    assert!(
        calls
            .iter()
            .all(|call| call[..2] == argv(&["-C", &repo.display().to_string()])),
        "{calls:?}"
    );
}

#[test]
fn a_failing_gh_is_one_line_and_exit_1() {
    let cutover = Cutover::new();
    cutover.through_stop_board();
    cutover
        .fake("gh")
        .fail("HTTP 403: Must have admin rights to Repository.");
    let ran = cutover.run(&["archive-repo"]);
    assert_fails(
        &ran,
        "agent-flow cutover: archive-repo: gh: exited 1: HTTP 403: Must have admin rights to Repository.",
    );
}

// --- Agent work and unknown steps -------------------------------------------------------

#[test]
fn an_agent_work_step_is_listed_and_never_run() {
    let cutover = Cutover::new();
    for id in ["rename-pass", "move-scratch", "rewrite-citations"] {
        let ran = cutover.run(&[id]);
        assert_fails(
            &ran,
            &format!("agent-flow cutover: {id}: agent work, never run by the verb"),
        );
    }
    for fake in ["bun", "systemctl", "tailscale", "ssh", "gh", "git"] {
        assert!(cutover.fake(fake).calls().is_empty(), "{fake} ran");
    }
}

#[test]
fn an_unknown_step_is_a_usage_error() {
    let cutover = Cutover::new();
    let ran = cutover.run(&["cleanup"]);
    assert_eq!(
        (ran.code, ran.out.len(), ran.err.as_slice()),
        (
            2,
            0,
            ["agent-flow cutover: no step cleanup; agent-flow cutover lists them".to_owned()]
                .as_slice()
        )
    );
}
