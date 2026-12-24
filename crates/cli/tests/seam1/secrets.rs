//! Secret Cards and `secret take` (ticket 57; ADR 0030; API-4, API-8,
//! VRB-2, VRB-11, RS-11): a value sent by `secret` goes straight to a 0600
//! file in a 0700 folder, per effort and ask; the ask log records only
//! `stored` and later `deleted`; main is told only the path, by an `ANSWER`
//! dispatch. `agent-flow secret take` writes the value to its destination
//! (a file at 0600, or a pipe), deletes the file and prints nothing of it;
//! `secret-replace` stores a new value and tells main again; the store's
//! purge deletes what an effort still holds.
//!
//! The never-printed rule is proven by grepping, for the value, every file
//! the instance writes (the destination's own excepted), the daemon's
//! output, every command's output, every response and every frame the fake
//! T3 received. No assertion here prints a value on failure: a check on a
//! value names only where it looked, and every helper that returns what the
//! instance said ([`run`], [`send`], [`dispatched`], …) first proves it
//! holds no value, so a later `assert_eq!` on it cannot print one.
//!
//! The effort's asks are `fixtures/asks/asks.jsonl` (ticket 56's): ask 4 is
//! the Secret Card, ask 1 an FYI. New in agent-flow: matt-board had no
//! Secret Card.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, Writer};
use agent_flow_store::journal_write::append_status_write;
use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fake_t3::Verify;
use crate::fixture::{Fixture, HttpAnswer, Outcome, Spawned};
use crate::support::clock::{self, T0, TestClock};
use crate::support::frames;
use crate::support::whois::{FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};

/// The fixture's effort.
const EFFORT: &str = "acme-2026-12-12";

/// Main's T3 thread.
const MAIN: &str = "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f";

/// The Secret Card.
const ASK: &str = "4";

/// The value Bernardo sends; never printed.
const VALUE: &str = "sk_test_57-only-in-its-file-4f1e9c";

/// The value Replace sends; never printed.
const NEW_VALUE: &str = "sk_test_57-replaced-value-9a2b7d";

/// How long the reach may take to answer.
const STEP: Duration = Duration::from_secs(30);

/// When the last ask opened, and so when a line is logged.
const LOGGED_AT: u64 = T0 + 6000;

/// [`LOGGED_AT`] as `ask pending` prints it.
const LOGGED_TIME: &str = "2025-12-12T00:40:06Z";

/// Whether `text` holds a value, or a part of one, so a value cut or split
/// still shows.
fn leaks(text: &str) -> bool {
    [
        VALUE,
        NEW_VALUE,
        "only-in-its-file",
        "4f1e9c",
        "replaced-value",
        "9a2b7d",
    ]
    .iter()
    .any(|part| text.contains(part))
}

/// Fails the test, naming only `what`, when `text` holds a value.
fn clean(text: &str, what: &str) {
    assert!(!leaks(text), "{what} holds a value");
}

/// Runs the binary; its output proven to hold no value.
fn run(fixture: &Fixture, args: &[&str]) -> Outcome {
    let outcome = fixture.run(args);
    clean(&outcome.out.join("\n"), "the command's stdout");
    clean(&outcome.err.join("\n"), "the command's stderr");
    outcome
}

/// An HTTP answer, proven to hold no value.
fn heard(answer: HttpAnswer) -> HttpAnswer {
    clean(&answer.body.to_string(), "the response");
    answer
}

fn fixture_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/asks")
        .join(name)
}

/// Appends one of main's ops to [`EFFORT`], at the test clock.
fn write_op(fixture: &Fixture, op: Value) {
    let instance = fixture.instance();
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let op: StatusOp = serde_json::from_value(op).expect("a status op");
    append_status_write(&instance, &effort, &Writer::main(), op).expect("the write lands");
}

/// Opens [`EFFORT`] with main on [`MAIN`], then every ask of `asks.jsonl`,
/// each at `T0 + offset`.
fn open_effort(fixture: &Fixture) {
    let clock: &TestClock = fixture.get();
    let environment = fixture
        .instance()
        .environment_id()
        .expect("the Environment id");
    clock.set(T0);
    write_op(
        fixture,
        json!({ "verb": "open", "repoRoot": "/home/b/acme", "scratchDir": "/home/b/acme/.scratch/e",
        "title": "acme", "environment": environment.to_string(),
        "main": { "harness": "claude-t3", "threadId": MAIN } }),
    );
    let text = std::fs::read_to_string(fixture_file("asks.jsonl")).expect("the asks");
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a fixture line");
        clock.set(T0 + line[0].as_u64().expect("an offset"));
        write_op(fixture, line[1].clone());
    }
}

/// A fixture with the effort open, its daemon logging at debug, and its
/// reach answering on the fake T3, which takes every dispatch.
fn started() -> (Fixture, Spawned) {
    let fixture = Fixture::builder()
        .t3_scenes(&["shell-subscribe"])
        .with(frames::reach)
        .with(clock::install)
        .env("AGENT_FLOW_LOG", "debug")
        .build();
    open_effort(&fixture);
    let daemon = fixture.daemon();
    daemon.wait_for("the reach's answer", STEP, |d| {
        d.stderr().contains("t3 reach answers")
    });
    fixture.t3().script_verify(Verify::default());
    (fixture, daemon)
}

