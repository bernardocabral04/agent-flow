//! The model the page draws (ADR 0002, 0028; spec "The page"): what the
//! compiler hands every view and what the API serves. It is a pure
//! projection of an effort's Records, its logs and the T3 facts at a moment;
//! the live view adds liveness, the ETA, each orchestrator's NEXT, the alarm
//! and main's live line. Node positions are the page's: a node carries only
//! its Swimlane and its blocking depth.
//!
//! **The page re-derives nothing.** Every chip a ticket shows is a field of
//! [`TicketNode`] (CHIP-3); a node's state word is computed only by
//! [`node_state_word`] and served as `stateWord` (CHIP-11); a Banner is a
//! [`Banner`] variant carrying everything the page draws (BAN-1). The words
//! more than one view prints live in [`crate::words`] (CHIP-10).
//!
//! **Agent text** reaches the page only as a tree of the safe Markdown
//! subset ([`MdRoot`]): the page never parses Markdown and never renders a
//! raw agent string as markup. Plain text by rule, never parsed: one-line
//! labels (ticket titles, Group titles, Stage names, names, ADR titles) and
//! Bernardo's own text in Sends and staged items.
//!
//! **Times** are UTC epoch milliseconds ([`EpochMs`]); a span is [`Millis`].
//! An `Option` serialises as `null`: every field is always present.
//!
//! Every type here crosses the API, derives `ts_rs::TS` and is exported into
//! `web/src/generated/` (GEN-1). A change to any of them is a QUESTION to
//! main, and a breaking one raises [`crate::protocol::PROTOCOL`] (API-7).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::error::InvalidValue;
use crate::journal::{AgentModel, RecordAddress};
use crate::logs::{AskAnswer, SendAction};
use crate::room_record::{
    AnswerChoice, Card, CardOption, Prototype, Recommendation, ResolutionCardFields, RoomResolution,
};
use crate::status_record::{AskCard, AskVia, Resolution};
use crate::vocab::{
    AbsPath, AgentId, AgentName, AgentRole, AskKind, AskLogNumber, AskNumber, BranchName, CardId,
    CardStatus, Diagnosis, DrillSubject, EffortId, EnvironmentId, EpochMs, Harness, HttpsUrl, Line,
    MdBody, MdText, OptionLetter, OwnedEntry, ProjectIconColor, ProjectId, ProjectMarkKind,
    PrototypeVersion, RepoPath, RoomKind, RoomName, RoomNumber, RoomStatus, RoomType, RoundNumber,
    RuleId, Rung, SendNumber, Sha, Size, ThreadId, TicketId, TicketKind, TicketState, TicketType,
    Writer,
};
use crate::words;

// ---------------------------------------------------------------------------
// The model's own vocabularies and newtypes

/// A vocabulary of the model: one enum, `rename_all = "kebab-case"` with
/// `strum::VariantArray`, as `crate::vocab`'s are (OP-2), so `words.ts` and
/// the docs print it from its variants.
macro_rules! model_vocabulary {
    (
        $(#[$meta:meta])*
        enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            serde::Serialize, serde::Deserialize, ts_rs::TS,
            strum::VariantArray, strum::Display, strum::EnumString, strum::IntoStaticStr,
        )]
        #[serde(rename_all = "kebab-case")]
        #[strum(serialize_all = "kebab-case")]
        #[ts(export)]
        pub enum $name {
            $( $(#[$vmeta])* $variant ),+
        }
    };
}
pub(crate) use model_vocabulary;

/// A text newtype of the model: it validates in `TryFrom<String>`, and its
/// `Deserialize` goes through it, as `crate::vocab`'s newtypes do; ts-rs
/// reads it as a plain `string`.
macro_rules! model_text {
    ($(#[$meta:meta])* $name:ident => $validate:path) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, ts_rs::TS)]
        #[ts(export, type = "string")]
        pub struct $name(String);

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as serde::Deserialize>::deserialize(deserializer)?;
                Self::try_from(text).map_err(serde::de::Error::custom)
            }
        }

        impl $name {
            /// The value as written.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = $crate::error::InvalidValue;
            fn try_from(text: String) -> Result<Self, $crate::error::InvalidValue> {
                $validate(&text)?;
                Ok(Self(text))
            }
        }

        impl TryFrom<&str> for $name {
            type Error = $crate::error::InvalidValue;
            fn try_from(text: &str) -> Result<Self, $crate::error::InvalidValue> {
                Self::try_from(text.to_owned())
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::error::InvalidValue;
            fn from_str(text: &str) -> Result<Self, $crate::error::InvalidValue> {
                Self::try_from(text)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}
pub(crate) use model_text;

fn one_line(what: &'static str, text: &str, max: usize) -> Result<(), InvalidValue> {
    if text.is_empty() {
        return Err(InvalidValue::Empty { what });
    }
    if text.chars().count() > max {
        return Err(InvalidValue::TooLong { what, max });
    }
    if text.contains(['\n', '\r']) {
        return Err(InvalidValue::shape(what, "one line", text));
    }
    Ok(())
}

/// A span of time in milliseconds: an ETA's figures, an age.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    Serialize,
    Deserialize,
    ts_rs::TS,
)]
#[ts(export, type = "number")]
pub struct Millis(pub u64);

model_text! {
    /// A link the page opens in a new tab: an `http` or `https` URL of one
    /// line with a host and no user part, at most 2048 characters. "Open in
    /// T3" and an external Markdown link take it; anything else is dropped
    /// before it reaches the model.
    WebLink => validate_web_link
}

fn validate_web_link(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a web link";
    const RULE: &str = "an http or https URL with a host and no user part";
    one_line(WHAT, text, 2048)?;
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .ok_or(InvalidValue::Rule {
            what: WHAT,
            rule: RULE,
        })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_ok = !authority.is_empty()
        && authority
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !host_ok || text.chars().any(char::is_whitespace) {
        return Err(InvalidValue::Rule {
            what: WHAT,
            rule: RULE,
        });
    }
    Ok(())
}

model_text! {
    /// A Swimlane's key: `main`, `research`, `decisions`, `spec`, `build`,
    /// `ship`, `group:<orch>` or `stage:<stage>`.
    LaneKey => validate_lane_key
}

fn validate_lane_key(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a Swimlane key";
    one_line(WHAT, text, 300)?;
    let fixed = ["main", "research", "decisions", "spec", "build", "ship"];
    let ok = fixed.contains(&text)
        || text
            .strip_prefix("group:")
            .is_some_and(|name| AgentName::try_from(name).is_ok())
        || text
            .strip_prefix("stage:")
            .is_some_and(|name| !name.is_empty());
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            WHAT,
            "main, research, decisions, spec, build, ship, group:<orch> or stage:<stage>",
            text,
        ))
    }
}

model_text! {
    /// What collapses on the graph: `decisions`, a Group (`group:<orch>`)
    /// or a Stage (`stage:<stage>`).
    CollapseKey => validate_collapse_key
}

fn validate_collapse_key(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a collapse key";
    one_line(WHAT, text, 300)?;
    let ok = text == "decisions"
        || text
            .strip_prefix("group:")
            .is_some_and(|name| AgentName::try_from(name).is_ok())
        || text
            .strip_prefix("stage:")
            .is_some_and(|name| !name.is_empty());
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            WHAT,
            "decisions, group:<orch> or stage:<stage>",
            text,
        ))
    }
}

model_text! {
    /// A node's id: `main`, `spec`, `pr`, `placeholder:build`,
    /// `placeholder:pr`, or a ticket's canonical id (`decision:04`,
    /// `build:36`).
    NodeId => validate_node_id
}

impl NodeId {
    /// The root's id.
    pub fn main() -> Self {
        Self("main".to_owned())
    }

    /// A ticket's node id.
    pub fn ticket(ticket: &TicketId) -> Self {
        Self(ticket.as_str().to_owned())
    }
}

fn validate_node_id(text: &str) -> Result<(), InvalidValue> {
    let fixed = ["main", "spec", "pr", "placeholder:build", "placeholder:pr"];
    if fixed.contains(&text) || TicketId::try_from(text).is_ok() {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            "a node id",
            "main, spec, pr, placeholder:build, placeholder:pr or a ticket id",
            text,
        ))
    }
}

model_text! {
    /// The ticket segment of a Document's address (ADR 0007): `main` for
    /// the effort's own Documents, else the ticket's label
    /// ([`TicketId::label`]): `04` for a decision ticket, `B6` for a build
    /// ticket. Only the compiler mints one, from a [`TicketId`]; no Legacy
    /// Record holds one, so a padded `B06` is refused.
    DocTicket => validate_doc_ticket
}

impl DocTicket {
    /// A ticket's segment: its label.
    pub fn ticket(ticket: &TicketId) -> Self {
        Self(ticket.label())
    }
}

fn validate_doc_ticket(text: &str) -> Result<(), InvalidValue> {
    // A ticket's label (`TicketId::label`, ADR 0007): a decision ticket's
    // two digits, or more without a leading zero; a build ticket's number
    // after a `B`, never zero-padded (`B0` is build ticket 0).
    let all_digits = |s: &str| s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit());
    let decision = |s: &str| all_digits(s) && s.len() >= 2 && !(s.len() > 2 && s.starts_with('0'));
    let build = |s: &str| all_digits(s) && (s == "0" || (!s.is_empty() && !s.starts_with('0')));
    let ok = text == "main" || decision(text) || text.strip_prefix('B').is_some_and(build);
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            "a Document's ticket",
            "main, or a ticket's label like 04 or B6",
            text,
        ))
    }
}

model_text! {
    /// A Document's name: its file's basename, unique within its node's
    /// Document list; no `/`, `\` or NUL, not `.` or `..`.
    DocumentName => validate_document_name
}

fn validate_document_name(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a Document's name";
    one_line(WHAT, text, 255)?;
    if text == "." || text == ".." || text.contains(['/', '\\', '\0']) {
        return Err(InvalidValue::shape(WHAT, "a file's basename", text));
    }
    Ok(())
}

model_text! {
    /// An image of the effort (ADR 0012), as the `image` route and
    /// `media-ticket` name it: the base64url of its absolute path, no
    /// padding, at most 4096 characters.
    ImageId => validate_image_id
}

fn validate_image_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an image id";
    one_line(WHAT, text, 4096)?;
    if text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Ok(())
    } else {
        Err(InvalidValue::shape(WHAT, "base64url with no padding", text))
    }
}

model_text! {
    /// A Project icon's content hash, as T3 names it (ADR 0043): the hex of
    /// the icon file's SHA-256, 64 lowercase hex digits. The icon route and
    /// an image mark name the bytes by it.
    IconHash => validate_icon_hash
}

fn validate_icon_hash(text: &str) -> Result<(), InvalidValue> {
    if text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            "an icon hash",
            "64 lowercase hex digits",
            text,
        ))
    }
}

model_text! {
    /// A capability's id in a Harness file (HRN-2): `CAP-<n>`, never
    /// renamed or reused.
    CapabilityId => validate_capability_id
}

fn validate_capability_id(text: &str) -> Result<(), InvalidValue> {
    let ok = text.strip_prefix("CAP-").is_some_and(|n| {
        !n.is_empty()
            && n.len() <= 4
            && !n.starts_with('0')
            && n.bytes().all(|b| b.is_ascii_digit())
    });
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape("a capability id", "CAP-<n>", text))
    }
}

model_vocabulary! {
    /// How a node is drawn (ADR 0007's legend): waiting (needs Bernardo),
    /// working, ready to start, next (waiting on unfinished blockers), done.
    enum NodePhase { Waiting, Working, ReadyToStart, Next, Done }
}

model_vocabulary! {
    /// Derived from the edges, never recorded: blockers unfinished (`next`),
    /// or every blocker done and no agent (`ready-to-start`).
    enum DerivedState { Next, ReadyToStart }
}

model_vocabulary! {
    /// Which part of the effort is live, as its card shows it.
    enum EffortPhase { Research, Decisions, Spec, Build, Ship, Finished }
}

model_vocabulary! {
    /// Why a room's Cards are read-only: resolved by its Record, on a
    /// `dropped` ticket, in a Finished effort, or in a Legacy effort.
    enum ReadOnlyReason { Resolved, Dropped, Finished, Legacy }
}

model_vocabulary! {
    /// A Banner's kind, in the stacking order of ADR 0028 (the compiler's
    /// `banners()` decides which show, BAN-2): Main down, Drill late,
    /// Harness unverified, missing capabilities, merged. `history` shows
    /// only under the Scrubber.
    enum BannerKind {
        MainDown,
        DrillLate,
        HarnessUnverified,
        MissingCapabilities,
        Merged,
        History,
    }
}

model_vocabulary! {
    /// The watchdog's two alarms (ADR 0020).
    enum AlarmKind { MainDown, DrillLate }
}

model_vocabulary! {
    /// Which rule raised a Drill late alarm (ADR 0020, 0030): a ticket asked
    /// main for an action too long, or main took no turn 5 minutes after a
    /// ring.
    enum AlarmRule { Ticket, Ring }
}

