//! The skeleton (ticket 26): the binary's version, its usage line and panic
//! hook (RS-6, VRB-4), a closed stdout (the EPIPE bug of spec "Problem
//! Statement"), `exec` against the program fakes (EXE-1, EXE-2, EXE-6), the
//! `Instance` (RS-10), the fake T3 (RCH-7) and the fixture builder (RS-12).
//! The hidden `test-probe` verb reaches what no verb reaches yet. The cases
//! ported from matt-board name their origin.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

use crate::fixture::{BINARY, Fixture, Outcome};
use crate::support::programs::{Answer, PROGRAMS, write_wrapper};

/// Every verb of the command line, in `Verb`'s order (spec "The verbs";
/// VRB-11). `verbs_lists_every_verb_the_command_line_registers` holds it to
/// the clap tree.
pub const VERBS: &[&str] = &[
    "daemon", "open", "status", "room", "ask", "secret", "drill", "show", "eta", "docs", "whoami",
    "harness", "pair", "check", "start", "cutover", "pushover",
];

/// One command of the clap tree, as `test-probe commands` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeCommand {
    /// Its words after `agent-flow` (`status ask-open`).
    pub path: String,
    /// Hidden from help and docs (`test-probe`, VRB-1).
    pub hidden: bool,
}

/// The binary's clap tree, every command at every depth, walked from
/// `Verb::command()` by the hidden probe (VRB-15).
pub fn command_tree(fixture: &Fixture) -> Vec<TreeCommand> {
    let outcome = fixture.run(&["test-probe", "commands"]);
    assert_eq!(outcome.code, 0, "test-probe commands: {:?}", outcome.err);
    outcome
        .out
        .iter()
        .map(|line| {
            let (mark, path) = line.split_once(' ').unwrap_or((line, ""));
            assert!(mark == "shown" || mark == "hidden", "{line}");
            TreeCommand {
                path: path.to_owned(),
                hidden: mark == "hidden",
            }
        })
        .collect()
}

/// The paths of the tree no hidden command holds.
pub fn shown_paths(fixture: &Fixture) -> Vec<String> {
    let tree = command_tree(fixture);
    let hidden: Vec<String> = tree
        .iter()
        .filter(|c| c.hidden)
        .map(|c| format!("{} ", c.path))
        .collect();
    tree.into_iter()
        .filter(|c| !c.hidden && !hidden.iter().any(|h| c.path.starts_with(h.as_str())))
        .map(|c| c.path)
        .collect()
}

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn probe_exec(fixture: &Fixture, timeout_ms: u64, rest: &[&str]) -> Outcome {
    let timeout = timeout_ms.to_string();
    let mut args = vec!["test-probe", "exec", "--timeout-ms", timeout.as_str()];
    args.extend_from_slice(rest);
    fixture.run(&args)
}

fn instance_lines(outcome: &Outcome) -> BTreeMap<String, String> {
    assert_eq!(
        outcome.code, 0,
        "test-probe instance failed: {:?}",
        outcome.err
    );
    outcome
        .out
        .iter()
        .map(|line| {
            let (name, value) = line.split_once(' ').unwrap_or((line, ""));
            (name.to_owned(), value.to_owned())
        })
        .collect()
}

// --- The command line ------------------------------------------------------

#[test]
fn version_prints_the_workspace_version() {
    let fixture = Fixture::new();
    let outcome = fixture.run(&["--version"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 0,
            out: lines(&[&format!(
                "agent-flow {}",
                agent_flow_schema::version::BUILD_VERSION
            )]),
            err: vec![],
        }
    );
}

#[test]
fn every_listed_verb_answers_its_help() {
    let fixture = Fixture::new();
    for verb in VERBS {
        let outcome = fixture.run(&[verb, "--help"]);
        assert_eq!(
            outcome.code, 0,
            "agent-flow {verb} --help: {:?}",
            outcome.err
        );
    }
}

#[test]
fn verbs_lists_every_verb_the_command_line_registers() {
    // from test/seam1/01-skeleton.test.ts ("runs from the worktree build and lists its verbs")
    let fixture = Fixture::new();
    let tree = command_tree(&fixture);
    let top: Vec<&str> = tree
        .iter()
        .filter(|c| !c.path.contains(' ') && !c.hidden)
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(top, VERBS);
    // The probe is the one hidden verb (VRB-1), its cases hidden with it.
    let hidden: Vec<&str> = tree
        .iter()
        .filter(|c| c.hidden && !c.path.contains(' '))
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(hidden, ["test-probe"]);
}

#[test]
fn every_command_of_the_tree_answers_its_help() {
    let fixture = Fixture::new();
    let paths = shown_paths(&fixture);
    for expected in [
        "status ask-open",
        "room patch",
        "harness verify",
        "pair revoke",
    ] {
        assert!(
            paths.iter().any(|p| p == expected),
            "{expected} in {paths:?}"
        );
    }
    for path in paths {
        let mut args: Vec<&str> = path.split(' ').collect();
        args.push("--help");
        let outcome = fixture.run(&args);
        assert_eq!(
            outcome.code, 0,
            "agent-flow {path} --help: {:?}",
            outcome.err
        );
        assert_eq!(
            outcome.err,
            Vec::<String>::new(),
            "agent-flow {path} --help"
        );
        assert!(
            outcome
                .out
                .iter()
                .any(|l| l.starts_with("Usage: agent-flow ")),
            "agent-flow {path} --help prints its usage: {:?}",
            outcome.out
        );
    }
}

