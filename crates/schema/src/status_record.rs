//! The Status Record (ADR 0004): one journal per orchestrator (main, and each
//! Orch), written only through `agent-flow open` and `agent-flow status`.
//!
//! An op is a struct `<Verb>Op` with `deny_unknown_fields` and a `///` on
//! every field, a variant of [`StatusOp`] (OP-1). The command parses a
//! ticket's header when the ticket is recorded, so `ticket` carries the
//! parsed identity, title, type, blockers, owned files and rules; the daemon
//! never reads the markdown for state. No op carries a time or a version
//! (OP-7).
//!
//! **Legacy lines.** matt-board's journals read through the upgraders
//! (`crate::version`) as Legacy efforts (ADR 0032). A field agent-flow added
//! that a matt-board line has no value for is an `Option` documented "absent
//! only on a Legacy line", and the op's `check` requires it. `check` is the
//! gate of a new write (OP-3): store runs it, through [`check_status_write`],
//! before it appends; a journal's replay never runs it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{Reason, WriteRefused};
use crate::journal::{AgentModel, RecordAddress, Write};
use crate::logs::AskAnswer;
use crate::room_record::{CardOption, Recommendation};
use crate::vocab::{
    AbsPath, AgentId, AgentName, AgentRole, AskKind, AskLogNumber, AskNumber, BranchName,
    Diagnosis, DrillCode, DrillSubject, EnvironmentId, Harness, HttpsUrl, Line, MdBody,
    OptionLetter, OwnedEntry, ProjectId, RepoPath, RuleId, Rung, Sha, Size, ThreadId, TicketId,
    TicketKind, TicketState, Writer, WriterRole,
};

// ---------------------------------------------------------------------------
// The ops

/// `open`: main, at charting, mints the effort and writes its first line,
/// the effort's manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OpenOp {
    /// The effort's repository root.
    pub repo_root: AbsPath,
    /// The effort's scratch dir in the repo.
    pub scratch_dir: AbsPath,
    /// The effort in a few words, shown after its Project's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Line>,
    /// The Environment the effort lives in for life (ADR 0031); every later
    /// write checks it. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentId>,
    /// Main's address, stamped from its thread. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<RecordAddress>,
    /// The T3 project main's thread belonged to at open, as T3 named it then
    /// (ADR 0043), stamped from the daemon's facts. Absent when the daemon
    /// did not answer or could not name main's thread or its project, and on
    /// a line written before it was stamped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<OpenProject>,
}

/// The T3 project an `open` line stamps (ADR 0043): its id and its title as
/// T3 had it at open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenProject {
    /// T3's id for the project.
    pub id: ProjectId,
    /// Its title in T3 at open.
    pub title: Line,
}

/// `main-thread <id>`: a new main records itself; replaces `main-session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MainThreadOp {
    /// The new main's address, stamped from its thread.
    pub main: RecordAddress,
}

/// `group <title…>`: an Orch's first write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupOp {
    /// The title of the Group this Orch directs.
    pub title: Line,
}

/// `ticket <path>`: record a ticket by its file; the command parses its header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TicketOp {
    /// The ticket file.
    pub path: AbsPath,
    /// S, M or L; none counts as M.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    /// The Stage a build ticket belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Line>,
    /// In a master build: the Orch whose Group the build ticket belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<AgentName>,
    /// Parsed from the header: `decision:NN` or `build:NN`.
    pub id: TicketId,
    /// Parsed from the header.
    pub title: Line,
    /// Parsed from the header's Type line, or `null` when it has none.
    #[serde(rename = "type")]
    pub ticket_type: Option<Line>,
    /// Parsed from the header's Blocked by line, each of the same kind as `id`.
    pub blockers: Vec<TicketId>,
    /// A build ticket's owned files, from its `**Owns:**` lines in order;
    /// absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owns: Option<Vec<OwnedEntry>>,
    /// A build ticket's pattern rules, from its `**Follows:**` line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub follows: Vec<RuleId>,
    /// The provider and model a pin of Bernardo's holds the build ticket to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<AgentModel>,
}

/// `delegate <ticket> <orch>`: from now on only that Orch's Status Record
/// writes the build ticket's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DelegateOp {
    /// The build ticket.
    pub ticket: TicketId,
    /// The Orch.
    pub orch: AgentName,
}

/// What a `resolved` decision ticket resolved into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum Resolution {
    /// An ADR.
    Adr {
        /// The ADR file.
        path: AbsPath,
    },
    /// Terms only (CONTEXT.md).
    TermsOnly,
    /// A research finding.
    Research {
        /// The research findings file.
        path: AbsPath,
    },
}

/// `state <ticket> <state>`: a ticket's state in its kind's vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StateOp {
    /// The ticket.
    pub ticket: TicketId,
    /// The state, from the ticket kind's vocabulary.
    pub state: TicketState,
    /// The commit SHA: required for ready, accepted and merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha: Option<Sha>,
    /// Required for resolved: an ADR, terms only, or research.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<Resolution>,
    /// Free text; the only place free text goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Line>,
    /// Blocked only: the decision ticket whose room the question went to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_on: Option<TicketId>,
    /// On a verdict (accepted, or back to working): why the Reviewer's other
    /// provider was not used, so the judge's helper confirmed (ADR 0036).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_provider_unavailable: Option<Line>,
}

/// `attach <name> <role> <ticket>`: an agent was launched on a ticket. A
/// re-launch is a `detach` and a new `attach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AttachOp {
    /// The agent's name.
    pub name: AgentName,
    /// Room, helper, Orch, lane or Reviewer.
    pub role: AgentRole,
    /// The ticket it works on.
    pub ticket: TicketId,
    /// A Sub-session's own thread (every role but helper). Absent only on a
    /// Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadId>,
    /// A helper's id, as its Agent call returned it (helper only; a Legacy
    /// line may carry it for any role).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentId>,
    /// The agent's provider and model. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentModel>,
    /// The Harness it runs in. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<Harness>,
    /// Its brief's path (every role but helper). Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<AbsPath>,
    /// A lane's worktree (lane only, with branch and base).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<AbsPath>,
    /// A lane's branch (lane only, with worktree and base).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<BranchName>,
    /// The branch the lane forked from (lane only, with worktree and branch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<BranchName>,
}

/// `detach <name>`: an agent finished, was retired or was replaced; a
/// Reviewer's archive is a `detach` of its `reviewer` attach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DetachOp {
    /// The agent's name.
    pub name: AgentName,
}

/// `next <line…>`: this orchestrator's NEXT, replacing the previous one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NextOp {
    /// The NEXT line.
    pub line: Line,
}

/// One of main's asks, as the Board draws it: a Card (ADR 0028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AskCard {
    /// The ask's title.
    pub title: Line,
    /// What Bernardo needs to answer it.
    pub body: MdBody,
    /// Lettered options, at most 26; a Secret Card has none.
    pub options: Vec<CardOption>,
    /// Main's recommendation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<Recommendation>,
    /// A Consent ask's allowing option, sent by holding (consent only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consent: Option<OptionLetter>,
}

/// `ask open <kind>`: main, before it stops on an ask. The ask's number is
/// its place among main's `ask-open` writes, from 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskOpenOp {
    /// What kind of ask, and so what it stops.
    pub kind: AskKind,
    /// The one ticket it stops (hard-stop, consent or secret only); none
    /// stops every dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<TicketId>,
    /// The ask as a Card. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<AskCard>,
}