fn secret_path(ask: &str) -> String {
    format!("/api/efforts/{EFFORT}/asks/{ask}/secret")
}

fn replace_path(ask: &str) -> String {
    format!("/api/efforts/{EFFORT}/asks/{ask}/secret-replace")
}

fn body(value: &str) -> String {
    json!({ "value": value }).to_string()
}

/// `secret` on ask `ask`.
fn send(fixture: &Fixture, ask: &str, value: &str) -> HttpAnswer {
    post(fixture, &secret_path(ask), &body(value))
}

/// `secret-replace` on ask `ask`.
fn replace(fixture: &Fixture, ask: &str, value: &str) -> HttpAnswer {
    post(fixture, &replace_path(ask), &body(value))
}

/// A signed write from the page.
fn post(fixture: &Fixture, path: &str, raw: &str) -> HttpAnswer {
    heard(fixture.http().post(path, &WRITE, raw))
}

/// A refusal's status, code and line.
fn refusal(answer: &HttpAnswer) -> (u16, Option<&str>, Option<&str>) {
    (answer.status, answer.code(), answer.error())
}

/// The Secret Card's file.
fn secret_file(fixture: &Fixture, ask: &str) -> PathBuf {
    fixture
        .instance()
        .secret_file(EFFORT, ask)
        .expect("the secret's path")
}

/// Whether `path` holds exactly `value`; the bytes are never printed.
fn holds(path: &Path, value: &str) -> bool {
    std::fs::read(path).is_ok_and(|bytes| bytes == value.as_bytes())
}

/// A file's or folder's permission bits.
fn mode(path: &Path) -> u32 {
    std::fs::metadata(path)
        .expect("the path exists")
        .permissions()
        .mode()
        & 0o777
}

