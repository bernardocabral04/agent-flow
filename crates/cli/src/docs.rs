//! The agent docs, `agent-flow docs [role]` (VRB-9, OP-9; ADR 0037, 0038).
//! Built from the clap tree of `Verb` and from the schemas: every section,
//! usage and argument comes from the tree, every field from its type's
//! `JsonSchema`, every vocabulary from its enum. Every example is parsed with
//! `try_parse_from`, its stdin read as the verb reads it, and a write
//! validated as the store validates it, before anything prints; one that
//! does not hold fails the docs with one line. So the docs cannot drift from
//! what the command accepts, and the skills point here instead of restating
//! the schema.
//!
//! The bare docs print every section. A role's view prints only the sections
//! that role uses, with no `writes:` lines: main and an Orch their Status
//! Record ops (by `STATUS_WRITERS`), a room its Record.

use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::journal::{RecordAddress, journal_line};
use agent_flow_schema::room_record::{
    CardPatch, PATCH_RULES, PrototypePatch, RoomCreateOp, RoomOp, RoomPatch, RoomPatchOp,
    RoomWrite, check_room_write,
};
use agent_flow_schema::status_record::{
    AskCard, AskClosedOp, AskOpenOp, AttachOp, DelegateOp, DetachOp, DocumentsOp, DrillOp,
    DrillRequestRow, GroupOp, MainThreadOp, NextOp, OpenOp, OpenProject, PrOpenOp, StateOp,
    StatusOp, StatusOpVerb, StatusRequestOp, StatusWrite, StatusWriter, TicketOp,
    check_status_write, status_writers,
};
use agent_flow_schema::version::CURRENT_VERSION;
use agent_flow_schema::vocab::{
    AgentRole, AskKind, CardStatus, Diagnosis, DrillCode, EffortId, EnvironmentId, EpochMs,
    Harness, MachineKind, ProjectIconColor, ProjectMarkKind, PrototypeBranch, Provider, RoomKind,
    RoomStatus, RoomType, Rung, Size, ThreadAuthor, TicketId, TicketKind, TicketState, TicketType,
    Writer, parse_ticket,
};
use clap::{Arg, Command, CommandFactory, FromArgMatches};
use serde_json::Value;
use strum::VariantArray;

use crate::Cli;
use crate::verbs;

/// A role's view of the docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum View {
    /// Main: the effort, its Status Record, its asks, the drill.
    Main,
    /// An Orch: its Status Record and the drill of its Group.
    Orch,
    /// A room: its own Record.
    Room,
}

impl View {
    fn word(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Orch => "orch",
            Self::Room => "room",
        }
    }

    /// The writer a view's Status Record examples write as, and whose ops it prints.
    fn status_writer(self) -> Option<(StatusWriter, &'static str)> {
        match self {
            Self::Main => Some((StatusWriter::Main, "main")),
            Self::Orch => Some((StatusWriter::Orch, EX_ORCH_WRITER)),
            Self::Room => None,
        }
    }

    /// The sections the view prints, by command path; a Status Record op is
    /// in when the view's writer may write it (OP-4).
    fn sections(self) -> &'static [&'static str] {
        match self {
            Self::Main => &[
                "open",
                "status",
                "ask",
                "ask pending",
                "secret",
                "secret take",
                "drill",
                "show",
                "eta",
                "whoami",
                "check",
                "cutover",
                "start",
            ],
            Self::Orch => &["status", "drill", "show", "eta", "whoami"],
            Self::Room => &[
                "room",
                "room create",
                "room patch",
                "room pending",
                "whoami",
            ],
        }
    }
}

// ---------------------------------------------------------------------------
// Example values

const EX_AT: u64 = 1_790_755_200_000;
const EX_EFFORT: &str = "acme-2026-12-12";
const EX_ENVIRONMENT: &str = "box";
const EX_ORCH_WRITER: &str = "orch:Orch-Build-A";
const EX_MAIN_THREAD: &str = "1e45c16f-e91a-4803-8455-21ee850e71f4";
const EX_CLAUDE_SESSION: &str = "9f998988-34c7-4a67-a897-5ad68572aec3";
const EX_ROOM_THREAD: &str = "4f8ebb7d-fbcf-4d67-ae7a-d3cf195b5298";
const EX_PROJECT: &str = "7c1b9e2a-5d3f-4a8e-9b6c-2f0e1d4a3b5c";
const EX_PROJECT_TITLE: &str = "Work / Acme";

/// One Status Record op's example: who writes it, the words after `status
/// --effort <effort> --as <writer>`, and its stdin (OP-9).
#[derive(Debug, Clone, Copy)]
pub struct StatusExample {
    /// The op.
    pub verb: StatusOpVerb,
    /// Who writes it in the bare docs; a view writes as its own role.
    pub writer: &'static str,
    /// The op's words, as a shell takes them.
    pub args: &'static str,
    /// The JSON it reads on stdin.
    pub stdin: Option<&'static str>,
}