/// How an ask's answer came to main.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum AskVia {
    /// The ask log's line `n`, which `ask pending` showed.
    Log {
        /// The ask log line.
        n: AskLogNumber,
    },
    /// Typed in main's conversation.
    Conversation,
}

/// `ask closed <ask>`: main records an ask's answer when it resumes; an ask
/// is never closed implicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskClosedOp {
    /// The ask it closes. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<AskNumber>,
    /// The answer, by option or text; required via conversation, and never a
    /// secret's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<AskAnswer>,
    /// How the answer came. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<AskVia>,
    /// Legacy only: matt-board closed a hard stop by its ticket, and the ask
    /// that names no ticket without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<TicketId>,
}

/// `pr open <url>`: main records the effort's PR; the daemon watches it
/// until it merges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrOpenOp {
    /// The PR's https URL.
    pub url: HttpsUrl,
}

impl PrOpenOp {
    /// A new `pr-open` records a URL with no user part and no query, where
    /// a token would be stored and shown on the Board. The refusal quotes
    /// none of the URL.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.url.may_hold_a_secret() {
            return refuse("url", "a PR's URL carries no user part and no query");
        }
        Ok(())
    }
}

/// `documents <path…>`: the Documents this Record points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentsOp {
    /// Every Document, at most 500, each once; replaces the previous list.
    pub paths: Vec<AbsPath>,
}

/// One row of a drill record: a row that asked for an action, `UNKNOWN`
/// rows included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
pub struct DrillRow {
    /// `main`, or a ticket, stored canonically.
    pub subject: DrillSubject,
    /// The row's diagnosis.
    pub diagnosis: Diagnosis,
    /// 1, 2 or 3: only on a row the recovery ladder counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rung: Option<Rung>,
    /// The stray paths the row lists, each a repo path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strays: Option<Vec<RepoPath>>,
    /// One line, the stable cause.
    pub reason: Line,
}

/// `drill <0|1|2>`: the RECORD line the drill prints, run exactly as printed
/// before acting on its rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrillOp {
    /// 0 nothing to act on, 1 something to act on, 2 not clean.
    pub code: DrillCode,
    /// Every row that asked for an action, `UNKNOWN` rows included; none for 0.
    pub rows: Vec<DrillRow>,
}

/// A Status Record op (OP-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "verb", rename_all = "kebab-case")]
pub enum StatusOp {
    /// Main mints the effort.
    Open(OpenOp),
    /// A new main records itself.
    MainThread(MainThreadOp),
    /// An Orch names its Group.
    Group(GroupOp),
    /// A ticket, parsed from its file.
    Ticket(TicketOp),
    /// A build ticket handed to an Orch.
    Delegate(DelegateOp),
    /// A ticket's state.
    State(StateOp),
    /// An agent launched on a ticket.
    Attach(AttachOp),
    /// An agent finished, retired or replaced.
    Detach(DetachOp),
    /// This orchestrator's NEXT.
    Next(NextOp),
    /// Main stops on an ask.
    AskOpen(AskOpenOp),
    /// Main records an ask's answer.
    AskClosed(AskClosedOp),
    /// The effort's PR.
    PrOpen(PrOpenOp),
    /// The Documents this Record points at.
    Documents(DocumentsOp),
    /// A drill record.
    Drill(DrillOp),
}

/// One Status Record journal line.
pub type StatusWrite = Write<StatusOp>;

/// A Status Record verb, as the journal and `STATUS_WRITERS` name it.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    strum::VariantArray,
    strum::Display,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum StatusOpVerb {
    Open,
    MainThread,
    Group,
    Ticket,
    Delegate,
    State,
    Attach,
    Detach,
    Next,
    AskOpen,
    AskClosed,
    PrOpen,
    Documents,
    Drill,
}

/// Who may write a Status Record: main or an Orch. A room never does, so
/// it has no value here (OP-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusWriter {
    Main,
    Orch,
}

const MAIN: &[StatusWriter] = &[StatusWriter::Main];
const ORCH: &[StatusWriter] = &[StatusWriter::Orch];
const BOTH: &[StatusWriter] = &[StatusWriter::Main, StatusWriter::Orch];

/// Who may write each verb, one entry per verb (OP-4). A room never writes a
/// Status Record. An Orch runs the drill for its Group and acts on its lanes'
/// rows (ADR 0030; spec "Crate: daemon", the watchdog), so it records it too.
pub const STATUS_WRITERS: [(StatusOpVerb, &[StatusWriter]); 14] = [
    (StatusOpVerb::Open, MAIN),
    (StatusOpVerb::MainThread, MAIN),
    (StatusOpVerb::Group, ORCH),
    (StatusOpVerb::Ticket, BOTH),
    (StatusOpVerb::Delegate, MAIN),
    (StatusOpVerb::State, BOTH),
    (StatusOpVerb::Attach, BOTH),
    (StatusOpVerb::Detach, BOTH),
    (StatusOpVerb::Next, BOTH),
    (StatusOpVerb::AskOpen, MAIN),
    (StatusOpVerb::AskClosed, MAIN),
    (StatusOpVerb::PrOpen, MAIN),
    (StatusOpVerb::Documents, BOTH),
    (StatusOpVerb::Drill, BOTH),
];

/// Who may write `verb`.
pub fn status_writers(verb: StatusOpVerb) -> &'static [StatusWriter] {
    STATUS_WRITERS
        .iter()
        .find(|(v, _)| *v == verb)
        .map_or(&[], |(_, writers)| *writers)
}

/// Whether `writer` may write `verb`: the one-line refusal when not.
pub fn writer_may_write(writer: &Writer, verb: StatusOpVerb) -> Result<(), WriteRefused> {
    let role = match writer.role() {
        WriterRole::Room(_) => return Err(WriteRefused::RoomWritesStatus),
        WriterRole::Main => StatusWriter::Main,
        WriterRole::Orch(_) => StatusWriter::Orch,
    };
    let allowed = status_writers(verb);
    if allowed.contains(&role) {
        return Ok(());
    }
    Err(WriteRefused::NotTheWriter {
        verb: verb.into(),
        allowed: match allowed {
            [StatusWriter::Main] => "main",
            [StatusWriter::Orch] => "an Orch",
            _ => "main or an Orch",
        },
    })
}

/// The rules a new Status Record write keeps alone: its writer may write
/// the verb (OP-4), and the op's own [`StatusOp::check`] (OP-3).
pub fn check_status_write(write: &StatusWrite) -> Result<(), WriteRefused> {
    writer_may_write(&write.writer, write.op.verb())?;
    write.op.check()
}

// ---------------------------------------------------------------------------
// Each op's check (OP-3): the rules one new write keeps alone.

/// The most `**Owns:**` entries one ticket may carry.
pub const MAX_OWNED_ENTRIES: usize = 500;
/// The most blockers one ticket may name.
pub const MAX_BLOCKERS: usize = 200;
/// The most Documents one Record points at.
pub const MAX_DOCUMENTS: usize = 500;
/// The most rows one drill record lists.
pub const MAX_DRILL_ROWS: usize = 200;
/// The most stray paths one drill row lists.
pub const MAX_STRAYS: usize = 500;
/// The most options one ask carries, as one Card does.
pub const MAX_ASK_OPTIONS: usize = crate::room_record::MAX_OPTIONS;