#[test]
fn a_verb_s_usage_error_is_one_line_exit_2_and_needs_no_instance() {
    // from test/seam1/02-docs.test.ts ("any other argument is refused with one line and exit 2")
    let fixture = Fixture::new();
    let cases: [(&[&str], &str); 5] = [
        (&["eta"], "agent-flow eta: missing <EFFORT>"),
        (
            &["status", "--effort", "acme", "--as", "main", "state", "B6"],
            // The verb's words stop at its first option (`refusal::verb_words`).
            "agent-flow status: missing <STATE>",
        ),
        (
            &[
                "status", "--effort", "acme", "--as", "main", "state", "7x", "working",
            ],
            "agent-flow status: invalid value \"7x\" for <TICKET>: a ticket is one of 04, B6, decision:04 or build:06, not \"7x\"",
        ),
        (
            &["harness", "verify", "gemini"],
            "agent-flow harness verify: invalid value \"gemini\" for <HARNESS>",
        ),
        (
            &["docs", "main", "room"],
            "agent-flow docs: unknown argument room",
        ),
    ];
    for (args, line) in cases {
        // A broken instance would refuse with exit 2 too; the line proves clap answered first.
        let outcome = fixture
            .command(args)
            .env("AGENT_FLOW_MODE", "nonsense")
            .output()
            .expect("the binary runs");
        let outcome = Outcome::of(&outcome);
        assert_eq!(
            outcome,
            Outcome {
                code: 2,
                out: vec![],
                err: lines(&[line]),
            },
            "agent-flow {args:?}"
        );
    }
}

#[test]
fn a_verb_with_a_result_code_that_cannot_answer_exits_2_with_one_line() {
    // from test/seam1/01-skeleton.test.ts (the drill registered with a result code)
    // VRB-14: no effort, no daemon; whether built yet or not, the verb cannot answer.
    let fixture = Fixture::new();
    let cases: [(&[&str], &str); 3] = [
        (&["drill", "no-such-effort"], "drill"),
        (&["check"], "check"),
        (&["harness", "verify", "claude-t3"], "harness verify"),
    ];
    for (args, words) in cases {
        let outcome = fixture.run(args);
        assert_eq!(outcome.code, 2, "agent-flow {args:?}: {:?}", outcome.err);
        assert_eq!(outcome.out, Vec::<String>::new(), "agent-flow {args:?}");
        assert_eq!(
            outcome.err.len(),
            1,
            "agent-flow {args:?}: {:?}",
            outcome.err
        );
        assert!(
            outcome.err[0].starts_with(&format!("agent-flow {words}: ")),
            "{:?}",
            outcome.err
        );
    }
}

#[test]
fn a_verb_without_a_result_code_that_cannot_answer_exits_1_with_one_line() {
    let fixture = Fixture::new();
    for verb in ["eta", "show"] {
        let outcome = fixture.run(&[verb, "no-such-effort"]);
        assert_eq!(outcome.code, 1, "agent-flow {verb}: {:?}", outcome.err);
        assert_eq!(outcome.out, Vec::<String>::new());
        assert_eq!(outcome.err.len(), 1, "{:?}", outcome.err);
        assert!(
            outcome.err[0].starts_with(&format!("agent-flow {verb}: ")),
            "{:?}",
            outcome.err
        );
    }
}

// --- The daemon client (RS-7, VRB-6) ---------------------------------------

/// A fake daemon on the instance's local socket: it reads one request line,
/// hands it to the test, and answers `answer` (or never answers, with `None`).
fn fake_daemon(fixture: &Fixture, answer: Option<Value>) -> std::sync::mpsc::Receiver<String> {
    use std::io::Write;
    let socket = fixture.instance().local_socket();
    std::fs::create_dir_all(socket.parent().expect("the socket's directory"))
        .expect("the state dir");
    let listener = std::os::unix::net::UnixListener::bind(&socket).expect("the local socket binds");
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the verb connects");
        let mut reader = BufReader::new(stream.try_clone().expect("the stream"));
        let mut request = String::new();
        reader.read_line(&mut request).expect("one request line");
        let _ = sender.send(request);
        match answer {
            Some(answer) => {
                let mut stream = stream;
                stream
                    .write_all(format!("{answer}\n").as_bytes())
                    .expect("the answer");
            }
            // Hold the connection open, silent, past the verb's wait.
            None => std::thread::sleep(Duration::from_secs(5)),
        }
    });
    receiver
}

#[test]
fn the_daemon_client_takes_the_daemon_s_facts() {
    let fixture = Fixture::new();
    let facts = json!({
        "at": 1_797_000_000_000_u64, "answers": true, "silentSince": null, "t3Version": "0.1.15",
        "threads": [], "openaiLanes": 1,
    });
    let requests = fake_daemon(&fixture, Some(json!({ "kind": "facts", "facts": facts })));
    let outcome = fixture.run(&["test-probe", "facts", "--effort", "acme-2026-12-12"]);
    assert_eq!(outcome.err, Vec::<String>::new());
    assert_eq!(outcome.code, 0);
    let printed: Value = serde_json::from_str(&outcome.out.join("\n")).expect("one JSON line");
    assert_eq!(printed, facts);
    let request: Value =
        serde_json::from_str(&requests.recv().expect("one request")).expect("JSON");
    assert_eq!(
        request,
        json!({ "op": "facts", "effort": "acme-2026-12-12" })
    );
}