/// One example per op an agent types, in `StatusVerb`'s order (OP-9). Each
/// is parsed as a command line and validated as a `StatusWrite` before the
/// docs print it.
pub const STATUS_EXAMPLES: [StatusExample; 13] = [
    StatusExample {
        verb: StatusOpVerb::MainThread,
        writer: "main",
        args: "main-thread 1e45c16f-e91a-4803-8455-21ee850e71f4",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Group,
        writer: EX_ORCH_WRITER,
        args: "group \"Build A: the backend spine\"",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Ticket,
        writer: "main",
        args: "ticket /home/you/Projects/acme/.scratch/acme/issues/06-send-pipeline.md --size L --stage backend --pin-provider openai --pin-model gpt-6.2-sol",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Delegate,
        writer: "main",
        args: "delegate B6 Orch-Build-A",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::State,
        writer: EX_ORCH_WRITER,
        args: "state B6 accepted --sha 3f78685 --note \"lands after review round 2\"",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Attach,
        writer: EX_ORCH_WRITER,
        args: "attach Lane-06-Send-pipeline lane B6 --thread 0c3d6a52-8d0e-4f43-9f61-6a1b0d7e5c21 --provider anthropic --model claude-opus-5-5 --harness claude-t3 --brief /home/you/Projects/acme/.scratch/acme/LANE-06-BRIEF.md --worktree /home/you/Projects/acme/.worktrees/06 --branch feat/06 --base feat/acme",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Detach,
        writer: EX_ORCH_WRITER,
        args: "detach Lane-06-Send-pipeline",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Next,
        writer: "main",
        args: "next \"waiting on room 04, then the spec\"",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::AskOpen,
        writer: "main",
        args: "ask-open consent --ticket B6",
        stdin: Some(
            r#"{"title":"Drop the old sessions table?","body":"B6's migration deletes `sessions`; nothing reads it since B4.","options":[{"letter":"A","text":"Drop it"},{"letter":"B","text":"Keep it one more release"}],"recommendation":{"option":"A","text":"Drop it","why":"Nothing has read it since B4, and it holds expired tokens."},"consent":"A"}"#,
        ),
    },
    StatusExample {
        verb: StatusOpVerb::AskClosed,
        writer: "main",
        args: "ask-closed 3 --log 5",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::PrOpen,
        writer: "main",
        args: "pr-open https://github.com/you/acme/pull/12",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Documents,
        writer: "main",
        args: "documents /home/you/Projects/acme/CONTEXT.md /home/you/Projects/acme/.scratch/acme/spec.md",
        stdin: None,
    },
    StatusExample {
        verb: StatusOpVerb::Drill,
        writer: "main",
        args: "drill 1",
        stdin: Some(
            r#"[{"subject":"B6","diagnosis":"OFFLINE","rung":2,"reason":"the lane's thread failed and nothing ran since; it isn't coming back"}]"#,
        ),
    },
];

/// A room subcommand's example: its words after `agent-flow`, and its stdin.
#[derive(Debug, Clone, Copy)]
pub struct RoomExample {
    /// The subcommand.
    pub sub: &'static str,
    /// The command line, as a shell takes it.
    pub args: &'static str,
    /// The JSON it reads on stdin.
    pub stdin: Option<&'static str>,
}

/// One example per `RoomVerb` subcommand.
pub const ROOM_EXAMPLES: [RoomExample; 3] = [
    RoomExample {
        sub: "create",
        args: "room --effort acme-2026-12-12 --room 04 create --name Room-04-Layout --kind grilling --type experience --resolved /home/you/Projects/acme/.scratch/acme/ROOM-04-RESOLVED.md --provider anthropic --model claude-opus-5-5",
        stdin: None,
    },
    RoomExample {
        sub: "patch",
        args: "room --effort acme-2026-12-12 --room 04 patch",
        stdin: Some(
            r#"{"status":"waiting","cards":[{"id":"1.1","round":1,"title":"Where does the Sidebar fold?","body":"Inside a room the Prototype needs the width.","options":[{"letter":"A","text":"Fold to a 60 px strip"},{"letter":"B","text":"Hide it"}],"recommendation":{"option":"A","text":"Fold to a strip","why":"Efforts stay one click away."},"durable":true}]}"#,
        ),
    },
    RoomExample {
        sub: "pending",
        args: "room --effort acme-2026-12-12 --room 04 pending",
        stdin: None,
    },
];

/// The example a verb's file declares, by the verb's name (VRB-16).
fn verb_example(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "daemon" => verbs::daemon::EXAMPLE,
        "open" => verbs::open::EXAMPLE,
        "status" => verbs::status::EXAMPLE,
        "room" => verbs::room::EXAMPLE,
        "ask" => verbs::ask::EXAMPLE,
        "secret" => verbs::secret::EXAMPLE,
        "drill" => verbs::drill::EXAMPLE,
        "show" => verbs::show::EXAMPLE,
        "eta" => verbs::eta::EXAMPLE,
        "docs" => verbs::docs::EXAMPLE,
        "whoami" => verbs::whoami::EXAMPLE,
        "harness" => verbs::harness::EXAMPLE,
        "pair" => verbs::pair::EXAMPLE,
        "check" => verbs::check::EXAMPLE,
        "start" => verbs::start::EXAMPLE,
        "cutover" => verbs::cutover::EXAMPLE,
        "pushover" => verbs::pushover::EXAMPLE,
        _ => return None,
    })
}