fn refuse(field: &'static str, reason: impl Into<Reason>) -> Result<(), WriteRefused> {
    Err(WriteRefused::invalid(field, reason))
}

/// The first value of `items` listed twice.
fn first_twice<T: Ord>(items: &[T]) -> Option<&T> {
    let mut seen = BTreeSet::new();
    items.iter().find(|item| !seen.insert(*item))
}

impl StatusOp {
    /// The op's verb.
    pub fn verb(&self) -> StatusOpVerb {
        match self {
            Self::Open(_) => StatusOpVerb::Open,
            Self::MainThread(_) => StatusOpVerb::MainThread,
            Self::Group(_) => StatusOpVerb::Group,
            Self::Ticket(_) => StatusOpVerb::Ticket,
            Self::Delegate(_) => StatusOpVerb::Delegate,
            Self::State(_) => StatusOpVerb::State,
            Self::Attach(_) => StatusOpVerb::Attach,
            Self::Detach(_) => StatusOpVerb::Detach,
            Self::Next(_) => StatusOpVerb::Next,
            Self::AskOpen(_) => StatusOpVerb::AskOpen,
            Self::AskClosed(_) => StatusOpVerb::AskClosed,
            Self::PrOpen(_) => StatusOpVerb::PrOpen,
            Self::Documents(_) => StatusOpVerb::Documents,
            Self::Drill(_) => StatusOpVerb::Drill,
        }
    }

    /// The rules a new write of this op keeps alone (OP-3).
    pub fn check(&self) -> Result<(), WriteRefused> {
        match self {
            Self::Open(op) => op.check(),
            Self::Ticket(op) => op.check(),
            Self::Delegate(op) => op.check(),
            Self::State(op) => op.check(),
            Self::Attach(op) => op.check(),
            Self::AskOpen(op) => op.check(),
            Self::AskClosed(op) => op.check(),
            Self::Documents(op) => op.check(),
            Self::Drill(op) => op.check(),
            Self::MainThread(op) => op.main.check(),
            Self::PrOpen(op) => op.check(),
            Self::Group(_) | Self::Detach(_) | Self::Next(_) => Ok(()),
        }
    }
}

impl OpenOp {
    /// A new `open` records its Environment and main's address.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.environment.is_none() {
            return refuse("environment", "open records the effort's Environment");
        }
        let Some(main) = &self.main else {
            return refuse("main", "run it from a T3 thread");
        };
        main.check()
    }
}

impl TicketOp {
    /// Owned files, Stage, Group, rules and a pin are a build ticket's;
    /// blockers are of the ticket's kind, each once, never itself.
    pub fn check(&self) -> Result<(), WriteRefused> {
        let kind = self.id.kind();
        if kind == TicketKind::Decision {
            if self.owns.is_some() {
                return refuse("owns", "owned files are for build tickets");
            }
            if self.stage.is_some() {
                return refuse("stage", "a Stage is for build tickets");
            }
            if self.group.is_some() {
                return refuse("group", "a Group is for build tickets");
            }
            if !self.follows.is_empty() {
                return refuse("follows", "pattern rules are for build tickets");
            }
            if self.pin.is_some() {
                return refuse("pin", "a pin is for build tickets");
            }
        }
        if self.blockers.len() > MAX_BLOCKERS {
            return refuse(
                "blockers",
                format!("a ticket names at most {MAX_BLOCKERS} blockers"),
            );
        }
        for blocker in &self.blockers {
            if blocker.kind() != kind {
                return refuse(
                    "blockers",
                    format!("{} is not of the same kind", blocker.label()),
                );
            }
            if blocker == &self.id {
                return refuse("blockers", "a ticket never blocks itself");
            }
        }
        if let Some(twice) = first_twice(&self.blockers) {
            return refuse("blockers", format!("{} is listed twice", twice.label()));
        }
        if let Some(owns) = &self.owns {
            if owns.len() > MAX_OWNED_ENTRIES {
                return refuse(
                    "owns",
                    format!(
                        "{} **Owns:** entries; a ticket owns at most {MAX_OWNED_ENTRIES}",
                        owns.len()
                    ),
                );
            }
            if let Some(twice) = first_twice(owns) {
                return refuse(
                    "owns",
                    format!("**Owns:** entry \"{twice}\" is listed twice"),
                );
            }
        }
        if let Some(twice) = first_twice(&self.follows) {
            return refuse("follows", format!("{twice} is listed twice"));
        }
        Ok(())
    }
}

impl DelegateOp {
    /// Only a build ticket is delegated.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.ticket.kind() != TicketKind::Build {
            return refuse("ticket", "only build tickets are delegated");
        }
        Ok(())
    }
}

impl StateOp {
    /// The state fits the ticket's kind; a SHA, a resolution, `waitsOn` and
    /// "other provider unavailable" each come only where they belong.
    pub fn check(&self) -> Result<(), WriteRefused> {
        let kind = self.ticket.kind();
        if !self.state.fits(kind) {
            let words: Vec<&str> = <TicketState as strum::VariantArray>::VARIANTS
                .iter()
                .filter(|s| s.fits(kind))
                .map(|s| (*s).into())
                .collect();
            return refuse(
                "state",
                format!("a {kind} ticket's state is one of {}", words.join(", ")),
            );
        }
        let needs_sha = kind == TicketKind::Build && self.state.needs_sha();
        match (needs_sha, self.sha.is_some()) {
            (true, false) => return refuse("sha", format!("{} needs the commit SHA", self.state)),
            (false, true) => return refuse("sha", format!("{} takes no SHA", self.state)),
            _ => {}
        }
        let needs_resolution = kind == TicketKind::Decision && self.state == TicketState::Resolved;
        match (needs_resolution, self.resolution.is_some()) {
            (true, false) => {
                return refuse(
                    "resolution",
                    "resolved needs an ADR, terms only, or research",
                );
            }
            (false, true) => {
                return refuse("resolution", format!("{} takes no resolution", self.state));
            }
            _ => {}
        }
        if let Some(waits_on) = &self.waits_on {
            if self.state != TicketState::Blocked {
                return refuse(
                    "waitsOn",
                    format!("--waits-on is only for blocked, not {}", self.state),
                );
            }
            if waits_on.kind() != TicketKind::Decision {
                return refuse(
                    "waitsOn",
                    format!(
                        "--waits-on names a decision ticket, not {}",
                        waits_on.label()
                    ),
                );
            }
        }
        if self.other_provider_unavailable.is_some()
            && !(kind == TicketKind::Build
                && matches!(self.state, TicketState::Accepted | TicketState::Working))
        {
            return refuse(
                "otherProviderUnavailable",
                "other provider unavailable goes only on a build ticket's verdict (accepted, or back to working)",
            );
        }
        Ok(())
    }
}