#[test]
fn the_daemon_client_answers_no_answer_at_once_when_no_daemon_listens() {
    let fixture = Fixture::new();
    let started = Instant::now();
    let outcome = fixture.run(&["test-probe", "facts"]);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: no answer from the daemon within 1 s"]),
        }
    );
}

#[test]
fn the_daemon_client_gives_up_on_a_silent_daemon_after_the_answer_wait() {
    let fixture = Fixture::new();
    let _requests = fake_daemon(&fixture, None);
    let started = Instant::now();
    let outcome = Outcome::of(
        &fixture
            .command(&["test-probe", "facts"])
            .env("AGENT_FLOW_TEST_ANSWER_WAIT", "300")
            .output()
            .expect("the binary runs"),
    );
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(300) && took < Duration::from_millis(1500),
        "{took:?}"
    );
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: no answer from the daemon within 300 ms"])
    );
    assert_eq!(outcome.code, 1);
}

#[test]
fn the_daemon_client_relays_a_refusal_as_its_one_line() {
    let fixture = Fixture::new();
    let _requests = fake_daemon(
        &fixture,
        Some(json!({ "kind": "refused", "error": "no such effort", "refusal": "not-found" })),
    );
    let outcome = fixture.run(&["test-probe", "facts"]);
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: the daemon refused: no such effort"])
    );
    assert_eq!(outcome.code, 1);
}

#[test]
fn an_unknown_verb_is_one_usage_line_and_exit_2() {
    // from test/seam1/01-skeleton.test.ts
    let fixture = Fixture::new();
    let outcome = fixture.run(&["frobnicate", "--now"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 2,
            out: vec![],
            err: lines(&["agent-flow: unknown verb frobnicate"]),
        }
    );
}

#[test]
fn a_nested_usage_error_names_the_verb_it_reached() {
    let fixture = Fixture::new();
    assert_eq!(
        fixture.run(&["test-probe", "nope"]),
        Outcome {
            code: 2,
            out: vec![],
            err: lines(&["agent-flow test-probe: unknown subcommand nope"]),
        }
    );
    assert_eq!(
        fixture.run(&["test-probe"]).err,
        lines(&["agent-flow test-probe: missing a subcommand; see agent-flow test-probe --help"])
    );
    assert_eq!(
        fixture.run(&[]).err,
        lines(&["agent-flow: missing a verb; see agent-flow --help"])
    );
    assert_eq!(
        fixture.run(&["test-probe", "lines", "1", "--bogus"]).err,
        lines(&["agent-flow test-probe lines: unknown argument --bogus"])
    );
}

#[test]
fn a_usage_error_names_the_verb_and_needs_no_instance() {
    let fixture = Fixture::new();
    // A broken instance would refuse with exit 2 too; the line proves clap answered first.
    let outcome = fixture
        .command(&["test-probe", "lines", "many"])
        .env("AGENT_FLOW_MODE", "nonsense")
        .output()
        .expect("the binary runs");
    let outcome = Outcome::of(&outcome);
    assert_eq!(outcome.code, 2);
    assert_eq!(outcome.out, Vec::<String>::new());
    assert_eq!(
        outcome.err,
        lines(&[
            "agent-flow test-probe lines: invalid value \"many\" for <COUNT>: invalid digit found in string"
        ])
    );
}

#[test]
fn the_panic_hook_prints_one_line_and_exits_1() {
    let fixture = Fixture::new();
    let outcome = fixture.run(&["test-probe", "panic", "the fold lost\na record"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe panic: internal error: the fold lost a record"]),
        }
    );
}

#[test]
fn a_closed_stdout_stops_the_output_and_keeps_the_verbs_code() {
    // The carried EPIPE bug (spec "Problem Statement"): `agent-flow drill | head -1`.
    let fixture = Fixture::new();
    let mut child = std::process::Command::new(BINARY)
        .args(["test-probe", "lines", "200000", "--exit", "3"])
        .env_clear()
        .envs(fixture.env())
        .current_dir(fixture.home())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let mut first = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut first)
        .expect("one line");
    // The reader is dropped here: stdout is closed, as `head -1` closes it.
    let output = child.wait_with_output().expect("the binary ends");
    assert_eq!(first, "line 1\n");
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

// --- exec, through the program fakes ---------------------------------------

#[test]
fn every_program_fake_is_on_path_and_logs_its_argv() {
    // from test/seam1/01-skeleton.test.ts
    let fixture = Fixture::new();
    for name in PROGRAMS {
        fixture
            .programs()
            .program(name)
            .answers(&["--version"], &format!("{name} fake"));
        let outcome = probe_exec(&fixture, 10_000, &[name, "--version"]);
        assert_eq!(outcome.err, Vec::<String>::new(), "{name}");
        assert_eq!(outcome.out, lines(&[&format!("{name} fake")]), "{name}");
        assert_eq!(
            fixture.programs().program(name).calls(),
            vec![lines(&["--version"])]
        );
    }
}

#[test]
fn a_program_without_a_fake_is_not_found_on_path() {
    let fixture = Fixture::new();
    // `ls` exists on the box; the fixture's PATH is its `bin` alone.
    let outcome = probe_exec(&fixture, 5_000, &["ls", "-la"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: ls: not found on PATH"]),
        }
    );
}

#[test]
fn a_program_is_a_bare_name() {
    let fixture = Fixture::new();
    let outcome = probe_exec(&fixture, 5_000, &["/bin/sh", "-c", "true"]);
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: \"/bin/sh\": could not start (not a bare program name)"])
    );
    assert_eq!(outcome.code, 1);
}

