//! `agent-flow status --effort <effort> --as <main|orch:<name>> <op> [args…]`
//!
//! Appends one write to the caller's Status Record (ADR 0004): main's, or the
//! Orch's named by `--as orch:<name>`. Each op is one variant of
//! [`StatusVerb`], in the order the docs print them (OP-5), and its `Args`
//! become the op as an agent types it, a [`StatusRequestOp`], through
//! `From<…Args>`: a plain field copy, except where flags combine into one
//! field (`state`'s resolution, `ticket`'s pin, `attach`'s agent). The
//! command adds what no agent types: `ticket`'s parsed header, and the
//! address it stamps from `T3CODE_THREAD_ID` for `main-thread`.
//!
//! Two ops read a JSON value on stdin, a quoted here-document, so the line
//! needs no shell escaping (spec "The drill verb's two bugs"):
//! - `drill <0|1|2>` reads its rows, a JSON array of drill rows; with 0 it
//!   reads nothing.
//! - `ask-open <kind>` reads its Card, a JSON object.
//!
//! `ticket <path>` reads the ticket file's header (until its first `## `
//! section; fenced code is never a field), in either of two formats told
//! apart by the header itself:
//! - a decision ticket: `# <Title>`, then plain `Type: <type>` and
//!   optionally `Blocked by: 02, 06`; its number is its file name's leading
//!   digits (`10-status.md`);
//! - a build ticket: `# <NN>: <Title>`, then `**Blocked by:** 2, 4`,
//!   optionally `**Type:** <type>`, one `**Owns:** <entry>` line per owned
//!   file or directory (ADR 0021, 0022), and one `**Follows:** RS-1, VRB-2`
//!   line naming its pattern rules.
//!
//! An empty Blocked by line, `—` or `none` means no blockers; a blocker is a
//! ticket number of the same kind, and any other token refuses the write.
//!
//! It writes only through `append_status_write` (VRB-7): a refusal is its
//! one line and leaves every journal unchanged. A write prints one short
//! line, `confirmation(&op, &record)` (OP-10): `ask-open` prints the number
//! the fold gave the ask, which the notebook's `ASK:` line takes.
//!
//! ADRs 0004, 0021, 0022, 0023, 0028, 0030, 0031.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;

use agent_flow_compiler::fold_status::FoldedStatus;
use agent_flow_schema::logs::AskAnswer;
use agent_flow_schema::status_record::{
    AskCard, AskClosedOp, AskOpenOp, AskVia, DelegateOp, DetachOp, DocumentsOp, DrillRequestOp,
    DrillRequestRow, GroupOp, MainThreadOp, MainThreadRequestOp, NextOp, PrOpenOp, Resolution,
    StateOp, StatusOp, StatusRequestOp, TicketOp, TicketRequestOp,
};
use agent_flow_schema::vocab::{
    AbsPath, AgentId, AgentName, AgentRole, AskKind, AskLogNumber, AskNumber, BranchName,
    DrillCode, EffortId, Harness, HttpsUrl, Line, MAX_TICKET_DIGITS, MdText, ModelId, OptionLetter,
    OwnedEntry, Provider, RuleId, Sha, Size, ThreadId, TicketId, TicketKind, TicketState, Writer,
    parse_ticket,
};
use agent_flow_store::journal_write::{AppendRefused, append_status_write};

use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::open::{THREAD_VAR, thread_address};
use crate::verbs::{agent_model, ask_log_number, ask_number, drill_code, vocab};

/// A command line the docs print, parsed before it prints (VRB-9). Each op's
/// own example is its `STATUS_EXAMPLES` entry in `docs.rs` (OP-9).
pub const EXAMPLE: &str =
    "status --effort acme-2026-12-12 --as main next \"waiting on room 04, then the spec\"";

/// The effort, the writer, and one op.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort the write belongs to.
    #[arg(long)]
    pub effort: EffortId,
    /// Who writes: main, or orch:<name>.
    #[arg(long = "as", value_name = "WRITER")]
    pub writer: Writer,
    /// The op.
    #[command(subcommand)]
    pub op: StatusVerb,
}

