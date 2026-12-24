//! Main's asks (ticket 56; ADR 0028, 0030; API-4, API-8, RCH-4, VRB-11):
//! an answer on the Board is appended to the ask log, checked against it,
//! and dispatched to main's thread at once as `ANSWER <ask> · from Bernardo
//! on the Board · created by agent-flow · <his words>`; `agent-flow ask
//! pending` prints what main has not acted on yet; `ask-closed` records an
//! answer typed in main's thread "via conversation".
//!
//! The routes run over raw HTTP to the fixture's daemon, signed with the
//! fixture's device key, its reach on the fake T3 (whose received
//! `dispatchCommand` frames show each dispatch). The effort's asks are
//! `fixtures/asks/asks.jsonl`: one `[offset ms, op]` line per `ask-open`,
//! appended through the store at the test clock's `T0 + offset`:
//!
//! | ask | kind | options |
//! |---|---|---|
//! | 1 | fyi | A Keep 50, B Take 200 |
//! | 2 | consent | A Allow: create it (allows), B Refuse |
//! | 3 | hard-stop | A Deploy, B Hold |
//! | 4 | secret | none |
//! | 5 | consent | A Allow (allows), B Refuse |
//! | 6 | pr | none |
//!
//! Ported in spirit from matt-board's `test/seam1/29-attention.test.ts` (the
//! hard stop answered on the Board) and `09-send.test.ts` (the log decides);
//! the ask log, the hold and the `ANSWER` dispatch are new in agent-flow.

use std::path::PathBuf;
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

/// The paired device the fixture signs with.
const DEVICE: &str = crate::support::device_key::FIXTURE_DEVICE_NAME;

/// How long the reach may take to answer.
const STEP: Duration = Duration::from_secs(30);

/// When the last ask opened, and so when an answer is logged.
const ANSWERED_AT: u64 = T0 + 6000;

/// [`ANSWERED_AT`] as `ask pending` prints it.
const ANSWERED_TIME: &str = "2025-12-12T00:40:06Z";

/// The `dispatchCommand` header of an answer to `ask`.
fn header(ask: u32) -> String {
    format!("ANSWER {ask} · from Bernardo on the Board · created by agent-flow · ")
}

fn fixture_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/asks")
        .join(name)
}

/// Opens [`EFFORT`] with main on [`MAIN`], then opens every ask of
/// `asks.jsonl`, each at `T0 + offset`.
fn open_effort(fixture: &Fixture) {
    let clock: &TestClock = fixture.get();
    let instance = fixture.instance();
    let environment = instance.environment_id().expect("the Environment id");
    let effort = EffortId::try_from(EFFORT).expect("an effort id");
    let write = |op: Value| {
        let op: StatusOp = serde_json::from_value(op).expect("a status op");
        append_status_write(&instance, &effort, &Writer::main(), op).expect("the write lands");
    };
    clock.set(T0);
    write(
        json!({ "verb": "open", "repoRoot": "/home/b/acme", "scratchDir": "/home/b/acme/.scratch/e",
        "title": "acme", "environment": environment.to_string(),
        "main": { "harness": "claude-t3", "threadId": MAIN } }),
    );
    let text = std::fs::read_to_string(fixture_file("asks.jsonl")).expect("the asks");
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a fixture line");
        clock.set(T0 + line[0].as_u64().expect("an offset"));
        write(line[1].clone());
    }
}

/// A fixture with the effort open, its daemon, and its reach answering on
/// the fake T3, which takes every dispatch.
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

fn answer_path(ask: &str) -> String {
    format!("/api/efforts/{EFFORT}/asks/{ask}/answer")
}

fn allow_path(ask: &str) -> String {
    format!("/api/efforts/{EFFORT}/asks/{ask}/allow")
}

/// A tap on option `option` of ask `ask`.
fn tap(fixture: &Fixture, ask: &str, option: &str) -> HttpAnswer {
    let body = json!({ "answer": { "kind": "option", "option": option } });
    fixture
        .http()
        .post(&answer_path(ask), &WRITE, &body.to_string())
}