model_vocabulary! {
    /// Why main is down (ADR 0030): the T3 server gives the T3 reach no
    /// answer, or main's thread is archived, missing or failed.
    enum MainDownReason { T3Silent, Archived, Missing, Failed }
}

model_vocabulary! {
    /// A thread as the T3 reach reads it now (spec "Liveness"): in a turn,
    /// idle, waiting on a person in T3 (a permission prompt), idle with work
    /// in the background, `STALLED` on an API error, `UNKNOWN` (failed for a
    /// cause the reach cannot read), or offline.
    enum ThreadLiveness { InTurn, Idle, Prompt, Background, Stalled, Unknown, Offline }
}

model_vocabulary! {
    /// Whose row a drill row is.
    enum SubjectKind { Effort, Ticket, Lane, Room, Orch, Reviewer }
}

model_vocabulary! {
    /// Why a ticket without a lane is `QUEUED` (spec "The drill's rows"):
    /// its owned files overlap a running lane's; the Sub-session cap; the
    /// OpenAI lane slot; or an ask that stops every dispatch.
    enum QueuedReason { Overlap, Cap, OpenaiSlot, Ask }
}

model_vocabulary! {
    /// Why a row reads `STALLED` (spec "Liveness", a spec choice): an API
    /// error (never counted on the ladder), a step that ended with the
    /// thread idle, or nothing running and nothing said.
    enum StalledCause { ApiError, StepEnded, Silent }
}

model_vocabulary! {
    /// What kind of Document a node links (ADR 0012).
    enum DocumentKind { Ticket, Resolved, Adr, Research, Context, Spec, Other }
}

model_vocabulary! {
    /// Where Bernardo acts on an attention item: on the Board, or in T3.
    enum ActWhere { Board, T3 }
}

model_vocabulary! {
    /// Why a room is offline: its effort is Main down, or its own thread is
    /// offline.
    enum OfflineReason { MainDown, ThreadOffline }
}

model_vocabulary! {
    /// Which staged item a Card's change flags (`wrap`: the Wrap up taking
    /// that Card's recommendation).
    enum StagedItemKind { Answer, Defer, Explore, Reopen, Reply, Wrap }
}

model_vocabulary! {
    /// The fields of a Card an item is staged against: what "Card changed
    /// since you staged this" compares.
    enum SnapshotField { Round, Title, Body, Options, Recommendation, Status, Resolution }
}

model_vocabulary! {
    /// Where a Document is served from: the live file while it exists, else
    /// the newest copy in the effort's folder.
    enum DocumentSource { Live, Copy }
}

// ---------------------------------------------------------------------------
// The safe Markdown subset (ADR 0002)

/// A tree of the safe Markdown subset: every piece of agent prose and every
/// Document reaches the page as one, never as an HTML string. Node types
/// are mdast's names, and text lives only in a leaf's `value`. Raw HTML
/// becomes plain `text`; a fenced block keeps its `lang`, so the page draws
/// a `mermaid` block as a diagram.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MdRoot {
    /// The blocks, in order.
    pub children: Vec<MdBlock>,
}

/// A block node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MdBlock {
    /// A paragraph.
    Paragraph {
        /// Its inline nodes.
        children: Vec<MdInline>,
    },
    /// A heading, depth 1 to 6.
    Heading {
        /// 1 to 6.
        depth: u8,
        /// Its inline nodes.
        children: Vec<MdInline>,
    },
    /// A code block; a `mermaid` one is drawn as a diagram.
    Code {
        /// The fence's language, if any.
        lang: Option<String>,
        /// The code.
        value: String,
    },
    /// A list.
    List {
        /// Numbered or bulleted.
        ordered: bool,
        /// A numbered list's first number.
        start: Option<u32>,
        /// Its items.
        children: Vec<MdListItem>,
    },
    /// A quote.
    Blockquote {
        /// Its blocks.
        children: Vec<MdBlock>,
    },
    /// A table.
    Table {
        /// Each column's alignment.
        align: Vec<Option<MdAlign>>,
        /// Its rows, the header first.
        children: Vec<MdTableRow>,
    },
    /// A rule.
    ThematicBreak,
}

/// One list item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MdListItem {
    /// Its blocks.
    pub children: Vec<MdBlock>,
}

/// One table row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MdTableRow {
    /// Its cells.
    pub children: Vec<MdTableCell>,
}

/// One table cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MdTableCell {
    /// Its inline nodes.
    pub children: Vec<MdInline>,
}

model_vocabulary! {
    /// A table column's alignment.
    enum MdAlign { Left, Right, Center }
}

/// An inline node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MdInline {
    /// Plain text.
    Text {
        /// The text.
        value: String,
    },
    /// Inline code.
    InlineCode {
        /// The code.
        value: String,
    },
    /// A hard line break.
    Break,
    /// Emphasis.
    Emphasis {
        /// Its inline nodes.
        children: Vec<MdInline>,
    },
    /// Strong emphasis.
    Strong {
        /// Its inline nodes.
        children: Vec<MdInline>,
    },
    /// A link the page may follow: an external web link, or one of the
    /// effort's own Documents. Any other link becomes its text.
    Link {
        /// Where it goes.
        href: MdHref,
        /// Its inline nodes.
        children: Vec<MdInline>,
    },
    /// An image of the effort (ADR 0012), fetched on a `media-ticket`. Any
    /// other image (`http(s)`, `data:`) becomes its text.
    Image {
        /// The image.
        image: ImageId,
        /// Its alt text.
        alt: String,
    },
}

/// Where a Markdown link goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MdHref {
    /// An `http(s)` URL, opened in a new tab with no referrer.
    External {
        /// The URL.
        url: WebLink,
    },
    /// One of the effort's Documents, opened on the Board.
    Document {
        /// Its node's ticket segment.
        ticket: DocTicket,
        /// Its name.
        document: DocumentName,
    },
}

// ---------------------------------------------------------------------------
// Node parts

/// A Board Document link on a node (ADR 0007: `/e/<environment>/<effort>/d/<ticket>/<document>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentRef {
    /// What kind of Document.
    pub kind: DocumentKind,
    /// The node's ticket segment.
    pub ticket: DocTicket,
    /// The Document's name, unique within the node's list.
    pub document: DocumentName,
    /// The live path the Record points at.
    pub path: AbsPath,
}

/// An agent attached to a ticket (or to the effort, for an Orch), as the
/// node and its detail draw it (ADR 0028): its provider's logo and model,
/// a speech bubble on a Sub-session, its kind, harness, launcher, branch
/// and "Open in T3".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AttachedAgent {
    /// Its name.
    pub name: AgentName,
    /// Room, helper, Orch, lane or Reviewer.
    pub role: AgentRole,
    /// Whether it is a Sub-session, with a conversation of its own (the
    /// speech bubble); a helper is not.
    pub sub_session: bool,
    /// When it was attached.
    pub since: EpochMs,
    /// Who launched it: the Status Record that attached it.
    pub writer: Writer,
    /// A Sub-session's own thread; `null` for a helper and on a Legacy line.
    pub thread: Option<ThreadId>,
    /// A helper's agent id.
    pub agent_id: Option<AgentId>,
    /// Its provider and model; `null` on a Legacy line.
    pub agent: Option<AgentModel>,
    /// The Harness it runs in; `null` on a Legacy line.
    pub harness: Option<Harness>,
    /// A lane's branch.
    pub branch: Option<BranchName>,
    /// The branch a lane forked from.
    pub base: Option<BranchName>,
    /// A lane's worktree.
    pub worktree: Option<AbsPath>,
    /// "Open in T3": its thread's T3 link, live only, when the T3 reach knows it.
    pub t3: Option<WebLink>,
    /// How the T3 reach reads its thread now; `null` while scrubbing, for a
    /// helper, and on a Legacy effort.
    pub liveness: Option<ThreadLiveness>,
}

/// An agent attached earlier and since detached (explicitly, or by its
/// ticket's state), for the node detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PastAgent {
    /// Its name.
    pub name: AgentName,
    /// Its role.
    pub role: AgentRole,
    /// Its provider and model; `null` on a Legacy line.
    pub agent: Option<AgentModel>,
    /// The Harness it ran in; `null` on a Legacy line.
    pub harness: Option<Harness>,
    /// Who launched it.
    pub writer: Writer,
    /// When it was attached.
    pub since: EpochMs,
    /// When it was detached.
    pub until: EpochMs,
}

/// A ticket's recorded state, as its owner's Record last wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecordedState {
    /// The state.
    pub state: TicketState,
    /// The commit SHA, for ready, accepted and merged.
    pub sha: Option<Sha>,
    /// What a resolved decision ticket resolved into.
    pub resolution: Option<Resolution>,
    /// The write's note.
    pub note: Option<Line>,
    /// The note's tree.
    pub note_md: Option<MdRoot>,
    /// On a verdict: why the Reviewer's other provider was not used (ADR
    /// 0036), shown as "other provider unavailable".
    pub other_provider_unavailable: Option<Line>,
    /// When it was written.
    pub at: EpochMs,
    /// Who wrote it.
    pub writer: Writer,
}

/// One Record's claim on a ticket's state, shown on a broken node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Claim {
    /// The Record.
    pub writer: Writer,
    /// The state it claims.
    pub state: TicketState,
    /// The SHA it claims.
    pub sha: Option<Sha>,
    /// When.
    pub at: EpochMs,
}

/// A node, card or Record line that failed: its one-line error, and since
/// when. Two owners claiming one ticket's state carry both claims; no
/// source has priority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrokenState {
    /// Why, in one line.
    pub error: Line,
    /// Since when (a broken node shows broken from the conflicting write).
    pub since: EpochMs,
    /// The claims, at most two.
    pub claims: Vec<Claim>,
}

/// A room as a node and the Sidebar's live rooms show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomSummary {
    /// The room's number: its decision ticket's.
    pub room: RoomNumber,
    /// Its decision ticket.
    pub ticket: TicketId,
    /// `04`.
    pub label: String,
    /// Its name; `null` when its Record is missing or broken.
    pub name: Option<RoomName>,
    /// Grilling or prototype.
    pub kind: Option<RoomKind>,
    /// What it decides (ADR 0013); `null` when its Record names none.
    #[serde(rename = "type")]
    pub room_type: Option<RoomType>,
    /// As its Record says; `null` when the Record is broken.
    pub status: Option<RoomStatus>,
    /// Its provider and model.
    pub agent: Option<AgentModel>,
    /// Its Harness.
    pub harness: Option<Harness>,
    /// Its thread.
    pub thread: Option<ThreadId>,
    /// "Open in T3", live only.
    pub t3: Option<WebLink>,
    /// How the T3 reach reads its thread now, live only.
    pub liveness: Option<ThreadLiveness>,
    /// Why its Cards are read-only, if they are.
    pub read_only: Option<ReadOnlyReason>,
    /// Set when its Record is broken.
    pub broken: Option<BrokenState>,
    /// Bernardo's Send to it that it has not handled yet (ADR 0046): its
    /// node is working, its words `Send queued` or `with the room`, and it
    /// never Requires attention. `null` when none is outstanding, or when its
    /// Cards are read-only.
    pub outstanding: Option<OutstandingSend>,
}

/// A room's outstanding Send (ADR 0046; CHIP-17): the lowest Send of
/// Bernardo's above its handled mark, queued until T3 accepts it, then with
/// the room until the room handles it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OutstandingSend {
    /// Its number.
    pub n: SendNumber,
    /// When T3 accepted it: with the room since then; `null` while it is
    /// queued.
    pub delivered: Option<EpochMs>,
}

/// The drill's row for one subject, as the model carries it. Live, the
/// daemon's: the diagnosis, since when it has held and since when it has
/// asked for an action (the page draws the ages), the rung, the reason, the
/// action asked, the stray paths. Under the Scrubber, the latest drill
/// record at or before the moment that lists the subject: what main
/// recorded and when (`recordedAt`), with no age, no kind and no action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DrillRowView {
    /// The row's subject.
    pub subject: DrillSubject,
    /// Its diagnosis.
    pub diagnosis: Diagnosis,
    /// Whose row; `null` under the Scrubber.
    pub kind: Option<SubjectKind>,
    /// Since when the diagnosis has held; `null` under the Scrubber.
    pub since: Option<EpochMs>,
    /// Since when it has asked for an action without a break; `null` while
    /// it asks for nothing, and under the Scrubber.
    pub asking_since: Option<EpochMs>,
    /// Its rung, on a row the ladder counts.
    pub rung: Option<Rung>,
    /// The stable cause, in one line.
    pub reason: Line,
    /// A `QUEUED` row's reason, for its chip.
    pub queued: Option<QueuedReason>,
    /// A `STALLED` row's cause.
    pub stalled: Option<StalledCause>,
    /// What it asks of main (or of an Orch); `null` when nothing, and under
    /// the Scrubber.
    pub action: Option<Line>,
    /// The stray paths riding along on it.
    pub strays: Vec<RepoPath>,
    /// Under the Scrubber: when main recorded the drill record it is read
    /// from; `null` live.
    pub recorded_at: Option<EpochMs>,
}