/// Every Status Record op an agent types, in the order the docs print them
/// (OP-5). `open` is its own verb.
#[derive(Debug, clap::Subcommand)]
pub enum StatusVerb {
    /// A new main records itself, by its own thread id; replaces main-session.
    MainThread(MainThreadArgs),
    /// An Orch's first write: the title of the Group it directs.
    Group(GroupArgs),
    /// Records a ticket by its file; the command parses its header (id, title, type, blockers, a build ticket's **Owns:** and **Follows:**) and refuses one it cannot parse. Record it again after editing the header.
    Ticket(TicketArgs),
    /// From now on only that Orch's Status Record writes the build ticket's state.
    Delegate(DelegateArgs),
    /// A ticket's state, in its kind's vocabulary; resolving, merging or cancelling detaches its agents.
    State(StateArgs),
    /// An agent was launched on a ticket; a re-launch is a detach and a new attach.
    Attach(AttachArgs),
    /// An agent finished, was retired or was replaced; a Reviewer's archive is its detach.
    Detach(DetachArgs),
    /// The writer's NEXT line, replacing the previous one.
    Next(NextArgs),
    /// Before main stops on an ask: the ask as a Card, on stdin. Prints the ask's number.
    AskOpen(AskOpenArgs),
    /// When main resumes: the ask's answer and how it came. An ask is never closed implicitly.
    AskClosed(AskClosedArgs),
    /// The effort's PR; the daemon watches it until it merges.
    PrOpen(PrOpenArgs),
    /// The Documents this Record points at, replacing the previous list.
    Documents(DocumentsArgs),
    /// Run the RECORD line the drill prints, exactly as printed, before acting on its rows; its rows on stdin.
    Drill(DrillArgs),
}

/// `main-thread <thread>`.
#[derive(Debug, clap::Args)]
pub struct MainThreadArgs {
    /// The new main's thread id: the caller's own T3CODE_THREAD_ID.
    pub thread: ThreadId,
}

/// `group <title>`.
#[derive(Debug, clap::Args)]
pub struct GroupArgs {
    /// The Group's title, one line.
    pub title: Line,
}

/// `ticket <path> [--size] [--stage] [--group] [--pin-provider --pin-model]`.
#[derive(Debug, clap::Args)]
pub struct TicketArgs {
    /// The ticket file, an absolute path.
    pub path: AbsPath,
    /// S, M or L; none counts as M.
    #[arg(long, value_parser = vocab::<Size>())]
    pub size: Option<Size>,
    /// The Stage a build ticket belongs to.
    #[arg(long)]
    pub stage: Option<Line>,
    /// In a master build: the Orch whose Group the build ticket joins.
    #[arg(long, value_name = "ORCH")]
    pub group: Option<AgentName>,
    /// The provider a pin of Bernardo's holds the build ticket to (with --pin-model).
    #[arg(long, value_parser = vocab::<Provider>(), requires = "pin_model", value_name = "PROVIDER")]
    pub pin_provider: Option<Provider>,
    /// The model a pin of Bernardo's holds the build ticket to (with --pin-provider).
    #[arg(long, requires = "pin_provider", value_name = "MODEL")]
    pub pin_model: Option<ModelId>,
}

/// `delegate <ticket> <orch>`.
#[derive(Debug, clap::Args)]
pub struct DelegateArgs {
    /// The build ticket.
    #[arg(value_parser = parse_ticket)]
    pub ticket: TicketId,
    /// The Orch's name.
    pub orch: AgentName,
}