/// Lines a section prints under its summary, by command path.
fn notes(path: &str) -> &'static [&'static str] {
    match path {
        "status" => &[
            "Main and each Orch keep a Status Record. Name the effort with --effort and yourself with --as (main, or orch:<your name>); the command checks you against the Record. A room never writes one; lanes, Reviewers and helpers write nothing (whoever receives their READY records it).",
        ],
        "status ticket" => &[
            "Every build ticket's header carries its **Owns:** lines, from the ownership map, one entry per line: `**Owns:** <path>` for a file, `**Owns:** <dir>/` for a directory. Recording the ticket again replaces the list. A build ticket without them is never dispatchable.",
        ],
        "status state" => &[
            "--waits-on is for blocked only: when main answers a lane's BLOCKED by opening a room, it records the room's ticket first, then the lane's ticket blocked again, naming it. The ticket's next state write drops it.",
        ],
        "status ask-open" => &[
            "It prints the ask's number, its place among main's ask-open writes: the notebook's `ASK: <kind> <ask id> <ticket | ->` line takes it. Several asks may be open at once.",
        ],
        "status ask-closed" => &[
            "Give how the answer came: --log <n>, the ask log line `ask pending` showed, or --conversation with the answer itself (--option or --text).",
        ],
        "room" => &[
            "A room writes only its own Record, through this command: create it as your first act on every launch and re-launch, then patch it. The command stamps your thread's address and checks you are the Record's room. Card text (title, body, options, recommendation, why, thread) is Markdown. Record an answer typed in your conversation as via conversation.",
        ],
        "room pending" => &[
            "Run it on every launch and re-launch and on every Send or `PENDING NN` message: what it prints is what you apply, never the message's text.",
        ],
        _ => &[],
    }
}

// ---------------------------------------------------------------------------
// The docs

/// The docs, one line per entry: whole with no view, else that role's view.
/// An example that does not parse or validate is the one line that fails them.
pub fn lines(view: Option<View>) -> Result<Vec<String>, String> {
    let mut command = Cli::command();
    command.build();
    let mut out = vec![
        match view {
            None => format!("# agent-flow agent docs · schema version {CURRENT_VERSION}"),
            Some(view) => format!(
                "# agent-flow agent docs · {} view · schema version {CURRENT_VERSION}",
                view.word()
            ),
        },
        String::new(),
        "Agents write Records only through this command, never over HTTP and never by editing files.".to_owned(),
        "The command stamps the schema version, the time and your thread's address (from T3CODE_THREAD_ID) on every write: never pass a time or an address.".to_owned(),
        "Every write names its effort. On a failure the command prints one line, `agent-flow <verb>: <reason>`, and changes nothing; on success it prints one short line.".to_owned(),
        "A JSON value on stdin (a Card, drill rows, a room patch) goes in a quoted here-document, `<<'JSON'`, so it needs no shell escaping.".to_owned(),
        "Paths are absolute. State values come only from the fixed vocabularies below; free text goes only in a note.".to_owned(),
        String::new(),
    ];
    out.extend(vocabularies());
    out.push("## Verbs".to_owned());
    out.push(String::new());
    for verb in command.get_subcommands().filter(|c| !c.is_hide_set()) {
        sections(&command, &[verb], view, &mut out)?;
    }
    Ok(out)
}