#[test]
fn a_non_zero_exit_is_its_first_stderr_line_and_never_stdout() {
    let fixture = Fixture::new();
    fixture.programs().t3().answer(
        Answer::new(&["auth", "session", "issue", "**"])
            .stdout("t3-token-SECRET\n")
            .stderr("\n  t3: not signed in\nsecond line\n")
            .exit(4),
    );
    let outcome = probe_exec(
        &fixture,
        10_000,
        &["t3", "auth", "session", "issue", "--json"],
    );
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: t3: exited 4: t3: not signed in"]),
        }
    );
    assert_eq!(
        fixture.programs().t3().calls(),
        vec![lines(&["auth", "session", "issue", "--json"])]
    );
}

#[test]
fn a_failing_fake_is_its_line() {
    let fixture = Fixture::new();
    fixture
        .programs()
        .tailscale()
        .fail("tailscale: not logged in");
    let outcome = probe_exec(
        &fixture,
        10_000,
        &["tailscale", "serve", "status", "--json"],
    );
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: tailscale: exited 1: tailscale: not logged in"])
    );
    assert_eq!(outcome.code, 1);
}

#[test]
fn stderr_s_line_is_at_most_200_characters() {
    let fixture = Fixture::new();
    let long = "x".repeat(300);
    fixture
        .programs()
        .gh()
        .answer(Answer::new(&["pr", "view", "*"]).stderr(&long).exit(1));
    let outcome = probe_exec(
        &fixture,
        10_000,
        &["gh", "pr", "view", "https://example.test/pr/1"],
    );
    assert_eq!(
        outcome.err,
        vec![format!(
            "agent-flow test-probe: gh: exited 1: {}",
            "x".repeat(200)
        )]
    );
}

#[test]
fn a_program_past_its_timeout_is_killed_and_is_one_line() {
    let fixture = Fixture::new();
    fixture.programs().ssh().hang();
    let started = Instant::now();
    let outcome = probe_exec(
        &fixture,
        1_500,
        &["ssh", "-o", "BatchMode=yes", "mac", "true"],
    );
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: ssh: no answer within 1.5 s"]),
        }
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the call waited {:?}",
        started.elapsed()
    );
    #[cfg(target_os = "linux")]
    fixture.assert_nothing_runs(Duration::from_secs(5));
}

#[test]
fn a_timeout_kills_what_the_program_started() {
    let fixture = Fixture::new();
    // The background sleep holds stdout open after its parent is killed.
    test_program(&fixture, "spawner", "/bin/sleep 600 &\n/bin/sleep 600\n");
    let started = Instant::now();
    let outcome = probe_exec(&fixture, 500, &["spawner"]);
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: spawner: no answer within 0.5 s"])
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the call waited {:?}",
        started.elapsed()
    );
    #[cfg(target_os = "linux")]
    fixture.assert_nothing_runs(Duration::from_secs(5));
}

#[test]
fn stdout_above_1_mb_is_unreadable_output_however_the_program_ends() {
    let fixture = Fixture::new();
    test_program(
        &fixture,
        "flood",
        "/bin/dd if=/dev/zero bs=1024 count=2048 2>/dev/null\necho failed >&2\nexit 3\n",
    );
    let outcome = probe_exec(&fixture, 20_000, &["flood"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: flood: unreadable output (more than 1 MB)"]),
        }
    );
}

#[test]
fn a_flood_of_stderr_keeps_its_first_line() {
    let fixture = Fixture::new();
    test_program(
        &fixture,
        "noisy",
        "echo 'first: the real reason' >&2\n/bin/dd if=/dev/zero bs=1024 count=8192 >&2 2>/dev/null\nexit 4\n",
    );
    let outcome = probe_exec(&fixture, 20_000, &["noisy"]);
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: noisy: exited 4: first: the real reason"])
    );
}

#[test]
fn stdout_above_1_mb_is_unreadable_output() {
    let fixture = Fixture::new();
    let big = "y".repeat(1024 * 1024 + 1);
    fixture.programs().gh().answers(&["api", "**"], &big);
    let outcome = probe_exec(&fixture, 20_000, &["gh", "api", "repos"]);
    assert_eq!(
        outcome,
        Outcome {
            code: 1,
            out: vec![],
            err: lines(&["agent-flow test-probe: gh: unreadable output (more than 1 MB)"]),
        }
    );
}

#[test]
fn stdin_is_null_unless_the_call_carries_bytes_and_env_and_cwd_reach_the_program() {
    let fixture = Fixture::new();
    let script = fixture.bin().join("echo-back");
    std::fs::write(
        &script,
        "#!/bin/sh\nread -r line\necho \"stdin:$line\"\necho \"env:$PROBE_VAR\"\npwd\n",
    )
    .expect("a test program");
    write_wrapper_permissions(&script);
    let root = fixture.root().display().to_string();

    let bare = probe_exec(&fixture, 10_000, &["echo-back"]);
    assert_eq!(
        bare.out,
        lines(&["stdin:", "env:", &fixture.home().display().to_string()])
    );

    let fed = probe_exec(
        &fixture,
        10_000,
        &[
            "--stdin",
            "hello\n",
            "--env",
            "PROBE_VAR=yes",
            "--cwd",
            &root,
            "echo-back",
        ],
    );
    assert_eq!(fed.err, Vec::<String>::new());
    assert_eq!(fed.out, lines(&["stdin:hello", "env:yes", &root]));
}