/// `state <ticket> <state> […]`.
#[derive(Debug, clap::Args)]
#[command(group = clap::ArgGroup::new("resolution").args(["adr", "terms_only", "research"]))]
pub struct StateArgs {
    /// The ticket.
    #[arg(value_parser = parse_ticket)]
    pub ticket: TicketId,
    /// The state, from the ticket kind's vocabulary.
    #[arg(value_parser = vocab::<TicketState>())]
    pub state: TicketState,
    /// The commit SHA: required for ready, accepted and merged.
    #[arg(long)]
    pub sha: Option<Sha>,
    /// resolved: the ADR it resolved into.
    #[arg(long, value_name = "PATH")]
    pub adr: Option<AbsPath>,
    /// resolved: terms only (CONTEXT.md).
    #[arg(long)]
    pub terms_only: bool,
    /// resolved: the research findings file.
    #[arg(long, value_name = "PATH")]
    pub research: Option<AbsPath>,
    /// Free text; the only place free text goes.
    #[arg(long)]
    pub note: Option<Line>,
    /// blocked only: the decision ticket whose room the question went to.
    #[arg(long, value_parser = parse_ticket, value_name = "TICKET")]
    pub waits_on: Option<TicketId>,
    /// On a verdict (accepted, or back to working): why the Reviewer's other provider was not used.
    #[arg(long, value_name = "REASON")]
    pub other_provider_unavailable: Option<Line>,
}

/// `attach <name> <role> <ticket> […]`.
#[derive(Debug, clap::Args)]
pub struct AttachArgs {
    /// The agent's name.
    pub name: AgentName,
    /// room, helper, orch, lane or reviewer.
    #[arg(value_parser = vocab::<AgentRole>())]
    pub role: AgentRole,
    /// The ticket it works on.
    #[arg(value_parser = parse_ticket)]
    pub ticket: TicketId,
    /// A Sub-session's own thread id (every role but helper).
    #[arg(long)]
    pub thread: Option<ThreadId>,
    /// A helper's id, as its Agent call returned it (helper only).
    #[arg(long, value_name = "ID")]
    pub agent_id: Option<AgentId>,
    /// Whose model runs it (with --model).
    #[arg(long, value_parser = vocab::<Provider>(), requires = "model")]
    pub provider: Option<Provider>,
    /// The model, as its provider names it (with --provider).
    #[arg(long, requires = "provider")]
    pub model: Option<ModelId>,
    /// The Harness it runs in.
    #[arg(long, value_parser = vocab::<Harness>())]
    pub harness: Option<Harness>,
    /// Its brief's path (every role but helper).
    #[arg(long, value_name = "PATH")]
    pub brief: Option<AbsPath>,
    /// A lane's worktree (with --branch and --base).
    #[arg(long, requires_all = ["branch", "base"], value_name = "PATH")]
    pub worktree: Option<AbsPath>,
    /// A lane's branch (with --worktree and --base).
    #[arg(long, requires_all = ["worktree", "base"])]
    pub branch: Option<BranchName>,
    /// The branch the lane forked from (with --worktree and --branch).
    #[arg(long, requires_all = ["worktree", "branch"])]
    pub base: Option<BranchName>,
}

/// `detach <name>`.
#[derive(Debug, clap::Args)]
pub struct DetachArgs {
    /// The agent's name.
    pub name: AgentName,
}

/// `next <line>`.
#[derive(Debug, clap::Args)]
pub struct NextArgs {
    /// The NEXT line.
    pub line: Line,
}

/// `ask-open <kind> [--ticket]`, the Card on stdin.
#[derive(Debug, clap::Args)]
pub struct AskOpenArgs {
    /// fyi, hard-stop, consent, secret or pr.
    #[arg(value_parser = vocab::<AskKind>())]
    pub kind: AskKind,
    /// The one ticket it stops (hard-stop, consent or secret); none stops every dispatch.
    #[arg(long, value_parser = parse_ticket)]
    pub ticket: Option<TicketId>,
}

/// `ask-closed <ask> [--log <n> | --conversation] [--option <letter> | --text <text>]`.
#[derive(Debug, clap::Args)]
#[command(group = clap::ArgGroup::new("via").args(["log", "conversation"]))]
#[command(group = clap::ArgGroup::new("answer").args(["option", "text"]))]
pub struct AskClosedArgs {
    /// The ask's number, as ask-open printed it.
    #[arg(value_parser = ask_number)]
    pub ask: AskNumber,
    /// The answer came as this ask log line, which `ask pending` showed.
    #[arg(long, value_parser = ask_log_number, value_name = "N")]
    pub log: Option<AskLogNumber>,
    /// The answer was typed in main's conversation (give it with --option or --text).
    #[arg(long)]
    pub conversation: bool,
    /// The answer: this option's letter.
    #[arg(long, value_name = "LETTER")]
    pub option: Option<OptionLetter>,
    /// The answer: Bernardo's own words.
    #[arg(long)]
    pub text: Option<MdText>,
}