/// The fixed values, each printed from its vocabulary (OP-2).
pub fn vocabularies() -> Vec<String> {
    let states = |kind: TicketKind| {
        TicketState::VARIANTS
            .iter()
            .filter(|s| s.fits(kind))
            .map(|s| -> &'static str { (*s).into() })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let filtered = |keep: fn(TicketState) -> bool| {
        TicketState::VARIANTS
            .iter()
            .copied()
            .filter(|s| keep(*s))
            .map(|s| -> &'static str { s.into() })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let ticket_asks = AskKind::VARIANTS
        .iter()
        .copied()
        .filter(|k| k.may_name_ticket())
        .map(|k| -> &'static str { k.into() })
        .collect::<Vec<_>>()
        .join(", ");
    let ladder = Diagnosis::VARIANTS
        .iter()
        .copied()
        .filter(|d| d.on_ladder())
        .map(|d| -> &'static str { d.into() })
        .collect::<Vec<_>>()
        .join(", ");
    let rungs = (0..=u8::MAX)
        .filter(|n| Rung::try_from(*n).is_ok())
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let codes = (0..=u8::MAX)
        .filter(|n| DrillCode::try_from(*n).is_ok())
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    vec![
        "## Fixed values".to_owned(),
        String::new(),
        format!("decision ticket states: {}", states(TicketKind::Decision)),
        format!("build ticket states: {}", states(TicketKind::Build)),
        format!(
            "states that need --sha: {}",
            filtered(TicketState::needs_sha)
        ),
        format!(
            "states that detach the ticket's agents: {}",
            filtered(TicketState::detaches)
        ),
        format!("agent roles: {}", words::<AgentRole>()),
        format!("ask kinds: {}", words::<AskKind>()),
        format!("asks that may name the one ticket they stop: {ticket_asks}"),
        format!("ticket sizes: {}", words::<Size>()),
        format!("room statuses: {}", words::<RoomStatus>()),
        format!("room kinds: {}", words::<RoomKind>()),
        format!("room types: {}", words::<RoomType>()),
        format!("ticket types: {}", words::<TicketType>()),
        format!("project mark kinds: {}", words::<ProjectMarkKind>()),
        format!("project icon colours: {}", words::<ProjectIconColor>()),
        format!("machine kinds: {}", words::<MachineKind>()),
        format!("card statuses: {}", words::<CardStatus>()),
        format!("thread authors: {}", words::<ThreadAuthor>()),
        format!("prototype branches: {}", words::<PrototypeBranch>()),
        format!("harnesses: {}", words::<Harness>()),
        format!("providers: {}", words::<Provider>()),
        format!("diagnoses: {}", words::<Diagnosis>()),
        format!("diagnoses on the recovery ladder (a row with a rung): {ladder}"),
        format!("rungs: {rungs}"),
        format!("drill result codes: {codes}"),
        tickets(),
        String::new(),
    ]
}

/// How a ticket is typed: each kind's label and canonical id, from `TicketId`.
fn tickets() -> String {
    let decision = TicketId::new(TicketKind::Decision, 4);
    let build = TicketId::new(TicketKind::Build, 6);
    format!(
        "tickets: {} or {decision} for a decision ticket, {} or {build} for a build ticket",
        decision.label(),
        build.label()
    )
}

/// Every word of a vocabulary, in its order.
fn words<T: VariantArray + Copy + Into<&'static str>>() -> String {
    T::VARIANTS
        .iter()
        .map(|value| -> &'static str { (*value).into() })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The section of the command at the end of `chain`, then its subcommands'.
fn sections(
    root: &Command,
    chain: &[&Command],
    view: Option<View>,
    out: &mut Vec<String>,
) -> Result<(), String> {
    let path = chain
        .iter()
        .map(|c| c.get_name())
        .collect::<Vec<_>>()
        .join(" ");
    let Some(command) = chain.last() else {
        return Ok(());
    };
    let status_op = path
        .strip_prefix("status ")
        .map(|op| {
            op.parse::<StatusOpVerb>()
                .map_err(|_| format!("status {op} is no Status Record op"))
        })
        .transpose()?;
    let shown = match (view, status_op) {
        (None, _) => true,
        (Some(view), Some(verb)) => view
            .status_writer()
            .is_some_and(|(writer, _)| status_writers(verb).contains(&writer)),
        (Some(view), None) => view.sections().contains(&path.as_str()),
    };
    let mut lines = vec![format!("### {path}"), format!("usage: {}", usage(chain))];
    if let Some(verb) = status_op {
        lines.push(format!("who: {}", who(verb, view)));
    }
    if let Some(about) = command.get_long_about().or(command.get_about()) {
        lines.push(about.to_string());
    }
    lines.extend(notes(&path).iter().map(|n| (*n).to_owned()));
    let arguments: Vec<String> = command
        .get_arguments()
        .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
        .map(argument_line)
        .collect();
    if !arguments.is_empty() {
        lines.push("arguments:".to_owned());
        lines.extend(arguments);
    }
    let body = if let Some(verb) = status_op {
        status_body(root, verb, view)?
    } else if let Some(sub) = path.strip_prefix("room ") {
        room_body(root, sub, view)?
    } else {
        plain_body(root, &path, chain, view)?
    };
    lines.extend(body);
    lines.push(String::new());
    if shown {
        out.extend(lines);
    }
    for sub in command.get_subcommands().filter(|c| !c.is_hide_set()) {
        let mut next = chain.to_vec();
        next.push(sub);
        sections(root, &next, view, out)?;
    }
    Ok(())
}

/// The usage of the command at the end of `chain`: each command's name and
/// its arguments, as a shell takes them.
fn usage(chain: &[&Command]) -> String {
    let mut words = vec!["agent-flow".to_owned()];
    for command in chain {
        words.push(command.get_name().to_owned());
        let args: Vec<&Arg> = command
            .get_arguments()
            .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
            .collect();
        words.extend(
            args.iter()
                .filter(|a| a.is_required_set() && !a.is_last_set())
                .map(|a| arg_usage(a)),
        );
        words.extend(
            args.iter()
                .filter(|a| !a.is_required_set() && !a.is_last_set())
                .map(|a| arg_usage(a)),
        );
        words.extend(args.iter().filter(|a| a.is_last_set()).map(|a| {
            if a.is_required_set() {
                format!("-- {}", arg_usage(a))
            } else {
                format!("[-- {}]", arg_usage(a))
            }
        }));
    }
    if let Some(last) = chain.last()
        && last.has_subcommands()
    {
        if last.is_subcommand_required_set() {
            words.push("<COMMAND>".to_owned());
        } else {
            words.push("[COMMAND]".to_owned());
        }
    }
    words.join(" ")
}

/// An argument's value name: its own, else its id in capitals.
fn value_name(arg: &Arg) -> String {
    arg.get_value_names()
        .and_then(|names| names.first())
        .map_or_else(|| arg.get_id().as_str().to_uppercase(), ToString::to_string)
}

/// One argument as the usage shows it: `<PATH>`, `[--size <SIZE>]`, `[--terms-only]`.
fn arg_usage(arg: &Arg) -> String {
    let many = arg
        .get_num_args()
        .is_some_and(|range| range.max_values() > 1);
    let value = format!("<{}>{}", value_name(arg), if many { "..." } else { "" });
    let shape = match arg.get_long() {
        None => value,
        Some(long) if arg.get_action().takes_values() => format!("--{long} {value}"),
        Some(long) => format!("--{long}"),
    };
    if arg.is_required_set() || arg.is_last_set() {
        shape
    } else {
        format!("[{shape}]")
    }
}

/// One argument's line: its usage, its help, and its values when fixed.
fn argument_line(arg: &Arg) -> String {
    let shape = match arg.get_long() {
        None => format!("<{}>", value_name(arg)),
        Some(long) if arg.get_action().takes_values() => {
            format!("--{long} <{}>", value_name(arg))
        }
        Some(long) => format!("--{long}"),
    };
    let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
    let values: Vec<String> = arg
        .get_possible_values()
        .iter()
        .filter(|v| !v.is_hide_set())
        .map(|v| v.get_name().to_owned())
        .collect();
    if values.is_empty() || !arg.get_action().takes_values() {
        format!("  {shape}  {help}")
    } else {
        format!("  {shape}  {help} (one of {})", values.join(", "))
    }
}

/// Who writes a Status Record op: from `STATUS_WRITERS`, or the view's role.
fn who(verb: StatusOpVerb, view: Option<View>) -> String {
    match view {
        Some(view) => view.word().to_owned(),
        None => status_writers(verb)
            .iter()
            .map(|w| match w {
                StatusWriter::Main => "main",
                StatusWriter::Orch => "an Orch",
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

// ---------------------------------------------------------------------------
// Bodies: fields, stdin, example, writes

/// A section's example: parsed with `try_parse_from` first (VRB-9).
fn parse(root: &Command, args: &str) -> Result<clap::ArgMatches, String> {
    let words = shell_words(args)?;
    root.clone()
        .try_get_matches_from(std::iter::once("agent-flow".to_owned()).chain(words))
        .map_err(|err| {
            let rendered = err.render().to_string();
            let first = rendered.lines().next().unwrap_or_default();
            format!(
                "the example `agent-flow {args}` does not parse: {}",
                first.strip_prefix("error: ").unwrap_or(first)
            )
        })
}

/// The parsed example as the verb's own `Args`.
fn example_cli(root: &Command, args: &str) -> Result<Cli, String> {
    let matches = parse(root, args)?;
    Cli::from_arg_matches(&matches).map_err(|err| format!("the example `agent-flow {args}`: {err}"))
}

/// The example's lines: the command, and its stdin as a quoted here-document.
fn example_lines(args: &str, stdin: Option<&str>) -> Vec<String> {
    match stdin {
        None => vec![format!("example: agent-flow {args}")],
        Some(body) => vec![
            format!("example: agent-flow {args} <<'JSON'"),
            body.to_owned(),
            "JSON".to_owned(),
        ],
    }
}

fn status_body(
    root: &Command,
    verb: StatusOpVerb,
    view: Option<View>,
) -> Result<Vec<String>, String> {
    let example = STATUS_EXAMPLES
        .iter()
        .find(|e| e.verb == verb)
        .ok_or_else(|| format!("status {verb} has no STATUS_EXAMPLES entry"))?;
    // A view writes as its own role where it may; a section the view does
    // not print is still checked, as its bare example.
    let writer = match view.and_then(View::status_writer) {
        Some((writer, word)) if status_writers(verb).contains(&writer) => word,
        _ => example.writer,
    };
    let args = format!("status --effort {EX_EFFORT} --as {writer} {}", example.args);
    let Cli {
        verb: crate::Verb::Status(status),
    } = example_cli(root, &args)?
    else {
        return Err(format!(
            "the example `agent-flow {args}` is not a status write"
        ));
    };
    let stdin = status.op.reads_stdin().then_some(example.stdin).flatten();
    if status.op.reads_stdin() != example.stdin.is_some() {
        return Err(format!(
            "the example of status {verb} gives stdin where the op reads none, or none where it reads it"
        ));
    }
    let request = status
        .op
        .request(stdin)
        .map_err(|err| format!("the example of status {verb}: {err}"))?;
    let op = complete(request)?;
    let write = StatusWrite {
        v: CURRENT_VERSION,
        at: EpochMs(EX_AT),
        effort: status.effort,
        writer: status.writer,
        op,
    };
    check_status_write(&write)
        .map_err(|err| format!("the example of status {verb} is refused: {err}"))?;
    let mut lines = Vec::new();
    match verb {
        StatusOpVerb::AskOpen => {
            lines.push(
                "stdin: the Card, one JSON object, in a quoted here-document. card fields:"
                    .to_owned(),
            );
            lines.extend(fields(&schemars::schema_for!(AskCard)));
        }
        StatusOpVerb::Drill => {
            lines.push("stdin: the rows that ask for an action, UNKNOWN rows included, one JSON array, in a quoted here-document; none for 0. row fields:".to_owned());
            lines.extend(fields(&schemars::schema_for!(DrillRequestRow)));
        }
        _ => {}
    }
    lines.push("fields:".to_owned());
    lines.extend(fields(&op_schema(verb)));
    lines.extend(example_lines(&args, example.stdin));
    if view.is_none() {
        lines.push(format!("writes: {}", written(&write)?));
    }
    Ok(lines)
}

fn room_body(root: &Command, sub: &str, view: Option<View>) -> Result<Vec<String>, String> {
    let example = ROOM_EXAMPLES
        .iter()
        .find(|e| e.sub == sub)
        .ok_or_else(|| format!("room {sub} has no ROOM_EXAMPLES entry"))?;
    let Cli {
        verb: crate::Verb::Room(room),
    } = example_cli(root, example.args)?
    else {
        return Err(format!(
            "the example `agent-flow {}` is not a room write",
            example.args
        ));
    };
    let writer = Writer::room(&room.room);
    let address = RecordAddress {
        harness: Harness::ClaudeT3,
        thread_id: value(EX_ROOM_THREAD)?,
        claude_session_id: None,
    };
    let mut lines = Vec::new();
    let op = match room.action {
        verbs::room::RoomVerb::Create(create) => {
            let ticket = parse_ticket(room.room.as_str()).map_err(|e| e.to_string())?;
            lines.push("fields:".to_owned());
            lines.extend(fields(&schemars::schema_for!(RoomCreateOp)));
            Some(RoomOp::Create(create.op(ticket, address)))
        }
        verbs::room::RoomVerb::Patch(patch) => {
            let text = example.stdin.unwrap_or_default();
            let parsed: RoomPatch = serde_json::from_str(text)
                .map_err(|err| format!("the example of room patch: {err}"))?;
            if patch.file.is_some() {
                return Err("the example of room patch reads stdin, not --file".to_owned());
            }
            lines.push("stdin: the patch, one JSON object, in a quoted here-document, unless --file names its file. Rules:".to_owned());
            lines.extend(PATCH_RULES.iter().map(|rule| format!("  - {rule}")));
            lines.push("patch fields:".to_owned());
            lines.extend(fields(&schemars::schema_for!(RoomPatch)));
            lines.push("card fields:".to_owned());
            lines.extend(fields(&schemars::schema_for!(CardPatch)));
            lines.push("prototype fields:".to_owned());
            lines.extend(fields(&schemars::schema_for!(PrototypePatch)));
            Some(RoomOp::Patch(RoomPatchOp {
                address: Some(address),
                patch: parsed,
            }))
        }
        verbs::room::RoomVerb::Pending => None,
    };
    lines.extend(example_lines(example.args, example.stdin));
    if let Some(op) = op {
        let write = RoomWrite {
            v: CURRENT_VERSION,
            at: EpochMs(EX_AT),
            effort: room.effort,
            writer,
            op,
        };
        check_room_write(&write)
            .map_err(|err| format!("the example of room {sub} is refused: {err}"))?;
        if view.is_none() {
            lines.push(format!("writes: {}", written(&write)?));
        }
    }
    Ok(lines)
}

/// Any other section: the verb's own `EXAMPLE` goes under the command its
/// words name (`pair revoke phone` under `pair revoke`).
fn plain_body(
    root: &Command,
    path: &str,
    chain: &[&Command],
    view: Option<View>,
) -> Result<Vec<String>, String> {
    let verb = chain.first().map(|c| c.get_name()).unwrap_or_default();
    let example = verb_example(verb).ok_or_else(|| format!("{verb} has no EXAMPLE"))?;
    let words = shell_words(example)?;
    let mut lines = Vec::new();
    let named = example_path(root, &words);
    if path == "open" {
        lines.push("fields:".to_owned());
        lines.extend(fields(&schemars::schema_for!(OpenOp)));
    }
    if named == path {
        let cli = example_cli(root, example)?;
        lines.extend(example_lines(example, None));
        if let crate::Verb::Open(open) = cli.verb
            && view.is_none()
        {
            let op = open.op(
                value::<EnvironmentId>(EX_ENVIRONMENT)?,
                RecordAddress {
                    harness: Harness::ClaudeT3,
                    thread_id: value(EX_MAIN_THREAD)?,
                    claude_session_id: Some(value(EX_CLAUDE_SESSION)?),
                },
                Some(OpenProject {
                    id: value(EX_PROJECT)?,
                    title: value(EX_PROJECT_TITLE)?,
                }),
            );
            let write = StatusWrite {
                v: CURRENT_VERSION,
                at: EpochMs(EX_AT),
                effort: value::<EffortId>(EX_EFFORT)?,
                writer: Writer::main(),
                op: StatusOp::Open(op),
            };
            check_status_write(&write)
                .map_err(|err| format!("the example of open is refused: {err}"))?;
            lines.push(format!("writes: {}", written(&write)?));
            lines.push(format!("prints: {EX_EFFORT}"));
        }
    }
    Ok(lines)
}

/// The command path an example's words name: its subcommand words, in order.
fn example_path(root: &Command, words: &[String]) -> String {
    let mut path = Vec::new();
    let mut current = root;
    for word in words {
        match current.find_subcommand(word) {
            Some(sub) => {
                path.push(sub.get_name().to_owned());
                current = sub;
            }
            None if word.starts_with('-') => {}
            None => break,
        }
    }
    path.join(" ")
}

/// What the command adds to an op as typed: the parsed ticket header and the
/// address it stamps, here with the docs' example values.
fn complete(request: StatusRequestOp) -> Result<StatusOp, String> {
    Ok(match request {
        StatusRequestOp::MainThread(op) => StatusOp::MainThread(MainThreadOp {
            main: RecordAddress {
                harness: Harness::ClaudeT3,
                thread_id: op.thread,
                claude_session_id: Some(value(EX_CLAUDE_SESSION)?),
            },
        }),
        StatusRequestOp::Ticket(op) => StatusOp::Ticket(TicketOp {
            path: op.path,
            size: op.size,
            stage: op.stage,
            group: op.group,
            id: value("build:06")?,
            title: value("Send pipeline")?,
            ticket_type: None,
            blockers: vec![value("build:02")?, value("build:04")?],
            owns: Some(vec![
                value("crates/daemon/src/send.rs")?,
                value("crates/cli/tests/seam1/send.rs")?,
            ]),
            follows: vec![value("VRB-1")?, value("OP-5")?],
            pin: op.pin,
        }),
        StatusRequestOp::Group(op) => StatusOp::Group(op),
        StatusRequestOp::Delegate(op) => StatusOp::Delegate(op),
        StatusRequestOp::State(op) => StatusOp::State(op),
        StatusRequestOp::Attach(op) => StatusOp::Attach(op),
        StatusRequestOp::Detach(op) => StatusOp::Detach(op),
        StatusRequestOp::Next(op) => StatusOp::Next(op),
        StatusRequestOp::AskOpen(op) => StatusOp::AskOpen(op),
        StatusRequestOp::AskClosed(op) => StatusOp::AskClosed(op),
        StatusRequestOp::PrOpen(op) => StatusOp::PrOpen(op),
        StatusRequestOp::Documents(op) => StatusOp::Documents(op),
        StatusRequestOp::Drill(op) => StatusOp::Drill(DrillOp::from(op)),
    })
}

/// The journalled op's schema, one arm per op (no `_` arm: a new op needs one).
fn op_schema(verb: StatusOpVerb) -> schemars::Schema {
    match verb {
        StatusOpVerb::Open => schemars::schema_for!(OpenOp),
        StatusOpVerb::MainThread => schemars::schema_for!(MainThreadOp),
        StatusOpVerb::Group => schemars::schema_for!(GroupOp),
        StatusOpVerb::Ticket => schemars::schema_for!(TicketOp),
        StatusOpVerb::Delegate => schemars::schema_for!(DelegateOp),
        StatusOpVerb::State => schemars::schema_for!(StateOp),
        StatusOpVerb::Attach => schemars::schema_for!(AttachOp),
        StatusOpVerb::Detach => schemars::schema_for!(DetachOp),
        StatusOpVerb::Next => schemars::schema_for!(NextOp),
        StatusOpVerb::AskOpen => schemars::schema_for!(AskOpenOp),
        StatusOpVerb::AskClosed => schemars::schema_for!(AskClosedOp),
        StatusOpVerb::PrOpen => schemars::schema_for!(PrOpenOp),
        StatusOpVerb::Documents => schemars::schema_for!(DocumentsOp),
        StatusOpVerb::Drill => schemars::schema_for!(DrillOp),
    }
}

/// A newtype's example value, validated by its own `TryFrom`.
fn value<T: TryFrom<&'static str, Error = InvalidValue>>(text: &'static str) -> Result<T, String> {
    T::try_from(text).map_err(|err| format!("the docs' example value: {err}"))
}

/// A write as its journal line, without the newline.
fn written<T: serde::Serialize>(write: &T) -> Result<String, String> {
    journal_line(write)
        .map(|line| line.trim_end().to_owned())
        .map_err(|err| err.to_string())
}

// ---------------------------------------------------------------------------
// Fields, from the JsonSchema (OP-1)

/// One line per field of an object schema: name, type, optional, description.
fn fields(schema: &schemars::Schema) -> Vec<String> {
    let root = schema.as_value();
    let required: Vec<&str> = root
        .get("required")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(properties) = root.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    properties
        .iter()
        .map(|(name, field)| {
            let optional = if required.contains(&name.as_str()) {
                ""
            } else {
                ", optional"
            };
            let description = field
                .get("description")
                .and_then(Value::as_str)
                .map(|d| format!(" — {}", d.split_whitespace().collect::<Vec<_>>().join(" ")))
                .unwrap_or_default();
            format!(
                "  {name}  {}{optional}{description}",
                type_text(root, field, 0)
            )
        })
        .collect()
}

/// A field's type in words. An object lists its fields; at the top level a
/// structured field is spelled out one level further.
fn type_text(root: &Value, schema: &Value, depth: usize) -> String {
    if depth > 3 {
        return "value".to_owned();
    }
    let schema = resolve(root, schema);
    if let Some(constant) = schema.get("const") {
        return constant.to_string();
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(alternatives) = schema.get(key).and_then(Value::as_array) {
            let real: Vec<String> = alternatives
                .iter()
                .filter(|a| resolve(root, a).get("type").and_then(Value::as_str) != Some("null"))
                .map(|a| type_text(root, a, depth))
                .collect();
            let null = real.len() < alternatives.len();
            return format!("{}{}", real.join(" | "), if null { " | null" } else { "" });
        }
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        let words: Vec<String> = values
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .collect();
        return format!("one of {}", words.join(", "));
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    let null = types.contains(&"null");
    let text = match types.iter().copied().find(|t| *t != "null") {
        Some("string") => "text".to_owned(),
        Some("integer") => "integer".to_owned(),
        Some("number") => "number".to_owned(),
        Some("boolean") => "true | false".to_owned(),
        Some("array") => format!(
            "list of {}",
            schema.get("items").map_or_else(
                || "values".to_owned(),
                |items| type_text(root, items, depth)
            )
        ),
        Some("object") => match schema.get("properties").and_then(Value::as_object) {
            None => "map".to_owned(),
            Some(properties) => {
                let required: Vec<&str> = schema
                    .get("required")
                    .and_then(Value::as_array)
                    .map(|n| n.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let parts: Vec<String> = properties
                    .iter()
                    .map(|(name, field)| {
                        let shown = if required.contains(&name.as_str()) {
                            name.clone()
                        } else {
                            format!("{name}?")
                        };
                        if let Some(constant) = resolve(root, field).get("const") {
                            format!("{name}: {constant}")
                        } else if depth == 0 && structured(root, field) {
                            format!("{shown}: {}", type_text(root, field, depth + 1))
                        } else {
                            shown
                        }
                    })
                    .collect();
                format!("{{ {} }}", parts.join(", "))
            }
        },
        _ => "value".to_owned(),
    };
    if null { format!("{text} | null") } else { text }
}

/// Whether a field's type has structure worth spelling out.
fn structured(root: &Value, schema: &Value) -> bool {
    let schema = resolve(root, schema);
    for key in ["anyOf", "oneOf"] {
        if let Some(alternatives) = schema.get(key).and_then(Value::as_array) {
            return alternatives.iter().any(|a| structured(root, a));
        }
    }
    let is = |t: &str| match schema.get("type") {
        Some(Value::String(s)) => s == t,
        Some(Value::Array(ts)) => ts.iter().any(|v| v.as_str() == Some(t)),
        _ => false,
    };
    is("object") || is("array") && schema.get("items").is_some_and(|i| structured(root, i))
}

/// A `$ref` resolved against the root's `$defs`.
fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
        return schema;
    };
    reference
        .strip_prefix("#/$defs/")
        .and_then(|name| root.get("$defs").and_then(|defs| defs.get(name)))
        .map_or(schema, |found| resolve(root, found))
}

// ---------------------------------------------------------------------------
// Shell words

/// The words a POSIX shell reads in `text`: bare words, `'single'` quotes as
/// they stand, `"double"` quotes with `\` escaping `"`, `\`, `$` and `` ` ``.
pub fn shell_words(text: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if let Some(done) = word.take() {
                    words.push(done);
                }
            }
            '\'' => {
                let current = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(inner) => current.push(inner),
                        None => return Err(format!("an unclosed ' in `{text}`")),
                    }
                }
            }
            '"' => {
                let current = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(escaped @ ('"' | '\\' | '$' | '`')) => current.push(escaped),
                            Some(other) => {
                                current.push('\\');
                                current.push(other);
                            }
                            None => return Err(format!("an unclosed \" in `{text}`")),
                        },
                        Some(inner) => current.push(inner),
                        None => return Err(format!("an unclosed \" in `{text}`")),
                    }
                }
            }
            '\\' => match chars.next() {
                Some(escaped) => word.get_or_insert_with(String::new).push(escaped),
                None => return Err(format!("a trailing \\ in `{text}`")),
            },
            other => word.get_or_insert_with(String::new).push(other),
        }
    }
    words.extend(word);
    Ok(words)
}