impl AttachOp {
    /// A Sub-session has its thread, a helper its agent id only; every agent
    /// has its provider, model and Harness; a Sub-session its brief; a lane
    /// its worktree, branch and base, together.
    pub fn check(&self) -> Result<(), WriteRefused> {
        let role = self.role;
        if role.is_sub_session() {
            if self.thread.is_none() {
                return refuse("thread", format!("a {role} is attached with --thread"));
            }
            if self.agent_id.is_some() {
                return refuse(
                    "agentId",
                    format!("--agent-id is only for a helper, not a {role}"),
                );
            }
            if self.brief.is_none() {
                return refuse("brief", format!("a {role} is attached with its brief"));
            }
        } else if self.thread.is_some() {
            return refuse(
                "thread",
                "a helper has no thread of its own: give --agent-id",
            );
        }
        if self.agent.is_none() {
            return refuse("agent", "an agent is attached with its provider and model");
        }
        if self.harness.is_none() {
            return refuse("harness", "an agent is attached with its harness");
        }
        let given = [
            self.worktree.is_some(),
            self.branch.is_some(),
            self.base.is_some(),
        ]
        .into_iter()
        .filter(|g| *g)
        .count();
        match (role, given) {
            (AgentRole::Lane, 3) => Ok(()),
            (AgentRole::Lane, _) => refuse(
                "worktree",
                "a lane is attached with --worktree, --branch and --base together",
            ),
            (_, 0) => Ok(()),
            (_, _) => refuse(
                "worktree",
                format!("--worktree, --branch and --base are only for a lane, not a {role}"),
            ),
        }
    }
}

impl AskOpenOp {
    /// A ticket only on a kind that may name one; the Card with its options
    /// well formed, a Secret Card with none, and a Consent ask's allowing
    /// option among them.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.ticket.is_some() && !self.kind.may_name_ticket() {
            return refuse(
                "ticket",
                format!(
                    "--ticket is only for a hard-stop, consent or secret ask, not {}",
                    self.kind
                ),
            );
        }
        let Some(card) = &self.card else {
            return refuse("card", "an ask carries its Card");
        };
        if card.options.len() > MAX_ASK_OPTIONS {
            return refuse(
                "card",
                format!("an ask has at most {MAX_ASK_OPTIONS} options"),
            );
        }
        let letters: Vec<&OptionLetter> = card.options.iter().map(|o| &o.letter).collect();
        if let Some(twice) = first_twice(&letters) {
            return refuse("card", format!("option {twice} is used twice"));
        }
        if self.kind == AskKind::Secret && !card.options.is_empty() {
            return refuse("card", "a Secret Card has no options: it is one field");
        }
        if let Some(option) = card.recommendation.as_ref().and_then(|r| r.option.as_ref())
            && !letters.contains(&option)
        {
            return refuse(
                "card",
                format!("its recommendation names no option {option}"),
            );
        }
        match (self.kind, &card.consent) {
            (AskKind::Consent, None) => {
                refuse("card", "a Consent ask marks the option that allows")
            }
            (AskKind::Consent, Some(option)) if !letters.contains(&option) => {
                refuse("card", format!("its consent mark names no option {option}"))
            }
            (AskKind::Consent, Some(_)) | (_, None) => Ok(()),
            (kind, Some(_)) => refuse(
                "card",
                format!("only a Consent ask has a consent mark, not {kind}"),
            ),
        }
    }
}

impl AskClosedOp {
    /// It names its ask and how the answer came; via conversation, the answer
    /// itself. `ticket` is a Legacy line's alone.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.ask.is_none() {
            return refuse("ask", "ask closed names the ask it closes");
        }
        if self.ticket.is_some() {
            return refuse("ticket", "an ask is closed by its number, not its ticket");
        }
        match (&self.via, &self.answer) {
            (None, _) => refuse(
                "via",
                "ask closed says how the answer came: the ask log line, or via conversation",
            ),
            (Some(AskVia::Conversation), None) => refuse(
                "answer",
                "an answer via conversation is recorded with the answer",
            ),
            (Some(_), _) => Ok(()),
        }
    }
}

impl DocumentsOp {
    /// At most 500 paths, each once.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.paths.len() > MAX_DOCUMENTS {
            return refuse(
                "paths",
                format!("a Record points at most at {MAX_DOCUMENTS} Documents"),
            );
        }
        if let Some(twice) = first_twice(&self.paths) {
            return refuse("paths", format!("{twice} is listed twice"));
        }
        Ok(())
    }
}

impl DrillOp {
    /// Each subject once; only rows that ask for an action, none retired; a
    /// rung only on a ladder row; and the code agrees with the rows.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.rows.len() > MAX_DRILL_ROWS {
            return refuse(
                "rows",
                format!(
                    "a drill record lists at most {MAX_DRILL_ROWS} rows, not {}",
                    self.rows.len()
                ),
            );
        }
        let subjects: Vec<&DrillSubject> = self.rows.iter().map(|r| &r.subject).collect();
        if let Some(twice) = first_twice(&subjects) {
            return refuse("rows", format!("subject {} is listed twice", twice.label()));
        }
        for row in &self.rows {
            let d = row.diagnosis;
            if d.is_retired() {
                return refuse("rows", format!("{d} is retired: no drill emits it"));
            }
            if !d.asks_main() {
                return refuse(
                    "rows",
                    format!("{d} asks main for nothing: a drill record never lists it"),
                );
            }
            if row.rung.is_some() && !d.on_ladder() {
                return refuse(
                    "rows",
                    format!("{d} is never on the recovery ladder: it takes no rung"),
                );
            }
            if row.strays.as_ref().is_some_and(|s| s.len() > MAX_STRAYS) {
                return refuse(
                    "rows",
                    format!("a row lists at most {MAX_STRAYS} stray paths"),
                );
            }
        }
        let unknown = self
            .rows
            .iter()
            .filter(|r| r.diagnosis == Diagnosis::Unknown)
            .count();
        let acting = self.rows.len() - unknown;
        match self.code.get() {
            0 if !self.rows.is_empty() => refuse("rows", "drill 0 lists no row"),
            1 if acting == 0 => refuse(
                "rows",
                "drill 1 lists at least one row that asks main for an action, other than UNKNOWN",
            ),
            2 if self.rows.is_empty() || acting > 0 => refuse(
                "rows",
                "drill 2 lists at least one row, and only UNKNOWN rows",
            ),
            _ => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// Requests: the ops as an agent types them (OP-1). They are the ops minus
// what the command adds: a ticket's parsed header, and the address it stamps
// from the thread. `open` is the command's own and has no request.

/// `main-thread <id>` as typed: the command stamps the rest of the address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MainThreadRequestOp {
    /// The new main's thread id, which must be the caller's own.
    pub thread: ThreadId,
}

/// `ticket <path>` as typed: the command parses the header into a [`TicketOp`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TicketRequestOp {
    /// The ticket file.
    pub path: AbsPath,
    /// S, M or L; none counts as M.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    /// The Stage a build ticket belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Line>,
    /// In a master build: the Orch whose Group the build ticket belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<AgentName>,
    /// The provider and model a pin of Bernardo's holds the build ticket to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<AgentModel>,
}