/// A `#!/bin/sh` program in the fixture's `bin`, beside the fakes.
fn test_program(fixture: &Fixture, name: &str, body: &str) {
    let path = fixture.bin().join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).expect("a test program");
    write_wrapper_permissions(&path);
}

fn write_wrapper_permissions(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("an executable test program");
}

#[test]
fn a_fake_written_by_a_test_joins_path() {
    let fixture = Fixture::new();
    write_wrapper(fixture.bin(), "codex");
    fixture
        .programs()
        .program("codex")
        .answers(&["plugin", "add", "*"], "added");
    let outcome = probe_exec(&fixture, 10_000, &["codex", "plugin", "add", "agent-flow"]);
    assert_eq!(outcome.out, lines(&["added"]));
}

// --- The Instance ----------------------------------------------------------

/// Every path, socket, port and value the Instance names (RS-10, ticket 26).
const INSTANCE_NAMES: &[&str] = &[
    "allowed_devices",
    "allowed_login",
    "answer_wait_ms",
    "api_port",
    "claude_config_dir",
    "codex_config_dir",
    "config_dir",
    "config_file",
    "dev_origins",
    "display_state",
    "efforts_dir",
    "harness_result",
    "home",
    "install_dir",
    "local_socket",
    "mac_host",
    "matt_board_config_dir",
    "matt_board_install_dir",
    "matt_board_state_dir",
    "mode",
    "operate_log",
    "page_origin",
    "pairing_sessions",
    "prototype_port",
    "push_keys",
    "push_settings",
    "pushover_conf",
    "pushover_endpoint",
    "secrets_dir",
    "serve_url",
    "slow_compile_ms",
    "state_dir",
    "t3_address",
    "t3_token",
    "test_clock",
    "watchdog_state",
    "web_push_endpoint",
    "whois_socket",
];

#[test]
fn a_test_instance_names_every_path_under_its_temp_dir() {
    let fixture = Fixture::new();
    let values = instance_lines(&fixture.run(&["test-probe", "instance"]));
    let names: Vec<&str> = values.keys().map(String::as_str).collect();
    assert_eq!(names, INSTANCE_NAMES);

    let root = fixture.root().display().to_string();
    let paths: Vec<_> = values
        .iter()
        .filter(|(_, value)| value.starts_with('/'))
        .collect();
    assert_eq!(paths.len(), 25, "{paths:?}");
    for (name, path) in paths {
        assert!(path.starts_with(&root), "{name} {path} is not under {root}");
    }
    let home = fixture.home().display().to_string();
    assert_eq!(values["mode"], "test");
    assert_eq!(
        values["state_dir"],
        format!("{home}/.local/state/agent-flow")
    );
    assert_eq!(values["config_dir"], format!("{home}/.config/agent-flow"));
    assert_eq!(
        values["api_port"],
        fixture.env()["AGENT_FLOW_TEST_API_PORT"]
    );
    assert_eq!(
        values["prototype_port"],
        fixture.env()["AGENT_FLOW_TEST_PROTOTYPE_PORT"]
    );
    assert_eq!(values["t3_address"], fixture.t3().url());
    assert_eq!(values["serve_url"], crate::fixture::SERVE_URL);
    assert_eq!(values["mac_host"], "mac");
    assert_eq!(
        values["page_origin"],
        "https://board.agent-flow.basalticware.com"
    );
    assert_eq!(values["web_push_endpoint"], "none");
    assert_eq!(values["pushover_endpoint"], "none");
    assert_eq!(values["answer_wait_ms"], "1000");
    assert_eq!(values["test_clock"], "none");
}

#[test]
fn the_instance_config_sets_serve_url() {
    let fixture = Fixture::builder()
        .config("serve_url", "https://agent-flow.tailce967b.ts.net/")
        .config("mac_host", "studio")
        .build();
    let values = instance_lines(&fixture.run(&["test-probe", "instance"]));
    assert_eq!(values["serve_url"], "https://agent-flow.tailce967b.ts.net");
    assert_eq!(values["mac_host"], "studio");
}

#[test]
fn a_malformed_instance_config_is_one_line_and_exit_2() {
    let fixture = Fixture::builder()
        .config("serve_link", "https://x.test")
        .build();
    let outcome = fixture.run(&["test-probe", "instance"]);
    assert_eq!(outcome.code, 2);
    assert_eq!(outcome.err.len(), 1, "{:?}", outcome.err);
    let config = fixture.config_file().display();
    assert!(
        outcome.err[0].starts_with(&format!(
            "agent-flow test-probe: {config}: unknown field `serve_link`"
        )),
        "{:?}",
        outcome.err
    );
}

#[test]
fn a_test_instance_sets_every_test_only_value() {
    // from test/seam1/01-skeleton.test.ts
    let fixture = Fixture::new();
    let clock = fixture.root().join("clock");
    std::fs::write(&clock, "1765500000000").expect("a clock file");
    let whois = fixture.root().join("whois.sock");
    let outcome = fixture
        .command(&["test-probe", "instance"])
        .env("AGENT_FLOW_TEST_CLOCK", clock.display().to_string())
        .env("AGENT_FLOW_TEST_WHOIS_SOCKET", whois.display().to_string())
        .env(
            "AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT",
            "http://127.0.0.1:9/push",
        )
        .env(
            "AGENT_FLOW_TEST_PUSHOVER_ENDPOINT",
            "http://localhost:9/1/messages.json",
        )
        .env(
            "AGENT_FLOW_TEST_DEV_ORIGINS",
            "http://127.0.0.1:5173, https://box.tailce967b.ts.net",
        )
        .env("AGENT_FLOW_TEST_SLOW_COMPILE", "250")
        .env("AGENT_FLOW_TEST_ANSWER_WAIT", "3000")
        .output()
        .expect("the binary runs");
    let values = instance_lines(&Outcome::of(&outcome));
    assert_eq!(values["test_clock"], clock.display().to_string());
    assert_eq!(values["whois_socket"], whois.display().to_string());
    assert_eq!(values["web_push_endpoint"], "http://127.0.0.1:9/push");
    assert_eq!(
        values["pushover_endpoint"],
        "http://localhost:9/1/messages.json"
    );
    assert_eq!(
        values["dev_origins"],
        "http://127.0.0.1:5173,https://box.tailce967b.ts.net"
    );
    assert_eq!(values["slow_compile_ms"], "250");
    assert_eq!(values["answer_wait_ms"], "3000");
}

