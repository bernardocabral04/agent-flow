//! Operate requests on the daemon's local socket (ticket 65; RCH-9, RCH-4;
//! spec "Operate requests"): the daemon mints each new thread's id and logs
//! it before T3 creates it, creates it with its first message in one
//! `launchThread` call, and refuses to dispatch to, read or archive a thread
//! its operate log does not hold. A `delegate_task` child of a held thread
//! is logged as derived from it before it is read or archived. The fake T3
//! answers create, dispatch, read and archive through its scripted verify
//! responder (`FakeT3::script_verify`).
//!
//! The helpers here ([`Live`], [`ask`]) serve `check_start.rs` and
//! `harness.rs` too.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use crate::api::{ACME, load_effort};
use crate::fake_t3::Verify;
use crate::fixture::{ARRIVAL, Fixture, Spawned, T3_ENVIRONMENT};
use crate::support::{clock, frames};

/// The fake T3's `dispatchCommand` requests of one command type.
pub fn commands(fixture: &Fixture, kind: &str) -> Vec<Value> {
    fixture
        .t3()
        .requests_of("orchestration.dispatchCommand")
        .into_iter()
        .filter(|request| request["payload"]["type"] == kind)
        .collect()
}

/// A fixture whose reach follows the fake T3, which answers create,
/// dispatch, read and archive with `verify`; its daemon, once the reach
/// answers; and a git repo in the home to run verbs from.
pub struct Live {
    pub fixture: Fixture,
    pub daemon: Spawned,
    pub repo: PathBuf,
}

impl Live {
    pub fn new(verify: Verify) -> Live {
        Live::start(Some(verify), false, true)
    }

    /// [`Live::new`] on the test clock, with `acme` loaded before the
    /// daemon starts.
    pub fn with_acme(verify: Verify) -> Live {
        Live::start(Some(verify), true, true)
    }

    /// [`Live::new`] whose T3 serves no Environment descriptor, so the reach
    /// reads no T3 version (and makes no "Open in T3" link).
    pub fn without_t3_version(verify: Verify) -> Live {
        Live::start(Some(verify), false, false)
    }

    /// [`Live::new`] whose fake T3 answers no create, dispatch, read or
    /// archive: they wait on T3.
    pub fn unscripted() -> Live {
        Live::start(None, false, true)
    }

    fn start(verify: Option<Verify>, acme: bool, environment: bool) -> Live {
        let mut builder = Fixture::builder()
            .t3_scenes(&["shell-subscribe"])
            .with(frames::reach);
        if acme {
            builder = builder.with(clock::install);
        }
        let fixture = builder.build();
        if environment {
            fixture.t3().environment(T3_ENVIRONMENT);
        }
        if let Some(verify) = verify {
            fixture.t3().script_verify(verify);
        }
        if acme {
            load_effort(&fixture, "acme.jsonl", ACME);
        }
        let repo = fixture.home().join("src/acme");
        std::fs::create_dir_all(repo.join(".git")).expect("a git repo");
        let daemon = fixture.daemon();
        daemon.wait_for("the reach's answer", ARRIVAL, |d| {
            d.stderr().contains("t3 reach answers")
        });
        Live {
            fixture,
            daemon,
            repo,
        }
    }

    /// The binary with these arguments, run from the repo.
    pub fn command(&self, args: &[&str]) -> assert_cmd::Command {
        let mut command = self.fixture.command(args);
        command.current_dir(&self.repo);
        command
    }

    /// "Open in T3" for `thread`, as the fake T3's descriptor makes it.
    pub fn link(&self, thread: &str) -> String {
        format!(
            "http://{}/{T3_ENVIRONMENT}/{thread}",
            self.fixture.t3().addr()
        )
    }

    /// The operate log's lines.
    pub fn operate_log(&self) -> Vec<Value> {
        read_lines(&self.fixture.instance().operate_log())
    }

    /// Creates a thread through the socket as `caller`, with `first`.
    pub fn create(&self, caller: &str, first: &str) -> String {
        let answer = ask(&self.fixture, &self.create_request(caller, first));
        assert_eq!(answer["kind"], "created", "{answer}");
        answer["thread"].as_str().expect("a thread id").to_owned()
    }

    /// The create request of a thread as `caller`, with `first`.
    pub fn create_request(&self, caller: &str, first: &str) -> Value {
        json!({ "op": "operate", "request": {
            "kind": "create", "caller": caller, "repo": self.repo.display().to_string(),
            "instance": "claude-personal", "model": "claude-haiku-5-5", "firstMessage": first,
        } })
    }

