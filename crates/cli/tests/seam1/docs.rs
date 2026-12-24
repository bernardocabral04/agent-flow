//! The docs and their drift guard (VRB-9, VRB-15, OP-9, OP-11). `agent-flow
//! docs` is built from the clap tree and the schemas; these cases hold it to
//! the tree the binary registers (walked from `Verb::command()` by the hidden
//! probe), so a verb, a `StatusVerb` op or a `RoomVerb` subcommand with no
//! section fails here. Ported from matt-board's `02-docs` where the case still
//! holds.

use std::collections::BTreeSet;

use crate::fixture::{BINARY, Fixture, Outcome};
use crate::skeleton::{VERBS, command_tree, shown_paths};

/// Every op of `StatusVerb`, as the spec's "Status Record ops" names them
/// (OP-11). `open` is its own verb. A new op joins this list and the tree.
const SPEC_STATUS_VERBS: &[&str] = &[
    "main-thread",
    "group",
    "ticket",
    "delegate",
    "state",
    "attach",
    "detach",
    "next",
    "ask-open",
    "ask-closed",
    "pr-open",
    "documents",
    "drill",
];

/// Every subcommand of `RoomVerb` (VRB-15: `room` keeps its own table).
const SPEC_ROOM_VERBS: &[&str] = &["create", "patch", "pending"];

/// The ops main writes, and those an Orch writes (`STATUS_WRITERS`, OP-4).
const MAIN_OPS: &[&str] = &[
    "main-thread",
    "ticket",
    "delegate",
    "state",
    "attach",
    "detach",
    "next",
    "ask-open",
    "ask-closed",
    "pr-open",
    "documents",
    "drill",
];
const ORCH_OPS: &[&str] = &[
    "group",
    "ticket",
    "state",
    "attach",
    "detach",
    "next",
    "documents",
    "drill",
];

/// The views `agent-flow docs <role>` takes.
const VIEWS: &[&str] = &["main", "orch", "room"];

fn docs(fixture: &Fixture, view: Option<&str>) -> Vec<String> {
    let mut args = vec!["docs"];
    args.extend(view);
    let outcome = fixture.run(&args);
    assert_eq!(
        (outcome.code, &outcome.err),
        (0, &Vec::<String>::new()),
        "agent-flow {args:?}"
    );
    assert!(!outcome.out.is_empty());
    outcome.out
}

/// The `### ` headings, without the marks.
fn sections(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix("### "))
        .map(str::to_owned)
        .collect()
}

/// The lines of one `### <name>` section, up to the next heading.
fn section<'a>(lines: &'a [String], name: &str) -> &'a [String] {
    let heading = format!("### {name}");
    let start = lines
        .iter()
        .position(|line| *line == heading)
        .unwrap_or_else(|| panic!("no section {heading}"));
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.starts_with("#"))
        .map_or(lines.len(), |n| start + 1 + n);
    &lines[start..end]
}

#[test]
fn every_command_of_the_tree_has_its_docs_section() {
    // from test/seam1/02-docs.test.ts ("every registered verb has a top-level grammar, or is status or room with their own tables")
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    let headings: BTreeSet<String> = sections(&full).into_iter().collect();
    let paths = shown_paths(&fixture);
    let missing: Vec<&String> = paths.iter().filter(|p| !headings.contains(*p)).collect();
    assert_eq!(
        missing,
        Vec::<&String>::new(),
        "commands with no docs section"
    );
    // Every verb is there, and no hidden one (VRB-1).
    for verb in VERBS {
        assert!(headings.contains(*verb), "### {verb}");
    }
    assert!(!full.iter().any(|line| line.contains("test-probe")));
}

#[test]
fn the_status_and_room_tables_are_the_spec_s_and_each_op_has_its_section() {
    let fixture = Fixture::new();
    let ops: Vec<String> = command_tree(&fixture)
        .into_iter()
        .filter_map(|c| c.path.strip_prefix("status ").map(str::to_owned))
        .collect();
    assert_eq!(ops, SPEC_STATUS_VERBS);
    let room: Vec<String> = command_tree(&fixture)
        .into_iter()
        .filter_map(|c| c.path.strip_prefix("room ").map(str::to_owned))
        .collect();
    assert_eq!(room, SPEC_ROOM_VERBS);
    let full = docs(&fixture, None);
    for op in SPEC_STATUS_VERBS {
        let lines = section(&full, &format!("status {op}"));
        for field in [
            "usage: agent-flow status --effort <EFFORT> --as <WRITER> ",
            "who: ",
            "example: agent-flow status --effort ",
        ] {
            assert!(
                lines.iter().any(|line| line.starts_with(field)),
                "status {op} has `{field}`: {lines:?}"
            );
        }
        assert!(
            lines.iter().any(|line| line == "fields:"),
            "status {op}: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.starts_with("writes: {\"v\":")),
            "status {op}: {lines:?}"
        );
    }
}