#[test]
fn a_test_instance_refuses_a_real_push_service() {
    // from test/seam1/01-skeleton.test.ts
    let fixture = Fixture::new();
    let outcome = fixture
        .command(&["test-probe", "instance"])
        .env(
            "AGENT_FLOW_TEST_PUSHOVER_ENDPOINT",
            "https://api.pushover.net/1/messages.json",
        )
        .output()
        .expect("the binary runs");
    let outcome = Outcome::of(&outcome);
    assert_eq!(outcome.code, 2);
    assert_eq!(
        outcome.err,
        lines(&[
            "agent-flow test-probe: AGENT_FLOW_TEST_PUSHOVER_ENDPOINT must be a loopback http(s) URL (a test's fake), with no user or query"
        ])
    );
}

/// The fixture's command as a live instance: the test-only ports removed.
fn live(fixture: &Fixture, args: &[&str]) -> assert_cmd::Command {
    let mut command = fixture.command(args);
    command
        .env("AGENT_FLOW_MODE", "live")
        .env_remove("AGENT_FLOW_TEST_API_PORT")
        .env_remove("AGENT_FLOW_TEST_PROTOTYPE_PORT");
    command
}

#[test]
fn a_live_instance_takes_none_of_the_test_only_values() {
    // from test/seam1/01-skeleton.test.ts
    let fixture = Fixture::new();
    let values = [
        ("AGENT_FLOW_TEST_API_PORT", "40001"),
        ("AGENT_FLOW_TEST_PROTOTYPE_PORT", "40002"),
        ("AGENT_FLOW_TEST_CLOCK", "/tmp/clock"),
        ("AGENT_FLOW_TEST_WHOIS_SOCKET", "/tmp/whois.sock"),
        (
            "AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT",
            "http://127.0.0.1:9/push",
        ),
        (
            "AGENT_FLOW_TEST_PUSHOVER_ENDPOINT",
            "http://127.0.0.1:9/push",
        ),
        ("AGENT_FLOW_TEST_DEV_ORIGINS", "http://127.0.0.1:5173"),
        ("AGENT_FLOW_TEST_SLOW_COMPILE", "10"),
        ("AGENT_FLOW_TEST_ANSWER_WAIT", "10"),
    ];
    for (name, value) in values {
        let outcome = Outcome::of(
            &live(&fixture, &["test-probe", "instance"])
                .env(name, value)
                .output()
                .expect("runs"),
        );
        assert_eq!(outcome.code, 2, "{name}");
        assert_eq!(
            outcome.err,
            vec![format!(
                "agent-flow test-probe: {name} is honoured only on a test instance (AGENT_FLOW_MODE=test)"
            )]
        );
    }
}

#[test]
fn a_live_instance_takes_the_xdg_defaults_and_its_own_ports() {
    let fixture = Fixture::new();
    let outcome = Outcome::of(
        &live(&fixture, &["test-probe", "instance"])
            .output()
            .expect("runs"),
    );
    let values = instance_lines(&outcome);
    let home = fixture.home().display().to_string();
    assert_eq!(values["mode"], "live");
    assert_eq!(
        values["state_dir"],
        format!("{home}/.local/state/agent-flow")
    );
    assert_eq!(values["config_dir"], format!("{home}/.config/agent-flow"));
    assert_eq!(
        values["install_dir"],
        format!("{home}/.local/opt/agent-flow")
    );
    assert_eq!(values["api_port"], "4480");
    assert_eq!(values["prototype_port"], "4481");
    assert_eq!(
        values["pushover_endpoint"],
        "https://api.pushover.net/1/messages.json"
    );
    assert_eq!(values["web_push_endpoint"], "subscription");
    assert_eq!(values["answer_wait_ms"], "1000");
    assert!(
        values["whois_socket"].contains("tailscale"),
        "{}",
        values["whois_socket"]
    );

    // The probe's other cases run only on a test instance.
    let refused = Outcome::of(
        &live(&fixture, &["test-probe", "lines", "1"])
            .output()
            .expect("runs"),
    );
    assert_eq!(
        refused.err,
        lines(&["agent-flow test-probe: only a test instance runs it"])
    );
    assert_eq!(refused.code, 1);
}

#[test]
fn a_test_instance_refuses_the_live_home() {
    let fixture = Fixture::new();
    let live_home = live_home();
    let outcome = fixture
        .command(&["test-probe", "instance"])
        .env("HOME", live_home.display().to_string())
        .output()
        .expect("the binary runs");
    let outcome = Outcome::of(&outcome);
    assert_eq!(outcome.code, 2);
    assert_eq!(
        outcome.err,
        vec![format!(
            "agent-flow test-probe: a test instance refuses the live home {}; set HOME to a temp directory",
            live_home.display()
        )]
    );
}