/// A resolved decision ticket's ADR, from its room Record at resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AdrRef {
    /// The ADR file.
    pub path: AbsPath,
    /// Its title, from the Resolution card.
    pub title: Option<Line>,
    /// Its Document, when it is one of the effort's.
    pub document: Option<DocumentName>,
}

/// What every node carries. Its Swimlane and depth are computed from the
/// whole effort, never from the moment compiled, so the Scrubber never
/// moves a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NodeBase {
    /// Its Swimlane.
    pub lane: LaneKey,
    /// Its blocking depth, left to right within the Swimlane.
    pub depth: u32,
    /// How it is drawn.
    pub phase: NodePhase,
    /// Exists at the end but not yet at the moment compiled (the Scrubber):
    /// drawn in its final place.
    pub ghost: bool,
    /// Counts as Requires attention.
    pub attention: bool,
    /// Its Documents.
    pub documents: Vec<DocumentRef>,
    /// Set when it is broken.
    pub broken: Option<BrokenState>,
    /// Its state word, from [`node_state_word`] only (CHIP-11).
    pub state_word: String,
    /// Whether it waits on Bernardo: a view adds "needs you" in words
    /// (CHIP-17).
    pub needs_you: bool,
    /// The state as a view prints it, from [`node_state_text`]:
    /// `⚠ broken`, `claimed · needs you`, `needs you` alone, or the state
    /// word.
    pub state_text: String,
}

/// The agent a ticket's node leads with (ADR 0049).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LeadAgent {
    /// The agent, as the node draws it.
    pub agent: AttachedAgent,
    /// Detached: the ticket's last worker, drawn as when live, its agents
    /// gone (a closed ticket).
    pub past: bool,
}

/// A ticket's node: every chip it shows is a field here (CHIP-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TicketNode {
    /// Its canonical id.
    pub id: TicketId,
    /// Decision or build.
    pub kind: TicketKind,
    /// Its number.
    pub number: u32,
    /// `04` or `B6`, from [`TicketId::label`] (ADR 0007).
    pub label: String,
    /// Its title, from the header.
    pub title: Line,
    /// The header's Type (grilling, prototype, research …), free text as
    /// written. No view draws it (ADR 0049): the Type badge reads
    /// `typeBadge`.
    pub ticket_type: Option<Line>,
    /// Its Ticket type (ADR 0049), the Type badge's and the detail's tag:
    /// its room's type once the room exists; before that the header's Type
    /// line read in the forms `<kind> (<type>)` and `research`; build for a
    /// build ticket. `null` for a line that reads as neither, and for a room
    /// whose Record names no type.
    pub type_badge: Option<TicketType>,
    /// Its room's kind, for the node detail: from the room's Record once the
    /// room exists, before that from the header's `<kind> (<type>)`; `null`
    /// on a build ticket, a research ticket and a line that names none.
    pub room_kind: Option<RoomKind>,
    /// The agent that did the work (ADR 0049): the last room or lane among
    /// its past agents, or on a research ticket its last helper, the
    /// research agent; never a past Reviewer or another helper. A closed
    /// ticket's node draws it as when live. `null` while none has detached.
    pub last_worker: Option<AttachedAgent>,
    /// The agent its node leads with (ADR 0049; CHIP-3): its room or lane,
    /// or a research ticket's helper, while one is attached; else its last
    /// worker, marked past; `null` otherwise. A Reviewer or another helper
    /// never leads: the node draws them after it, or folds them into `+N`.
    pub lead: Option<LeadAgent>,
    /// What every node carries.
    #[serde(flatten)]
    pub node: NodeBase,
    /// Its recorded state; `null` before one is written.
    pub recorded: Option<RecordedState>,
    /// Its derived state, while its recorded state is open or none.
    pub derived: Option<DerivedState>,
    /// S, M or L; `null` counts as M.
    pub size: Option<Size>,
    /// A build ticket's Stage.
    pub stage: Option<Line>,
    /// The Orch whose Group it belongs to.
    pub group: Option<AgentName>,
    /// The Record that writes its state now (after delegation, the Orch).
    pub owner: Writer,
    /// The provider and model a pin of Bernardo's holds it to.
    pub pin: Option<AgentModel>,
    /// A build ticket's owned files.
    pub owns: Vec<OwnedEntry>,
    /// A build ticket's pattern rules.
    pub follows: Vec<RuleId>,
    /// Its agents now: its room, lane, Reviewer and helpers.
    pub agents: Vec<AttachedAgent>,
    /// Agents attached earlier and since detached.
    pub past_agents: Vec<PastAgent>,
    /// A resolved decision ticket's ADR.
    pub adr: Option<AdrRef>,
    /// The tickets it waits on.
    pub blockers: Vec<TicketId>,
    /// The tickets that wait on it.
    pub unblocks: Vec<TicketId>,
    /// A decision ticket's room.
    pub room: Option<RoomSummary>,
    /// The open asks that stop it (a hard stop, Consent ask or Secret Card
    /// that names it).
    pub asks: Vec<AskNumber>,
    /// When it was first recorded.
    pub since: EpochMs,
    /// The drill's row for it (a room's row is its ticket's): live, the
    /// daemon's, none while Main down or Finished; scrubbed, from the latest
    /// drill record at or before the moment that lists it.
    pub drill: Option<DrillRowView>,
    /// The row of its Reviewer, beside its lane's.
    pub reviewer_drill: Option<DrillRowView>,
}

/// One of main's threads, in order: a change of main is a `main-thread`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MainThread {
    /// Its address.
    pub address: RecordAddress,
    /// When it was recorded.
    pub at: EpochMs,
}

/// The effort's PR, as main recorded it and the PR watch saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrView {
    /// Its URL, with any user part and query taken out ([`pr_url_for_model`]).
    pub url: HttpsUrl,
    /// When `pr-open` was written.
    pub since: EpochMs,
    /// When the daemon saw it merged.
    pub merged: Option<EpochMs>,
    /// While the last PR check failed: why, in one line, until the next
    /// success clears it. The PR node draws `PR check failed: <reason>`.
    pub check_failed: Option<Line>,
}

/// The root node: main.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MainNode {
    /// What every node carries.
    #[serde(flatten)]
    pub node: NodeBase,
    /// Main's address now; `null` on a Legacy effort, whose main was never
    /// a T3 thread.
    pub address: Option<RecordAddress>,
    /// Every main thread, in order.
    pub threads: Vec<MainThread>,
    /// Its provider and model, when the T3 reach knows them.
    pub agent: Option<AgentModel>,
    /// "Open in T3", live only.
    pub t3: Option<WebLink>,
    /// Live only: main linked (`true`) or down (`false`).
    pub live: Option<bool>,
    /// Live only: since when main is down.
    pub down_since: Option<EpochMs>,
    /// Live only: how the T3 reach reads main's thread.
    pub liveness: Option<ThreadLiveness>,
    /// Stopped on an open ask that names no ticket.
    pub ask_flag: bool,
    /// The effort's PR.
    pub pr: Option<PrView>,
    /// The Orchs main launched.
    pub agents: Vec<AttachedAgent>,
    /// The drill's row for the effort itself (subject `main`).
    pub drill: Option<DrillRowView>,
}

/// The spec's node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SpecNode {
    /// What every node carries.
    #[serde(flatten)]
    pub node: NodeBase,
}

/// The PR's node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrNode {
    /// What every node carries.
    #[serde(flatten)]
    pub node: NodeBase,
    /// The PR; `null` on a ghost, before `pr-open`.
    pub pr: Option<PrView>,
}

/// Which dashed placeholder.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS, strum::IntoStaticStr,
)]
#[ts(export)]
pub enum PlaceholderId {
    /// The build tickets to come.
    #[serde(rename = "placeholder:build")]
    #[strum(serialize = "placeholder:build")]
    Build,
    /// The PR to come.
    #[serde(rename = "placeholder:pr")]
    #[strum(serialize = "placeholder:pr")]
    Pr,
}

/// A dashed placeholder for the build tickets or the PR, until a build
/// ticket is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaceholderNode {
    /// Which placeholder.
    pub id: PlaceholderId,
    /// What every node carries.
    #[serde(flatten)]
    pub node: NodeBase,
}

/// A node of the graph, main first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ModelNode {
    /// The root.
    Main(Box<MainNode>),
    /// A ticket.
    Ticket(Box<TicketNode>),
    /// The spec.
    Spec(Box<SpecNode>),
    /// The PR.
    Pr(Box<PrNode>),
    /// A placeholder.
    Placeholder(Box<PlaceholderNode>),
}

impl ModelNode {
    /// What every node carries.
    pub fn base(&self) -> &NodeBase {
        match self {
            Self::Main(n) => &n.node,
            Self::Ticket(n) => &n.node,
            Self::Spec(n) => &n.node,
            Self::Pr(n) => &n.node,
            Self::Placeholder(n) => &n.node,
        }
    }

    /// What every node carries, to change.
    pub fn base_mut(&mut self) -> &mut NodeBase {
        match self {
            Self::Main(n) => &mut n.node,
            Self::Ticket(n) => &mut n.node,
            Self::Spec(n) => &mut n.node,
            Self::Pr(n) => &mut n.node,
            Self::Placeholder(n) => &mut n.node,
        }
    }

    /// The node's id.
    pub fn id(&self) -> NodeId {
        match self {
            Self::Main(_) => NodeId::main(),
            Self::Ticket(n) => NodeId::ticket(&n.id),
            Self::Spec(_) => NodeId("spec".to_owned()),
            Self::Pr(_) => NodeId("pr".to_owned()),
            Self::Placeholder(n) => NodeId(<&'static str>::from(n.id).to_owned()),
        }
    }

    /// Sets `stateWord`, `needsYou` and `stateText` from the node's other
    /// fields: the one place the compiler stamps them (CHIP-11).
    pub fn stamp_state(&mut self) {
        let word = node_state_word(self);
        let needs_you = node_needs_you(self);
        let text = node_state_text(self);
        let base = self.base_mut();
        base.state_word = word.to_owned();
        base.needs_you = needs_you;
        base.state_text = text;
    }
}

/// A blocking edge: `to` waits on `from`. Every ticket is rooted at main.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Edge {
    /// The blocker.
    pub from: NodeId,
    /// The node that waits.
    pub to: NodeId,
}

/// A Swimlane, top to bottom: main, research, decisions, spec, one per
/// Group or Stage (or build), then ship.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Lane {
    /// Its key.
    pub key: LaneKey,
    /// Its title.
    pub title: String,
    /// A Group's Orch, shown in its lane label with its logo and model.
    pub orch: Option<AttachedAgent>,
}

/// What a collapsible block carries: the decisions block, a Group, a Stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockBase {
    /// Its collapse key.
    pub key: CollapseKey,
    /// Rolled up from its tickets; `null` while it has none.
    pub state: Option<NodePhase>,
    /// Collapsed when nothing in it is live.
    pub collapsed_by_default: bool,
    /// This device's choice if it made one, else the default.
    pub collapsed: bool,
    /// Its tickets.
    pub tickets: Vec<TicketId>,
}

/// A Group: an Orch's build tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Group {
    /// What a block carries.
    #[serde(flatten)]
    pub block: BlockBase,
    /// The Orch.
    pub orch: AgentName,
    /// The Orch's attachment, or `null` while it is not attached.
    pub orch_agent: Option<AttachedAgent>,
    /// From the Orch's `group` write; `null` until it writes one.
    pub title: Option<Line>,
}

/// A Stage of build tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Stage {
    /// What a block carries.
    #[serde(flatten)]
    pub block: BlockBase,
    /// Its name.
    pub name: Line,
}

// ---------------------------------------------------------------------------
// Main's asks (ADR 0026, 0028, 0030)

/// The trees of a Card's agent prose, beside its raw fields; lists run
/// parallel to the Card's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MdOption {
    /// The option's letter.
    pub letter: OptionLetter,
    /// Its text's tree.
    pub text: MdRoot,
}

/// A recommendation's trees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MdRecommendation {
    /// Its text's tree.
    pub text: MdRoot,
    /// Why, as a tree.
    pub why: MdRoot,
}

/// An ask's Card prose as trees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AskCardMd {
    /// The body's tree.
    pub body: MdRoot,
    /// One per option.
    pub options: Vec<MdOption>,
    /// The recommendation's trees.
    pub recommendation: Option<MdRecommendation>,
}

/// Where an ask stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AskStatus {
    /// Open, with no answer yet.
    Open,
    /// Answered on the Board and dispatched to main, which has not recorded
    /// it yet (`agent-flow ask pending` shows it).
    Sent {
        /// The ask log line.
        n: AskLogNumber,
        /// When Bernardo answered.
        at: EpochMs,
        /// What he answered; `null` for a Secret Card, whose value is never
        /// shown again.
        answer: Option<AskAnswer>,
    },
    /// Closed by main's `ask-closed`.
    Closed {
        /// When main recorded it.
        at: EpochMs,
        /// The answer; `null` for a Secret Card.
        answer: Option<AskAnswer>,
        /// Through the ask log, or "via conversation".
        via: AskVia,
    },
}