/// The ask log's lines.
fn ask_log(fixture: &Fixture) -> Vec<Value> {
    let path = fixture
        .instance()
        .ask_log(EFFORT)
        .expect("the ask log's path");
    match std::fs::read_to_string(path) {
        Ok(text) => text
            .lines()
            .map(|line| {
                clean(line, "an ask log line");
                serde_json::from_str(line).expect("an ask log line")
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Makes the ask log read-only (`true`), so its next append fails, or
/// writable again.
fn freeze_ask_log(fixture: &Fixture, frozen: bool) {
    let path = fixture
        .instance()
        .ask_log(EFFORT)
        .expect("the ask log's path");
    let mode = if frozen { 0o400 } else { 0o600 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("its mode");
}

/// The files in the effort's secrets folder (none when it is gone).
fn secret_folder_files(fixture: &Fixture) -> Vec<String> {
    let file = secret_file(fixture, ASK);
    let folder = file.parent().expect("the effort's folder");
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|entry| {
                    entry
                        .expect("an entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn stored(n: u64, at: u64) -> Value {
    json!({ "type": "stored", "v": 2, "n": n, "at": at, "ask": 4 })
}

fn deleted(n: u64, at: u64) -> Value {
    json!({ "type": "deleted", "v": 2, "n": n, "at": at, "ask": 4 })
}

/// Each `dispatchCommand` the fake T3 received: its thread and text.
fn dispatched(fixture: &Fixture) -> Vec<(String, String)> {
    fixture
        .t3()
        .requests_of("orchestration.dispatchCommand")
        .iter()
        .map(|frame| {
            clean(&frame.to_string(), "a dispatch");
            let payload = &frame["payload"];
            assert_eq!(payload["type"], "message.dispatch", "a message dispatch");
            assert_eq!(payload["createdBy"], "user", "created by the user");
            (
                payload["threadId"].as_str().expect("a thread").to_owned(),
                payload["text"].as_str().expect("a text").to_owned(),
            )
        })
        .collect()
}

/// The notice main receives for ask 4: only the path.
fn notice(fixture: &Fixture) -> (String, String) {
    let path = secret_file(fixture, ASK);
    (
        MAIN.to_owned(),
        format!(
            "ANSWER 4 · from Bernardo on the Board · created by agent-flow · stored at {}; take it with: agent-flow secret take 4 --effort {EFFORT} --to <destination>",
            path.display()
        ),
    )
}

/// The Secret Card as the live model shows it.
fn card_secret(fixture: &Fixture) -> Value {
    let effort = heard(fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]));
    assert_eq!(effort.status, 200, "the effort reads");
    effort.body["asks"]
        .as_array()
        .expect("the asks")
        .iter()
        .find(|view| view["ask"] == 4)
        .map(|view| view["secret"].clone())
        .expect("ask 4 in the effort")
}

/// `agent-flow secret take <ask> --effort <EFFORT> --to <to>`.
fn take(fixture: &Fixture, to: &str) -> Outcome {
    run(
        fixture,
        &["secret", "take", ASK, "--effort", EFFORT, "--to", to],
    )
}

/// The one line a take prints.
fn took(to: &Path, n: u64) -> Vec<String> {
    vec![format!(
        "took ask 4's secret to {}; its file is deleted, as ask log line {n}",
        to.display()
    )]
}

/// A folder in the fixture's home for destinations.
fn destinations(fixture: &Fixture) -> PathBuf {
    let dir = fixture.home().join("dest");
    std::fs::create_dir_all(&dir).expect("the destinations' folder");
    dir
}

#[test]
fn a_secret_lands_at_0600_in_a_0700_folder_and_main_is_told_only_its_path() {
    let (fixture, _daemon) = started();
    let sent = send(&fixture, ASK, VALUE);
    assert_eq!(
        (sent.status, &sent.body),
        (200, &json!({ "at": LOGGED_AT })),
        "the answer holds only when"
    );

    let file = secret_file(&fixture, ASK);
    assert!(holds(&file, VALUE), "{} holds the value", file.display());
    assert_eq!(mode(&file), 0o600);
    let folder = file.parent().expect("the effort's folder");
    assert_eq!(mode(folder), 0o700);
    assert_eq!(mode(&fixture.instance().secrets_dir()), 0o700);
    let listed: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(listed, vec![ASK], "no temp file is left");

    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
    assert_eq!(dispatched(&fixture), vec![notice(&fixture)]);
    let pending = run(&fixture, &["ask", "pending", "--effort", EFFORT]);
    assert_eq!(
        pending.out,
        vec![format!(
            "ANSWER 4 · log 1 · secret · stored · {LOGGED_TIME}"
        )]
    );
    assert_eq!(
        card_secret(&fixture),
        json!({ "kind": "stored", "at": LOGGED_AT, "path": file.display().to_string() })
    );
}

#[test]
fn secret_take_writes_the_file_at_0600_deletes_the_secret_and_prints_nothing_of_it() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let clock: &TestClock = fixture.get();
    clock.set(LOGGED_AT + 60_000);

    // A destination that exists, readable by others, is replaced at 0600.
    let to = destinations(&fixture).join("token");
    std::fs::write(&to, "old").expect("an old token");
    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o644)).expect("0644");
    let taken = take(&fixture, &to.display().to_string());
    assert_eq!((taken.code, &taken.err), (0, &Vec::<String>::new()));
    assert_eq!(taken.out, took(&to, 2));
    assert!(holds(&to, VALUE), "{} holds the value", to.display());
    assert_eq!(mode(&to), 0o600);

    let file = secret_file(&fixture, ASK);
    assert!(!file.exists(), "the secret's file is deleted");
    let folder = file.parent().expect("the effort's folder");
    assert_eq!(std::fs::read_dir(folder).expect("the folder").count(), 0);
    assert_eq!(
        ask_log(&fixture),
        vec![stored(1, LOGGED_AT), deleted(2, LOGGED_AT + 60_000)]
    );
    assert_eq!(
        card_secret(&fixture),
        json!({ "kind": "deleted", "at": LOGGED_AT + 60_000 })
    );
    assert_eq!(
        run(&fixture, &["ask", "pending", "--effort", EFFORT]).out,
        vec![
            format!("ANSWER 4 · log 1 · secret · stored · {LOGGED_TIME}"),
            "ANSWER 4 · log 2 · secret · deleted · 2025-12-12T00:41:06Z".to_owned(),
        ]
    );

    // A second take fails with one line and touches nothing.
    let again = take(
        &fixture,
        &destinations(&fixture).join("again").display().to_string(),
    );
    assert_eq!(
        (again.code, again.out.len(), again.err),
        (
            1,
            0,
            vec![
                "agent-flow secret take: ask 4 holds no secret: it was taken, as ask log line 2"
                    .to_owned()
            ]
        )
    );
    assert!(!destinations(&fixture).join("again").exists());
    assert_eq!(ask_log(&fixture).len(), 2);
}

#[test]
fn secret_take_writes_to_a_pipe() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let pipe = destinations(&fixture).join("pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "the pipe is made");
    let reader = {
        let pipe = pipe.clone();
        std::thread::spawn(move || std::fs::read(pipe).expect("the pipe reads"))
    };
    let taken = take(&fixture, &pipe.display().to_string());
    assert_eq!((taken.code, &taken.err), (0, &Vec::<String>::new()));
    assert_eq!(taken.out, took(&pipe, 2));
    let read = reader.join().expect("the reader ends");
    assert!(read == VALUE.as_bytes(), "the pipe carried the value");
    assert!(!secret_file(&fixture, ASK).exists());
    assert_eq!(ask_log(&fixture).len(), 2);
}

#[test]
fn a_take_the_ask_log_does_not_record_leaves_no_plaintext() {
    // A value delivered, then the closing `deleted` append failing: the
    // claim is gone all the same, and the line says so.
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    freeze_ask_log(&fixture, true);
    let to = destinations(&fixture).join("token");
    let taken = take(&fixture, &to.display().to_string());
    freeze_ask_log(&fixture, false);
    assert_eq!((taken.code, taken.out.len(), taken.err.len()), (1, 0, 1));
    assert!(
        taken.err[0].starts_with(
            "agent-flow secret take: the value reached its destination and its file is deleted, but the ask log did not record the take: "
        ),
        "{:?}",
        taken.err
    );
    assert!(holds(&to, VALUE), "{} holds the value", to.display());
    assert_eq!(secret_folder_files(&fixture), Vec::<String>::new());
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
    let again = take(
        &fixture,
        &destinations(&fixture).join("again").display().to_string(),
    );
    assert_eq!(
        again.err,
        vec![
            "agent-flow secret take: ask 4 holds no secret: its file is gone: another take has it, or took it without the ask log recording it"
        ]
    );
}

#[test]
fn a_replace_the_ask_log_does_not_record_leaves_no_file() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    freeze_ask_log(&fixture, true);
    let replaced = replace(&fixture, ASK, NEW_VALUE);
    freeze_ask_log(&fixture, false);
    assert_eq!((replaced.status, replaced.code()), (500, Some("internal")));
    let line = replaced.error().unwrap_or_default();
    assert!(
        line.starts_with("the ask log did not record the value (")
            && line.ends_with("), so its file is deleted; send it again with Replace"),
        "{line}"
    );
    assert_eq!(secret_folder_files(&fixture), Vec::<String>::new());
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
    // Replace sends it again.
    assert_eq!(replace(&fixture, ASK, NEW_VALUE).status, 200);
    let file = secret_file(&fixture, ASK);
    assert!(
        holds(&file, NEW_VALUE),
        "{} holds the new value",
        file.display()
    );
}

#[test]
fn a_take_never_writes_into_the_secrets_folder() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let file = secret_file(&fixture, ASK);
    let folder = file.parent().expect("the effort's folder").to_path_buf();
    let link = destinations(&fixture).join("into-secrets");
    std::os::unix::fs::symlink(&folder, &link).expect("a link into the folder");
    let reason = "is inside agent-flow's secrets folder, where a taken value never goes";
    for to in [
        file.clone(),
        folder.join("5"),
        fixture.instance().secrets_dir().join("other-2026-12-12/1"),
        link.join("token"),
        link.join("4"),
    ] {
        let refused = take(&fixture, &to.display().to_string());
        assert_eq!(
            (refused.code, refused.out.len(), refused.err),
            (
                1,
                0,
                vec![format!(
                    "agent-flow secret take: the destination {}: {reason}; the secret is kept",
                    to.display()
                )]
            ),
            "{}",
            to.display()
        );
    }
    assert!(
        holds(&file, VALUE),
        "{} still holds the value",
        file.display()
    );
    assert_eq!(secret_folder_files(&fixture), vec![ASK.to_owned()]);
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
}