/// `pr-open <url>`.
#[derive(Debug, clap::Args)]
pub struct PrOpenArgs {
    /// The PR's https URL, with no user part and no query.
    pub url: HttpsUrl,
}

/// `documents <path>…`.
#[derive(Debug, clap::Args)]
pub struct DocumentsArgs {
    /// Every Document, each an absolute path, at most 500.
    #[arg(required = true, num_args = 1..)]
    pub paths: Vec<AbsPath>,
}

/// `drill <0|1|2>`, the rows on stdin.
#[derive(Debug, clap::Args)]
pub struct DrillArgs {
    /// 0 nothing to act on, 1 something to act on, 2 not clean.
    #[arg(value_parser = drill_code)]
    pub code: DrillCode,
}

impl From<MainThreadArgs> for MainThreadRequestOp {
    fn from(args: MainThreadArgs) -> Self {
        Self {
            thread: args.thread,
        }
    }
}

impl From<GroupArgs> for GroupOp {
    fn from(args: GroupArgs) -> Self {
        Self { title: args.title }
    }
}

impl From<TicketArgs> for TicketRequestOp {
    fn from(args: TicketArgs) -> Self {
        Self {
            path: args.path,
            size: args.size,
            stage: args.stage,
            group: args.group,
            pin: agent_model(args.pin_provider, args.pin_model),
        }
    }
}

impl From<DelegateArgs> for DelegateOp {
    fn from(args: DelegateArgs) -> Self {
        Self {
            ticket: args.ticket,
            orch: args.orch,
        }
    }
}

impl From<StateArgs> for StateOp {
    fn from(args: StateArgs) -> Self {
        // The three flags are one field; clap lets at most one through.
        let resolution = match (args.adr, args.terms_only, args.research) {
            (Some(path), _, _) => Some(Resolution::Adr { path }),
            (None, true, _) => Some(Resolution::TermsOnly),
            (None, false, Some(path)) => Some(Resolution::Research { path }),
            (None, false, None) => None,
        };
        Self {
            ticket: args.ticket,
            state: args.state,
            sha: args.sha,
            resolution,
            note: args.note,
            waits_on: args.waits_on,
            other_provider_unavailable: args.other_provider_unavailable,
        }
    }
}

impl From<AttachArgs> for agent_flow_schema::status_record::AttachOp {
    fn from(args: AttachArgs) -> Self {
        Self {
            name: args.name,
            role: args.role,
            ticket: args.ticket,
            thread: args.thread,
            agent_id: args.agent_id,
            agent: agent_model(args.provider, args.model),
            harness: args.harness,
            brief: args.brief,
            worktree: args.worktree,
            branch: args.branch,
            base: args.base,
        }
    }
}

impl From<DetachArgs> for DetachOp {
    fn from(args: DetachArgs) -> Self {
        Self { name: args.name }
    }
}

impl From<NextArgs> for NextOp {
    fn from(args: NextArgs) -> Self {
        Self { line: args.line }
    }
}

impl From<AskClosedArgs> for AskClosedOp {
    fn from(args: AskClosedArgs) -> Self {
        // `--log` and `--conversation` are one field, and so are `--option`
        // and `--text`; clap lets at most one of each through.
        let via = match (args.log, args.conversation) {
            (Some(n), _) => Some(AskVia::Log { n }),
            (None, true) => Some(AskVia::Conversation),
            (None, false) => None,
        };
        let answer = match (args.option, args.text) {
            (Some(option), _) => Some(AskAnswer::Option { option }),
            (None, Some(text)) => Some(AskAnswer::Text { text }),
            (None, None) => None,
        };
        Self {
            ask: Some(args.ask),
            answer,
            via,
            ticket: None,
        }
    }
}

impl From<PrOpenArgs> for PrOpenOp {
    fn from(args: PrOpenArgs) -> Self {
        Self { url: args.url }
    }
}

impl From<DocumentsArgs> for DocumentsOp {
    fn from(args: DocumentsArgs) -> Self {
        Self { paths: args.paths }
    }
}