/// Where a Secret Card's value is: never stored, stored in its file, or
/// deleted once main read it. The value itself never reaches the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SecretState {
    /// Nothing sent yet.
    Empty,
    /// Kept in its file, a 0600 file only Bernardo can read.
    Stored {
        /// When it was stored (or replaced).
        at: EpochMs,
        /// The file main is told.
        path: AbsPath,
    },
    /// Deleted when main first read it.
    Deleted {
        /// When.
        at: EpochMs,
    },
}

/// One of main's asks as the effort page's "Main asks you" draws it: a
/// Card (ADR 0028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AskView {
    /// Its number in the effort.
    pub ask: AskNumber,
    /// FYI, hard stop, consent, secret or PR.
    pub kind: AskKind,
    /// The one ticket it stops; `null` stops every dispatch.
    pub ticket: Option<TicketId>,
    /// When it opened.
    pub since: EpochMs,
    /// The Card; `null` on a Legacy ask, which had none.
    pub card: Option<AskCard>,
    /// The Card's prose as trees.
    pub md: Option<AskCardMd>,
    /// Open, sent or closed.
    pub status: AskStatus,
    /// A Secret Card's value: where it is, never what it is.
    pub secret: Option<SecretState>,
    /// An open ask on a Finished effort: "left open when the effort finished".
    pub left_open: bool,
}

// ---------------------------------------------------------------------------
// Requires attention

/// An open Card as a list shows it: its id and its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CardHead {
    /// The Card.
    pub id: CardId,
    /// Its title's tree.
    pub title: MdRoot,
}

/// A room as an attention item names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AttentionRoom {
    /// The room.
    pub room: RoomNumber,
    /// Its decision ticket.
    pub ticket: TicketId,
    /// `04`.
    pub label: String,
    /// Its ticket's title.
    pub title: Line,
    /// Its name.
    pub name: Option<RoomName>,
    /// Grilling or prototype.
    pub kind: RoomKind,
    /// What it decides.
    #[serde(rename = "type")]
    pub room_type: Option<RoomType>,
    /// Its provider and model.
    pub agent: Option<AgentModel>,
    /// The next open Card, so Bernardo can judge its weight.
    pub next_card: Option<CardHead>,
    /// Every open Card, in order.
    pub open_cards: Vec<CardHead>,
    /// A prototype room's Prototype version.
    pub prototype: Option<PrototypeVersion>,
    /// Its thread is offline: Sends to it queue.
    pub offline: bool,
}

/// The thread waiting on a person in T3 (a permission prompt).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromptThread {
    /// Whose thread: main's, or an agent's.
    pub role: Option<AgentRole>,
    /// The agent's name; `null` for main.
    pub name: Option<AgentName>,
    /// Its ticket; `null` for main and an Orch.
    pub ticket: Option<TicketId>,
    /// The thread.
    pub thread: ThreadId,
    /// "Open in T3".
    pub t3: Option<WebLink>,
}

/// What an attention item is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AttentionSubject {
    /// A room waiting for a Send.
    Room {
        /// The room.
        room: AttentionRoom,
    },
    /// One of main's open asks.
    Ask {
        /// The ask.
        ask: AskNumber,
        /// Its kind.
        ask_kind: AskKind,
        /// The ticket it stops.
        ticket: Option<TicketId>,
        /// Its Card's title; `null` on a Legacy ask.
        title: Option<Line>,
    },
    /// A thread waiting on a person in T3.
    Prompt {
        /// The thread.
        thread: PromptThread,
    },
    /// Main down, once its alarm is raised.
    Down {
        /// The alarm.
        alarm: Alarm,
        /// "Open in T3" on main's thread.
        t3: Option<WebLink>,
    },
    /// Drill late.
    Late {
        /// The alarm.
        alarm: Alarm,
        /// "Open in T3" on main's thread.
        t3: Option<WebLink>,
    },
}

/// One item that Requires attention. The effort's set holds every item,
/// ordered by how long it has waited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AttentionItem {
    /// Stable within a compile: `<effort>/<kind>[/<what>]`.
    pub id: String,
    /// Its effort.
    pub effort: EffortId,
    /// Its effort's name: the compiled effort name, which pushes read
    /// (PSH-5).
    pub effort_title: String,
    /// Since when it has waited.
    pub since: EpochMs,
    /// Where Bernardo acts on it.
    #[serde(rename = "where")]
    pub act_where: ActWhere,
    /// What it is.
    pub subject: AttentionSubject,
}

// ---------------------------------------------------------------------------
// Banners and the alarm

/// The effort's standing alarm (ADR 0020), at most one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Alarm {
    /// Main down or Drill late.
    pub kind: AlarmKind,
    /// A Drill late alarm's rule; `null` for Main down.
    pub rule: Option<AlarmRule>,
    /// Since when.
    pub since: EpochMs,
    /// Why, in one line.
    pub reason: Line,
    /// While no push for it was sent: why not, shown as
    /// `push not sent: <reason>` (PSH-6).
    pub push_not_sent: Option<Line>,
}

/// A missing optional capability, as the Harness file words it (ADR 0028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MissingCapability {
    /// Its id in the Harness file.
    pub id: CapabilityId,
    /// The capability, in the file's words.
    pub capability: Line,
    /// What is lost without it.
    pub lost: Line,
}

/// A Banner: one thing about the whole effort, under the top bar. Each
/// variant carries everything the page draws (BAN-1); its title is
/// [`crate::words::banner_title`] (BAN-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Banner {
    /// Main cannot be reached.
    MainDown {
        /// Since when.
        since: EpochMs,
        /// Why.
        reason: MainDownReason,
        /// "Open in T3" on main's thread.
        t3: Option<WebLink>,
        /// While no push for it was sent: why not.
        push_not_sent: Option<Line>,
        /// Whether Abandon is offered: the effort is not Finished (BAN-6).
        abandon_offered: bool,
    },
    /// Main is linked but not acting (the build only).
    DrillLate {
        /// The rule that raised it.
        rule: AlarmRule,
        /// Since when.
        since: EpochMs,
        /// Why, in one line.
        reason: Line,
        /// "Open in T3" on main's thread.
        t3: Option<WebLink>,
        /// While no push for it was sent: why not.
        push_not_sent: Option<Line>,
    },
    /// The running harness or T3 is newer than the last Harness
    /// verification; it blocks nothing.
    HarnessUnverified {
        /// The harness.
        harness: Harness,
        /// The versions running now, as the reach reports them.
        running: Line,
        /// The versions the last verification passed on; `null` for never.
        verified: Option<Line>,
    },
    /// Optional capabilities the last Harness verification found missing: a
    /// neutral Banner, folded to one line per device.
    MissingCapabilities {
        /// The harness.
        harness: Harness,
        /// Each capability and what is lost without it.
        capabilities: Vec<MissingCapability>,
    },
    /// The PR merged: the effort is Finished.
    Merged {
        /// When.
        at: EpochMs,
        /// The PR.
        url: HttpsUrl,
        /// Whether Settle is offered: nothing requires attention (ADR
        /// 0001, BAN-6).
        settle_offered: bool,
    },
    /// Under the Scrubber: the effort as it was at a moment.
    History {
        /// The moment.
        at: EpochMs,
    },
}

impl Banner {
    /// Its kind.
    pub fn kind(&self) -> BannerKind {
        match self {
            Self::MainDown { .. } => BannerKind::MainDown,
            Self::DrillLate { .. } => BannerKind::DrillLate,
            Self::HarnessUnverified { .. } => BannerKind::HarnessUnverified,
            Self::MissingCapabilities { .. } => BannerKind::MissingCapabilities,
            Self::Merged { .. } => BannerKind::Merged,
            Self::History { .. } => BannerKind::History,
        }
    }

    /// Its title, written once in `BANNER_TITLES` (BAN-12).
    pub fn title(&self) -> &'static str {
        words::banner_title(self.kind())
    }
}

// ---------------------------------------------------------------------------
// ETA, NEXT, liveness and main's live line

/// A ticket kind's share of what is left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "status",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum EtaPart {
    /// Its tickets left and the active time they take at its throughput.
    Estimate {
        /// Tickets left.
        tickets: u32,
        /// Active time they take.
        active: Millis,
    },
    /// Not enough history yet.
    InsufficientData,
    /// No ticket of the kind registered yet.
    NoTicketsYet,
    /// No build ticket yet: as many as earlier finished efforts had are assumed.
    Assumed {
        /// Tickets assumed.
        tickets: u32,
        /// Active time they take.
        active: Millis,
    },
    /// Every ticket of the kind is done.
    Done,
}

/// What waits on Bernardo now, as the ETA names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EtaYourTime {
    /// Rooms waiting for a Send.
    pub rooms: u32,
    /// Each open ask's kind.
    pub asks: Vec<AskKind>,
    /// Threads waiting on a person in T3.
    pub prompts: u32,
    /// The standing alarm's kind.
    pub alarm: Option<AlarmKind>,
}

/// Why nothing is moving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EtaStalled {
    /// Main is down, or nothing was written for a while with nothing
    /// waiting on Bernardo.
    pub reason: EtaStallReason,
    /// Since when.
    pub since: EpochMs,
}

model_vocabulary! {
    /// Why the ETA names the work left and no finish time.
    enum EtaStallReason { MainDown, Quiet }
}

/// The ETA, live only. `text` is exactly what the Status band shows and
/// `agent-flow eta` prints. It learns only from this Environment's own
/// finished efforts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Eta {
    /// The text.
    pub text: String,
    /// When it was worked out.
    pub at: EpochMs,
    /// Likely wall time to the finish.
    pub likely: Option<Millis>,
    /// The optimistic end of its range.
    pub optimistic: Option<Millis>,
    /// The pessimistic end of its range.
    pub pessimistic: Option<Millis>,
    /// Active work left, before the calendar.
    pub active: Option<Millis>,
    /// The decision tickets' share.
    pub decision: EtaPart,
    /// The build tickets' share.
    pub build: EtaPart,
    /// "waiting on you now: …".
    pub your_time: EtaYourTime,
    /// Set while nothing is moving; `null` on a Finished effort.
    pub stalled: Option<EtaStalled>,
}

/// One orchestrator's NEXT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NextLine {
    /// Whose.
    pub writer: Writer,
    /// The line.
    pub line: Line,
    /// Its tree.
    pub md: MdRoot,
    /// When.
    pub at: EpochMs,
}

/// The harness main runs in, and whether its version passed a Harness
/// verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HarnessCheck {
    /// The harness.
    pub harness: Harness,
    /// The versions running now; `null` when the reach does not say.
    pub running: Option<Line>,
    /// Whether the last Harness verification passed on them.
    pub verified: bool,
}

/// Liveness, live only (ADR 0006, 0030): computed from the T3 reach and
/// never recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Liveness {
    /// The T3 reach gets an answer from T3 now.
    pub t3_answers: bool,
    /// Main's thread is readable through the reach now (Linked).
    pub linked: bool,
    /// Main is not down.
    pub main_live: bool,
    /// Since when main is down.
    pub main_down_since: Option<EpochMs>,
    /// Main's harness and its verification.
    pub harness: Option<HarnessCheck>,
}

/// Main's turn, as the T3 reach reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "state",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MainTurn {
    /// In a turn since then.
    InTurn {
        /// Since when.
        since: EpochMs,
    },
    /// Idle since then.
    Idle {
        /// Since when.
        since: EpochMs,
    },
    /// The reach cannot say.
    Unknown,
}

/// The tickets whose rows ask main for an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MainWaiting {
    /// How many, at least 1.
    pub count: u32,
    /// Since when the oldest has asked.
    pub oldest_since: EpochMs,
}

/// The Sub-session count against the cap (ADR 0033, 0036), from Records
/// alone: rooms not resolved or dropped, Orchs whose Group is not all
/// merged, lanes not merged or cancelled, and Reviewers attached and not
/// detached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubSessionCount {
    /// Open now.
    pub open: u32,
    /// The cap, [`SUB_SESSION_CAP`].
    pub cap: u32,
}

/// The Sub-session cap: 10 per effort (ADR 0033).
pub const SUB_SESSION_CAP: u32 = 10;

/// Main's live line (spec "Main's live line"): live only, none while Main
/// down or on a Finished effort. A composed line (CHIP-15):
/// `main: in a turn 6m · 2 tickets waiting, oldest 12m · Sub-sessions 4 of 10`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MainLine {
    /// Main's turn.
    pub turn: MainTurn,
    /// The tickets waiting on main; `null` when none.
    pub waiting: Option<MainWaiting>,
    /// The Sub-session count.
    pub sub_sessions: SubSessionCount,
}

const MINUTE_MS: u64 = 60_000;