#[test]
fn each_section_shows_its_usage_and_every_example_is_a_command_the_shell_runs() {
    // from test/seam1/02-docs.test.ts ("every verb in the grammar table is documented, with its usage and an example from that table")
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    let paths = shown_paths(&fixture);
    for path in &paths {
        let lines = section(&full, path);
        // The usage names each word of the path, in order, each command's
        // arguments after its own word (`status --effort … ticket <PATH>`).
        let usage = lines
            .iter()
            .find_map(|l| l.strip_prefix("usage: agent-flow "))
            .unwrap_or_else(|| panic!("### {path} has its usage: {lines:?}"));
        let mut rest = usage.split(' ');
        for word in path.split(' ') {
            assert!(rest.any(|w| w == word), "### {path}: usage {usage}");
        }
        // A command no other command extends is run as it is: it has an example.
        let leaf = !paths.iter().any(|p| p.starts_with(&format!("{path} ")));
        if leaf {
            assert!(
                lines.iter().any(|l| l.starts_with(&format!(
                    "example: agent-flow {}",
                    path.split(' ').next().unwrap_or_default()
                ))),
                "### {path} has an example: {lines:?}"
            );
        }
    }
    // Each printed example, run as printed through a shell (its here-document
    // included), parses: the docs print a line the command accepts.
    let mut examples = 0;
    let mut lines = full.iter();
    while let Some(line) = lines.next() {
        let Some(example) = line.strip_prefix("example: agent-flow ") else {
            continue;
        };
        let mut script = format!("exec \"$AGENT_FLOW_BIN\" test-probe parse -- {example}");
        if let Some((_, tag)) = example.rsplit_once("<<'") {
            let tag = tag.trim_end_matches('\'');
            for body in lines.by_ref() {
                script.push('\n');
                script.push_str(body);
                if body == tag {
                    break;
                }
            }
        }
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&script)
            .env_clear()
            .envs(fixture.env())
            .env("AGENT_FLOW_BIN", BINARY)
            .current_dir(fixture.home())
            .output()
            .expect("the shell runs");
        let outcome = Outcome::of(&output);
        assert_eq!(
            (outcome.code, outcome.err),
            (0, vec![]),
            "example: agent-flow {example}"
        );
        examples += 1;
    }
    assert!(examples >= paths.len() / 2, "{examples} examples");
}

#[test]
fn the_docs_print_every_vocabulary_from_the_schema() {
    // from test/seam1/02-docs.test.ts ("prints every vocabulary exactly as the validators hold it")
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    for line in [
        "decision ticket states: open, claimed, resolved, dropped",
        "build ticket states: open, working, blocked, ready, accepted, merged, cancelled, superseded",
        "agent roles: room, helper, orch, lane, reviewer",
        "ask kinds: fyi, hard-stop, consent, secret, pr",
        "ticket sizes: S, M, L",
        "harnesses: claude-t3, codex-t3",
        "providers: anthropic, openai",
        "ticket types: research, build, domain, technical, experience",
        "project mark kinds: image, lucide, emoji, monogram, folder",
        "project icon colours: gray, red, orange, amber, yellow, lime, green, emerald, teal, cyan, sky, blue, indigo, violet, purple, fuchsia, pink, rose",
        "machine kinds: server, cloud, linux, desktop, laptop, mac-mini, mac-studio",
        "tickets: 04 or decision:04 for a decision ticket, B6 or build:06 for a build ticket",
    ] {
        assert!(full.iter().any(|l| l == line), "{line}");
    }
    // The command stamps the time and the address (OP-7).
    assert!(full.iter().any(|l| l.contains("never pass a time")));
}