impl AskOpenArgs {
    /// The op, with the Card read from stdin.
    pub fn with_card(self, card: AskCard) -> AskOpenOp {
        AskOpenOp {
            kind: self.kind,
            ticket: self.ticket,
            card: Some(card),
        }
    }
}

impl DrillArgs {
    /// The op, with the rows read from stdin (none for 0).
    pub fn with_rows(self, rows: Vec<DrillRequestRow>) -> DrillRequestOp {
        DrillRequestOp {
            code: self.code,
            rows,
        }
    }
}

impl StatusVerb {
    /// Whether the op reads a JSON value on stdin: `ask-open`'s Card, and a
    /// `drill` record's rows unless its code is 0.
    pub fn reads_stdin(&self) -> bool {
        match self {
            Self::AskOpen(_) => true,
            Self::Drill(args) => args.code.get() != 0,
            _ => false,
        }
    }

    /// The op as the agent typed it, with what it read on stdin (`None` when
    /// [`StatusVerb::reads_stdin`] is false). A JSON value that does not fit
    /// is the one line serde gives, its values taken out (RS-11).
    pub fn request(self, stdin: Option<&str>) -> Result<StatusRequestOp, String> {
        Ok(match self {
            Self::MainThread(args) => StatusRequestOp::MainThread(args.into()),
            Self::Group(args) => StatusRequestOp::Group(args.into()),
            Self::Ticket(args) => StatusRequestOp::Ticket(args.into()),
            Self::Delegate(args) => StatusRequestOp::Delegate(args.into()),
            Self::State(args) => StatusRequestOp::State(args.into()),
            Self::Attach(args) => StatusRequestOp::Attach(args.into()),
            Self::Detach(args) => StatusRequestOp::Detach(args.into()),
            Self::Next(args) => StatusRequestOp::Next(args.into()),
            Self::AskOpen(args) => {
                let card = json(stdin, "the Card")?;
                StatusRequestOp::AskOpen(args.with_card(card))
            }
            Self::AskClosed(args) => StatusRequestOp::AskClosed(args.into()),
            Self::PrOpen(args) => StatusRequestOp::PrOpen(args.into()),
            Self::Documents(args) => StatusRequestOp::Documents(args.into()),
            Self::Drill(args) => {
                let rows = if args.code.get() == 0 {
                    Vec::new()
                } else {
                    json(stdin, "the rows")?
                };
                StatusRequestOp::Drill(args.with_rows(rows))
            }
        })
    }
}

/// One JSON value read on stdin.
fn json<T: serde::de::DeserializeOwned>(stdin: Option<&str>, what: &str) -> Result<T, String> {
    let text = stdin.unwrap_or_default();
    if text.trim().is_empty() {
        return Err(format!(
            "{what}: nothing on stdin; give it as JSON in a quoted here-document"
        ));
    }
    serde_json::from_str(text).map_err(|err| {
        format!(
            "{what} on stdin: {}",
            agent_flow_schema::error::Reason::from_serde(&err)
        )
    })
}

/// Appends the op to the caller's Status Record and prints its confirmation.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let fail = failer(io, "status");
    let Args { effort, writer, op } = args;
    let stdin = if op.reads_stdin() {
        let mut text = String::new();
        if let Err(err) = io.stdin().read_to_string(&mut text) {
            return fail.fail(format!("cannot read stdin: {err}"));
        }
        Some(text)
    } else {
        None
    };
    let request = match op.request(stdin.as_deref()) {
        Ok(request) => request,
        Err(reason) => return fail.fail(reason),
    };
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        // VRB-5: an instance refused is exit 2.
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let op = match complete(request, &io.env) {
        Ok(op) => op,
        Err(reason) => return fail.fail(reason),
    };
    match append_status_write(&instance, &effort, &writer, op) {
        Ok(appended) => {
            io.out(&confirmation(&appended.write.op, &appended.record));
            Exit::OK
        }
        // VRB-5: the instance's clock or Environment id unreadable is exit 2.
        Err(AppendRefused::Instance(err)) => fail.code(Exit::USAGE).fail(err),
        Err(refused) => fail.fail(refused),
    }
}