/// An age as the drill's chip and main's line print it: `6m`, `3h 20m`,
/// `2d 4h` (whole minutes, rounded down). Built from `words.ts`' pieces
/// only: a number, then [`words::AGE_MINUTES`], [`words::AGE_HOURS`] or
/// [`words::AGE_DAYS`]; two parts joined by [`words::SPACE`].
pub fn age_text(ms: Millis) -> String {
    use words::{AGE_DAYS, AGE_HOURS, AGE_MINUTES, SPACE};
    let m = ms.0 / MINUTE_MS;
    if m < 60 {
        return format!("{m}{AGE_MINUTES}");
    }
    let h = m / 60;
    if h < 24 {
        return if m.is_multiple_of(60) {
            format!("{h}{AGE_HOURS}")
        } else {
            format!("{h}{AGE_HOURS}{SPACE}{}{AGE_MINUTES}", m % 60)
        };
    }
    let d = h / 24;
    if h.is_multiple_of(24) {
        format!("{d}{AGE_DAYS}")
    } else {
        format!("{d}{AGE_DAYS}{SPACE}{}{AGE_HOURS}", h % 24)
    }
}

/// Main's line as one composed status line, at `now`, as `agent-flow show`
/// prints it. The page composes the same from `words.ts`, in this order:
///
/// 1. [`words::MAIN_LINE`] and [`words::LABEL_JOIN`] (`main: `);
/// 2. the turn: `LIVENESS_WORDS["in-turn"]` or `LIVENESS_WORDS.idle`, a
///    [`words::SPACE`] and its age ([`age_text`]), or
///    [`words::TURN_UNKNOWN`];
/// 3. [`words::JOIN`], then the tickets waiting on main: the count, a
///    `SPACE`, [`words::TICKET_WAITING`] (for 1) or
///    [`words::TICKETS_WAITING`], a `SPACE` and the oldest one's age; or
///    [`words::NOTHING_WAITING`];
/// 4. [`words::JOIN`], then [`sub_sessions_text`].
///
/// `main: in a turn 6m · 2 tickets waiting, oldest 12m · Sub-sessions 4 of 10`.
pub fn main_line_text(line: &MainLine, now: EpochMs) -> String {
    use words::{JOIN, SPACE};
    let age = |since: EpochMs| age_text(Millis(now.0.saturating_sub(since.0)));
    let turn = match line.turn {
        MainTurn::InTurn { since } => {
            format!(
                "{}{SPACE}{}",
                words::liveness_word(ThreadLiveness::InTurn),
                age(since)
            )
        }
        MainTurn::Idle { since } => {
            format!(
                "{}{SPACE}{}",
                words::liveness_word(ThreadLiveness::Idle),
                age(since)
            )
        }
        MainTurn::Unknown => words::TURN_UNKNOWN.to_owned(),
    };
    let waiting = match &line.waiting {
        None => words::NOTHING_WAITING.to_owned(),
        Some(w) => {
            let tickets = if w.count == 1 {
                words::TICKET_WAITING
            } else {
                words::TICKETS_WAITING
            };
            format!("{}{SPACE}{tickets}{SPACE}{}", w.count, age(w.oldest_since))
        }
    };
    format!(
        "{}{}{turn}{JOIN}{waiting}{JOIN}{}",
        words::MAIN_LINE,
        words::LABEL_JOIN,
        sub_sessions_text(&line.sub_sessions),
    )
}

/// `Sub-sessions 4 of 10`: [`words::SUB_SESSIONS`], the count, [`words::OF`]
/// and the cap, each joined by [`words::SPACE`].
pub fn sub_sessions_text(count: &SubSessionCount) -> String {
    use words::{OF, SPACE, SUB_SESSIONS};
    format!(
        "{SUB_SESSIONS}{SPACE}{}{SPACE}{OF}{SPACE}{}",
        count.open, count.cap
    )
}

// ---------------------------------------------------------------------------
// The effort model

/// One write on the Scrubber: when, who, and the effort's phase after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortMoment {
    /// When.
    pub at: EpochMs,
    /// A Record's writer; `null` for the daemon's merged fact.
    pub writer: Option<Writer>,
    /// The effort's phase after it.
    pub phase: EffortPhase,
}

/// A Finished effort's merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Finished {
    /// When the daemon saw the PR merged.
    pub at: EpochMs,
    /// The PR.
    pub url: HttpsUrl,
}

/// A Settled effort, a fact its Environment keeps (ADR 0031, 0034, 0044).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Settled {
    /// When Bernardo settled it.
    pub at: EpochMs,
}

/// An Abandoned effort: it comes back if a main registers again; a Legacy
/// one never does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Abandoned {
    /// When Bernardo abandoned it; `null` for a Legacy effort, abandoned for good.
    pub at: Option<EpochMs>,
    /// Since when its main was down.
    pub main_down_since: Option<EpochMs>,
}

/// The effort's flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortFlags {
    /// Its PR merged.
    pub finished: Option<Finished>,
    /// Abandoned.
    pub abandoned: Option<Abandoned>,
    /// On the Settled shelf.
    pub settled: Option<Settled>,
    /// A matt-board effort (ADR 0032): read-only for good, no liveness, no
    /// delivery, the `matt-board` chip.
    pub legacy: bool,
}

/// The Scrubber's range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TimeRange {
    /// The `open` write.
    pub start: EpochMs,
    /// The last write, or now, live.
    pub end: EpochMs,
}

/// An effort's Project as the page draws it (ADR 0043, 0044): T3's project
/// its main belongs to, or, with none, the Repo name and the folder. The
/// compiler builds it once (`agent_flow_compiler::project`); every view
/// draws it as served.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortProject {
    /// T3's id for the Project; `null` when the effort has none (a Legacy
    /// effort, or one T3 never named).
    pub id: Option<ProjectId>,
    /// Its name: T3's title for it, exactly as T3 shows it, or the Repo
    /// name when there is no Project.
    pub name: String,
    /// What its mark draws.
    pub mark: ProjectMark,
    /// T3's derived monogram for its name, which the mark draws when the
    /// Project has no icon or its image fails; `null` with no Project.
    pub monogram: Option<Monogram>,
}

/// What a Project mark draws (ADR 0043, 0045): the image T3 finds for the
/// Project, by its content hash; T3's explicit icon (a Lucide icon, an
/// emoji, a monogram); T3's derived monogram when it has neither; or the
/// folder for an effort with no Project. Its tag is a [`ProjectMarkKind`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ProjectMark {
    /// The image T3 finds for the Project, whose bytes the daemon holds:
    /// the page fetches it on the icon route,
    /// `/api/projects/:project/icon/:hash`.
    Image {
        /// Its content hash.
        hash: IconHash,
    },
    /// A Lucide icon, by its kebab-case name, in one of T3's colours.
    Lucide {
        /// The icon's name (`rocket`).
        name: Line,
        /// Its colour.
        color: ProjectIconColor,
    },
    /// An emoji, drawn as text.
    Emoji {
        /// The emoji.
        emoji: Line,
    },
    /// A monogram: the Project's own, or T3's derived one.
    Monogram {
        /// Its letters (`MW`).
        text: String,
        /// Its colour.
        color: ProjectIconColor,
    },
    /// The neutral folder of an effort with no Project.
    Folder,
}

impl ProjectMark {
    /// Its kind, the vocabulary the page and the docs name it by.
    pub const fn kind(&self) -> ProjectMarkKind {
        match self {
            Self::Image { .. } => ProjectMarkKind::Image,
            Self::Lucide { .. } => ProjectMarkKind::Lucide,
            Self::Emoji { .. } => ProjectMarkKind::Emoji,
            Self::Monogram { .. } => ProjectMarkKind::Monogram,
            Self::Folder => ProjectMarkKind::Folder,
        }
    }
}

/// A monogram: its letters and its colour, as T3 draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Monogram {
    /// Its letters.
    pub text: String,
    /// Its colour.
    pub color: ProjectIconColor,
}

/// The effort model (ADR 0002): what the `effort` route serves, live or at
/// a moment, and what `agent-flow show` prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortModel {
    /// The effort.
    pub effort: EffortId,
    /// Its Environment; `null` on a Legacy effort.
    pub environment: Option<EnvironmentId>,
    /// The effort name (ADR 0043): its Project's name, or its Repo name,
    /// then the `open` title, compiled once. Always served; optional so a
    /// body without it still reads (API-7), the page's protocol-1 adapter
    /// filling it.
    pub name: Option<String>,
    /// Its Project. Always served; optional as `name` is, the adapter
    /// filling a protocol-1 body's with no Project.
    pub project: Option<EffortProject>,
    /// The `open` write's few words, as main wrote them.
    pub subtitle: Option<Line>,
    /// The repo root.
    pub repo_root: AbsPath,
    /// The scratch dir.
    pub scratch_dir: AbsPath,
    /// Live (now) or replayed at `at`.
    pub live: bool,
    /// The moment compiled.
    pub at: EpochMs,
    /// The Scrubber's range.
    pub range: TimeRange,
    /// Every write across the whole effort, whatever `at` is.
    pub moments: Vec<EffortMoment>,
    /// Finished, abandoned, settled, Legacy.
    pub flags: EffortFlags,
    /// Its phase.
    pub phase: EffortPhase,
    /// Every node, main first.
    pub nodes: Vec<ModelNode>,
    /// Every edge.
    pub edges: Vec<Edge>,
    /// The Swimlanes, top to bottom.
    pub lanes: Vec<Lane>,
    /// The decisions block.
    pub decisions: BlockBase,
    /// The Groups.
    pub groups: Vec<Group>,
    /// The Stages.
    pub stages: Vec<Stage>,
    /// Every room.
    pub rooms: Vec<RoomSummary>,
    /// Main's asks, open ones first, oldest first, then the answered ones.
    pub asks: Vec<AskView>,
    /// The one Requires-attention set, computed once, longest waiting first.
    pub attention: Vec<AttentionItem>,
    /// The Banners, in stacking order.
    pub banners: Vec<Banner>,
    /// The Banners this device folded to one line.
    pub folded_banners: Vec<BannerKind>,
    /// Broken Record lines that belong to no node.
    pub broken: Vec<BrokenState>,
    /// The Sub-session count, from Records alone.
    pub sub_sessions: SubSessionCount,
    /// Live only.
    pub liveness: Option<Liveness>,
    /// Live only.
    pub eta: Option<Eta>,
    /// Live only: each orchestrator's NEXT, main's first.
    pub next: Option<Vec<NextLine>>,
    /// Live only, none on a Finished effort.
    pub alarm: Option<Alarm>,
    /// Live only, none while Main down or on a Finished effort.
    pub main_line: Option<MainLine>,
}

impl EffortModel {
    /// The root node, main.
    pub fn main(&self) -> Option<&MainNode> {
        match self.nodes.first() {
            Some(ModelNode::Main(main)) => Some(main),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// The state word (CHIP-11)

/// A ticket whose recorded state is open, or that has none.
fn recorded_open(ticket: &TicketNode) -> bool {
    ticket
        .recorded
        .as_ref()
        .is_none_or(|r| r.state == TicketState::Open)
}

/// A node's state word, in ADR 0004's fixed vocabularies: the one word the
/// graph, the node detail, the phone's list and `agent-flow show` print.
///
/// - a ticket: `Send queued` or `with the room` while its room has an
///   outstanding Send and it works (CHIP-17); else its recorded state,
///   or its phase word while that is open or none (next or ready to start,
///   working while an agent is attached, waiting while it waits on
///   Bernardo);
/// - main: merged once its PR merged, down, stopped on an ask, done, else
///   running;
/// - the spec: "being written" while working, else its phase word;
/// - the PR: "not open yet" on a ghost, merged or open;
/// - a placeholder: its phase word.
///
/// A broken node shows "⚠ broken" in place of it, and a view adds "needs
/// you"; neither is a state word ([`node_state_text`] prints both).
pub fn node_state_word(node: &ModelNode) -> &'static str {
    let phase = words::phase_word(node.base().phase);
    match node {
        ModelNode::Ticket(t) => match (&t.recorded, outstanding_send(t)) {
            (_, Some(send)) => words::outstanding_send_word(send),
            (Some(r), None) if r.state != TicketState::Open => r.state.into(),
            _ => phase,
        },
        ModelNode::Main(m) => {
            if m.pr.as_ref().is_some_and(|pr| pr.merged.is_some()) {
                words::STATE_MERGED
            } else if m.live == Some(false) {
                words::STATE_DOWN
            } else if m.ask_flag {
                words::STATE_STOPPED_ON_ASK
            } else if m.node.phase == NodePhase::Done {
                words::STATE_DONE
            } else {
                words::STATE_RUNNING
            }
        }
        ModelNode::Spec(s) => {
            if s.node.phase == NodePhase::Working {
                words::STATE_BEING_WRITTEN
            } else {
                phase
            }
        }
        ModelNode::Pr(p) => {
            if p.node.ghost || p.pr.is_none() {
                words::STATE_NOT_OPEN_YET
            } else if p.pr.as_ref().is_some_and(|pr| pr.merged.is_some()) {
                words::STATE_MERGED
            } else {
                words::STATE_OPEN
            }
        }
        ModelNode::Placeholder(_) => phase,
    }
}

/// A ticket's room's outstanding Send while the ticket works on it (not
/// done, and no ask stops it): its state word is the Send's (CHIP-17).
fn outstanding_send(t: &TicketNode) -> Option<&OutstandingSend> {
    if t.node.phase != NodePhase::Working {
        return None;
    }
    t.room.as_ref().and_then(|r| r.outstanding.as_ref())
}

/// Whether a view adds "needs you": a ticket waits on Bernardo exactly
/// while its phase is waiting (its room waits for a Send and none of his is
/// outstanding, or an ask stops it; CHIP-17).
pub fn node_needs_you(node: &ModelNode) -> bool {
    matches!(node, ModelNode::Ticket(t) if t.node.phase == NodePhase::Waiting)
}

/// The state as a view prints it (CHIP-17): "⚠ broken" alone on a broken
/// node (ADR 0007), `claimed · needs you` after a recorded state, `needs
/// you` alone while that is open or none, else the state word.
pub fn node_state_text(node: &ModelNode) -> String {
    if node.base().broken.is_some() {
        return words::BROKEN.to_owned();
    }
    let word = node_state_word(node);
    match node {
        ModelNode::Ticket(t) if node_needs_you(node) => {
            if recorded_open(t) {
                words::NEEDS_YOU.to_owned()
            } else {
                format!("{word}{}{}", words::JOIN, words::NEEDS_YOU)
            }
        }
        _ => word.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// The room view

/// The trees of a Card's agent prose, beside its raw fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CardMd {
    /// The title's tree.
    pub title: MdRoot,
    /// The body's tree.
    pub body: MdRoot,
    /// One per option.
    pub options: Vec<MdOption>,
    /// The recommendation's trees.
    pub recommendation: Option<MdRecommendation>,
    /// One per thread entry.
    pub thread: Vec<MdRoot>,
    /// A recorded text answer's tree.
    pub answer_text: Option<MdRoot>,
    /// One per explore row: its pros and cons.
    pub explore: Option<Vec<MdProsCons>>,
    /// The Resolution card's decision and assumptions.
    pub resolution: Option<MdResolution>,
}

/// An explore row's pros and cons as trees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MdProsCons {
    /// The pros.
    pub pros: MdRoot,
    /// The cons.
    pub cons: MdRoot,
}

/// The Resolution card's prose as trees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MdResolution {
    /// The decision.
    pub decision: MdRoot,
    /// One per assumption.
    pub assumptions: Vec<MdRoot>,
}

/// One Card in the room view: the folded Card with its trees, or the
/// broken Card's error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CardView {
    /// A Card that folded.
    Card {
        /// The Card.
        card: Box<Card>,
        /// Its prose as trees.
        md: Box<CardMd>,
        /// Its Send state (ADR 0046), read from the Send log and the
        /// Record; `null` for none.
        send: Option<CardSendState>,
    },
    /// A Card whose writes do not fold.
    Broken {
        /// Its id as written.
        id: String,
        /// Why.
        broken: BrokenState,
    },
}

