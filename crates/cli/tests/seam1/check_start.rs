//! `agent-flow check` and `agent-flow start` (ticket 65; VRB-11, VRB-14,
//! RCH-9; spec "The verbs"): init's terminal path, through the daemon's
//! local socket, against the fake T3.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

use agent_flow_schema::version::BUILD_VERSION;
use serde_json::json;

use crate::fake_t3::Verify;
use crate::fixture::{ARRIVAL, Fixture, Outcome};
use crate::operate::{Live, commands};

fn outcome(command: &mut assert_cmd::Command) -> Outcome {
    Outcome::of(&command.output().expect("the binary runs"))
}

// --- start ----------------------------------------------------------------

#[test]
fn start_creates_the_thread_with_init_as_its_first_message_and_prints_its_link() {
    let live = Live::new(Verify::default());
    let started = outcome(&mut live.command(&[
        "start",
        "claude-personal",
        "claude-haiku-5-5",
        "--",
        "--plan-only",
        "offline sync for the editor",
    ]));
    assert_eq!((started.code, started.err.len()), (0, 0), "{started:?}");

    let launches = live.fixture.t3().requests_of("orchestration.launchThread");
    assert_eq!(launches.len(), 1, "one launchThread: {launches:?}");
    let payload = &launches[0]["payload"];
    let thread = payload["threadId"].as_str().expect("the thread's id");
    assert_eq!(started.out, [live.link(thread)]);
    assert_eq!(
        payload["initialMessage"]["text"],
        "/agent-flow:init --plan-only \"offline sync for the editor\"",
        "init as typed, with no header"
    );
    assert_eq!(payload["modelSelection"]["instanceId"], "claude-personal");
    assert_eq!(payload["modelSelection"]["model"], "claude-haiku-5-5");

    // The repo was no T3 project yet: start added it, before the launch.
    let projects = live.fixture.t3().requests_of("projects.mutate");
    assert_eq!(projects.len(), 1, "{projects:?}");
    assert_eq!(
        projects[0]["payload"]["workspaceRoot"],
        json!(live.repo.display().to_string())
    );
    assert_eq!(payload["projectId"], projects[0]["payload"]["projectId"]);

    // Never a dispatch.
    assert!(commands(&live.fixture, "message.dispatch").is_empty());
    let log = live.operate_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(
        (&log[0]["type"], &log[0]["thread"], &log[0]["by"]),
        (&json!("create"), &json!(thread), &json!("start"))
    );
}

#[test]
fn start_on_a_codex_instance_invokes_init_with_a_dollar() {
    let live = Live::new(Verify::default());
    let started = outcome(&mut live.command(&["start", "codex-personal", "openai/gpt-6.2-sol"]));
    assert_eq!(started.code, 0, "{started:?}");
    let launches = live.fixture.t3().requests_of("orchestration.launchThread");
    assert_eq!(
        launches[0]["payload"]["initialMessage"]["text"],
        "$agent-flow:init"
    );
}

#[test]
fn start_refuses_an_instance_of_no_harness_and_a_folder_outside_a_repo() {
    let live = Live::new(Verify::default());
    let unknown = outcome(&mut live.command(&["start", "gemini-personal", "gemini-3"]));
    assert_eq!(
        (unknown.code, unknown.out.len(), unknown.err.clone()),
        (
            2,
            0,
            vec![
                "agent-flow start: invalid value \"gemini-personal\" for <INSTANCE>: not a claude-<pool> or codex-<pool> instance"
                    .to_owned()
            ]
        )
    );

    let outside = live.fixture.home().join("notes");
    std::fs::create_dir_all(&outside).expect("a folder");
    let mut command = live
        .fixture
        .command(&["start", "claude-personal", "claude-haiku-5-5"]);
    command.current_dir(&outside);
    let refused = outcome(&mut command);
    assert_eq!(
        (refused.code, refused.err.clone()),
        (
            1,
            vec![format!(
                "agent-flow start: {} is not in a git repo: run start from the repo the effort is for",
                outside.display()
            )]
        )
    );
    assert!(
        live.fixture
            .t3()
            .requests_of("orchestration.launchThread")
            .is_empty()
    );
}

// --- check ----------------------------------------------------------------

#[test]
fn check_exits_0_when_the_daemon_answers_at_the_plugins_version_and_t3_answers() {
    let live = Live::new(Verify::default());
    let checked = outcome(&mut live.command(&["check"]));
    assert_eq!(
        (checked.code, checked.out, checked.err),
        (
            0,
            vec![format!(
                "ok: the daemon answers at {BUILD_VERSION}, and its T3 reach answers (T3 0.1.15)"
            )],
            vec![]
        )
    );
}

#[test]
fn check_exits_1_with_the_t3_line_when_the_reach_does_not_answer() {
    let live = Live::new(Verify::default());
    live.fixture.t3().stop_answering();
    live.daemon.wait_for("the reach's silence", ARRIVAL, |d| {
        d.stderr().contains("t3 reach not answering")
    });
    let checked = outcome(&mut live.command(&["check"]));
    assert_eq!(
        (checked.code, checked.out, checked.err),
        (
            1,
            vec!["t3: the daemon's T3 reach does not answer on its token".to_owned()],
            vec![]
        )
    );
}

#[test]
fn check_exits_2_with_the_daemon_line_when_no_daemon_answers() {
    let fixture = Fixture::new();
    let checked = fixture.run(&["check"]);
    assert_eq!(
        (checked.code, checked.out, checked.err),
        (
            2,
            vec![],
            vec!["agent-flow check: no answer from the daemon within 5 s".to_owned()]
        )
    );
}

/// A daemon of another version: a socket that answers `check` once, as a
/// daemon of version `0.0.1` whose reach answers would.
#[test]
fn check_exits_1_with_the_version_line_when_the_daemon_runs_another_version() {
    let fixture = Fixture::new();
    let socket = fixture.instance().local_socket();
    std::fs::create_dir_all(socket.parent().expect("its folder")).expect("the socket's folder");
    let listener = UnixListener::bind(&socket).expect("the stand-in daemon's socket");
    let stand_in = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the verb connects");
        let mut request = String::new();
        BufReader::new(&stream)
            .read_line(&mut request)
            .expect("its request");
        let answer = json!({ "kind": "check", "check": {
            "version": "0.0.1", "t3Answers": true, "t3Version": "0.1.15",
        } });
        (&stream)
            .write_all(format!("{answer}\n").as_bytes())
            .expect("the answer");
        request
    });
    let checked = fixture.run(&["check"]);
    let request = stand_in.join().expect("the stand-in answered");
    assert_eq!(request.trim(), r#"{"op":"check"}"#);
    assert_eq!(
        (checked.code, checked.out, checked.err),
        (
            1,
            vec![format!(
                "version: the daemon runs 0.0.1, and the plugin is {BUILD_VERSION}"
            )],
            vec![]
        )
    );
}