/// A Status Record op as an agent types it (OP-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "verb", rename_all = "kebab-case")]
pub enum StatusRequestOp {
    /// A new main records itself.
    MainThread(MainThreadRequestOp),
    /// An Orch names its Group.
    Group(GroupOp),
    /// A ticket, by its file.
    Ticket(TicketRequestOp),
    /// A build ticket handed to an Orch.
    Delegate(DelegateOp),
    /// A ticket's state.
    State(StateOp),
    /// An agent launched on a ticket.
    Attach(AttachOp),
    /// An agent finished, retired or replaced.
    Detach(DetachOp),
    /// This orchestrator's NEXT.
    Next(NextOp),
    /// Main stops on an ask.
    AskOpen(AskOpenOp),
    /// Main records an ask's answer.
    AskClosed(AskClosedOp),
    /// The effort's PR.
    PrOpen(PrOpenOp),
    /// The Documents this Record points at.
    Documents(DocumentsOp),
    /// A drill record, its subjects as typed.
    Drill(DrillRequestOp),
}

impl StatusRequestOp {
    /// The op's verb.
    pub fn verb(&self) -> StatusOpVerb {
        match self {
            Self::MainThread(_) => StatusOpVerb::MainThread,
            Self::Group(_) => StatusOpVerb::Group,
            Self::Ticket(_) => StatusOpVerb::Ticket,
            Self::Delegate(_) => StatusOpVerb::Delegate,
            Self::State(_) => StatusOpVerb::State,
            Self::Attach(_) => StatusOpVerb::Attach,
            Self::Detach(_) => StatusOpVerb::Detach,
            Self::Next(_) => StatusOpVerb::Next,
            Self::AskOpen(_) => StatusOpVerb::AskOpen,
            Self::AskClosed(_) => StatusOpVerb::AskClosed,
            Self::PrOpen(_) => StatusOpVerb::PrOpen,
            Self::Documents(_) => StatusOpVerb::Documents,
            Self::Drill(_) => StatusOpVerb::Drill,
        }
    }
}

/// A drill row as main types it: the subject in any form
/// [`DrillSubject::parse_typed`] reads (`B4`, `05`, `build:04`, `main`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrillRequestRow {
    /// `main`, a ticket, `orch:<name>` or `reviewer:<ticket>`, as typed.
    #[serde(deserialize_with = "typed_subject")]
    pub subject: DrillSubject,
    /// The row's diagnosis.
    pub diagnosis: Diagnosis,
    /// 1, 2 or 3: only on a row the recovery ladder counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rung: Option<Rung>,
    /// The stray paths the row lists, each a repo path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strays: Option<Vec<RepoPath>>,
    /// One line, the stable cause.
    pub reason: Line,
}

/// `drill <0|1|2> [--rows <json>]` as typed: no `--rows` for none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrillRequestOp {
    /// 0 nothing to act on, 1 something to act on, 2 not clean.
    pub code: DrillCode,
    /// The rows, subjects as typed; none for 0.
    #[serde(default)]
    pub rows: Vec<DrillRequestRow>,
}

fn typed_subject<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<DrillSubject, D::Error> {
    let text = String::deserialize(deserializer)?;
    DrillSubject::parse_typed(&text).map_err(serde::de::Error::custom)
}