/// A Card's Send state (ADR 0046): what became of what Bernardo sent on
/// it. No Card status: it is read from the Send log and the room's Record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CardSendState {
    /// A Sent Card: a Send the room has not handled carries it, so it is
    /// locked.
    Sent {
        /// The Send.
        n: SendNumber,
        /// When T3 accepted the Send: with the room since then; `null`
        /// while it is queued.
        delivered: Option<EpochMs>,
        /// The answer the Send carries on it; `null` when it carries
        /// another action (a thread entry, a defer, a reopen, an explore).
        answer: Option<AnswerChoice>,
    },
    /// The room took the answer of a Send in.
    TakenIn {
        /// The Send whose answer it recorded.
        n: SendNumber,
        /// When the room recorded it.
        at: EpochMs,
    },
    /// The room handled the Send that carried an answer to it without
    /// taking the answer in, and the Card is open again.
    AskedBack {
        /// The last handled Send that carried an answer to it.
        n: SendNumber,
        /// The answer that Send carried.
        answer: AnswerChoice,
        /// The room's thread entries on it since that Send.
        thread_new: u32,
    },
    /// Answered, and followed up in a later Round by the Card that depends
    /// on it.
    ContinuedIn {
        /// The follow-up Card.
        card: CardId,
    },
}

/// The Prototype's prose as trees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrototypeMd {
    /// The question.
    pub question: MdRoot,
    /// The note.
    pub note: MdRoot,
    /// One per feedback entry.
    pub feedback: Vec<MdRoot>,
}

/// The Prototype beside the Card. Its file is served by the Prototype
/// listener on a `media-ticket`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrototypeView {
    /// The Prototype as folded.
    pub prototype: Prototype,
    /// Its prose as trees.
    pub md: PrototypeMd,
}

/// The room's folded Record, for the room view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomRecordView {
    /// Its name.
    pub name: RoomName,
    /// Grilling or prototype.
    pub kind: RoomKind,
    /// What it decides.
    #[serde(rename = "type")]
    pub room_type: Option<RoomType>,
    /// Waiting, working or resolved.
    pub status: RoomStatus,
    /// When status last changed.
    pub since: EpochMs,
    /// The last Send number it handled; 0 for none.
    pub handled: u32,
    /// Its thread.
    pub address: Option<RecordAddress>,
    /// Its provider and model.
    pub agent: Option<AgentModel>,
    /// At resolution: the ADR, or terms only.
    pub resolution: Option<RoomResolution>,
    /// Its Cards, in the order first written.
    pub cards: Vec<CardView>,
    /// A prototype room's Prototype.
    pub prototype: Option<PrototypeView>,
}

/// The room's status line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum RoomStatusView {
    /// Working, on Send N when there is one.
    Working {
        /// Since when.
        since: EpochMs,
        /// The Send it works on.
        send: Option<SendNumber>,
        /// Live only: its thread is idle though its Record says working, so
        /// Send is unlocked.
        idle: bool,
    },
    /// Waiting for a Send.
    Waiting {
        /// Since when.
        since: EpochMs,
        /// The last Send it handled.
        handled: u32,
    },
    /// Offline: Sends to it queue.
    Offline {
        /// Since when.
        since: EpochMs,
        /// Why.
        reason: OfflineReason,
        /// Its Record's status.
        record: RoomStatus,
        /// Its queued Send.
        queued: Option<SendNumber>,
    },
    /// Resolved.
    Resolved {
        /// Since when.
        since: EpochMs,
        /// How.
        resolution: Option<RoomResolution>,
    },
}

/// One Send's state, from the Send log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SendState {
    /// Its number.
    pub n: SendNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// What it carried: Bernardo's own text, shown plain.
    pub actions: Vec<SendAction>,
    /// The Cards its actions name, locked while it is outstanding.
    pub cards: Vec<CardId>,
    /// Not yet handled by the room.
    pub outstanding: bool,
    /// Logged and not yet delivered.
    pub queued: bool,
    /// When T3 accepted its `dispatchCommand`.
    pub delivered: Option<EpochMs>,
}

/// The room's Send status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomSendStatus {
    /// The last Send it handled.
    pub handled: u32,
    /// The next free Send number.
    pub next: SendNumber,
    /// Every Send, in number order.
    pub sends: Vec<SendState>,
    /// The queued Send, if one is: at most one is in flight.
    pub queued: Option<SendNumber>,
    /// Whether the Send gate would take a Send now.
    pub open: bool,
    /// While the room works on a Send: when Send unlocks (5 minutes of
    /// working, ADR 0003).
    pub unlocks_at: Option<EpochMs>,
}

/// The Card fields an item is staged against: what "Card changed since you
/// staged this" compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CardSnapshot {
    /// Its Round.
    pub round: RoundNumber,
    /// Its title.
    pub title: MdText,
    /// Its body.
    pub body: MdBody,
    /// Its options.
    pub options: Vec<CardOption>,
    /// Its recommendation.
    pub recommendation: Option<Recommendation>,
    /// Its status.
    pub status: CardStatus,
    /// The Resolution card's fields.
    pub resolution: Option<ResolutionCardFields>,
}

/// A staged answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedAnswer {
    /// What it chose.
    pub choice: AnswerChoice,
    /// The Card as it was when staged.
    pub snapshot: CardSnapshot,
}

/// A staged defer, explore or reopen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedFlag {
    /// The Card as it was when staged.
    pub snapshot: CardSnapshot,
}

/// A staged thread message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedReply {
    /// Bernardo's words.
    pub text: MdText,
    /// The Card as it was when staged.
    pub snapshot: CardSnapshot,
}

/// What is staged on one Card.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedCard {
    /// An answer.
    pub answer: Option<StagedAnswer>,
    /// A defer.
    pub defer: Option<StagedFlag>,
    /// An explore request.
    pub explore: Option<StagedFlag>,
    /// A reopen.
    pub reopen: Option<StagedFlag>,
    /// Thread messages, at most 100.
    pub replies: Vec<StagedReply>,
}

/// The Wrap up: it takes the room's recommendation on every open Card, so
/// it keeps a snapshot of each Card it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedWrap {
    /// Each Card it takes, as it was when staged.
    pub cards: BTreeMap<CardId, CardSnapshot>,
}

/// A room's staged items (ADR 0003): display state following Bernardo
/// between devices; the last edit wins.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedItems {
    /// Per Card.
    pub cards: BTreeMap<CardId, StagedCard>,
    /// Prototype feedback, at most 100.
    pub proto: Vec<MdText>,
    /// The Wrap up, or `null`.
    pub wrap: Option<StagedWrap>,
}

/// A room's staged set: its items and their revision.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StagedSet {
    /// Bumped on every write.
    pub revision: u32,
    /// The items.
    pub items: StagedItems,
}

/// A Card as it was when an item was staged, as trees, so the view can name
/// what changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangedWas {
    /// The title's tree.
    pub title: MdRoot,
    /// The body's tree.
    pub body: MdRoot,
    /// One per option.
    pub options: Vec<MdOption>,
    /// The recommendation's trees.
    pub recommendation: Option<MdRecommendation>,
}

/// A staged item whose Card changed since it was staged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangedItem {
    /// The Card.
    pub card: CardId,
    /// Which item.
    pub item: StagedItemKind,
    /// A reply's index among the Card's staged replies.
    pub index: Option<u32>,
    /// What changed, at least one field.
    pub fields: Vec<SnapshotField>,
    /// The Card as it was.
    pub was: ChangedWas,
}

/// A ticket on the "you are here" strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StripTicket {
    /// The ticket.
    pub id: TicketId,
    /// `04`.
    pub label: String,
    /// Its title.
    pub title: Line,
    /// Its phase.
    pub phase: NodePhase,
}

/// The "you are here" strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Strip {
    /// The room's ticket.
    pub ticket: StripTicket,
    /// Its blockers.
    pub blockers: Vec<StripTicket>,
    /// What it unblocks.
    pub unblocks: Vec<StripTicket>,
    /// How many other items Require attention in this Environment.
    pub attention_count: u32,
    /// The jump: the item that has waited longest in this Environment that
    /// Bernardo answers on the Board, this effort first; `null` when none.
    pub jump: Option<AttentionItem>,
}

/// The `room` route's view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomView {
    /// Its effort.
    pub effort: EffortId,
    /// The room.
    pub room: RoomNumber,
    /// Its decision ticket.
    pub ticket: TicketId,
    /// `04`.
    pub label: String,
    /// Its ticket's title.
    pub title: Line,
    /// Its Harness.
    pub harness: Option<Harness>,
    /// "Open in T3", live only.
    pub t3: Option<WebLink>,
    /// How the T3 reach reads its thread now, live only.
    pub liveness: Option<ThreadLiveness>,
    /// Why its Cards are read-only, if they are.
    pub read_only: Option<ReadOnlyReason>,
    /// The folded Record now (rooms are never replayed); `null` when its
    /// `create` is missing or broken.
    pub record: Option<RoomRecordView>,
    /// Set when its Record is broken.
    pub broken: Option<BrokenState>,
    /// The status line.
    pub status: Option<RoomStatusView>,
    /// Its Sends.
    pub sends: RoomSendStatus,
    /// Its staged set.
    pub staged: StagedSet,
    /// Staged items whose Card changed.
    pub changed: Vec<ChangedItem>,
    /// The "you are here" strip.
    pub strip: Strip,
}

// ---------------------------------------------------------------------------
// Home

/// One node of an Effort preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewNode {
    /// The node.
    pub id: NodeId,
    /// Its Swimlane.
    pub lane: LaneKey,
    /// Its depth.
    pub depth: u32,
    /// Its phase.
    pub phase: NodePhase,
}

/// An Effort preview: the graph in miniature, in the same Swimlanes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortPreview {
    /// The Swimlanes' keys, top to bottom.
    pub lanes: Vec<LaneKey>,
    /// Its nodes.
    pub nodes: Vec<PreviewNode>,
    /// Its edges.
    pub edges: Vec<Edge>,
}