#[test]
fn a_notice_t3_refuses_keeps_the_secret_and_replace_tells_main_again() {
    let (fixture, _daemon) = started();
    fixture.t3().refuse_dispatches(true);
    let sent = send(&fixture, ASK, VALUE);
    assert_eq!((sent.status, sent.code()), (503, Some("unavailable")));
    let line = sent.error().unwrap_or_default();
    assert!(
        line.starts_with(
            "the secret is stored, as ask log line 1, but T3 did not take main's notice (T3 refused orchestration.dispatchCommand: "
        ) && line.ends_with("); Replace it to tell main again"),
        "{line}"
    );
    let file = secret_file(&fixture, ASK);
    assert!(holds(&file, VALUE), "{} holds the value", file.display());
    assert_eq!(mode(&file), 0o600);
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
    assert_eq!(
        run(&fixture, &["ask", "pending", "--effort", EFFORT]).out,
        vec![format!(
            "ANSWER 4 · log 1 · secret · stored · {LOGGED_TIME}"
        )]
    );
    assert_eq!(dispatched(&fixture), vec![notice(&fixture)], "tried once");

    fixture.t3().refuse_dispatches(false);
    let replaced = replace(&fixture, ASK, VALUE);
    assert_eq!(replaced.status, 200);
    assert_eq!(
        dispatched(&fixture),
        vec![notice(&fixture), notice(&fixture)],
        "main is told again"
    );
    assert_eq!(
        ask_log(&fixture),
        vec![stored(1, LOGGED_AT), stored(2, LOGGED_AT)]
    );
}

#[test]
fn a_pipe_nothing_reads_is_refused_at_once_and_the_secret_kept() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let pipe = destinations(&fixture).join("pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "the pipe is made");
    let refused = take(&fixture, &pipe.display().to_string());
    assert_eq!(
        (refused.code, refused.out.len(), refused.err),
        (
            1,
            0,
            vec![format!(
                "agent-flow secret take: the destination {}: is a pipe nothing reads; the secret is kept",
                pipe.display()
            )]
        )
    );
    let file = secret_file(&fixture, ASK);
    assert!(
        holds(&file, VALUE),
        "{} still holds the value",
        file.display()
    );
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
}