/// The op to journal: the request plus what the command adds, `ticket`'s
/// parsed header and `main-thread`'s stamped address; or the one line that
/// refuses it.
fn complete(request: StatusRequestOp, env: &BTreeMap<String, String>) -> Result<StatusOp, String> {
    Ok(match request {
        StatusRequestOp::MainThread(op) => {
            let main = thread_address(env)?;
            if main.thread_id != op.thread {
                return Err(format!(
                    "main-thread {} is not this thread: {THREAD_VAR} is {}",
                    op.thread, main.thread_id
                ));
            }
            StatusOp::MainThread(MainThreadOp { main })
        }
        StatusRequestOp::Group(op) => StatusOp::Group(op),
        StatusRequestOp::Ticket(op) => StatusOp::Ticket(ticket_op(op)?),
        StatusRequestOp::Delegate(op) => StatusOp::Delegate(op),
        StatusRequestOp::State(op) => StatusOp::State(op),
        StatusRequestOp::Attach(op) => StatusOp::Attach(op),
        StatusRequestOp::Detach(op) => StatusOp::Detach(op),
        StatusRequestOp::Next(op) => StatusOp::Next(op),
        StatusRequestOp::AskOpen(op) => StatusOp::AskOpen(op),
        StatusRequestOp::AskClosed(op) => StatusOp::AskClosed(op),
        StatusRequestOp::PrOpen(op) => StatusOp::PrOpen(op),
        StatusRequestOp::Documents(op) => StatusOp::Documents(op),
        StatusRequestOp::Drill(op) => StatusOp::Drill(op.into()),
    })
}

/// The one short line a write prints (OP-10): `recorded <the verb's
/// words>`, unless the line carries a value of the op, or, for `ask-open`,
/// the number its Record gave the ask (its place among main's `ask-open`
/// writes), which the notebook's `ASK: <kind> <ask id> <ticket | ->` line
/// takes.
pub fn confirmation(op: &StatusOp, record: &FoldedStatus) -> String {
    match op {
        StatusOp::Ticket(op) => format!("recorded ticket {}", op.id.label()),
        StatusOp::State(op) => format!("recorded {} {}", op.ticket.label(), op.state),
        StatusOp::Delegate(op) => format!("delegated {} to {}", op.ticket.label(), op.orch),
        StatusOp::Attach(op) => format!("attached {} to {}", op.name, op.ticket.label()),
        StatusOp::Detach(op) => format!("detached {}", op.name),
        StatusOp::AskOpen(op) => {
            let number = record
                .asks
                .last()
                .map_or_else(String::new, |ask| ask.number.to_string());
            let stops = op
                .ticket
                .as_ref()
                .map_or_else(String::new, |ticket| format!(" {}", ticket.label()));
            format!("recorded ask {number}: {}{stops}", op.kind)
        }
        StatusOp::AskClosed(op) => match &op.ask {
            Some(ask) => format!("recorded ask {ask} closed"),
            None => "recorded ask-closed".to_owned(),
        },
        StatusOp::Drill(op) => format!("recorded drill {}", op.code),
        StatusOp::Documents(op) => {
            let n = op.paths.len();
            format!("recorded {n} document{}", if n == 1 { "" } else { "s" })
        }
        StatusOp::Open(_)
        | StatusOp::MainThread(_)
        | StatusOp::Group(_)
        | StatusOp::Next(_)
        | StatusOp::PrOpen(_) => format!("recorded {}", op.verb()),
    }
}

/// The `ticket` op: the request, its file's header parsed in; or the one
/// line refusing it.
fn ticket_op(request: TicketRequestOp) -> Result<TicketOp, String> {
    let path = Path::new(request.path.as_str());
    let text = std::fs::read(path)
        .map_err(|err| format!("cannot read ticket {}: {}", request.path, err.kind()))?;
    let text = String::from_utf8_lossy(&text);
    let header =
        parse_header(path, &text).map_err(|reason| format!("ticket {}: {reason}", request.path))?;
    Ok(TicketOp {
        path: request.path,
        size: request.size,
        stage: request.stage,
        group: request.group,
        id: header.id,
        title: header.title,
        ticket_type: header.ticket_type,
        blockers: header.blockers,
        owns: header.owns,
        follows: header.follows,
        pin: request.pin,
    })
}