/// Bernardo's own words on ask `ask`.
fn words(fixture: &Fixture, ask: &str, text: &str) -> HttpAnswer {
    let body = json!({ "answer": { "kind": "text", "text": text } });
    fixture
        .http()
        .post(&answer_path(ask), &WRITE, &body.to_string())
}

/// The hold on option `option` of ask `ask`.
fn hold(fixture: &Fixture, ask: &str, option: &str) -> HttpAnswer {
    let body = json!({ "option": option });
    fixture
        .http()
        .post(&allow_path(ask), &WRITE, &body.to_string())
}

/// A refusal's status, code and line.
fn refusal(answer: &HttpAnswer) -> (u16, Option<&str>, Option<&str>) {
    (answer.status, answer.code(), answer.error())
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
            .map(|line| serde_json::from_str(line).expect("an ask log line"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Main's journal in the effort.
fn journal_path(fixture: &Fixture) -> PathBuf {
    fixture
        .instance()
        .status_journal(EFFORT)
        .expect("the journal's path")
}

/// Main's journal, one JSON value per line.
fn status_journal(fixture: &Fixture) -> Vec<Value> {
    std::fs::read_to_string(journal_path(fixture))
        .expect("main's journal")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a journal line"))
        .collect()
}

/// Each `dispatchCommand` the fake T3 received: its thread and text.
fn dispatched(fixture: &Fixture) -> Vec<(String, String)> {
    fixture
        .t3()
        .requests_of("orchestration.dispatchCommand")
        .iter()
        .map(|frame| {
            let payload = &frame["payload"];
            assert_eq!(payload["type"], "message.dispatch", "{frame}");
            assert_eq!(payload["createdBy"], "user", "{frame}");
            (
                payload["threadId"].as_str().expect("a thread").to_owned(),
                payload["text"].as_str().expect("a text").to_owned(),
            )
        })
        .collect()
}

/// `agent-flow ask pending --effort <EFFORT>`.
fn pending(fixture: &Fixture) -> Outcome {
    fixture.run(&["ask", "pending", "--effort", EFFORT])
}

/// `agent-flow status … ask-closed <ask> <how…>`, which must land.
fn close(fixture: &Fixture, ask: &str, how: &[&str]) {
    let mut args = vec![
        "status",
        "--effort",
        EFFORT,
        "--as",
        "main",
        "ask-closed",
        ask,
    ];
    args.extend_from_slice(how);
    let outcome = fixture.run(&args);
    assert_eq!(outcome.code, 0, "{outcome:?}");
    assert_eq!(outcome.out, vec![format!("recorded ask {ask} closed")]);
}

/// The effort's ask `ask` as the live model shows it.
fn ask_view(fixture: &Fixture, ask: u64) -> Value {
    let effort = fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    assert_eq!(effort.status, 200, "{effort:?}");
    effort.body["asks"]
        .as_array()
        .expect("the asks")
        .iter()
        .find(|view| view["ask"] == ask)
        .cloned()
        .unwrap_or_else(|| panic!("no ask {ask} in {}", effort.body))
}

#[test]
fn a_tap_is_logged_dispatched_to_main_and_pending_until_ask_closed() {
    let (fixture, _daemon) = started();
    assert_eq!(pending(&fixture).out, vec!["nothing pending"]);

    let answered = tap(&fixture, "1", "B");
    assert_eq!(answered.status, 200, "{answered:?}");
    assert_eq!(answered.body, json!({ "n": 1 }));

    assert_eq!(
        ask_log(&fixture),
        vec![
            json!({ "type": "answer", "v": 2, "n": 1, "at": ANSWERED_AT, "ask": 1,
            "answer": { "kind": "option", "option": "B" }, "device": DEVICE })
        ]
    );
    assert_eq!(
        dispatched(&fixture),
        vec![(MAIN.to_owned(), format!("{}option B: Take 200", header(1)))]
    );
    let shown = pending(&fixture);
    assert_eq!((shown.code, shown.err.len()), (0, 0), "{shown:?}");
    assert_eq!(
        shown.out,
        vec![format!(
            "ANSWER 1 · log 1 · fyi · option B: Take 200 · {ANSWERED_TIME} · {DEVICE}"
        )]
    );
    assert_eq!(ask_view(&fixture, 1)["status"]["kind"], "sent");

    close(&fixture, "1", &["--log", "1"]);
    assert_eq!(pending(&fixture).out, vec!["nothing pending"]);
    let closed = ask_view(&fixture, 1);
    assert_eq!(closed["status"]["kind"], "closed");
    assert_eq!(closed["status"]["via"], json!({ "kind": "log", "n": 1 }));
}

#[test]
fn own_words_are_logged_and_dispatched_as_written() {
    let (fixture, _daemon) = started();
    let text = "Take 200,\nbut only after the probe reruns";
    let answered = words(&fixture, "1", text);
    assert_eq!(answered.status, 200, "{answered:?}");
    assert_eq!(
        ask_log(&fixture)[0]["answer"],
        json!({ "kind": "text", "text": text })
    );
    assert_eq!(
        dispatched(&fixture),
        vec![(MAIN.to_owned(), format!("{}{text}", header(1)))]
    );
    assert_eq!(
        pending(&fixture).out,
        vec![format!(
            "ANSWER 1 · log 1 · fyi · own words: \"Take 200,\\nbut only after the probe reruns\" · {ANSWERED_TIME} · {DEVICE}"
        )]
    );
}

#[test]
fn a_consent_asks_allowing_option_is_refused_on_a_tap_and_taken_from_the_hold() {
    let (fixture, _daemon) = started();
    // The allowing option on a tap: refused, nothing logged or sent.
    assert_eq!(
        refusal(&tap(&fixture, "2", "A")),
        (
            409,
            Some("consent"),
            Some("option A allows ask 2: it is sent by holding, through ask-allow")
        )
    );
    // The hold carries only the allowing option, and only on a Consent ask.
    assert_eq!(
        refusal(&hold(&fixture, "2", "B")),
        (
            409,
            Some("consent"),
            Some(
                "only option A allows ask 2; any other answer is sent on a tap, through ask-answer"
            )
        )
    );
    assert_eq!(
        refusal(&hold(&fixture, "3", "A")),
        (
            409,
            Some("consent"),
            Some("ask 3 is a hard-stop ask: only a Consent ask's allowing option is held")
        )
    );
    assert!(ask_log(&fixture).is_empty());
    assert!(dispatched(&fixture).is_empty());

    // Its other option sends on a tap; the allowing one sends from the hold.
    let refused = tap(&fixture, "2", "B");
    assert_eq!((refused.status, &refused.body), (200, &json!({ "n": 1 })));
    let allowed = hold(&fixture, "5", "A");
    assert_eq!((allowed.status, &allowed.body), (200, &json!({ "n": 2 })));
    assert_eq!(
        dispatched(&fixture),
        vec![
            (MAIN.to_owned(), format!("{}option B: Refuse", header(2))),
            (MAIN.to_owned(), format!("{}option A: Allow", header(5))),
        ]
    );
    assert_eq!(
        pending(&fixture).out,
        vec![
            format!("ANSWER 2 · log 1 · consent · option B: Refuse · {ANSWERED_TIME} · {DEVICE}"),
            format!("ANSWER 5 · log 2 · consent · option A: Allow · {ANSWERED_TIME} · {DEVICE}"),
        ]
    );
}

#[test]
fn a_doubled_or_forged_answer_changes_nothing_pending_reads_only_the_log() {
    let (fixture, _daemon) = started();
    assert_eq!(tap(&fixture, "3", "A").body, json!({ "n": 1 }));
    // The same answer again is the line already logged, dispatched again
    // (a dispatch T3 did not take is sent again so); the log keeps one line.
    let again = tap(&fixture, "3", "A");
    assert_eq!((again.status, &again.body), (200, &json!({ "n": 1 })));
    // Another answer: the ask is answered.
    assert_eq!(
        refusal(&tap(&fixture, "3", "B")),
        (
            409,
            Some("ask-closed"),
            Some("ask 3 is already answered, as ask log line 1")
        )
    );
    // The hold's line sent again by a tap is still no consent.
    assert_eq!(hold(&fixture, "5", "A").body, json!({ "n": 2 }));
    assert_eq!(refusal(&tap(&fixture, "5", "A")).1, Some("consent"));
    // An answer to an ask main never opened, or to an option its Card lacks.
    assert_eq!(
        refusal(&tap(&fixture, "9", "A")),
        (
            404,
            Some("not-found"),
            Some("no ask 9 in effort acme-2026-12-12: main has opened 6")
        )
    );
    assert_eq!(
        refusal(&tap(&fixture, "1", "C")),
        (400, Some("invalid"), Some("ask 1 has no option C"))
    );
    assert_eq!(ask_log(&fixture).len(), 2);
    let deploy = (MAIN.to_owned(), format!("{}option A: Deploy", header(3)));
    let allow = (MAIN.to_owned(), format!("{}option A: Allow", header(5)));
    assert_eq!(
        dispatched(&fixture),
        vec![deploy.clone(), deploy.clone(), allow.clone()]
    );
    // An ANSWER message that is not the log's is no answer: `ask pending`
    // prints the log's lines only, however often a message reached main.
    let deploy_line =
        format!("ANSWER 3 · log 1 · hard-stop · option A: Deploy · {ANSWERED_TIME} · {DEVICE}");
    let allow_line =
        format!("ANSWER 5 · log 2 · consent · option A: Allow · {ANSWERED_TIME} · {DEVICE}");
    assert_eq!(pending(&fixture).out, vec![deploy_line, allow_line.clone()]);
    // Once main closes it, the ask takes no answer, not even its own again.
    close(&fixture, "3", &["--log", "1"]);
    for answer in ["A", "B"] {
        assert_eq!(
            refusal(&tap(&fixture, "3", answer)),
            (409, Some("ask-closed"), Some("ask 3 is closed"))
        );
    }
    assert_eq!(pending(&fixture).out, vec![allow_line]);
    assert_eq!(dispatched(&fixture), vec![deploy.clone(), deploy, allow]);
}

#[test]
fn several_asks_are_open_at_once_and_each_is_answered_alone() {
    let (fixture, _daemon) = started();
    let clock: &TestClock = fixture.get();
    assert_eq!(tap(&fixture, "3", "B").body, json!({ "n": 1 }));
    clock.set(ANSWERED_AT + 60_000);
    assert_eq!(words(&fixture, "6", "merged").body, json!({ "n": 2 }));
    assert_eq!(
        dispatched(&fixture),
        vec![
            (MAIN.to_owned(), format!("{}option B: Hold", header(3))),
            (MAIN.to_owned(), format!("{}merged", header(6))),
        ]
    );
    assert_eq!(
        pending(&fixture).out,
        vec![
            format!("ANSWER 3 · log 1 · hard-stop · option B: Hold · {ANSWERED_TIME} · {DEVICE}"),
            format!(
                "ANSWER 6 · log 2 · pr · own words: \"merged\" · 2025-12-12T00:41:06Z · {DEVICE}"
            ),
        ]
    );
    // Closing one leaves the other pending, and the asks still open.
    close(&fixture, "6", &["--log", "2"]);
    assert_eq!(
        pending(&fixture).out,
        vec![format!(
            "ANSWER 3 · log 1 · hard-stop · option B: Hold · {ANSWERED_TIME} · {DEVICE}"
        )]
    );
    assert_eq!(ask_view(&fixture, 1)["status"]["kind"], "open");
    assert_eq!(ask_view(&fixture, 3)["status"]["kind"], "sent");
}

#[test]
fn a_torn_whole_ask_log_line_keeps_its_number_and_the_next_answer_takes_the_next() {
    // review S1.1: an answer line torn at its newline is a whole line once
    // the next line lands after it; the next answer is numbered after it,
    // so line 2 is never two answers and the dispatch is the new one's.
    let (fixture, _daemon) = started();
    assert_eq!(tap(&fixture, "3", "B").body, json!({ "n": 1 }));
    let path = fixture
        .instance()
        .ask_log(EFFORT)
        .expect("the ask log's path");
    let torn = json!({ "type": "answer", "v": 2, "n": 2, "at": ANSWERED_AT, "ask": 1,
        "answer": { "kind": "option", "option": "A" }, "device": DEVICE });
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the ask log");
    std::io::Write::write_all(&mut file, torn.to_string().as_bytes()).expect("a torn line");

    assert_eq!(words(&fixture, "6", "merged").body, json!({ "n": 3 }));
    let numbers: Vec<Value> = ask_log(&fixture).iter().map(|l| l["n"].clone()).collect();
    assert_eq!(numbers, [json!(1), json!(2), json!(3)]);
    assert_eq!(
        dispatched(&fixture).last(),
        Some(&(MAIN.to_owned(), format!("{}merged", header(6))))
    );
}

#[test]
fn an_answer_line_torn_at_its_newline_is_dispatched_when_sent_again() {
    // review R1: the same answer sent again is the torn line the writer
    // counts; the line is finished on disk, so the read that dispatches it
    // finds it, and the ask reads answered.
    let (fixture, _daemon) = started();
    assert_eq!(tap(&fixture, "3", "B").body, json!({ "n": 1 }));
    let path = fixture
        .instance()
        .ask_log(EFFORT)
        .expect("the ask log's path");
    let torn = json!({ "type": "answer", "v": 2, "n": 2, "at": ANSWERED_AT, "ask": 1,
        "answer": { "kind": "option", "option": "A" }, "device": DEVICE });
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the ask log");
    std::io::Write::write_all(&mut file, torn.to_string().as_bytes()).expect("a torn line");

    let again = tap(&fixture, "1", "A");
    assert_eq!((again.status, &again.body), (200, &json!({ "n": 2 })));
    assert_eq!(
        dispatched(&fixture).last(),
        Some(&(MAIN.to_owned(), format!("{}option A: Keep 50", header(1))))
    );
    assert_eq!(ask_log(&fixture).len(), 2);
    assert_eq!(ask_view(&fixture, 1)["status"]["kind"], "sent");
}

#[test]
fn a_finished_effort_takes_no_answer_nor_consent_not_even_one_logged_before() {
    // review S1.5: once the PR fact is merged the effort is read-only
    let (fixture, _daemon) = started();
    assert_eq!(tap(&fixture, "3", "B").body, json!({ "n": 1 }));
    let path = fixture
        .instance()
        .pr_fact(EFFORT)
        .expect("the PR fact's path");
    let merged =
        json!({ "merged": { "at": ANSWERED_AT, "url": "https://github.com/b/acme/pull/1" } });
    std::fs::write(path, merged.to_string()).expect("the merged fact");
    let finished = Some("effort acme-2026-12-12 is Finished and takes no answer");
    assert_eq!(
        refusal(&tap(&fixture, "3", "B")),
        (409, Some("conflict"), finished)
    );
    assert_eq!(
        refusal(&tap(&fixture, "1", "A")),
        (409, Some("conflict"), finished)
    );
    assert_eq!(
        refusal(&hold(&fixture, "5", "A")),
        (409, Some("conflict"), finished)
    );
    assert_eq!(ask_log(&fixture).len(), 1);
    assert_eq!(dispatched(&fixture).len(), 1);
}

#[test]
fn an_answer_typed_in_mains_thread_closes_via_conversation() {
    // The note from lane 31: init closes an fyi it proceeded past unanswered
    // via conversation, with the text "proceeded unanswered" (OP-11: the
    // journal's lines, the command's output and the model).
    let (fixture, _daemon) = started();
    let opened = status_journal(&fixture);
    assert_eq!(opened.len(), 7, "open and six asks");
    close(
        &fixture,
        "1",
        &["--conversation", "--text", "proceeded unanswered"],
    );
    close(&fixture, "3", &["--conversation", "--option", "B"]);
    let line = |op: Value| json!({ "v": 2, "at": ANSWERED_AT, "effort": EFFORT, "writer": "main", "op": op });
    let fyi_closed = line(json!({ "verb": "ask-closed", "ask": 1,
        "answer": { "kind": "text", "text": "proceeded unanswered" },
        "via": { "kind": "conversation" } }));
    let stop_closed = line(json!({ "verb": "ask-closed", "ask": 3,
        "answer": { "kind": "option", "option": "B" },
        "via": { "kind": "conversation" } }));
    let mut journal = opened.clone();
    journal.extend([fyi_closed, stop_closed]);
    assert_eq!(status_journal(&fixture), journal);

    let fyi = ask_view(&fixture, 1);
    assert_eq!(
        fyi["status"],
        json!({ "kind": "closed", "at": ANSWERED_AT, "via": { "kind": "conversation" },
            "answer": { "kind": "text", "text": "proceeded unanswered" } })
    );
    let stop = ask_view(&fixture, 3);
    assert_eq!(stop["status"]["via"], json!({ "kind": "conversation" }));
    assert_eq!(
        stop["status"]["answer"],
        json!({ "kind": "option", "option": "B" })
    );
    // A closed ask takes no answer from the Board, and nothing is pending.
    assert_eq!(
        refusal(&tap(&fixture, "1", "A")),
        (409, Some("ask-closed"), Some("ask 1 is closed"))
    );
    assert_eq!(pending(&fixture).out, vec!["nothing pending"]);

    // Via conversation the answer itself is required: the command refuses
    // the close, and the journal keeps every byte.
    let bytes = std::fs::read(journal_path(&fixture)).expect("main's journal");
    let bare = fixture.run(&[
        "status",
        "--effort",
        EFFORT,
        "--as",
        "main",
        "ask-closed",
        "6",
        "--conversation",
    ]);
    assert_eq!(bare.code, 1, "{bare:?}");
    assert_eq!(
        bare.err,
        vec!["agent-flow status: answer: an answer via conversation is recorded with the answer"]
    );
    assert_eq!(
        std::fs::read(journal_path(&fixture)).expect("main's journal"),
        bytes
    );

    // Such a line, written by another hand, folds broken: the ask stays open
    // and the effort names the line.
    let answerless = line(json!({ "verb": "ask-closed", "ask": 6,
        "via": { "kind": "conversation" } }));
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(journal_path(&fixture))
        .expect("main's journal");
    std::io::Write::write_all(&mut file, format!("{answerless}\n").as_bytes())
        .expect("the line lands");
    journal.push(answerless);
    assert_eq!(status_journal(&fixture), journal);
    assert_eq!(ask_view(&fixture, 6)["status"], json!({ "kind": "open" }));
    let effort = fixture.http().get(&format!("/api/efforts/{EFFORT}"), &[]);
    let broken = effort.body["broken"].as_array().expect("the broken lines");
    assert_eq!(
        broken
            .iter()
            .map(|b| b["error"].as_str().unwrap_or_default())
            .collect::<Vec<_>>(),
        vec![
            "main's Status Record, line 10: answer: an answer via conversation is recorded with the answer"
        ],
        "{broken:?}"
    );
}

#[test]
fn no_answer_text_reaches_a_log_line() {
    let (fixture, daemon) = started();
    let secret_ish = "the phrase 9f3c-only-in-the-answer";
    assert_eq!(words(&fixture, "1", secret_ish).status, 200);
    assert_eq!(tap(&fixture, "3", "A").status, 200);
    daemon.wait_for("the dispatch's log line", STEP, |d| {
        d.stderr().matches("ask answer dispatched").count() == 2
    });
    let logged = daemon.stderr();
    for word in [secret_ish, "Deploy", "option A"] {
        assert!(!logged.contains(word), "{word:?} in the daemon's log");
    }
}

#[test]
fn a_secret_card_and_an_unknown_effort_or_bad_request_are_refused() {
    let (fixture, _daemon) = started();
    assert_eq!(
        refusal(&words(&fixture, "4", "sk_test_123")),
        (
            409,
            Some("conflict"),
            Some("ask 4 is a Secret Card: its value goes by its own Send secret")
        )
    );
    let none = fixture.http().post(
        "/api/efforts/none-2026-12-12/asks/1/answer",
        &WRITE,
        &json!({ "answer": { "kind": "option", "option": "A" } }).to_string(),
    );
    assert_eq!(
        refusal(&none),
        (404, Some("not-found"), Some("no effort none-2026-12-12"))
    );
    for ask in ["0", "x"] {
        let bad = tap(&fixture, ask, "A");
        assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{bad:?}");
    }
    for body in [r#"{"answer":{"kind":"vote"}}"#, r#"{"option":"A"}"#, "[]"] {
        let bad = fixture.http().post(&answer_path("1"), &WRITE, body);
        assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{body}");
    }
    let bad = fixture.http().post(
        &allow_path("2"),
        &WRITE,
        r#"{"answer":{"kind":"option","option":"A"}}"#,
    );
    assert_eq!((bad.status, bad.code()), (400, Some("invalid")), "{bad:?}");
    assert!(ask_log(&fixture).is_empty());
    assert!(dispatched(&fixture).is_empty());
}

#[test]
fn with_t3_not_answering_an_answer_is_refused_and_nothing_logged() {
    let (fixture, daemon) = started();
    fixture.t3().stop_answering();
    daemon.wait_for("the reach's silence", STEP, |d| {
        d.stderr().contains("t3 reach not answering")
    });
    assert_eq!(
        refusal(&tap(&fixture, "1", "A")),
        (
            503,
            Some("unavailable"),
            Some("T3 does not answer, so main cannot have the answer now; nothing was logged")
        )
    );
    assert!(ask_log(&fixture).is_empty());
    assert_eq!(pending(&fixture).out, vec!["nothing pending"]);
}

#[test]
fn both_routes_are_behind_the_gate_the_session_and_the_origin() {
    // API-8: 403 without the gate, 401 unsigned or expired, 403 for a wrong
    // Origin, on both routes. The `session` refusal "the device is not
    // paired" (daemon/asks.rs) is not reached here: the session check that
    // admits a request has just found and touched the device, so only a
    // revoke landing between it and the handler reaches it.
    let (fixture, _daemon) = started();
    let tap_body = json!({ "answer": { "kind": "option", "option": "A" } }).to_string();
    let hold_body = json!({ "option": "A" }).to_string();
    for (path, body) in [(answer_path("1"), &tap_body), (allow_path("2"), &hold_body)] {
        let unlisted = fixture.http().post(
            &path,
            &[WRITE[0], WRITE[1], (FORWARDED_FOR, UNLISTED_DEVICE.ip)],
            body,
        );
        assert_eq!(
            (unlisted.status, unlisted.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unserved = fixture
            .http()
            .without_header(LOGIN_HEADER)
            .post(&path, &WRITE, body);
        assert_eq!(
            (unserved.status, unserved.code()),
            (403, Some("gate")),
            "{path}"
        );
        let unsigned = fixture.http().unsigned().post(&path, &WRITE, body);
        assert_eq!(
            refusal(&unsigned),
            (
                401,
                Some("session"),
                Some("the request carries no single DPoP proof")
            ),
            "{path}"
        );
        let evil =
            fixture
                .http()
                .post(&path, &[("origin", "https://evil.example"), WRITE[1]], body);
        assert_eq!(
            refusal(&evil),
            (403, Some("origin"), Some("a write needs the page's Origin")),
            "{path}"
        );
    }
    // A session lapsed after 30 days unused, on both routes.
    let clock: &TestClock = fixture.get();
    clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    for (path, body) in [(answer_path("1"), &tap_body), (allow_path("2"), &hold_body)] {
        let lapsed = fixture.http().post(&path, &WRITE, body);
        assert_eq!(
            refusal(&lapsed),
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
}

#[test]
fn ask_pending_fails_with_one_line_without_an_effort_it_can_read() {
    // VRB-2, VRB-11: exit 1 and one stderr line.
    let fixture = Fixture::builder().with(clock::install).build();
    let unknown = fixture.run(&["ask", "pending", "--effort", "none-2026-12-12"]);
    assert_eq!(
        (unknown.code, unknown.out.len(), unknown.err),
        (
            1,
            0,
            vec!["agent-flow ask pending: no effort none-2026-12-12".to_owned()]
        )
    );
    let threadless = fixture.run(&["ask", "pending"]);
    assert_eq!(
        (threadless.code, threadless.err),
        (
            1,
            vec![
                "agent-flow ask pending: give --effort, or run it from main's T3 thread (T3CODE_THREAD_ID is not set)"
                    .to_owned()
            ]
        )
    );
    let bad = fixture.run(&["ask", "pending", "--effort", "NOT AN ID"]);
    assert_eq!((bad.code, bad.err.len()), (2, 1), "{bad:?}");
}