#[test]
fn a_refused_take_keeps_the_secret_and_never_writes_its_own_output() {
    let (fixture, _daemon) = started();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let dest = destinations(&fixture);
    let line = |to: &str, reason: &str| {
        format!("agent-flow secret take: the destination {to}: {reason}; the secret is kept")
    };
    let own = "is this command's own output, which is never given a secret";
    for (to, reason) in [
        ("/dev/stdout".to_owned(), own),
        ("/dev/stderr".to_owned(), own),
        ("/dev/fd/1".to_owned(), own),
        (dest.display().to_string(), "is not a file or a pipe"),
        (
            dest.join("none/token").display().to_string(),
            "its folder does not exist",
        ),
    ] {
        let refused = take(&fixture, &to);
        assert_eq!(
            (refused.code, refused.out.len(), refused.err),
            (1, 0, vec![line(&to, reason)]),
            "{to}"
        );
    }
    let relative = take(&fixture, "token");
    assert_eq!((relative.code, relative.out.len()), (2, 0));
    assert_eq!(relative.err.len(), 1, "one usage line");

    // An ask that is no Secret Card, one never sent, and an unknown effort.
    let fyi = run(
        &fixture,
        &["secret", "take", "1", "--effort", EFFORT, "--to", "/tmp/x"],
    );
    assert_eq!(
        (fyi.code, fyi.err),
        (
            1,
            vec!["agent-flow secret take: ask 1 is a fyi ask, not a Secret Card".to_owned()]
        )
    );
    let none = run(
        &fixture,
        &[
            "secret",
            "take",
            "4",
            "--effort",
            "none-2026-12-12",
            "--to",
            "/tmp/x",
        ],
    );
    assert_eq!(
        (none.code, none.err),
        (
            1,
            vec!["agent-flow secret take: no effort none-2026-12-12".to_owned()]
        )
    );
    let threadless = run(&fixture, &["secret", "take", "4", "--to", "/tmp/x"]);
    assert_eq!(
        (threadless.code, threadless.err),
        (
            1,
            vec![
                "agent-flow secret take: give --effort, or run it from main's T3 thread (T3CODE_THREAD_ID is not set)"
                    .to_owned()
            ]
        )
    );

    // The secret is still stored, and still taken once.
    let file = secret_file(&fixture, ASK);
    assert!(
        holds(&file, VALUE),
        "{} still holds the value",
        file.display()
    );
    assert_eq!(ask_log(&fixture), vec![stored(1, LOGGED_AT)]);
    let to = dest.join("token");
    assert_eq!(take(&fixture, &to.display().to_string()).out, took(&to, 2));
    assert!(holds(&to, VALUE), "{} holds the value", to.display());
}

#[test]
fn a_secret_never_sent_cannot_be_taken() {
    let (fixture, _daemon) = started();
    let to = destinations(&fixture).join("token");
    let taken = take(&fixture, &to.display().to_string());
    assert_eq!(
        (taken.code, taken.out.len(), taken.err),
        (
            1,
            0,
            vec!["agent-flow secret take: ask 4 holds no secret: it was never sent".to_owned()]
        )
    );
    assert!(!to.exists());
}

#[test]
fn replace_stores_a_new_value_and_tells_main_again() {
    let (fixture, _daemon) = started();
    // Replace needs a value to replace; `secret` takes only the first.
    assert_eq!(
        refusal(&replace(&fixture, ASK, NEW_VALUE)),
        (
            409,
            Some("conflict"),
            Some("ask 4 has no secret to replace: send it first")
        )
    );
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    assert_eq!(
        refusal(&send(&fixture, ASK, NEW_VALUE)),
        (
            409,
            Some("conflict"),
            Some("ask 4 already has a secret, as ask log line 1: Replace stores a new one")
        )
    );
    let file = secret_file(&fixture, ASK);
    assert!(holds(&file, VALUE), "the first value is kept");

    let clock: &TestClock = fixture.get();
    clock.set(LOGGED_AT + 1000);
    let replaced = replace(&fixture, ASK, NEW_VALUE);
    assert_eq!(
        (replaced.status, &replaced.body),
        (200, &json!({ "at": LOGGED_AT + 1000 }))
    );
    assert!(
        holds(&file, NEW_VALUE),
        "{} holds the new value",
        file.display()
    );
    assert_eq!(mode(&file), 0o600);
    assert_eq!(
        ask_log(&fixture),
        vec![stored(1, LOGGED_AT), stored(2, LOGGED_AT + 1000)]
    );
    assert_eq!(
        dispatched(&fixture),
        vec![notice(&fixture), notice(&fixture)]
    );

    // Taken, then replaced again: stored anew, and taken once more.
    let to = destinations(&fixture).join("token");
    assert_eq!(take(&fixture, &to.display().to_string()).out, took(&to, 3));
    assert!(
        holds(&to, NEW_VALUE),
        "{} holds the new value",
        to.display()
    );
    assert_eq!(
        refusal(&send(&fixture, ASK, VALUE)),
        (
            409,
            Some("conflict"),
            Some("ask 4 already has a secret, as ask log line 3: Replace stores a new one")
        )
    );
    assert_eq!(replace(&fixture, ASK, VALUE).status, 200);
    assert_eq!(
        card_secret(&fixture)["kind"],
        "stored",
        "the Card is stored again"
    );
    assert_eq!(dispatched(&fixture).len(), 3);
    assert_eq!(take(&fixture, &to.display().to_string()).out, took(&to, 5));
    assert!(holds(&to, VALUE), "{} holds the last value", to.display());
}