/// What a ticket's header gives.
struct Header {
    id: TicketId,
    title: Line,
    ticket_type: Option<Line>,
    blockers: Vec<TicketId>,
    owns: Option<Vec<OwnedEntry>>,
    follows: Vec<RuleId>,
}

/// Parses the header of the ticket file at `path` whose text is `text`
/// (ported from matt-board's `command/src/ticket-header.ts`, with
/// `**Follows:**` added).
fn parse_header(path: &Path, text: &str) -> Result<Header, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let all: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let first = all.iter().position(|l| !l.trim().is_empty());
    let title_line = first
        .and_then(|i| all.get(i))
        .and_then(|l| heading(l))
        .ok_or("the header has no `# <title>` line first")?;
    // The header runs to the first `## ` section; fenced code is never a field.
    let mut header: Vec<&str> = Vec::new();
    let mut fenced = false;
    for line in all.iter().skip(first.map_or(0, |i| i + 1)) {
        if !fenced && is_section(line) {
            break;
        }
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced {
            header.push(line.trim_end());
        }
    }

    // A build ticket has the bold Blocked by line; a decision ticket, plain fields.
    let kind = if !fields(&header, "Blocked by", true).is_empty() {
        TicketKind::Build
    } else if !fields(&header, "Blocked by", false).is_empty()
        || !fields(&header, "Type", false).is_empty()
    {
        TicketKind::Decision
    } else {
        return Err("the header is neither a decision ticket's (Type: line) nor a build ticket's (**Blocked by:** line)".to_owned());
    };
    let bold = kind == TicketKind::Build;
    let blocked = fields(&header, "Blocked by", bold);
    let types = fields(&header, "Type", bold);
    if blocked.len() > 1 {
        return Err("the header has more than one Blocked by line".to_owned());
    }
    if types.len() > 1 {
        return Err("the header has more than one Type line".to_owned());
    }

    // A build ticket's title carries its number (`# 03: …`); a decision
    // ticket's number is its file name's, and its title is kept whole.
    let (number, title) = match (kind, numbered(title_line)) {
        (TicketKind::Build, Some((digits, title))) => (Some(digits), title),
        _ => (
            path.file_name()
                .and_then(|n| n.to_str())
                .and_then(file_number),
            title_line,
        ),
    };
    let Some(digits) = number else {
        return Err(match kind {
            TicketKind::Build => "no ticket number: neither the title (`# NN: …`) nor the file name (`NN-….md`) gives one",
            TicketKind::Decision => "no ticket number: the file name does not start with one (`NN-….md`)",
        }
        .to_owned());
    };
    let number = ticket_number(digits).ok_or_else(|| {
        format!("ticket number {digits} has more than {MAX_TICKET_DIGITS} digits")
    })?;
    if number == 0 {
        return Err("a ticket number starts at 1".to_owned());
    }
    let title = Line::try_from(title).map_err(|err| format!("the title: {err}"))?;
    let ticket_type = match types.first() {
        None => None,
        Some(&"") => {
            return Err("the header's Type line is empty".to_owned());
        }
        Some(value) => Some(Line::try_from(*value).map_err(|err| format!("the Type line: {err}"))?),
    };
    let blockers = blockers(blocked.first().copied().unwrap_or("—"), kind)?;
    let (owns, follows) = match kind {
        TicketKind::Build => (owned(&header)?, rules(&header)?),
        TicketKind::Decision => (None, Vec::new()),
    };
    Ok(Header {
        id: TicketId::new(kind, number),
        title,
        ticket_type,
        blockers,
        owns,
        follows,
    })
}

/// A `# <title>` line's title, a closing run of `#` taken off.
fn heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('#')?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    // A closing run of `#` after a space goes, as matt-board's `/^#\s+(.+?)(?:\s+#+)?\s*$/`
    // takes it: `# ##` keeps `##` as its title.
    let title = rest.trim();
    let title = match title.rsplit_once(char::is_whitespace) {
        Some((before, closer)) if closer.chars().all(|c| c == '#') && !before.trim().is_empty() => {
            before.trim_end()
        }
        _ => title,
    };
    (!title.is_empty()).then_some(title)
}