/// An effort's card on home, in the compiler's order (ADR 0028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffortCard {
    /// The effort.
    pub effort: EffortId,
    /// Its Environment: the card's Environment chip.
    pub environment: EnvironmentId,
    /// The effort name (ADR 0043): its Project's name, or its Repo name,
    /// then the `open` title, compiled once. Always served; optional so a
    /// body without it still reads (API-7), the page's protocol-1 adapter
    /// filling it.
    pub name: Option<String>,
    /// Its Project. Always served; optional as `name` is, the adapter
    /// filling a protocol-1 body's with no Project.
    pub project: Option<EffortProject>,
    /// The `open` write's few words, as main wrote them.
    pub subtitle: Option<Line>,
    /// Its phase.
    pub phase: EffortPhase,
    /// The state dot: its rolled-up phase.
    pub dot: NodePhase,
    /// Its own items that need Bernardo, longest waiting first, each with its age.
    pub waiting: Vec<AttentionItem>,
    /// Main is not down.
    pub main_live: bool,
    /// The ETA.
    pub eta: Option<Eta>,
    /// Main's NEXT.
    pub next: Option<NextLine>,
    /// Its Effort preview.
    pub preview: EffortPreview,
    /// The Sub-session count.
    pub sub_sessions: SubSessionCount,
    /// Its merge, when Finished.
    pub finished: Option<Finished>,
    /// When it was opened.
    pub opened_at: EpochMs,
    /// Its last write.
    pub last_write_at: EpochMs,
}

/// An effort on the Settled shelf: settled, abandoned or Legacy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettledEffort {
    /// The effort.
    pub effort: EffortId,
    /// Its Environment; `null` for a Legacy effort.
    pub environment: Option<EnvironmentId>,
    /// The effort name (ADR 0043): its Project's name, or its Repo name,
    /// then the `open` title, compiled once. Always served; optional so a
    /// body without it still reads (API-7), the page's protocol-1 adapter
    /// filling it.
    pub name: Option<String>,
    /// Its Project. Always served; optional as `name` is, the adapter
    /// filling a protocol-1 body's with no Project.
    pub project: Option<EffortProject>,
    /// The `open` write's few words, as main wrote them.
    pub subtitle: Option<Line>,
    /// Finished, abandoned, settled, Legacy.
    pub flags: EffortFlags,
    /// Its Effort preview.
    pub preview: EffortPreview,
}

/// An effort whose main Status Record has no readable `open` line: a broken
/// card carrying why, never dropped (ADR 0002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrokenEffort {
    /// The effort.
    pub effort: EffortId,
    /// Why, in one line.
    pub error: Line,
    /// The unreadable line's stamp, when one can be read.
    pub since: Option<EpochMs>,
}

/// The `home` route's view of one Environment: its efforts first, in the
/// compiler's order (ADR 0028), and the Settled shelf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Home {
    /// The daemon's clock.
    pub now: EpochMs,
    /// This Environment.
    pub environment: EnvironmentId,
    /// The efforts: the longest-waiting item first, then others that need
    /// Bernardo, then working, then finished.
    pub efforts: Vec<EffortCard>,
    /// Efforts that cannot be compiled.
    pub broken: Vec<BrokenEffort>,
    /// The Settled shelf, collapsed on the page; Legacy efforts only here.
    pub settled: Vec<SettledEffort>,
    /// This device's Sidebar fold.
    pub sidebar_folded: bool,
}

// ---------------------------------------------------------------------------
// A Document

/// The `document` route's view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentView {
    /// Its effort.
    pub effort: EffortId,
    /// Its node's ticket segment.
    pub ticket: DocTicket,
    /// Its name.
    pub document: DocumentName,
    /// What kind.
    pub kind: DocumentKind,
    /// The live file, or a copy.
    pub source: DocumentSource,
    /// Its tree; `null` when it could not be parsed.
    pub tree: Option<MdRoot>,
    /// Why it could not be parsed.
    pub error: Option<Line>,
}

// ---------------------------------------------------------------------------
// A PR's URL in the model

