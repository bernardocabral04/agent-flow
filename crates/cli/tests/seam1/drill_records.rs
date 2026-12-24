//! The drill record through the binary (ticket 53; ADR 0016, 0019, 0021;
//! OP-11): `agent-flow status … drill <code>` with its rows on stdin as a
//! quoted here-document, the journal line it writes, every refusal in one
//! line with every journal unchanged, an Orch's own drill records, and the
//! records the drill then reads back (its RECORD block compared with the
//! writer's last one).
//!
//! Ported from matt-board's `test/seam1/39-drill-records.test.ts` ("the
//! drill record"), the rows moved from `--rows '<json>'` onto stdin (spec
//! "The drill verb's two bugs"). Not ported: the lane cap (retired, ADR
//! 0033), and `ticket`'s owned files, `attach`'s address, one ask per hard
//! stop and `--waits-on` (ticket 45's `status_record.rs`). New: an Orch
//! writes its own drill records (`STATUS_WRITERS`), where matt-board's were
//! main's only.

use agent_flow_schema::version::CURRENT_VERSION;
use serde_json::{Value, json};

use crate::drill::{EFFORT, World};
use crate::fixture::Outcome;

/// `agent-flow status --effort <effort> --as <writer> drill <args…>`, with
/// `rows` on stdin when given.
fn drill_record(w: &World, writer: &str, args: &[&str], rows: Option<&str>) -> Outcome {
    let mut argv = vec!["status", "--effort", EFFORT, "--as", writer, "drill"];
    argv.extend_from_slice(args);
    let mut command = w.fixture.command(&argv);
    if let Some(rows) = rows {
        command.write_stdin(rows.to_owned());
    }
    Outcome::of(&command.output().expect("the binary runs"))
}

/// A write that must land: exit 0 and its one line.
fn landed(w: &World, writer: &str, args: &[&str], rows: Option<&str>) -> String {
    let out = drill_record(w, writer, args, rows);
    assert_eq!(
        (out.code, out.err.as_slice()),
        (0, &[][..]),
        "{args:?}: {out:?}"
    );
    assert_eq!(out.out.len(), 1, "{out:?}");
    out.out[0].clone()
}

/// The lines of `writer`'s journal, parsed.
fn journal(w: &World, writer: &str) -> Vec<Value> {
    let instance = w.fixture.instance();
    let path = match writer.strip_prefix("orch:") {
        Some(name) => instance.orch_status_journal(EFFORT, name),
        None => instance.status_journal(EFFORT),
    }
    .expect("a journal path");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a journal line"))
        .collect()
}

/// Main's journal's last line.
fn last_line(w: &World) -> Value {
    journal(w, "main").pop().expect("a line")
}

#[test]
fn code_0_with_no_rows_is_confirmed_and_journalled() {
    // from test/seam1/39-drill-records.test.ts ("code 0 with no rows,
    // confirmed, and its journal line").
    let w = World::quiet();
    w.advance(1000);
    let at = w.clock().now();
    assert_eq!(landed(&w, "main", &["0"], None), "recorded drill 0");
    assert_eq!(
        last_line(&w),
        json!({ "v": CURRENT_VERSION, "at": at, "effort": EFFORT, "writer": "main",
                "op": { "verb": "drill", "code": 0, "rows": [] } })
    );
}

#[test]
fn code_1_rows_are_journalled_with_their_subjects_stored_canonically() {
    // from test/seam1/39-drill-records.test.ts ("code 1 with rows: subjects
    // stored canonically, the journal's bytes as written"); `TICK-MISSING`
    // is retired (DRL-4), so main's row is `PARKED`.
    let w = World::quiet();
    w.advance(1000);
    let at = w.clock().now();
    let typed = json!([
        { "subject": "B1", "diagnosis": "STALLED", "rung": 1, "reason": "nothing running and nothing said" },
        { "subject": "decision:05", "diagnosis": "OFFLINE", "rung": 2, "reason": "room not listed" },
        { "subject": "build:02", "diagnosis": "STRAYED", "rung": 1,
          "strays": ["web/src/x.ts", "app/[id]/page.tsx"], "reason": "stray" },
        { "subject": "06", "diagnosis": "UNKNOWN", "reason": "the thread cannot be read" },
        { "subject": "orch:alpha", "diagnosis": "AWAITING-MAIN", "reason": "its last message opens QUESTION" },
        { "subject": "reviewer:B4", "diagnosis": "LINGERING", "reason": "its ticket merged" },
        { "subject": "main", "diagnosis": "PARKED", "reason": "nothing is moving" }
    ]);
    assert_eq!(
        landed(&w, "main", &["1"], Some(&typed.to_string())),
        "recorded drill 1"
    );
    let mut stored = typed.clone();
    stored[0]["subject"] = json!("build:01");
    stored[3]["subject"] = json!("decision:06");
    stored[5]["subject"] = json!("reviewer:build:04");
    assert_eq!(
        last_line(&w),
        json!({ "v": CURRENT_VERSION, "at": at, "effort": EFFORT, "writer": "main",
                "op": { "verb": "drill", "code": 1, "rows": stored } })
    );
}