    /// Waits until the reach's facts show `thread`.
    pub fn until_seen(&self, thread: &str) {
        let started = std::time::Instant::now();
        loop {
            let facts = ask(&self.fixture, &json!({ "op": "facts", "effort": null }));
            let seen = facts["facts"]["threads"]
                .as_array()
                .is_some_and(|threads| threads.iter().any(|t| t["thread"] == thread));
            if seen {
                return;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "the reach never showed {thread}"
            );
            std::thread::sleep(crate::fixture::POLL);
        }
    }
}

/// A JSONL file's lines; none when it is missing.
pub fn read_lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect()
}

/// Asks the daemon's local socket `request` and reads its one answer.
pub fn ask(fixture: &Fixture, request: &Value) -> Value {
    let mut stream =
        UnixStream::connect(fixture.instance().local_socket()).expect("the local socket");
    stream
        .set_read_timeout(Some(ARRIVAL.max(Duration::from_secs(10))))
        .expect("a read timeout");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .expect("the request is sent");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .expect("one answer line");
    serde_json::from_str(&line).expect("the answer is JSON")
}

/// `request` as an operate request on `thread`.
fn on(kind: &str, thread: &str) -> Value {
    let mut request = json!({ "kind": kind, "thread": thread });
    if kind == "dispatch" {
        request["text"] = json!("run the steps");
    }
    json!({ "op": "operate", "request": request })
}

#[test]
fn a_thread_the_operate_log_does_not_hold_is_neither_dispatched_to_read_nor_archived() {
    let live = Live::new(Verify::default());
    // main's thread, say: T3 has it, no operate request made it.
    for kind in ["dispatch", "read", "archive"] {
        let answer = ask(&live.fixture, &on(kind, "t-main"));
        assert_eq!(
            (&answer["kind"], &answer["refusal"]),
            (&json!("refused"), &json!("forbidden")),
            "{kind}: {answer}"
        );
        assert_eq!(
            answer["error"],
            "thread t-main was not created by an operate request; nothing was sent to T3",
            "{kind}: {answer}"
        );
    }
    assert!(commands(&live.fixture, "message.dispatch").is_empty());
    assert!(commands(&live.fixture, "thread.archive").is_empty());
    assert!(
        live.fixture
            .t3()
            .requests_of("orchestration.getThreadProjection")
            .is_empty()
    );
    assert!(live.operate_log().is_empty());
}

#[test]
fn a_create_is_logged_before_t3_launches_it_with_its_first_message_in_one_call() {
    let live = Live::new(Verify::default());
    let thread = live.create("start", "/agent-flow:init --plan-only");

    let log = live.operate_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(
        (&log[0]["type"], &log[0]["thread"], &log[0]["by"]),
        (&json!("create"), &json!(thread), &json!("start")),
        "{log:?}"
    );
    let launches = live.fixture.t3().requests_of("orchestration.launchThread");
    assert_eq!(launches.len(), 1, "{launches:?}");
    let payload = &launches[0]["payload"];
    assert_eq!(payload["threadId"], json!(thread));
    assert_eq!(
        payload["initialMessage"]["text"],
        "/agent-flow:init --plan-only"
    );
    assert_eq!(payload["modelSelection"]["instanceId"], "claude-personal");
    assert_eq!(payload["modelSelection"]["model"], "claude-haiku-5-5");
}

/// The id is logged before T3 is asked: T3 dropping the socket mid-create
/// leaves the minted id in the log and no thread launched.
#[test]
fn a_create_t3_fails_leaves_its_minted_id_logged() {
    let live = Live::unscripted();
    let request = live.create_request("start", "/agent-flow:init");
    let socket = live.fixture.instance().local_socket();
    let asked = std::thread::spawn(move || {
        let mut stream = UnixStream::connect(socket).expect("the local socket");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("a read timeout");
        stream
            .write_all(format!("{request}\n").as_bytes())
            .expect("the request is sent");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("one answer line");
        serde_json::from_str::<Value>(&line).expect("the answer is JSON")
    });
    // T3 holds the project's creation; then it drops the socket.
    live.fixture
        .t3()
        .wait_for("the project's creation", ARRIVAL, |frames| {
            frames.iter().any(|f| f["tag"] == "projects.mutate")
        });
    live.fixture.t3().stop_answering();
    let answer = asked.join().expect("the create answered");
    assert_eq!(answer["kind"], "refused", "{answer}");

    let log = live.operate_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(
        (&log[0]["type"], &log[0]["by"]),
        (&json!("create"), &json!("start"))
    );
    assert!(
        live.fixture
            .t3()
            .requests_of("orchestration.launchThread")
            .is_empty()
    );
}