/// A PR's URL as the model may quote it: any user part and any query taken
/// out, where a token would hide (a Legacy `pr-open` may hold one), the
/// fragment kept. `None` when what is left is not an https URL.
pub fn pr_url_for_model(url: &HttpsUrl) -> Option<HttpsUrl> {
    let text = url.as_str();
    let rest = text.strip_prefix("https://")?;
    let (before_fragment, fragment) = match rest.find('#') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    let without_query = before_fragment.split('?').next().unwrap_or("");
    let (authority, path) = match without_query.find('/') {
        Some(at) => (&without_query[..at], &without_query[at..]),
        None => (without_query, ""),
    };
    let host = authority.rsplit('@').next().unwrap_or("");
    HttpsUrl::try_from(format!("https://{host}{path}{fragment}")).ok()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde_json::json;
    use strum::VariantArray;

    use super::*;

    fn base(phase: NodePhase) -> NodeBase {
        NodeBase {
            lane: LaneKey::try_from("build").unwrap(),
            depth: 0,
            phase,
            ghost: false,
            attention: false,
            documents: Vec::new(),
            broken: None,
            state_word: String::new(),
            needs_you: false,
            state_text: String::new(),
        }
    }

    fn recorded(state: TicketState) -> RecordedState {
        RecordedState {
            state,
            sha: None,
            resolution: None,
            note: None,
            note_md: None,
            other_provider_unavailable: None,
            at: EpochMs(1),
            writer: Writer::main(),
        }
    }

    fn ticket(phase: NodePhase, state: Option<TicketState>) -> TicketNode {
        let id = TicketId::new(TicketKind::Build, 6);
        TicketNode {
            label: id.label(),
            id,
            kind: TicketKind::Build,
            number: 6,
            title: Line::try_from("Schema").unwrap(),
            ticket_type: None,
            type_badge: None,
            room_kind: None,
            last_worker: None,
            lead: None,
            node: base(phase),
            recorded: state.map(recorded),
            derived: None,
            size: None,
            stage: None,
            group: None,
            owner: Writer::main(),
            pin: None,
            owns: Vec::new(),
            follows: Vec::new(),
            agents: Vec::new(),
            past_agents: Vec::new(),
            adr: None,
            blockers: Vec::new(),
            unblocks: Vec::new(),
            room: None,
            asks: Vec::new(),
            since: EpochMs(1),
            drill: None,
            reviewer_drill: None,
        }
    }

    fn pr_view(merged: Option<EpochMs>) -> PrView {
        PrView {
            url: HttpsUrl::try_from("https://github.com/o/r/pull/1").unwrap(),
            since: EpochMs(1),
            merged,
            check_failed: None,
        }
    }

    fn main_node(phase: NodePhase) -> MainNode {
        MainNode {
            node: base(phase),
            address: None,
            threads: Vec::new(),
            agent: None,
            t3: None,
            live: Some(true),
            down_since: None,
            liveness: None,
            ask_flag: false,
            pr: None,
            agents: Vec::new(),
            drill: None,
        }
    }

    fn ticket_node(phase: NodePhase, state: Option<TicketState>) -> ModelNode {
        ModelNode::Ticket(Box::new(ticket(phase, state)))
    }

    fn main_with(f: impl FnOnce(&mut MainNode)) -> ModelNode {
        let mut m = main_node(NodePhase::Working);
        f(&mut m);
        ModelNode::Main(Box::new(m))
    }

    fn pr_node(ghost: bool, pr: Option<PrView>) -> ModelNode {
        let mut node = base(NodePhase::Next);
        node.ghost = ghost;
        ModelNode::Pr(Box::new(PrNode { node, pr }))
    }

    fn broken() -> BrokenState {
        BrokenState {
            error: Line::try_from("two Records claim B6's state").unwrap(),
            since: EpochMs(1),
            claims: Vec::new(),
        }
    }

    /// A ticket shows its recorded state, or its phase word while that is
    /// open or none: every state and every phase.
    #[test]
    fn a_ticket_shows_its_recorded_state_or_its_phase() {
        let rows = [
            (Some(TicketState::Claimed), "claimed"),
            (Some(TicketState::Resolved), "resolved"),
            (Some(TicketState::Dropped), "dropped"),
            (Some(TicketState::Working), "working"),
            (Some(TicketState::Blocked), "blocked"),
            (Some(TicketState::Ready), "ready"),
            (Some(TicketState::Accepted), "accepted"),
            (Some(TicketState::Merged), "merged"),
            (Some(TicketState::Cancelled), "cancelled"),
            (Some(TicketState::Superseded), "superseded"),
        ];
        for (state, word) in rows {
            assert_eq!(
                node_state_word(&ticket_node(NodePhase::Working, state)),
                word,
                "{state:?}"
            );
        }
        let phases = [
            (NodePhase::Waiting, "waiting"),
            (NodePhase::Working, "working"),
            (NodePhase::ReadyToStart, "ready to start"),
            (NodePhase::Next, "next"),
            (NodePhase::Done, "done"),
        ];
        for (phase, word) in phases {
            for state in [None, Some(TicketState::Open)] {
                assert_eq!(
                    node_state_word(&ticket_node(phase, state)),
                    word,
                    "{phase:?} {state:?}"
                );
            }
        }
        // Every state has a row.
        assert_eq!(rows.len() + 1, TicketState::VARIANTS.len());
    }

    /// Main: merged once its PR merged, then down, stopped on an ask, done,
    /// else running.
    #[test]
    fn main_shows_merged_down_stopped_done_or_running() {
        let rows: [(&str, ModelNode, &str); 7] = [
            ("running", main_with(|_| {}), "running"),
            (
                "done",
                main_with(|m| m.node.phase = NodePhase::Done),
                "done",
            ),
            ("ask", main_with(|m| m.ask_flag = true), "stopped on an ask"),
            (
                "down",
                main_with(|m| {
                    m.live = Some(false);
                    m.ask_flag = true;
                }),
                "down",
            ),
            ("scrubbed", main_with(|m| m.live = None), "running"),
            (
                "open PR",
                main_with(|m| m.pr = Some(pr_view(None))),
                "running",
            ),
            (
                "merged",
                main_with(|m| {
                    m.live = Some(false);
                    m.pr = Some(pr_view(Some(EpochMs(2))));
                }),
                "merged",
            ),
        ];
        for (name, node, word) in rows {
            assert_eq!(node_state_word(&node), word, "{name}");
        }
    }

    /// The spec reads "being written" while working; the PR "not open yet"
    /// before `pr-open` and on a ghost, else merged or open; a placeholder
    /// its phase word.
    #[test]
    fn the_spec_the_pr_and_a_placeholder_have_their_own_words() {
        let spec = |phase| ModelNode::Spec(Box::new(SpecNode { node: base(phase) }));
        let placeholder = |phase| {
            ModelNode::Placeholder(Box::new(PlaceholderNode {
                id: PlaceholderId::Build,
                node: base(phase),
            }))
        };
        let rows: [(&str, ModelNode, &str); 8] = [
            ("spec working", spec(NodePhase::Working), "being written"),
            ("spec waiting", spec(NodePhase::Waiting), "waiting"),
            ("spec done", spec(NodePhase::Done), "done"),
            ("pr none", pr_node(false, None), "not open yet"),
            ("pr open", pr_node(false, Some(pr_view(None))), "open"),
            (
                "pr merged",
                pr_node(false, Some(pr_view(Some(EpochMs(2))))),
                "merged",
            ),
            ("placeholder next", placeholder(NodePhase::Next), "next"),
            (
                "placeholder ready",
                placeholder(NodePhase::ReadyToStart),
                "ready to start",
            ),
        ];
        for (name, node, word) in rows {
            assert_eq!(node_state_word(&node), word, "{name}");
        }
    }

    /// A ghost (under the Scrubber, not yet at the moment) keeps its word,
    /// except the PR, which is not open yet; a broken node keeps its word
    /// too, and its text reads "⚠ broken" alone in place of it (ADR 0007).
    #[test]
    fn ghost_and_broken_nodes() {
        let mut ghost_ticket = ticket(NodePhase::Next, None);
        ghost_ticket.node.ghost = true;
        let mut broken_ticket = ticket(NodePhase::Working, Some(TicketState::Ready));
        broken_ticket.node.broken = Some(broken());
        let mut broken_main = main_node(NodePhase::Working);
        broken_main.node.broken = Some(broken());
        let rows: [(&str, ModelNode, &str); 4] = [
            (
                "ghost ticket",
                ModelNode::Ticket(Box::new(ghost_ticket)),
                "next",
            ),
            (
                "ghost pr with a PR",
                pr_node(true, Some(pr_view(Some(EpochMs(2))))),
                "not open yet",
            ),
            (
                "broken ticket",
                ModelNode::Ticket(Box::new(broken_ticket)),
                "ready",
            ),
            (
                "broken main",
                ModelNode::Main(Box::new(broken_main)),
                "running",
            ),
        ];
        for (name, node, word) in rows {
            assert_eq!(node_state_word(&node), word, "{name}");
            let text = if node.base().broken.is_some() {
                "⚠ broken"
            } else {
                word
            };
            assert_eq!(node_state_text(&node), text, "{name}");
        }
        let mut waiting_broken = ticket(NodePhase::Waiting, Some(TicketState::Claimed));
        waiting_broken.node.broken = Some(broken());
        assert_eq!(
            node_state_text(&ModelNode::Ticket(Box::new(waiting_broken))),
            "⚠ broken"
        );
    }

    /// "needs you" rides on a waiting ticket alone: after its recorded
    /// state, or alone while that is open or none (CHIP-17).
    #[test]
    fn a_waiting_ticket_needs_you() {
        let rows: [(&str, ModelNode, bool, &str); 6] = [
            (
                "waiting none",
                ticket_node(NodePhase::Waiting, None),
                true,
                "needs you",
            ),
            (
                "waiting open",
                ticket_node(NodePhase::Waiting, Some(TicketState::Open)),
                true,
                "needs you",
            ),
            (
                "waiting claimed",
                ticket_node(NodePhase::Waiting, Some(TicketState::Claimed)),
                true,
                "claimed · needs you",
            ),
            (
                "working",
                ticket_node(NodePhase::Working, Some(TicketState::Working)),
                false,
                "working",
            ),
            (
                "spec waiting",
                ModelNode::Spec(Box::new(SpecNode {
                    node: base(NodePhase::Waiting),
                })),
                false,
                "waiting",
            ),
            (
                "main ask",
                main_with(|m| m.ask_flag = true),
                false,
                "stopped on an ask",
            ),
        ];
        for (name, node, needs, text) in rows {
            assert_eq!(node_needs_you(&node), needs, "{name}");
            assert_eq!(node_state_text(&node), text, "{name}");
        }
    }

    /// A ticket whose room has an outstanding Send says `Send queued`, then
    /// `with the room`, never "needs you"; once its ticket is done, or with
    /// no Send outstanding, it says what it said before (CHIP-17; ADR 0046).
    #[test]
    fn an_outstanding_send_is_worded_and_never_needs_you() {
        let with_send = |phase, state, delivered: Option<u64>| {
            let mut t = ticket(phase, state);
            let room = RoomSummary {
                room: RoomNumber::try_from("04").unwrap(),
                ticket: TicketId::new(TicketKind::Decision, 4),
                label: "04".to_owned(),
                name: None,
                kind: None,
                room_type: None,
                status: Some(RoomStatus::Waiting),
                agent: None,
                harness: None,
                thread: None,
                t3: None,
                liveness: None,
                read_only: None,
                broken: None,
                outstanding: Some(OutstandingSend {
                    n: SendNumber::try_from(3).unwrap(),
                    delivered: delivered.map(EpochMs),
                }),
            };
            t.room = Some(room);
            ModelNode::Ticket(Box::new(t))
        };
        let rows: [(&str, ModelNode, bool, &str); 6] = [
            (
                "queued",
                with_send(NodePhase::Working, None, None),
                false,
                "Send queued",
            ),
            (
                "with the room",
                with_send(NodePhase::Working, None, Some(5)),
                false,
                "with the room",
            ),
            (
                "claimed, with the room",
                with_send(NodePhase::Working, Some(TicketState::Claimed), Some(5)),
                false,
                "with the room",
            ),
            (
                "done",
                with_send(NodePhase::Done, Some(TicketState::Resolved), Some(5)),
                false,
                "resolved",
            ),
            (
                "an ask stops it: the ask needs him",
                with_send(NodePhase::Waiting, None, Some(5)),
                true,
                "needs you",
            ),
            (
                "handled: waiting again",
                ticket_node(NodePhase::Waiting, None),
                true,
                "needs you",
            ),
        ];
        for (name, node, needs, text) in rows {
            assert_eq!(node_needs_you(&node), needs, "{name}");
            assert_eq!(node_state_text(&node), text, "{name}");
        }
    }

    /// `stamp_state` writes all three fields the views print.
    #[test]
    fn stamp_state_fills_the_node() {
        let mut node = ticket_node(NodePhase::Waiting, Some(TicketState::Claimed));
        node.stamp_state();
        assert_eq!(node.base().state_word, "claimed");
        assert!(node.base().needs_you);
        assert_eq!(node.base().state_text, "claimed · needs you");
    }

    #[test]
    fn ages_round_down_to_whole_units() {
        let rows = [
            (0, "0m"),
            (59_999, "0m"),
            (6 * 60_000, "6m"),
            (60 * 60_000, "1h"),
            (200 * 60_000, "3h 20m"),
            (24 * 3_600_000, "1d"),
            (52 * 3_600_000 + 59 * 60_000, "2d 4h"),
        ];
        for (ms, text) in rows {
            assert_eq!(age_text(Millis(ms)), text, "{ms}");
        }
    }

    #[test]
    fn mains_line_composes_its_parts() {
        let now = EpochMs(100 * 60_000);
        let line = |turn, waiting| MainLine {
            turn,
            waiting,
            sub_sessions: SubSessionCount {
                open: 4,
                cap: SUB_SESSION_CAP,
            },
        };
        let rows = [
            (
                line(
                    MainTurn::InTurn {
                        since: EpochMs(94 * 60_000),
                    },
                    Some(MainWaiting {
                        count: 2,
                        oldest_since: EpochMs(88 * 60_000),
                    }),
                ),
                "main: in a turn 6m · 2 tickets waiting, oldest 12m · Sub-sessions 4 of 10",
            ),
            (
                line(
                    MainTurn::Idle {
                        since: EpochMs(99 * 60_000),
                    },
                    Some(MainWaiting {
                        count: 1,
                        oldest_since: EpochMs(99 * 60_000),
                    }),
                ),
                "main: idle 1m · 1 ticket waiting, oldest 1m · Sub-sessions 4 of 10",
            ),
            (
                line(MainTurn::Unknown, None),
                "main: turn state unknown · nothing waiting · Sub-sessions 4 of 10",
            ),
        ];
        for (line, text) in rows {
            assert_eq!(main_line_text(&line, now), text);
        }
    }

    /// A Legacy `pr-open` URL loses its user part and query before the
    /// model quotes it; the fragment stays.
    #[test]
    fn a_pr_url_reaches_the_model_without_a_secret() {
        let rows = [
            (
                "https://github.com/o/r/pull/1",
                "https://github.com/o/r/pull/1",
            ),
            (
                "https://user:token@github.com/o/r/pull/1",
                "https://github.com/o/r/pull/1",
            ),
            (
                "https://github.com/o/r/pull/1?token=x",
                "https://github.com/o/r/pull/1",
            ),
            (
                "https://tok@github.com/o/r/pull/1?a=b#files",
                "https://github.com/o/r/pull/1#files",
            ),
            (
                "https://github.com:8443/o/r/pull/1",
                "https://github.com:8443/o/r/pull/1",
            ),
        ];
        for (input, want) in rows {
            let url = HttpsUrl::try_from(input).unwrap();
            let out = pr_url_for_model(&url).unwrap();
            assert_eq!(out.as_str(), want, "{input}");
            assert!(!out.may_hold_a_secret(), "{input}");
        }
    }

    /// Each model newtype takes its good values and refuses the rest.
    #[test]
    fn model_newtypes_validate() {
        fn check<T: TryFrom<&'static str>>(
            name: &str,
            good: &[&'static str],
            bad: &[&'static str],
        ) {
            for &text in good {
                assert!(T::try_from(text).is_ok(), "{name} refused {text:?}");
            }
            for &text in bad {
                assert!(T::try_from(text).is_err(), "{name} took {text:?}");
            }
        }
        check::<WebLink>(
            "WebLink",
            &[
                "https://t3.local/thread/1",
                "http://localhost:3773/t/a?b=c#d",
                "http://[::1]:80/x",
            ],
            &[
                "",
                "ftp://x",
                "https://",
                "https://u:p@host/x",
                "https://host/a b",
                "https://host/\nx",
                "javascript:alert(1)",
            ],
        );
        check::<LaneKey>(
            "LaneKey",
            &[
                "main",
                "research",
                "decisions",
                "spec",
                "build",
                "ship",
                "group:orch-a",
                "stage:Stage 1",
            ],
            &["", "lanes", "group:", "stage:", "group:a b"],
        );
        check::<CollapseKey>(
            "CollapseKey",
            &["decisions", "group:orch-a", "stage:1"],
            &["", "main", "build", "group:"],
        );
        check::<NodeId>(
            "NodeId",
            &[
                "main",
                "spec",
                "pr",
                "placeholder:build",
                "placeholder:pr",
                "decision:04",
                "build:36",
            ],
            &["", "ticket", "placeholder:spec", "B36", "04"],
        );
        check::<DocTicket>(
            "DocTicket",
            &["main", "00", "04", "12", "123", "B0", "B6", "B36", "B123"],
            &[
                "",
                "4",
                "B",
                "B06",
                "B00",
                "B012",
                "012",
                "b06",
                "decision:04",
                "../x",
            ],
        );
        check::<DocumentName>(
            "DocumentName",
            &["spec.md", "0028-board.md", "notes"],
            &["", ".", "..", "a/b", "a\\b", "a\0b", "a\nb"],
        );
        check::<IconHash>(
            "IconHash",
            &[
                "0000000000000000000000000000000000000000000000000000000000000000",
                "ababababababababababababababababababababababababababababababab09",
            ],
            &[
                "",
                "000000000000000000000000000000000000000000000000000000000000000",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                "gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg",
                "00000000000000000000000000000000000000000000000000000000000000000",
            ],
        );
        check::<ImageId>(
            "ImageId",
            &["L2hvbWUvYS5wbmc", "a-b_c"],
            &["", "a=b", "a/b", "a+b"],
        );
        check::<CapabilityId>(
            "CapabilityId",
            &["CAP-1", "CAP-42"],
            &["", "CAP-", "CAP-01", "cap-1", "CAP-1a"],
        );
    }

    /// Every label `TicketId::label` prints reads back wherever a label is
    /// read: as a Document's ticket, through `parse_ticket` and a drill
    /// subject, and (a decision ticket's) as a room. Every boundary of the
    /// number, both kinds, so the label and its readers cannot drift.
    #[test]
    fn every_label_reads_back() {
        for number in [0, 1, 9, 10, 99, 100, 101, 999, 1000, 999_999_999] {
            for kind in [TicketKind::Decision, TicketKind::Build] {
                let id = TicketId::new(kind, number);
                let label = id.label();
                assert!(
                    DocTicket::try_from(DocTicket::ticket(&id).as_str()).is_ok(),
                    "{label}"
                );
                assert_eq!(crate::vocab::parse_ticket(&label).unwrap(), id, "{label}");
                let subject = crate::vocab::DrillSubject::parse_typed(&label).unwrap();
                assert_eq!(subject.label(), label);
                let reviewer = format!("reviewer:{label}");
                let subject = crate::vocab::DrillSubject::parse_typed(&reviewer).unwrap();
                assert_eq!(subject.label(), reviewer);
                if kind == TicketKind::Decision {
                    assert!(RoomNumber::try_from(label.as_str()).is_ok(), "{label}");
                }
            }
        }
        let labels: Vec<String> = [
            (TicketKind::Build, 0),
            (TicketKind::Decision, 0),
            (TicketKind::Build, 6),
        ]
        .into_iter()
        .map(|(kind, n)| TicketId::new(kind, n).label())
        .collect();
        assert_eq!(labels, ["B0", "00", "B6"]);
    }

    /// A node crosses the wire tagged by `type`, its base flattened, and a
    /// tagged enum's fields camelCase like every other field.
    #[test]
    fn the_wire_shape_of_a_node_and_a_banner() {
        let mut node = ticket_node(NodePhase::ReadyToStart, None);
        node.stamp_state();
        let value = serde_json::to_value(&node).unwrap();
        assert_eq!(value["type"], json!("ticket"));
        assert_eq!(value["id"], json!("build:06"));
        assert_eq!(value["label"], json!("B6"));
        assert!(
            DocTicket::try_from(DocTicket::ticket(&TicketId::new(TicketKind::Build, 6)).as_str())
                .is_ok()
        );
        assert_eq!(value["phase"], json!("ready-to-start"));
        assert_eq!(value["stateWord"], json!("ready to start"));
        assert_eq!(value["needsYou"], json!(false));
        assert!(value.get("node").is_none());
        let back: ModelNode = serde_json::from_value(value).unwrap();
        assert_eq!(back, node);

        let banner = Banner::MainDown {
            since: EpochMs(5),
            reason: MainDownReason::T3Silent,
            t3: None,
            push_not_sent: Some(Line::try_from("pushes are off").unwrap()),
            abandon_offered: true,
        };
        assert_eq!(
            serde_json::to_value(&banner).unwrap(),
            json!({ "kind": "main-down", "since": 5, "reason": "t3-silent", "t3": null, "pushNotSent": "pushes are off", "abandonOffered": true })
        );
        assert_eq!(banner.title(), "Main down");
    }

    /// A Project mark's serde tag is its [`ProjectMarkKind`]'s word.
    #[test]
    fn a_project_marks_tag_is_its_kinds_word() {
        let line = |t: &str| Line::try_from(t).unwrap();
        for mark in [
            ProjectMark::Image {
                hash: IconHash::try_from("0".repeat(64)).unwrap(),
            },
            ProjectMark::Lucide {
                name: line("rocket"),
                color: ProjectIconColor::Violet,
            },
            ProjectMark::Emoji {
                emoji: line("🌱")
            },
            ProjectMark::Monogram {
                text: "MW".to_owned(),
                color: ProjectIconColor::Teal,
            },
            ProjectMark::Folder,
        ] {
            assert_eq!(
                serde_json::to_value(&mark).unwrap()["kind"],
                serde_json::to_value(mark.kind()).unwrap()
            );
        }
    }
}