#[test]
fn the_routes_refuse_what_is_no_open_secret_card_and_a_bad_body() {
    let (fixture, _daemon) = started();
    for path in [secret_path("1"), replace_path("1")] {
        assert_eq!(
            refusal(&post(&fixture, &path, &body(VALUE))),
            (
                409,
                Some("conflict"),
                Some("ask 1 is a fyi ask, not a Secret Card")
            ),
            "{path}"
        );
    }
    assert_eq!(
        refusal(&send(&fixture, "9", VALUE)),
        (
            404,
            Some("not-found"),
            Some("no ask 9 in effort acme-2026-12-12: main has opened 6")
        )
    );
    let none = post(
        &fixture,
        "/api/efforts/none-2026-12-12/asks/4/secret",
        &body(VALUE),
    );
    assert_eq!(
        refusal(&none),
        (404, Some("not-found"), Some("no effort none-2026-12-12"))
    );
    for ask in ["0", "x"] {
        let bad = send(&fixture, ask, VALUE);
        assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{ask}");
    }
    let long = "k".repeat(16_385);
    for (what, raw) in [
        ("empty", body("")),
        ("too long", body(&long)),
        ("a number", r#"{"value":5}"#.to_owned()),
        (
            "an extra field",
            json!({ "value": VALUE, "keep": true }).to_string(),
        ),
        ("no value", "{}".to_owned()),
    ] {
        let bad = post(&fixture, &secret_path(ASK), &raw);
        assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{what}");
    }
    assert_eq!(
        send(&fixture, ASK, "").error(),
        Some("the body: a secret is empty at line 1 column 12")
    );

    // A Secret Card main closed takes no value.
    let closed = run(
        &fixture,
        &[
            "status",
            "--effort",
            EFFORT,
            "--as",
            "main",
            "ask-closed",
            ASK,
            "--conversation",
            "--text",
            "placed it myself",
        ],
    );
    assert_eq!(closed.code, 0, "the close lands");
    for path in [secret_path(ASK), replace_path(ASK)] {
        assert_eq!(
            refusal(&post(&fixture, &path, &body(VALUE))),
            (409, Some("ask-closed"), Some("ask 4 is closed")),
            "{path}"
        );
    }
    assert!(ask_log(&fixture).is_empty());
    assert!(dispatched(&fixture).is_empty());
    assert!(!secret_file(&fixture, ASK).exists());
}

#[test]
fn with_t3_not_answering_nothing_is_stored() {
    let (fixture, daemon) = started();
    fixture.t3().stop_answering();
    daemon.wait_for("the reach's silence", STEP, |d| {
        d.stderr().contains("t3 reach not answering")
    });
    for path in [secret_path(ASK), replace_path(ASK)] {
        assert_eq!(
            refusal(&post(&fixture, &path, &body(VALUE))),
            (
                503,
                Some("unavailable"),
                Some("T3 does not answer, so main cannot be told now; nothing was stored")
            ),
            "{path}"
        );
    }
    assert!(ask_log(&fixture).is_empty());
    assert!(!secret_file(&fixture, ASK).exists());
}

#[test]
fn both_routes_are_behind_the_gate_the_session_and_the_origin() {
    // API-8: 403 without the gate, 401 unsigned or expired, 403 for a wrong
    // Origin, on both routes; nothing is stored by any of them.
    let (fixture, _daemon) = started();
    let raw = body(VALUE);
    for path in [secret_path(ASK), replace_path(ASK)] {
        let unlisted = heard(fixture.http().post(
            &path,
            &[WRITE[0], WRITE[1], (FORWARDED_FOR, UNLISTED_DEVICE.ip)],
            &raw,
        ));
        assert_eq!(
            (unlisted.status, unlisted.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unserved = heard(
            fixture
                .http()
                .without_header(LOGIN_HEADER)
                .post(&path, &WRITE, &raw),
        );
        assert_eq!(
            (unserved.status, unserved.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unsigned = heard(fixture.http().unsigned().post(&path, &WRITE, &raw));
        assert_eq!(
            refusal(&unsigned),
            (
                401,
                Some("session"),
                Some("the request carries no single DPoP proof")
            ),
            "{path}"
        );
        let evil = heard(fixture.http().post(
            &path,
            &[("origin", "https://evil.example"), WRITE[1]],
            &raw,
        ));
        assert_eq!(
            refusal(&evil),
            (403, Some("origin"), Some("a write needs the page's Origin")),
            "{path}"
        );
    }
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    for path in [secret_path(ASK), replace_path(ASK)] {
        assert_eq!(
            refusal(&post(&fixture, &path, &raw)),
            (
                401,
                Some("session"),
                Some("the session lapsed after 30 days unused")
            ),
            "{path}"
        );
    }
    assert!(ask_log(&fixture).is_empty());
    assert!(dispatched(&fixture).is_empty());
    assert!(!secret_file(&fixture, ASK).exists());
}

#[test]
fn the_purge_deletes_every_secret_the_effort_still_holds() {
    // Tickets 58 (abandon) and 61 (finish) call the purge; until their
    // routes exist it is reached through the store, as they will call it.
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    // A second Secret Card, ask 7, sent and taken; ask 4 sent and left.
    clock.set(T0 + 7000);
    write_op(
        &fixture,
        json!({ "verb": "ask-open", "kind": "secret",
        "card": { "title": "The deploy token", "body": "", "options": [] } }),
    );
    assert_eq!(send(&fixture, "7", NEW_VALUE).status, 200);
    let to = destinations(&fixture).join("deploy");
    let taken = run(
        &fixture,
        &[
            "secret",
            "take",
            "7",
            "--effort",
            EFFORT,
            "--to",
            &to.display().to_string(),
        ],
    );
    assert_eq!(taken.code, 0, "ask 7 is taken");
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    let file = secret_file(&fixture, ASK);
    let folder = file.parent().expect("the effort's folder").to_path_buf();
    std::fs::write(folder.join(".4.left.taking"), "a claim left by a crash").expect("a leftover");

    clock.set(T0 + 9000);
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    agent_flow_store::secrets::purge(&fixture.instance(), &effort).expect("the purge");
    assert!(!folder.exists(), "the effort's secrets folder is gone");
    let log = ask_log(&fixture);
    assert_eq!(log.len(), 4, "stored 7, deleted 7, stored 4, deleted 4");
    assert_eq!(
        log[3],
        json!({ "type": "deleted", "v": 2, "n": 4, "at": T0 + 9000, "ask": 4 })
    );
    assert_eq!(
        card_secret(&fixture),
        json!({ "kind": "deleted", "at": T0 + 9000 })
    );
    // Nothing left: a second purge logs nothing.
    agent_flow_store::secrets::purge(&fixture.instance(), &effort).expect("the purge again");
    assert_eq!(ask_log(&fixture).len(), 4);
    let again = take(
        &fixture,
        &destinations(&fixture).join("x").display().to_string(),
    );
    assert_eq!(
        again.err,
        vec!["agent-flow secret take: ask 4 holds no secret: it was taken, as ask log line 4"]
    );
}

#[test]
fn no_value_reaches_a_log_a_journal_a_response_a_dispatch_or_an_output() {
    // RS-11: every surface the instance writes or says, grepped for both
    // values. Only the destinations hold them.
    let (fixture, daemon) = started();
    let mut said: Vec<String> = Vec::new();
    let mut answer = |a: HttpAnswer| {
        said.push(a.body.to_string());
        said.extend(a.headers.iter().map(|(k, v)| format!("{k}: {v:?}")));
        a.status
    };
    assert_eq!(answer(send(&fixture, ASK, VALUE)), 200);
    assert_eq!(answer(send(&fixture, ASK, NEW_VALUE)), 409);
    assert_eq!(answer(replace(&fixture, ASK, NEW_VALUE)), 200);
    assert_eq!(answer(send(&fixture, "1", VALUE)), 409);
    let bad = format!("{{\"value\":\"{VALUE}\",\"leak\":\"{NEW_VALUE}\"}}");
    assert_eq!(
        answer(fixture.http().post(&secret_path(ASK), &WRITE, &bad)),
        400
    );
    let evil = fixture.http().post(
        &secret_path(ASK),
        &[("origin", "https://evil.example"), WRITE[1]],
        &body(VALUE),
    );
    assert_eq!(answer(evil), 403);
    let dest = destinations(&fixture);
    let kept = dest.join("kept");
    let mut outcomes = vec![
        take(&fixture, "/dev/stdout"),
        take(&fixture, &dest.display().to_string()),
        take(&fixture, &kept.display().to_string()),
        take(&fixture, &dest.join("second").display().to_string()),
        run(&fixture, &["ask", "pending", "--effort", EFFORT]),
    ];
    assert_eq!(answer(replace(&fixture, ASK, VALUE)), 200);
    let effort = fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(answer(effort), 200);
    outcomes.push(run(&fixture, &["show", EFFORT]));
    assert!(holds(&kept, NEW_VALUE), "the take landed");
    daemon.wait_for("the daemon's lines", STEP, |d| {
        d.stderr().matches("secret stored, main told").count() == 3
    });

    // The values, and their own parts, so a value cut or split still shows.
    let leaks = |text: &str| {
        [
            VALUE,
            NEW_VALUE,
            "only-in-its-file",
            "4f1e9c",
            "replaced-value",
            "9a2b7d",
        ]
        .iter()
        .any(|part| text.contains(part))
    };
    for (i, outcome) in outcomes.iter().enumerate() {
        let text = format!("{}\n{}", outcome.out.join("\n"), outcome.err.join("\n"));
        assert!(!leaks(&text), "command {i}'s output holds a value");
    }
    for (i, text) in said.iter().enumerate() {
        assert!(!leaks(text), "response part {i} holds a value");
    }
    assert!(
        !leaks(&daemon.stderr()),
        "the daemon's stderr holds a value"
    );
    assert!(
        !leaks(&daemon.stdout()),
        "the daemon's stdout holds a value"
    );
    for (i, frame) in fixture.t3().received().iter().enumerate() {
        assert!(!leaks(&frame.to_string()), "T3 frame {i} holds a value");
    }

    // Every file under the fixture's root: the state and config folders
    // (journals, the ask log, the Send logs), the daemon's logs, the fakes'
    // logs and the temp folder. Only the stored secret and the destination
    // may hold a value.
    let allowed = [secret_file(&fixture, ASK), kept.clone()];
    let mut checked = 0;
    let mut stack = vec![fixture.root().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a folder").flatten() {
            let path = entry.path();
            let kind = entry.file_type().expect("its type");
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() && !allowed.contains(&path) {
                let bytes = std::fs::read(&path).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes);
                assert!(!leaks(&text), "{} holds a value", path.display());
                checked += 1;
            }
        }
    }
    assert!(checked > 5, "the grep read the instance's files");
    assert!(
        fixture.instance().ask_log(EFFORT).expect("a path").exists(),
        "the ask log was among them"
    );
}

/// Every file and folder under the secrets folder, at any depth (none when
/// it is gone or empty).
fn secrets_written(fixture: &Fixture) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![fixture.instance().secrets_dir()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            found.push(path);
        }
    }
    found
}

/// The effort's flags as the live model shows them.
fn flags(fixture: &Fixture) -> Value {
    let effort = heard(fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]));
    assert_eq!(effort.status, 200, "the effort reads");
    effort.body["flags"].clone()
}