#[test]
fn each_view_prints_and_its_sections_are_the_full_docs_own() {
    // from test/seam1/02-docs.test.ts ("bare docs prints every section either view prints")
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    let headings: BTreeSet<String> = sections(&full).into_iter().collect();
    for view in VIEWS {
        let lines = docs(&fixture, Some(view));
        assert!(lines[0].contains(&format!("{view} view")), "{:?}", lines[0]);
        for heading in sections(&lines) {
            assert!(headings.contains(&heading), "docs {view}: ### {heading}");
        }
        // A view prints no `writes:` line.
        assert!(
            !lines.iter().any(|l| l.starts_with("writes: ")),
            "docs {view}"
        );
    }
}

#[test]
fn each_view_holds_the_ops_and_verbs_its_role_uses() {
    let fixture = Fixture::new();
    let main = sections(&docs(&fixture, Some("main")));
    let orch = sections(&docs(&fixture, Some("orch")));
    let room = sections(&docs(&fixture, Some("room")));
    let status = |view: &[String]| -> Vec<String> {
        view.iter()
            .filter_map(|h| h.strip_prefix("status ").map(str::to_owned))
            .collect()
    };
    assert_eq!(status(&main), MAIN_OPS);
    assert_eq!(status(&orch), ORCH_OPS);
    assert_eq!(status(&room), Vec::<String>::new());
    for verb in [
        "open",
        "ask pending",
        "secret take",
        "drill",
        "show",
        "eta",
        "whoami",
        "check",
        "start",
    ] {
        assert!(main.iter().any(|h| h == verb), "main view: {verb}");
    }
    for verb in ["drill", "whoami"] {
        assert!(orch.iter().any(|h| h == verb), "orch view: {verb}");
    }
    for verb in ["room create", "room patch", "room pending", "whoami"] {
        assert!(room.iter().any(|h| h == verb), "room view: {verb}");
    }
    assert!(!orch.iter().any(|h| h == "open" || h.starts_with("room")));
    assert!(!room.iter().any(|h| h == "open" || h == "drill"));
}

#[test]
fn the_ticket_state_attach_and_ask_sections_document_their_flags() {
    // from test/seam1/02-docs.test.ts ("the ticket verb documents size and stage, and state documents SHA, resolution and note")
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    let has = |name: &str, flags: &[&str]| {
        let lines = section(&full, name).join("\n");
        for flag in flags {
            assert!(lines.contains(flag), "### {name} documents {flag}");
        }
    };
    has(
        "status ticket",
        &[
            "--size",
            "--stage",
            "--group",
            "--pin-provider",
            "--pin-model",
            "**Owns:**",
        ],
    );
    has(
        "status state",
        &[
            "--sha",
            "--adr",
            "--terms-only",
            "--research",
            "--note",
            "--waits-on",
            "--other-provider-unavailable",
        ],
    );
    has(
        "status attach",
        &[
            "--thread",
            "--agent-id",
            "--provider",
            "--model",
            "--harness",
            "--brief",
            "--worktree",
            "--branch",
            "--base",
        ],
    );
    has("status ask-open", &["--ticket", "stdin: ", "consent"]);
    has(
        "status ask-closed",
        &["--log", "--conversation", "--option", "--text"],
    );
    has("status drill", &["stdin: ", "rows"]);
    has("room patch", &["stdin", "--file", "null deletes a key"]);
    has("secret take", &["--to"]);
}

#[test]
fn the_open_section_prints_the_stamped_project_from_its_schema() {
    // Ticket 23 (VRB-9, OP-1): `open`'s new optional field prints from the
    // op's schema, and the example's line carries it.
    let fixture = Fixture::new();
    let full = docs(&fixture, None);
    let open = section(&full, "open");
    let field = open
        .iter()
        .find(|line| line.trim_start().starts_with("project "))
        .unwrap_or_else(|| panic!("no project field: {open:?}"));
    assert!(
        field.contains(
            "{ id, title } | null, optional — The T3 project main's thread belonged to at open"
        ),
        "{field}"
    );
    let writes = open
        .iter()
        .find(|line| line.starts_with("writes: "))
        .expect("the example's line");
    assert!(writes.contains(r#""project":{"id":"#), "{writes}");
}

#[test]
fn an_unknown_view_is_refused_with_one_line_and_exit_2() {
    // from test/seam1/02-docs.test.ts ("a wrong view and two arguments are refused with the same line")
    let fixture = Fixture::new();
    let outcome = fixture.run(&["docs", "lane"]);
    assert_eq!(outcome.code, 2);
    assert_eq!(outcome.out, Vec::<String>::new());
    assert_eq!(
        outcome.err,
        vec!["agent-flow docs: invalid value \"lane\" for [ROLE]".to_owned()]
    );
}