/// Whether `line` opens a `## ` section.
fn is_section(line: &str) -> bool {
    line.strip_prefix("##")
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// A build ticket's title as `<digits>: <title>`, the title not empty (as
/// matt-board's `/^(\d+):\s*(.+)$/`: `# 03:` alone is a whole title, numbered
/// from the file name).
fn numbered(title: &str) -> Option<(&str, &str)> {
    let (digits, rest) = title.split_once(':')?;
    let rest = rest.trim();
    let ok = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty();
    ok.then_some((digits, rest))
}

/// A ticket number of at most [`MAX_TICKET_DIGITS`] digits, which a
/// [`TicketId`] holds; `None` for anything else.
fn ticket_number(digits: &str) -> Option<u32> {
    let ok = !digits.is_empty()
        && digits.len() <= MAX_TICKET_DIGITS
        && digits.chars().all(|c| c.is_ascii_digit());
    ok.then(|| digits.parse().ok()).flatten()
}

/// A file name's leading digits, followed by `-`, `_`, `.`, a space or nothing.
fn file_number(name: &str) -> Option<&str> {
    let end = name
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(name.len());
    let digits = &name[..end];
    let after = name[end..].chars().next();
    (!digits.is_empty() && matches!(after, None | Some('-' | '_' | '.' | ' '))).then_some(digits)
}

/// The values of the header's fields named `name`: `bold` picks
/// `**Name:** value`, else plain `Name: value`, the name in any case. Only
/// lines starting at the margin count.
fn fields<'a>(lines: &[&'a str], name: &str, bold: bool) -> Vec<&'a str> {
    lines
        .iter()
        .filter_map(|line| {
            let rest = if bold { line.strip_prefix("**")? } else { line };
            let head = rest.get(..name.len())?;
            if !head.eq_ignore_ascii_case(name) {
                return None;
            }
            let rest = &rest[name.len()..];
            let value = if bold {
                rest.strip_prefix(":**")?
            } else {
                rest.strip_prefix(':')?
            };
            Some(value.trim())
        })
        .collect()
}

/// Whether a field's value says "nothing": empty, `—` or `none…`.
fn says_none(value: &str) -> bool {
    let value = value.trim();
    let none = value
        .get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case("none"))
        && !value[4..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
    value.is_empty() || value == "—" || none
}

/// A Blocked by line's tickets, each of `kind`.
fn blockers(value: &str, kind: TicketKind) -> Result<Vec<TicketId>, String> {
    if says_none(value) {
        return Ok(Vec::new());
    }
    value
        .split(',')
        .map(|token| {
            let token = token.trim();
            ticket_number(token).map(|n| TicketId::new(kind, n)).ok_or_else(|| {
                let shown: String = token.chars().take(40).collect();
                format!("blocker \"{shown}\" is not a ticket number (write 02, 06, \"—\" or \"none\")")
            })
        })
        .collect()
}

/// A build ticket's `**Owns:**` entries in order; `None` when it has none.
fn owned(header: &[&str]) -> Result<Option<Vec<OwnedEntry>>, String> {
    let entries = fields(header, "Owns", true)
        .into_iter()
        .map(|value| {
            OwnedEntry::try_from(value).map_err(|err| format!("**Owns:** entry \"{value}\": {err}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((!entries.is_empty()).then_some(entries))
}

/// A build ticket's `**Follows:**` rules, in order.
fn rules(header: &[&str]) -> Result<Vec<RuleId>, String> {
    let lines = fields(header, "Follows", true);
    if lines.len() > 1 {
        return Err("the header has more than one Follows line".to_owned());
    }
    let Some(value) = lines.first().copied().filter(|v| !says_none(v)) else {
        return Ok(Vec::new());
    };
    value
        .split(',')
        .map(str::trim)
        .map(|rule| RuleId::try_from(rule).map_err(|err| format!("**Follows:** {err}")))
        .collect()
}