#[test]
fn code_2_takes_unknown_rows_only() {
    // from test/seam1/39-drill-records.test.ts ("code 2 with UNKNOWN rows only").
    let w = World::quiet();
    let rows = json!([{ "subject": "B3", "diagnosis": "UNKNOWN", "reason": "git failed" }]);
    assert_eq!(
        landed(&w, "main", &["2"], Some(&rows.to_string())),
        "recorded drill 2"
    );
}

#[test]
fn each_refusal_is_one_line_and_leaves_the_journal_unchanged() {
    // from test/seam1/39-drill-records.test.ts ("refused: …", "refused: a
    // row whose diagnosis … asks for nothing", "more than 200 rows is
    // refused; 200 is taken"). Each row's words are the schema's; the
    // case pins the part that names the fault.
    let w = World::quiet();
    let row = |subject: &str, diagnosis: &str| json!({ "subject": subject, "diagnosis": diagnosis, "reason": "x" });
    let many = |n: u32| {
        Value::Array(
            (0..n)
                .map(|i| row(&format!("B{}", i + 20), "STALLED"))
                .collect(),
        )
        .to_string()
    };
    let cases: Vec<(&str, Option<String>, &str)> = vec![
        ("1", Some("[{".to_owned()), "the rows on stdin: "),
        ("1", Some(r#"{"subject":"B1"}"#.to_owned()), "the rows on stdin: "),
        (
            "1",
            Some(json!([{ "subject": "B1", "diagnosis": "STALLED" }]).to_string()),
            "reason",
        ),
        (
            "1",
            Some(
                json!([{ "subject": "B1", "diagnosis": "STALLED", "reason": "x", "since": 1 }])
                    .to_string(),
            ),
            "since",
        ),
        (
            "1",
            Some(json!([row("B1", "AT-BARRIER")]).to_string()),
            "the rows on stdin: ",
        ),
        (
            "1",
            Some(json!([row("lane-1", "STALLED")]).to_string()),
            "a ticket is one of 04, B6, decision:04 or build:06",
        ),
        (
            "1",
            Some(json!([row("B1", "STALLED"), row("build:01", "QUIET")]).to_string()),
            "subject B1 is listed twice",
        ),
        (
            "1",
            Some(
                json!([{ "subject": "B1", "diagnosis": "AWAITING-MAIN", "rung": 1, "reason": "x" }])
                    .to_string(),
            ),
            "AWAITING-MAIN is never on the recovery ladder: it takes no rung",
        ),
        (
            "1",
            Some(
                json!([{ "subject": "B1", "diagnosis": "STALLED", "rung": 4, "reason": "x" }])
                    .to_string(),
            ),
            "the rows on stdin: ",
        ),
        (
            "1",
            Some(json!([row("B1", "TICK-MISSING")]).to_string()),
            "TICK-MISSING is retired: no drill emits it",
        ),
        (
            "1",
            Some("[]".to_owned()),
            "drill 1 lists at least one row that asks main for an action, other than UNKNOWN",
        ),
        (
            "1",
            Some(json!([row("B1", "UNKNOWN")]).to_string()),
            "drill 1 lists at least one row that asks main for an action, other than UNKNOWN",
        ),
        (
            "2",
            Some("[]".to_owned()),
            "drill 2 lists at least one row, and only UNKNOWN rows",
        ),
        (
            "2",
            Some(json!([row("B1", "UNKNOWN"), row("B2", "STALLED")]).to_string()),
            "drill 2 lists at least one row, and only UNKNOWN rows",
        ),
        ("1", None, "the rows: nothing on stdin"),
        ("1", Some(many(201)), "a drill record lists at most 200 rows, not 201"),
    ];
    let mut cases = cases;
    for diagnosis in ["OK", "STARTING", "QUEUED", "REQUIRES-ATTENTION"] {
        cases.push((
            "1",
            Some(json!([row("B1", diagnosis)]).to_string()),
            match diagnosis {
                "OK" => "OK asks main for nothing: a drill record never lists it",
                "STARTING" => "STARTING asks main for nothing: a drill record never lists it",
                "QUEUED" => "QUEUED asks main for nothing: a drill record never lists it",
                _ => "REQUIRES-ATTENTION asks main for nothing: a drill record never lists it",
            },
        ));
    }
    let before = journal(&w, "main");
    for (code, rows, said) in &cases {
        let out = drill_record(&w, "main", &[code], rows.as_deref());
        assert_eq!(out.code, 1, "{code} {rows:?}: {out:?}");
        assert_eq!(out.out, Vec::<String>::new());
        assert_eq!(out.err.len(), 1, "{out:?}");
        assert!(
            out.err[0].starts_with("agent-flow status: ") && out.err[0].contains(said),
            "{code} {rows:?}: {:?} does not say {said:?}",
            out.err[0]
        );
        assert_eq!(journal(&w, "main"), before, "{code} {rows:?}");
    }
    // A code outside 0, 1 and 2 is a usage error.
    let three = drill_record(&w, "main", &["3"], None);
    assert_eq!(three.code, 2, "{three:?}");
    assert_eq!(three.err.len(), 1);
    // 200 rows are taken.
    assert_eq!(
        landed(&w, "main", &["1"], Some(&many(200))),
        "recorded drill 1"
    );
}

#[test]
fn every_drill_record_is_kept_in_order_and_the_drill_reads_the_latest() {
    // from test/seam1/39-drill-records.test.ts ("the docs' examples run as
    // printed, and every drill record is kept, in order"): the docs'
    // `status drill` example, run as printed through a shell, lands; the
    // drill compares its result with the latest record only.
    let w = World::quiet();
    w.build(3, &["src/three.rs"], &[]);
    let docs = w.fixture.run(&["docs", "main"]);
    assert_eq!(docs.code, 0, "{docs:?}");
    let heading = docs
        .out
        .iter()
        .position(|l| l == "### status drill")
        .expect("the docs' status drill section");
    // The example is the command line, then its here-document's two lines.
    let at = heading
        + docs.out[heading..]
            .iter()
            .position(|l| l.starts_with("example: "))
            .expect("its example");
    let script = format!(
        "{}\n{}\n{}\n",
        &docs.out[at]["example: ".len()..],
        docs.out[at + 1],
        docs.out[at + 2]
    )
    .replace("acme-2026-12-12", EFFORT);
    let ran = w.shell(&script);
    assert_eq!(
        (ran.code, ran.err.as_slice()),
        (0, &[][..]),
        "{script}: {ran:?}"
    );

    // B3 dispatchable is not what the docs' example recorded: the drill prints its block.
    let first = w.drill();
    assert!(first.record.is_some());
    assert_eq!(w.record(&first).out, ["recorded drill 1"]);
    assert_eq!(w.drill().record, None);
    // An older record that differs changes nothing: only the latest is read.
    let codes: Vec<(u64, usize)> = journal(&w, "main")
        .iter()
        .filter(|l| l["op"]["verb"] == "drill")
        .map(|l| {
            (
                l["op"]["code"].as_u64().expect("a code"),
                l["op"]["rows"].as_array().expect("rows").len(),
            )
        })
        .collect();
    assert_eq!(codes, [(1, 1), (1, 1)]);
}

#[test]
fn an_orch_writes_its_own_drill_records_and_main_does_not_read_them_as_its_own() {
    // New in agent-flow (`STATUS_WRITERS`: `drill` is main's and each
    // Orch's): an Orch's record lands in its own journal, and main's drill
    // still compares with main's last record.
    let w = World::quiet();
    w.write("orch:alpha", json!({ "verb": "group", "title": "Alpha" }));
    w.build(3, &["src/three.rs"], &[]);
    let r = w.drill();
    let rows = r.record.as_ref().expect("a RECORD block")[1].clone();
    assert_eq!(
        landed(&w, "orch:alpha", &["1"], Some(&rows)),
        "recorded drill 1"
    );
    let orch = journal(&w, "orch:alpha");
    assert_eq!(orch.last().expect("a line")["op"]["verb"], "drill");
    assert!(w.drill().record.is_some(), "main's own last record is none");
}