#[test]
fn starts_thread_takes_no_dispatch_and_starts_first_message_is_only_init() {
    let live = Live::new(Verify::default());
    let thread = live.create("start", "/agent-flow:init");
    let answer = ask(&live.fixture, &on("dispatch", &thread));
    assert_eq!(answer["refusal"], "forbidden", "{answer}");
    assert_eq!(
        answer["error"],
        format!("thread {thread} is start's: it takes no dispatch; nothing was sent to T3"),
    );
    assert!(commands(&live.fixture, "message.dispatch").is_empty());

    // start's first message is init's invocation, and nothing else.
    let other = ask(
        &live.fixture,
        &json!({ "op": "operate", "request": {
            "kind": "create", "caller": "start", "repo": live.repo.display().to_string(),
            "instance": "claude-personal", "model": "claude-haiku-5-5", "firstMessage": "SEND 1 · hello",
        } }),
    );
    assert_eq!(other["refusal"], "invalid", "{other}");
    assert_eq!(
        other["error"],
        "start's first message is /agent-flow:init or $agent-flow:init and its arguments; nothing was created",
    );
    assert_eq!(
        live.fixture
            .t3()
            .requests_of("orchestration.launchThread")
            .len(),
        1
    );
}

#[test]
fn a_harness_verify_thread_is_dispatched_to_read_and_archived_with_its_children() {
    let live = Live::new(Verify {
        replies: vec!["READY".to_owned()],
        children: vec!["t-child-1".to_owned()],
    });
    let thread = live.create("harness-verify", "reply READY");
    let launches = live.fixture.t3().requests_of("orchestration.launchThread");
    assert_eq!(
        launches[0]["payload"]["initialMessage"]["text"],
        "VERIFY · from agent-flow harness verify · created by agent-flow · reply READY",
        "the daemon heads a verification thread's first message (RCH-4)"
    );

    let sent = ask(&live.fixture, &on("dispatch", &thread));
    assert_eq!(sent, json!({ "kind": "dispatched", "thread": thread }));
    let dispatches = commands(&live.fixture, "message.dispatch");
    assert_eq!(dispatches.len(), 1);
    assert_eq!(
        dispatches[0]["payload"]["text"],
        "VERIFY · from agent-flow harness verify · created by agent-flow · run the steps"
    );
    assert_eq!(dispatches[0]["payload"]["createdBy"], "user");
    assert_eq!(dispatches[0]["payload"]["creationSource"], "server");

    // A child no read named yet is not held.
    let early = ask(&live.fixture, &on("archive", "t-child-1"));
    assert_eq!(early["refusal"], "forbidden", "{early}");

    let read = ask(&live.fixture, &on("read", &thread));
    assert_eq!(read["kind"], "thread", "{read}");
    let texts: Vec<&str> = read["thread"]["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|m| m["text"].as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "VERIFY · from agent-flow harness verify · created by agent-flow · reply READY",
            "VERIFY · from agent-flow harness verify · created by agent-flow · run the steps",
            "READY",
        ]
    );
    assert_eq!(read["thread"]["children"], json!(["t-child-1"]));

    for archived in ["t-child-1", thread.as_str()] {
        let answer = ask(&live.fixture, &on("archive", archived));
        assert_eq!(
            answer,
            json!({ "kind": "archived", "thread": archived }),
            "{archived}"
        );
    }
    let archives: Vec<Value> = commands(&live.fixture, "thread.archive")
        .into_iter()
        .map(|request| request["payload"]["threadId"].clone())
        .collect();
    assert_eq!(archives, [json!("t-child-1"), json!(thread)]);

    let log: Vec<(Value, Value, Value)> = live
        .operate_log()
        .into_iter()
        .map(|line| {
            (
                line["type"].clone(),
                line["thread"].clone(),
                line["by"].clone(),
            )
        })
        .collect();
    let by = json!("harness-verify");
    assert_eq!(
        log,
        [
            (json!("create"), json!(thread), by.clone()),
            (json!("create"), json!("t-child-1"), by),
            (json!("archive"), json!("t-child-1"), Value::Null),
            (json!("archive"), json!(thread), Value::Null),
        ]
    );
}