/// Marks [`EFFORT`] Abandoned at `at`, main down since `since`: the settled
/// fact `abandon` writes (ticket 58's shape), written where the store reads
/// it, since Main down is ticket 51's.
fn write_abandoned(fixture: &Fixture, at: u64, since: u64) {
    let path = fixture
        .instance()
        .settled_fact(EFFORT)
        .expect("the settled fact's path");
    let fact = json!({ "settled": null, "abandoned": { "at": at, "mainDownSince": since } });
    std::fs::write(path, fact.to_string()).expect("the settled fact is written");
}

/// Writes [`EFFORT`]'s merged fact: ticket 58's
/// `fixtures/finished/merged.json`, its `at` moved to `at` (ticket 61
/// writes it live), where the store reads it.
fn write_merged(fixture: &Fixture, at: u64) {
    let merged =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/seam1/fixtures/finished/merged.json");
    let text = std::fs::read_to_string(merged).expect("the merged fact");
    let mut fact: Value = serde_json::from_str(&text).expect("a merged fact");
    fact["merged"]["at"] = json!(at);
    let path = fixture
        .instance()
        .pr_fact(EFFORT)
        .expect("the PR fact's path");
    std::fs::write(path, fact.to_string()).expect("the merged fact is written");
}

/// Both routes on ask 4 refused with `line`, nothing logged, dispatched or
/// written under the secrets folder.
fn both_refused(fixture: &Fixture, line: &str, logged: usize) {
    for path in [secret_path(ASK), replace_path(ASK)] {
        assert_eq!(
            refusal(&post(fixture, &path, &body(NEW_VALUE))),
            (409, Some("conflict"), Some(line)),
            "{path}"
        );
    }
    assert_eq!(ask_log(fixture).len(), logged, "nothing more is logged");
    assert_eq!(secrets_written(fixture), Vec::<PathBuf>::new());
}