fn live_home() -> std::path::PathBuf {
    nix::unistd::User::from_uid(nix::unistd::Uid::current())
        .expect("the passwd database")
        .expect("this user")
        .dir
}

#[test]
fn a_home_that_climbs_back_with_dot_dot_is_refused() {
    let fixture = Fixture::new();
    let climbing = format!("{}/missing/..", live_home().display());
    let outcome = fixture
        .command(&["test-probe", "instance"])
        .env("HOME", climbing)
        .output()
        .expect("the binary runs");
    let outcome = Outcome::of(&outcome);
    assert_eq!(outcome.code, 2);
    assert_eq!(
        outcome.err,
        lines(&["agent-flow test-probe: HOME must be an absolute path with no `..`"])
    );
}

/// Runs the binary as a user the passwd database does not know, in a user
/// namespace, or `None` where the box allows no unprivileged one.
#[cfg(target_os = "linux")]
fn run_as_unknown_user(fixture: &Fixture, args: &[&str]) -> Option<Outcome> {
    let unshare = ["/usr/bin/unshare", "/bin/unshare"]
        .into_iter()
        .find(|path| std::path::Path::new(path).exists())?;
    let namespace = ["--user", "--map-user=54321", "--map-group=54321"];
    let allowed = std::process::Command::new(unshare)
        .args(namespace)
        .arg("/bin/true")
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !allowed {
        return None;
    }
    let output = std::process::Command::new(unshare)
        .args(namespace)
        .arg(BINARY)
        .args(args)
        .env_clear()
        .envs(fixture.env())
        .current_dir(fixture.home())
        .output()
        .expect("the binary runs");
    Some(Outcome::of(&output))
}

#[cfg(target_os = "linux")]
#[test]
fn a_test_instance_with_no_passwd_home_fails_closed() {
    let fixture = Fixture::new();
    let Some(outcome) = run_as_unknown_user(&fixture, &["test-probe", "instance"]) else {
        eprintln!("skipped: this box allows no unprivileged user namespace");
        return;
    };
    assert_eq!(
        outcome,
        Outcome {
            code: 2,
            out: vec![],
            err: lines(&[
                "agent-flow test-probe: a test instance needs the account's home from the passwd database, to refuse it"
            ]),
        }
    );
}

#[test]
fn a_value_that_can_carry_a_secret_is_refused_and_never_echoed() {
    fn config_line(fixture: &Fixture, field: &str, rule: &str) -> String {
        format!(
            "agent-flow test-probe: {field} in {} must be {rule}",
            fixture.config_file().display()
        )
    }
    fn refused(outcome: Outcome, line: String) {
        assert_eq!(
            outcome,
            Outcome {
                code: 2,
                out: vec![],
                err: vec![line],
            }
        );
    }
    fn with_env(name: &str, value: &str) -> Outcome {
        let output = Fixture::new()
            .command(&["test-probe", "instance"])
            .env(name, value)
            .output()
            .expect("the binary runs");
        Outcome::of(&output)
    }
    let loopback = "must be a loopback http(s) URL (a test's fake), with no user or query";

    let fixture = Fixture::builder()
        .config("t3_address", "wss://agent:hunter2@t3.test/ws?token=s3cret")
        .build();
    refused(
        fixture.run(&["test-probe", "instance"]),
        config_line(
            &fixture,
            "t3_address",
            "a ws:// or wss:// URL, with no user or query",
        ),
    );

    let fixture = Fixture::builder()
        .config("serve_url", "https://:hunter2@agent-flow.test")
        .build();
    refused(
        fixture.run(&["test-probe", "instance"]),
        config_line(
            &fixture,
            "serve_url",
            "an origin like https://host:port, with no user, path or query",
        ),
    );

    refused(
        with_env(
            "AGENT_FLOW_TEST_PUSHOVER_ENDPOINT",
            "http://u:hunter2@127.0.0.1:9/1/messages.json?token=s3cret",
        ),
        format!("agent-flow test-probe: AGENT_FLOW_TEST_PUSHOVER_ENDPOINT {loopback}"),
    );
    refused(
        with_env(
            "AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT",
            "http://127.0.0.1:9/push#s3cret",
        ),
        format!("agent-flow test-probe: AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT {loopback}"),
    );
    refused(
        with_env("AGENT_FLOW_TEST_API_PORT", "s3cret"),
        "agent-flow test-probe: AGENT_FLOW_TEST_API_PORT must be a port number".to_owned(),
    );

    // serde_json quotes a value of the wrong type; the line keeps only where.
    let fixture = Fixture::builder().config("mac_host", 987_654_321).build();
    let outcome = fixture.run(&["test-probe", "instance"]);
    assert_eq!(outcome.code, 2);
    assert_eq!(outcome.err.len(), 1, "{:?}", outcome.err);
    let line = &outcome.err[0];
    assert!(
        line.starts_with(&format!(
            "agent-flow test-probe: {}: a field holds the wrong type at line 1, column ",
            fixture.config_file().display()
        )) && !line.contains("987654321"),
        "{line}"
    );
}

#[test]
fn an_unknown_test_variable_is_refused() {
    let fixture = Fixture::new();
    let outcome = fixture
        .command(&["test-probe", "instance"])
        .env("AGENT_FLOW_TEST_CLOK", "/tmp/clock")
        .output()
        .expect("the binary runs");
    assert_eq!(
        Outcome::of(&outcome).err,
        lines(&["agent-flow test-probe: AGENT_FLOW_TEST_CLOK is not a variable agent-flow reads"])
    );
}