/// A derived child is read and archived only: no dispatch goes to it, and
/// no thread it launched is derived (no grandchildren). A child the shell
/// shows under the verification thread derives too, before any read names
/// it.
#[test]
fn a_derived_child_takes_no_dispatch_and_derives_no_grandchild() {
    let live = Live::new(Verify {
        replies: vec!["READY".to_owned()],
        children: vec!["t-child-1".to_owned()],
    });
    let thread = live.create("harness-verify", "reply READY");
    let read = ask(&live.fixture, &on("read", &thread));
    assert_eq!(read["thread"]["children"], json!(["t-child-1"]), "{read}");

    let sent = ask(&live.fixture, &on("dispatch", "t-child-1"));
    assert_eq!(sent["refusal"], "forbidden", "{sent}");
    assert_eq!(
        sent["error"],
        "thread t-child-1 was not created for this verification: it is read and archived only; nothing was sent to T3"
    );
    assert_eq!(commands(&live.fixture, "message.dispatch").len(), 0);

    // The shell shows a child of the verification thread, and one of t-child-1.
    let row = |id: &str, parent: &str| {
        frames::with(
            frames::thread_row("launch-thread", None),
            &[
                ("id", json!(id)),
                (
                    "lineage",
                    json!({ "parentThreadId": parent, "relationshipToParent": "subagent", "rootThreadId": thread }),
                ),
            ],
        )
    };
    live.fixture.t3().set_thread(&row("t-child-2", &thread));
    live.fixture
        .t3()
        .set_thread(&row("t-grandchild", "t-child-1"));
    live.until_seen("t-grandchild");
    live.until_seen("t-child-2");

    let grandchild = ask(&live.fixture, &on("archive", "t-grandchild"));
    assert_eq!(grandchild["refusal"], "forbidden", "{grandchild}");
    let shown = ask(&live.fixture, &on("archive", "t-child-2"));
    assert_eq!(shown, json!({ "kind": "archived", "thread": "t-child-2" }));
    let archived = ask(&live.fixture, &on("archive", "t-child-1"));
    assert_eq!(
        archived,
        json!({ "kind": "archived", "thread": "t-child-1" })
    );

    let logged: Vec<(Value, Value)> = live
        .operate_log()
        .into_iter()
        .map(|line| (line["type"].clone(), line["thread"].clone()))
        .collect();
    assert_eq!(
        logged,
        [
            (json!("create"), json!(thread)),
            (json!("create"), json!("t-child-1")),
            (json!("create"), json!("t-child-2")),
            (json!("archive"), json!("t-child-2")),
            (json!("archive"), json!("t-child-1")),
        ]
    );
}

/// `start`'s thread is main: its children are its own, never derived into
/// the operate log, so none is read or archived through the socket.
#[test]
fn a_starts_threads_children_are_not_derived() {
    let live = Live::new(Verify {
        replies: vec!["READY".to_owned()],
        children: vec!["t-lane-1".to_owned()],
    });
    let thread = live.create("start", "/agent-flow:init");
    let read = ask(&live.fixture, &on("read", &thread));
    assert_eq!(read["thread"]["children"], json!(["t-lane-1"]), "{read}");
    let archive = ask(&live.fixture, &on("archive", "t-lane-1"));
    assert_eq!(archive["refusal"], "forbidden", "{archive}");
    assert_eq!(live.operate_log().len(), 1);
}

#[test]
fn a_create_while_t3_does_not_answer_logs_nothing() {
    let live = Live::new(Verify::default());
    live.fixture.t3().stop_answering();
    live.daemon.wait_for("the reach's silence", ARRIVAL, |d| {
        d.stderr().contains("t3 reach not answering")
    });
    let answer = ask(
        &live.fixture,
        &json!({ "op": "operate", "request": {
            "kind": "create", "caller": "start", "repo": live.repo.display().to_string(),
            "instance": "claude-personal", "model": "claude-haiku-5-5", "firstMessage": "/agent-flow:init",
        } }),
    );
    assert_eq!(answer["refusal"], "unavailable", "{answer}");
    assert_eq!(
        answer["error"],
        "T3 does not answer the daemon's reach; nothing was created"
    );
    assert!(live.operate_log().is_empty());
}