#[test]
fn an_abandoned_effort_takes_no_secret_until_main_registers_again() {
    // Ticket 90 (story 36: nothing is left behind once an effort is
    // abandoned). New in agent-flow: matt-board had no Secret Card.
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    clock.set(T0 + 7000);
    write_abandoned(&fixture, T0 + 7000, T0 + 6500);
    assert_eq!(
        flags(&fixture)["abandoned"],
        json!({ "at": T0 + 7000, "mainDownSince": T0 + 6500 })
    );
    both_refused(
        &fixture,
        "effort acme-2026-12-12 is Abandoned: its secrets are deleted, and no new one is stored",
        0,
    );
    assert!(dispatched(&fixture).is_empty(), "main is told nothing");

    // Main registers again: the effort is no longer Abandoned, and its open
    // Secret Card takes a value.
    clock.set(T0 + 8000);
    write_op(
        &fixture,
        json!({ "verb": "main-thread", "main": { "harness": "claude-t3", "threadId": MAIN } }),
    );
    assert_eq!(flags(&fixture)["abandoned"], Value::Null);
    let sent = send(&fixture, ASK, VALUE);
    assert_eq!(
        (sent.status, &sent.body),
        (200, &json!({ "at": T0 + 8000 }))
    );
    assert!(
        holds(&secret_file(&fixture, ASK), VALUE),
        "the value is stored"
    );
    assert_eq!(ask_log(&fixture), vec![stored(1, T0 + 8000)]);
}

#[test]
fn a_finished_effort_takes_no_secret_after_its_purge() {
    // Ticket 90 (story 36): once the merged fact makes the effort Finished
    // and its secrets are purged (ticket 61 calls the purge; here it is
    // reached through the store, as 61 will call it), neither route stores
    // a value again. An abandoned effort whose PR merged reads Finished.
    // New in agent-flow: matt-board had no Secret Card.
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    assert_eq!(send(&fixture, ASK, VALUE).status, 200);
    clock.set(T0 + 7000);
    write_abandoned(&fixture, T0 + 6500, T0 + 6200);
    write_merged(&fixture, T0 + 7000);
    let ended = flags(&fixture);
    assert_eq!(ended["finished"]["at"], json!(T0 + 7000), "{ended}");
    assert_eq!(ended["abandoned"], Value::Null, "{ended}");
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    agent_flow_store::secrets::purge(&fixture.instance(), &effort).expect("the purge");
    assert_eq!(
        ask_log(&fixture),
        vec![stored(1, LOGGED_AT), deleted(2, T0 + 7000)]
    );
    both_refused(
        &fixture,
        "effort acme-2026-12-12 is Finished: its secrets are deleted, and no new one is stored",
        2,
    );
    assert_eq!(
        dispatched(&fixture),
        vec![notice(&fixture)],
        "main is told only once"
    );
}