// --- The fixture builder ---------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
struct Marker(String);

#[test]
fn a_helper_adds_environment_and_config_and_stays_reachable() {
    let fixture = Fixture::builder()
        .with(|setup| {
            let dir = setup.dir("marker");
            setup.env("AGENT_FLOW_TEST_SLOW_COMPILE", "5");
            setup.config("serve_url", "http://127.0.0.1:1");
            Marker(dir.display().to_string())
        })
        .build();
    let values = instance_lines(&fixture.run(&["test-probe", "instance"]));
    assert_eq!(values["slow_compile_ms"], "5");
    assert_eq!(values["serve_url"], "http://127.0.0.1:1");
    let marker: &Marker = fixture.get();
    assert_eq!(
        marker.0,
        fixture.root().join("marker").display().to_string()
    );
}

// --- The fake T3 -----------------------------------------------------------

fn connect(fixture: &Fixture) -> WebSocket<TcpStream> {
    let request = tungstenite::http::Request::builder()
        .uri(format!("{}?orchestrationProtocol=2", fixture.t3().url()))
        .header("Host", fixture.t3().addr().to_string())
        .header("Authorization", "Bearer test-token")
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header(
            "Sec-WebSocket-Key",
            tungstenite::handshake::client::generate_key(),
        )
        .body(())
        .expect("a request");
    let stream = TcpStream::connect(fixture.t3().addr()).expect("the fake T3 answers");
    let (socket, _) = tungstenite::client(request, stream).expect("a WebSocket");
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(300)))
        .expect("a read timeout");
    socket
}

fn send(socket: &mut WebSocket<TcpStream>, frame: Value) {
    socket
        .send(Message::text(frame.to_string()))
        .expect("a frame sent");
}

/// The next frame within the read timeout, or `None`.
fn next(socket: &mut WebSocket<TcpStream>) -> Option<Value> {
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                return Some(serde_json::from_str(text.as_str()).expect("JSON"));
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

#[test]
fn the_fake_t3_replays_recorded_frames_on_the_client_s_ids_and_waits_for_acks() {
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe", "project-create"])
        .build();
    let mut socket = connect(&fixture);
    let recorded_shell = crate::fake_t3::scene("shell-subscribe");

    send(
        &mut socket,
        json!({ "_tag": "Request", "id": "100", "tag": "orchestration.subscribeShell", "payload": {}, "headers": [] }),
    );
    let first = next(&mut socket).expect("the first chunk");
    assert_eq!(first["_tag"], "Chunk");
    assert_eq!(first["requestId"], "100");
    assert_eq!(first["values"], recorded_shell[1].1["values"]);
    assert_eq!(
        next(&mut socket),
        None,
        "a second chunk came before the Ack"
    );

    send(&mut socket, json!({ "_tag": "Ack", "requestId": "100" }));
    let second = next(&mut socket).expect("the second chunk");
    assert_eq!(second["requestId"], "100");
    send(&mut socket, json!({ "_tag": "Ack", "requestId": "100" }));
    let third = next(&mut socket).expect("the third chunk");
    assert_eq!(third["values"], recorded_shell[3].1["values"]);
    send(&mut socket, json!({ "_tag": "Ack", "requestId": "100" }));

    send(
        &mut socket,
        json!({ "_tag": "Request", "id": "101", "tag": "projects.mutate", "payload": {}, "headers": [] }),
    );
    let exit = next(&mut socket).expect("the Exit");
    assert_eq!(exit["_tag"], "Exit");
    assert_eq!(exit["requestId"], "101");
    assert_eq!(exit["exit"]["_tag"], "Success");
    let chunk = next(&mut socket).expect("the shell's chunk");
    assert_eq!(chunk["requestId"], "100");

    send(&mut socket, json!({ "_tag": "Ping" }));
    assert_eq!(next(&mut socket), Some(json!({ "_tag": "Pong" })));

    let handshakes = fixture.t3().handshakes();
    assert_eq!(handshakes.len(), 1);
    assert_eq!(handshakes[0].path, "/ws?orchestrationProtocol=2");
    assert_eq!(
        handshakes[0].authorization.as_deref(),
        Some("Bearer test-token")
    );
    let tags: Vec<String> = fixture
        .t3()
        .received()
        .iter()
        .map(|frame| frame["_tag"].as_str().unwrap_or("?").to_owned())
        .collect();
    assert_eq!(
        tags,
        lines(&["Request", "Ack", "Ack", "Ack", "Request", "Ping"])
    );
    assert_eq!(fixture.t3().requests().len(), 2);
}

#[test]
fn the_fake_t3_holds_a_request_the_tape_has_not_reached() {
    let fixture = Fixture::builder().t3_scenes(&["projection"]).build();
    let mut socket = connect(&fixture);
    send(
        &mut socket,
        json!({ "_tag": "Request", "id": "7", "tag": "orchestration.dispatchCommand", "payload": {}, "headers": [] }),
    );
    assert_eq!(next(&mut socket), None);
    send(
        &mut socket,
        json!({ "_tag": "Request", "id": "8", "tag": "orchestration.getThreadProjection", "payload": {}, "headers": [] }),
    );
    let exit = next(&mut socket).expect("the projection");
    assert_eq!(exit["requestId"], "8");
    fixture
        .t3()
        .wait_for("both requests", Duration::from_secs(1), |frames| {
            frames.len() == 2
        });
}