impl From<DrillRequestOp> for DrillOp {
    /// The record as journalled: the same rows, subjects stored canonically.
    fn from(request: DrillRequestOp) -> Self {
        Self {
            code: request.code,
            rows: request
                .rows
                .into_iter()
                .map(|row| DrillRow {
                    subject: row.subject,
                    diagnosis: row.diagnosis,
                    rung: row.rung,
                    strays: row.strays,
                    reason: row.reason,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde_json::{Value, json};

    use super::*;

    const THREAD: &str = "1e45c16f-e91a-4803-8455-21ee850e71f4";

    fn line(writer: &str, op: Value) -> Value {
        json!({ "v": 2, "at": 1_797_000_000_000_u64, "effort": "agent-flow-2026-12-12", "writer": writer, "op": op })
    }

    /// One new write of every op, as store would append it, each passing its check.
    fn every_op() -> Vec<(&'static str, Value)> {
        let main = json!({ "harness": "claude-t3", "threadId": THREAD, "claudeSessionId": "9f998988-34c7-4a67-a897-5ad68572aec3" });
        vec![
            (
                "main",
                json!({ "verb": "open", "repoRoot": "/home/u/agent-flow", "scratchDir": "/home/u/agent-flow/.scratch/x",
                "title": "Phase 1", "environment": "example-box", "main": main }),
            ),
            (
                "main",
                json!({ "verb": "main-thread", "main": { "harness": "codex-t3", "threadId": "4f8ebb7d-fbcf-4d67-ae7a-d3cf195b5298" } }),
            ),
            (
                "orch:Group-A",
                json!({ "verb": "group", "title": "The store" }),
            ),
            (
                "main",
                json!({ "verb": "ticket", "path": "/home/u/agent-flow/.scratch/x/issues/36-schema.md", "size": "L", "stage": "2",
                "id": "build:36", "title": "schema: the Records", "type": null, "blockers": ["build:26"],
                "owns": ["crates/schema/src/lib.rs", "crates/schema/"], "follows": ["RS-16", "OP-1"],
                "pin": { "provider": "openai", "model": "gpt-6.2-sol" } }),
            ),
            (
                "main",
                json!({ "verb": "ticket", "path": "/home/u/agent-flow/.scratch/x/issues/09-daemon.md",
                "id": "decision:09", "title": "How the daemon sees the work", "type": "grilling", "blockers": [] }),
            ),
            (
                "main",
                json!({ "verb": "delegate", "ticket": "build:36", "orch": "Group-A" }),
            ),
            (
                "main",
                json!({ "verb": "state", "ticket": "build:36", "state": "ready", "sha": "a777e4e" }),
            ),
            (
                "main",
                json!({ "verb": "state", "ticket": "build:36", "state": "accepted", "sha": "a777e4e",
                "note": "round 1", "otherProviderUnavailable": "the Codex quota is spent" }),
            ),
            (
                "main",
                json!({ "verb": "state", "ticket": "build:36", "state": "blocked", "waitsOn": "decision:09" }),
            ),
            (
                "main",
                json!({ "verb": "state", "ticket": "decision:09", "state": "resolved",
                "resolution": { "kind": "adr", "path": "/home/u/agent-flow/docs/adr/0030-x.md" } }),
            ),
            (
                "main",
                json!({ "verb": "attach", "name": "Lane-36-Schema-records", "role": "lane", "ticket": "build:36",
                "thread": THREAD, "agent": { "provider": "anthropic", "model": "claude-opus-5-5" }, "harness": "claude-t3",
                "brief": "/home/u/agent-flow/.scratch/x/briefs/36.md", "worktree": "/home/u/agent-flow/.worktrees/36",
                "branch": "feat/36", "base": "feat/agent-flow-phase-1" }),
            ),
            (
                "orch:Group-A",
                json!({ "verb": "attach", "name": "Helper-1", "role": "helper", "ticket": "build:36",
                "agentId": "a1b2c3", "agent": { "provider": "anthropic", "model": "claude-haiku-5-5" }, "harness": "claude-t3" }),
            ),
            (
                "main",
                json!({ "verb": "detach", "name": "Lane-36-Schema-records" }),
            ),
            (
                "main",
                json!({ "verb": "next", "line": "review B36, then dispatch B37" }),
            ),
            (
                "main",
                json!({ "verb": "ask-open", "kind": "consent", "ticket": "build:82",
                "card": { "title": "Install the Release on the Mac?", "body": "It writes the LaunchAgent.",
                    "options": [{ "letter": "A", "text": "Install it" }, { "letter": "B", "text": "Not yet" }],
                    "recommendation": { "option": "A", "text": "Install it", "why": "the probe passed" }, "consent": "A" } }),
            ),
            (
                "main",
                json!({ "verb": "ask-open", "kind": "secret",
                "card": { "title": "The Pushover token", "body": "", "options": [] } }),
            ),
            (
                "main",
                json!({ "verb": "ask-closed", "ask": 1, "answer": { "kind": "option", "option": "A" }, "via": { "kind": "log", "n": 3 } }),
            ),
            (
                "main",
                json!({ "verb": "ask-closed", "ask": 2, "answer": { "kind": "text", "text": "later" }, "via": { "kind": "conversation" } }),
            ),
            (
                "main",
                json!({ "verb": "pr-open", "url": "https://github.com/o/agent-flow/pull/1" }),
            ),
            (
                "orch:Group-A",
                json!({ "verb": "documents", "paths": ["/home/u/agent-flow/.scratch/x/spec.md"] }),
            ),
            (
                "main",
                json!({ "verb": "drill", "code": 1, "rows": [
                { "subject": "build:36", "diagnosis": "STALLED", "rung": 1, "reason": "nothing running and nothing said" },
                { "subject": "build:37", "diagnosis": "STRAYED", "rung": 2, "strays": ["Cargo.toml"], "reason": "a stray path" },
                { "subject": "main", "diagnosis": "UNKNOWN", "reason": "T3 did not answer" }] }),
            ),
            ("main", json!({ "verb": "drill", "code": 0, "rows": [] })),
        ]
    }

    /// Every op parses, passes its check, and writes back the same JSON.
    #[test]
    fn every_op_parses_validates_and_round_trips() {
        let mut verbs = BTreeSet::new();
        for (writer, op) in every_op() {
            let value = line(writer, op);
            let write: StatusWrite = serde_json::from_value(value.clone()).unwrap();
            check_status_write(&write).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&write).unwrap(), value);
            verbs.insert(write.op.verb());
        }
        let all: BTreeSet<StatusOpVerb> = <StatusOpVerb as strum::VariantArray>::VARIANTS
            .iter()
            .copied()
            .collect();
        assert_eq!(verbs, all, "a verb has no case");
    }

    /// An unknown field, in any op or in the envelope, is refused with one line.
    #[test]
    fn an_unknown_field_is_refused_with_one_line() {
        for (writer, op) in every_op() {
            let mut value = line(writer, op);
            value["op"]["bogus"] = json!(1);
            let err = serde_json::from_value::<StatusWrite>(value)
                .unwrap_err()
                .to_string();
            assert!(err.contains("unknown field `bogus`"), "{err}");
            assert_eq!(err.lines().count(), 1, "{err}");
        }
        let mut value = line("main", json!({ "verb": "next", "line": "x" }));
        value["time"] = json!(1);
        assert!(serde_json::from_value::<StatusWrite>(value).is_err());
        let err = serde_json::from_value::<StatusOp>(json!({ "verb": "lane-cap", "cap": 6 }))
            .unwrap_err();
        assert!(
            err.to_string().contains("unknown variant `lane-cap`"),
            "{err}"
        );
    }

    /// No op type has a time or a version field (OP-7): store stamps both on the envelope.
    #[test]
    fn no_op_carries_a_time_or_a_version() {
        fn property_names(schema: &Value, out: &mut BTreeSet<String>) {
            match schema {
                Value::Object(map) => {
                    if let Some(Value::Object(props)) = map.get("properties") {
                        out.extend(props.keys().cloned());
                    }
                    map.values().for_each(|v| property_names(v, out));
                }
                Value::Array(items) => items.iter().for_each(|v| property_names(v, out)),
                _ => {}
            }
        }
        // A Prototype's `version` is its revision number, which the room
        // patches; the schema version is the envelope's `v`.
        for (schema, revision_allowed) in [
            (
                serde_json::to_value(schemars::schema_for!(StatusOp)).unwrap(),
                false,
            ),
            (
                serde_json::to_value(schemars::schema_for!(StatusRequestOp)).unwrap(),
                false,
            ),
            (
                serde_json::to_value(schemars::schema_for!(crate::room_record::RoomOp)).unwrap(),
                true,
            ),
        ] {
            let mut names = BTreeSet::new();
            property_names(&schema, &mut names);
            assert!(
                names.contains("verb") && names.contains("ticket"),
                "the walk found the ops"
            );
            if revision_allowed {
                names.remove("version");
            }
            for stamp in [
                "v",
                "at",
                "time",
                "since",
                "version",
                "versionAt",
                "createdAt",
                "updatedAt",
            ] {
                assert!(!names.contains(stamp), "an op carries {stamp}");
            }
        }
    }

    /// Each rule an op checks alone refuses a new write with its one line (OP-3).
    #[test]
    fn each_check_refuses_with_its_line() {
        let attach = |extra: Value| {
            let mut op = json!({ "verb": "attach", "name": "R-1", "role": "room", "ticket": "decision:09",
                "thread": THREAD, "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "harness": "claude-t3", "brief": "/b.md" });
            for (k, v) in extra.as_object().unwrap() {
                if v.is_null() {
                    op.as_object_mut().unwrap().remove(k);
                } else {
                    op[k] = v.clone();
                }
            }
            op
        };
        // A row with no `// from` comment is new in agent-flow (spec "The Records").
        let table: Vec<(Value, &str)> = vec![
            (
                json!({ "verb": "open", "repoRoot": "/r", "scratchDir": "/r/s", "main": { "harness": "claude-t3", "threadId": THREAD } }),
                "environment: open records the effort's Environment",
            ),
            (
                json!({ "verb": "open", "repoRoot": "/r", "scratchDir": "/r/s", "environment": "box" }),
                "main: run it from a T3 thread",
            ),
            (
                json!({ "verb": "open", "repoRoot": "/r", "scratchDir": "/r/s", "environment": "box",
                    "main": { "harness": "codex-t3", "threadId": THREAD, "claudeSessionId": "424b30e6-fd2a" } }),
                "claudeSessionId: a codex-t3 thread carries no Claude session id",
            ),
            (
                json!({ "verb": "pr-open", "url": "https://user:token@github.com/o/agent-flow/pull/1" }),
                "url: a PR's URL carries no user part and no query",
            ),
            (
                json!({ "verb": "pr-open", "url": "https://github.com/o/agent-flow/pull/1?token=x" }),
                "url: a PR's URL carries no user part and no query",
            ),
            (
                json!({ "verb": "main-thread",
                    "main": { "harness": "codex-t3", "threadId": THREAD, "claudeSessionId": "424b30e6-fd2a" } }),
                "claudeSessionId: a codex-t3 thread carries no Claude session id",
            ),
            // from matt-board schema/src/status-record.ts TicketOp superRefine
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "decision:01", "title": "t", "type": null, "blockers": [], "owns": ["a"] }),
                "owns: owned files are for build tickets",
            ),
            // from matt-board schema/src/status-record.ts TicketOp superRefine (stage)
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "decision:01", "title": "t", "type": null, "blockers": [], "stage": "1" }),
                "stage: a Stage is for build tickets",
            ),
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "decision:01", "title": "t", "type": null, "blockers": [], "follows": ["RS-1"] }),
                "follows: pattern rules are for build tickets",
            ),
            // from matt-board schema/src/status-record.ts TicketOp superRefine (blockers)
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "build:01", "title": "t", "type": null, "blockers": ["decision:02"] }),
                "blockers: 02 is not of the same kind",
            ),
            // from matt-board schema/src/status-record.ts TicketOp superRefine (blockers)
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "build:01", "title": "t", "type": null, "blockers": ["build:01"] }),
                "blockers: a ticket never blocks itself",
            ),
            // from matt-board schema/src/status-record.ts TicketOp superRefine (blockers)
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "build:01", "title": "t", "type": null, "blockers": ["build:02", "build:02"] }),
                "blockers: B2 is listed twice",
            ),
            // from matt-board schema/src/vocab.ts ownedEntriesProblem
            (
                json!({ "verb": "ticket", "path": "/t.md", "id": "build:01", "title": "t", "type": null, "blockers": [], "owns": ["a", "a"] }),
                "owns: **Owns:** entry \"a\" is listed twice",
            ),
            // from matt-board schema/src/status-record.ts DelegateOp refine
            (
                json!({ "verb": "delegate", "ticket": "decision:01", "orch": "O" }),
                "ticket: only build tickets are delegated",
            ),
            (
                json!({ "verb": "state", "ticket": "decision:01", "state": "merged" }),
                "state: a decision ticket's state is one of open, claimed, resolved, dropped",
            ),
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "claimed" }),
                "state: a build ticket's state is one of open, working, blocked, ready, accepted, merged, cancelled, superseded",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (sha)
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "merged" }),
                "sha: merged needs the commit SHA",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (sha)
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "working", "sha": "a777e4e" }),
                "sha: working takes no SHA",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (resolution)
            (
                json!({ "verb": "state", "ticket": "decision:01", "state": "resolved" }),
                "resolution: resolved needs an ADR, terms only, or research",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (resolution)
            (
                json!({ "verb": "state", "ticket": "decision:01", "state": "claimed", "resolution": { "kind": "terms-only" } }),
                "resolution: claimed takes no resolution",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (waitsOn)
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "working", "waitsOn": "decision:02" }),
                "waitsOn: --waits-on is only for blocked, not working",
            ),
            // from matt-board schema/src/status-record.ts StateOp superRefine (waitsOn)
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "blocked", "waitsOn": "build:02" }),
                "waitsOn: --waits-on names a decision ticket, not B2",
            ),
            (
                json!({ "verb": "state", "ticket": "build:01", "state": "blocked", "otherProviderUnavailable": "down" }),
                "otherProviderUnavailable: other provider unavailable goes only on a build ticket's verdict (accepted, or back to working)",
            ),
            (
                attach(json!({ "thread": null })),
                "thread: a room is attached with --thread",
            ),
            (
                attach(json!({ "agentId": "a1" })),
                "agentId: --agent-id is only for a helper, not a room",
            ),
            (
                attach(json!({ "brief": null })),
                "brief: a room is attached with its brief",
            ),
            (
                attach(json!({ "role": "helper", "brief": null })),
                "thread: a helper has no thread of its own: give --agent-id",
            ),
            (
                attach(json!({ "harness": null })),
                "harness: an agent is attached with its harness",
            ),
            (
                attach(json!({ "agent": null })),
                "agent: an agent is attached with its provider and model",
            ),
            (
                attach(json!({ "role": "lane", "ticket": "build:01", "branch": "feat/1" })),
                "worktree: a lane is attached with --worktree, --branch and --base together",
            ),
            (
                attach(json!({ "role": "lane", "ticket": "build:01" })),
                "worktree: a lane is attached with --worktree, --branch and --base together",
            ),
            (
                attach(json!({ "branch": "feat/1" })),
                "worktree: --worktree, --branch and --base are only for a lane, not a room",
            ),
            (
                json!({ "verb": "ask-open", "kind": "fyi", "ticket": "build:01", "card": { "title": "t", "body": "", "options": [] } }),
                "ticket: --ticket is only for a hard-stop, consent or secret ask, not fyi",
            ),
            (
                json!({ "verb": "ask-open", "kind": "hard-stop" }),
                "card: an ask carries its Card",
            ),
            (
                json!({ "verb": "ask-open", "kind": "fyi", "card": { "title": "t", "body": "", "options": [
                { "letter": "A", "text": "x" }, { "letter": "A", "text": "y" }] } }),
                "card: option A is used twice",
            ),
            (
                json!({ "verb": "ask-open", "kind": "secret", "card": { "title": "t", "body": "", "options": [{ "letter": "A", "text": "x" }] } }),
                "card: a Secret Card has no options: it is one field",
            ),
            (
                json!({ "verb": "ask-open", "kind": "fyi", "card": { "title": "t", "body": "", "options": [{ "letter": "A", "text": "x" }],
                "recommendation": { "option": "B", "text": "b", "why": "w" } } }),
                "card: its recommendation names no option B",
            ),
            (
                json!({ "verb": "ask-open", "kind": "consent", "card": { "title": "t", "body": "", "options": [{ "letter": "A", "text": "x" }] } }),
                "card: a Consent ask marks the option that allows",
            ),
            (
                json!({ "verb": "ask-open", "kind": "consent", "card": { "title": "t", "body": "", "options": [{ "letter": "A", "text": "x" }], "consent": "B" } }),
                "card: its consent mark names no option B",
            ),
            (
                json!({ "verb": "ask-open", "kind": "hard-stop", "card": { "title": "t", "body": "", "options": [{ "letter": "A", "text": "x" }], "consent": "A" } }),
                "card: only a Consent ask has a consent mark, not hard-stop",
            ),
            (
                json!({ "verb": "ask-closed", "via": { "kind": "conversation" }, "answer": { "kind": "text", "text": "x" } }),
                "ask: ask closed names the ask it closes",
            ),
            (
                json!({ "verb": "ask-closed", "ask": 1, "ticket": "build:01", "via": { "kind": "log", "n": 1 } }),
                "ticket: an ask is closed by its number, not its ticket",
            ),
            (
                json!({ "verb": "ask-closed", "ask": 1 }),
                "via: ask closed says how the answer came: the ask log line, or via conversation",
            ),
            (
                json!({ "verb": "ask-closed", "ask": 1, "via": { "kind": "conversation" } }),
                "answer: an answer via conversation is recorded with the answer",
            ),
            // from matt-board schema/src/status-record.ts DocumentsOp refine
            (
                json!({ "verb": "documents", "paths": ["/a", "/a"] }),
                "paths: /a is listed twice",
            ),
            // from matt-board schema/src/status-record.ts drillRules
            (
                json!({ "verb": "drill", "code": 0, "rows": [{ "subject": "main", "diagnosis": "PARKED", "reason": "r" }] }),
                "rows: drill 0 lists no row",
            ),
            // from matt-board schema/src/status-record.ts drillRules
            (
                json!({ "verb": "drill", "code": 1, "rows": [{ "subject": "main", "diagnosis": "UNKNOWN", "reason": "r" }] }),
                "rows: drill 1 lists at least one row that asks main for an action, other than UNKNOWN",
            ),
            // from matt-board schema/src/status-record.ts drillRules
            (
                json!({ "verb": "drill", "code": 2, "rows": [{ "subject": "main", "diagnosis": "PARKED", "reason": "r" }] }),
                "rows: drill 2 lists at least one row, and only UNKNOWN rows",
            ),
            // from matt-board schema/src/status-record.ts drillRules
            (
                json!({ "verb": "drill", "code": 2, "rows": [] }),
                "rows: drill 2 lists at least one row, and only UNKNOWN rows",
            ),
            (
                json!({ "verb": "drill", "code": 1, "rows": [{ "subject": "main", "diagnosis": "TICK-MISSING", "reason": "r" }] }),
                "rows: TICK-MISSING is retired: no drill emits it",
            ),
            // from matt-board schema/src/status-record.ts drillRules (SILENT_DIAGNOSES)
            (
                json!({ "verb": "drill", "code": 1, "rows": [{ "subject": "build:01", "diagnosis": "QUEUED", "reason": "r" }] }),
                "rows: QUEUED asks main for nothing: a drill record never lists it",
            ),
            // from matt-board schema/src/status-record.ts drillRules (LADDER_DIAGNOSES)
            (
                json!({ "verb": "drill", "code": 1, "rows": [{ "subject": "build:01", "diagnosis": "BLOCKED", "rung": 1, "reason": "r" }] }),
                "rows: BLOCKED is never on the recovery ladder: it takes no rung",
            ),
            // from matt-board schema/src/status-record.ts drillRules (subject twice)
            (
                json!({ "verb": "drill", "code": 1, "rows": [
                { "subject": "build:01", "diagnosis": "BLOCKED", "reason": "r" },
                { "subject": "build:01", "diagnosis": "STALLED", "reason": "r" }] }),
                "rows: subject B1 is listed twice",
            ),
        ];
        for (op, expected) in table {
            let parsed: StatusOp =
                serde_json::from_value(op.clone()).unwrap_or_else(|e| panic!("{op}: {e}"));
            let err = parsed.check().expect_err(&op.to_string());
            assert_eq!(err.to_string(), expected, "{op}");
            assert_eq!(err.kind(), crate::vocab::RefusalKind::Invalid);
        }
    }

    /// `STATUS_WRITERS` names each verb once; a room never writes a Status Record (OP-4).
    #[test]
    fn status_writers_forbid_a_room_and_name_each_verb_once() {
        let verbs: Vec<StatusOpVerb> = STATUS_WRITERS.iter().map(|(v, _)| *v).collect();
        assert_eq!(verbs, <StatusOpVerb as strum::VariantArray>::VARIANTS);
        let table = [
            (
                "room:05",
                StatusOpVerb::Next,
                Some("a room never writes a Status Record"),
            ),
            (
                "room:05",
                StatusOpVerb::Ticket,
                Some("a room never writes a Status Record"),
            ),
            (
                "orch:G",
                StatusOpVerb::Open,
                Some("open is written only by main"),
            ),
            (
                "orch:G",
                StatusOpVerb::AskOpen,
                Some("ask-open is written only by main"),
            ),
            (
                "main",
                StatusOpVerb::Group,
                Some("group is written only by an Orch"),
            ),
            ("orch:G", StatusOpVerb::Drill, None),
            ("main", StatusOpVerb::State, None),
        ];
        for (writer, verb, refusal) in table {
            let got = writer_may_write(&Writer::try_from(writer).unwrap(), verb);
            assert_eq!(
                got.as_ref().err().map(ToString::to_string).as_deref(),
                refusal,
                "{writer} {verb}"
            );
            if let Err(err) = got {
                assert_eq!(err.kind(), crate::vocab::RefusalKind::Forbidden);
            }
        }
        let write: StatusWrite =
            serde_json::from_value(line("room:05", json!({ "verb": "next", "line": "x" })))
                .unwrap();
        assert_eq!(
            check_status_write(&write).unwrap_err(),
            WriteRefused::RoomWritesStatus
        );
    }

    /// The request ops an agent types parse with the same strictness.
    #[test]
    fn request_ops_parse_strictly() {
        let ok = [
            json!({ "verb": "main-thread", "thread": THREAD }),
            json!({ "verb": "ticket", "path": "/t.md", "size": "S", "pin": { "provider": "openai", "model": "gpt-6.2-sol" } }),
            json!({ "verb": "next", "line": "x" }),
        ];
        for op in ok {
            let parsed: StatusRequestOp = serde_json::from_value(op.clone()).unwrap();
            assert_eq!(serde_json::to_value(&parsed).unwrap(), op);
        }
        assert_eq!(
            serde_json::from_value::<StatusRequestOp>(
                json!({ "verb": "ticket", "path": "/t.md", "id": "build:01" })
            )
            .unwrap_err()
            .to_string()
            .lines()
            .count(),
            1
        );
        assert!(
            serde_json::from_value::<StatusRequestOp>(
                json!({ "verb": "open", "repoRoot": "/r", "scratchDir": "/s" })
            )
            .is_err()
        );
    }

    /// A typed drill record reads its subjects canonically, as main's command
    /// line gives them; no rows reads as none.
    #[test]
    fn a_typed_drill_record_reads_canonically() {
        // from matt-board schema/src/status-record.ts DrillRequestOp (TypedSubject)
        let typed: StatusRequestOp =
            serde_json::from_value(json!({ "verb": "drill", "code": 1, "rows": [
            { "subject": "B4", "diagnosis": "STALLED", "rung": 1, "reason": "r" },
            { "subject": "reviewer:B4", "diagnosis": "AWAITING-MAIN", "reason": "r" },
            { "subject": "orch:Group-A", "diagnosis": "AWAITING-MAIN", "reason": "r" },
            { "subject": "05", "diagnosis": "OFFLINE", "rung": 2, "reason": "r" }] }))
            .unwrap();
        let StatusRequestOp::Drill(request) = typed else {
            panic!("a drill")
        };
        let op = DrillOp::from(request);
        op.check().unwrap();
        let subjects: Vec<&str> = op.rows.iter().map(|r| r.subject.as_str()).collect();
        assert_eq!(
            subjects,
            [
                "build:04",
                "reviewer:build:04",
                "orch:Group-A",
                "decision:05"
            ]
        );
        let empty: StatusRequestOp =
            serde_json::from_value(json!({ "verb": "drill", "code": 0 })).unwrap();
        let StatusRequestOp::Drill(request) = empty else {
            panic!("a drill")
        };
        assert_eq!(DrillOp::from(request).rows, []);
        let err = serde_json::from_value::<StatusRequestOp>(
            json!({ "verb": "drill", "code": 1, "rows": [
            { "subject": "lane", "diagnosis": "STALLED", "reason": "r" }] }),
        )
        .unwrap_err();
        assert_eq!(err.to_string().lines().count(), 1, "{err}");
    }

    /// A decision ticket takes no Group, named as such.
    #[test]
    fn a_decision_ticket_takes_no_group() {
        // from matt-board schema/src/status-record.ts TicketOp superRefine (group)
        let op: StatusOp = serde_json::from_value(
            json!({ "verb": "ticket", "path": "/t.md", "id": "decision:01",
            "title": "t", "type": null, "blockers": [], "group": "G" }),
        )
        .unwrap();
        assert_eq!(
            op.check().unwrap_err().to_string(),
            "group: a Group is for build tickets"
        );
    }
}
