//! The fixed vocabularies and the newtypes every Record field takes (OP-2).
//!
//! A vocabulary is one enum, `rename_all = "kebab-case"` with
//! `strum::VariantArray`, so the docs print it from [`words`] and nothing
//! restates it by hand. Three keep the casing their values are written in:
//! [`Diagnosis`] (`READY-UNREVIEWED`, as the drill prints and matt-board's
//! journals hold it), [`Size`] (`S`, `M`, `L`) and [`PrototypeBranch`]
//! (`Logic`, `UI`).
//!
//! A newtype holds a validated value: it validates in `TryFrom<String>`, and
//! its `Deserialize` goes through it (what `#[serde(try_from = "String")]`
//! does, written out so ts-rs reads the type as a plain `string`), so a write
//! with a bad value is refused with the newtype's one line ([`InvalidValue`]).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use strum::VariantArray;

use crate::error::{InvalidValue, is_line_break};

/// Every value of a vocabulary, as it is written, in its declared order.
pub fn words<T>() -> Vec<&'static str>
where
    T: VariantArray + Copy + Into<&'static str>,
{
    T::VARIANTS.iter().map(|v| (*v).into()).collect()
}

macro_rules! vocabulary {
    (
        $(#[$meta:meta])*
        enum $name:ident as $case:literal {
            $( $(#[$vmeta:meta])* $variant:ident ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS,
            strum::VariantArray, strum::Display, strum::EnumString, strum::IntoStaticStr,
        )]
        #[serde(rename_all = $case)]
        #[strum(serialize_all = $case)]
        #[ts(export)]
        pub enum $name {
            $( $(#[$vmeta])* $variant ),+
        }
    };
}

// ---------------------------------------------------------------------------
// Vocabularies

vocabulary! {
    /// A ticket's kind: a decision ticket (a room's) or a build ticket (a lane's).
    enum TicketKind as "kebab-case" { Decision, Build }
}

vocabulary! {
    /// A ticket's state. A decision ticket moves open → claimed → resolved,
    /// or ends dropped; a build ticket moves open → working → blocked |
    /// ready → accepted → merged, or ends cancelled or superseded. Which
    /// states a kind takes is [`TicketState::fits`].
    enum TicketState as "kebab-case" {
        Open, Claimed, Resolved, Dropped,
        Working, Blocked, Ready, Accepted, Merged, Cancelled, Superseded,
    }
}

impl TicketState {
    /// Whether a ticket of `kind` takes this state.
    pub const fn fits(self, kind: TicketKind) -> bool {
        match self {
            Self::Open => true,
            Self::Claimed | Self::Resolved | Self::Dropped => {
                matches!(kind, TicketKind::Decision)
            }
            Self::Working
            | Self::Blocked
            | Self::Ready
            | Self::Accepted
            | Self::Merged
            | Self::Cancelled
            | Self::Superseded => matches!(kind, TicketKind::Build),
        }
    }

    /// Whether a build ticket's write of this state carries the commit SHA.
    pub const fn needs_sha(self) -> bool {
        matches!(self, Self::Ready | Self::Accepted | Self::Merged)
    }

    /// Whether recording this state detaches the ticket's agents implicitly
    /// (ADR 0004: resolving, merging or cancelling).
    pub const fn detaches(self) -> bool {
        matches!(self, Self::Resolved | Self::Merged | Self::Cancelled)
    }
}

vocabulary! {
    /// A room Record's status (ADR 0003).
    enum RoomStatus as "kebab-case" { Waiting, Working, Resolved }
}

vocabulary! {
    /// What a room runs: an interview, or an interview around a Prototype.
    enum RoomKind as "kebab-case" { Grilling, Prototype }
}

vocabulary! {
    /// What a room decides (ADR 0013): the product's rules and terms, how it
    /// is built, or how it looks and feels.
    enum RoomType as "kebab-case" { Domain, Technical, Experience }
}

vocabulary! {
    /// A ticket's Ticket type (ADR 0049): research, a build ticket's build,
    /// or the decision a room's ticket takes ([`RoomType`]'s three).
    enum TicketType as "kebab-case" { Research, Build, Domain, Technical, Experience }
}

vocabulary! {
    /// What a Project mark draws (ADR 0043, 0045): the Project's image (by
    /// content hash), its Lucide icon, its emoji, its monogram, or the folder
    /// of an effort with no Project.
    enum ProjectMarkKind as "kebab-case" { Image, Lucide, Emoji, Monogram, Folder }
}

vocabulary! {
    /// T3's 18 project icon colours, in T3's declared order at the wire's
    /// tag (v0.1.15, `ProjectIconColor`): the order T3's monogram colour
    /// hash indexes, so the order is data and never re-sorted.
    enum ProjectIconColor as "kebab-case" {
        Gray, Red, Orange, Amber, Yellow, Lime, Green, Emerald, Teal,
        Cyan, Sky, Blue, Indigo, Violet, Purple, Fuchsia, Pink, Rose,
    }
}

vocabulary! {
    /// An Environment's Machine kind (ADR 0050): T3 Code's seven kinds, in
    /// T3's own values at the wire's tag (v0.1.15,
    /// `ENVIRONMENT_MACHINE_KINDS`), as its T3 resolves it: its Settings'
    /// environment icon, else its platform's machine, else `server`.
    enum MachineKind as "kebab-case" {
        Server, Cloud, Linux, Desktop, Laptop, MacMini, MacStudio,
    }
}

vocabulary! {
    /// An attached agent's role (ADR 0030, 0033, 0036). A room, an Orch, a
    /// lane and a Reviewer are Sub-sessions with their own thread; a helper is
    /// a native subagent with an agent id.
    enum AgentRole as "kebab-case" { Room, Helper, Orch, Lane, Reviewer }
}

impl AgentRole {
    /// Whether an agent of this role is a Sub-session, addressed by its own thread.
    pub const fn is_sub_session(self) -> bool {
        !matches!(self, Self::Helper)
    }
}

vocabulary! {
    /// What main stopped on (ADR 0028), and so what an open ask stops: an
    /// `fyi` or `pr` ask stops every dispatch; a `hard-stop`, `consent` or
    /// `secret` ask stops the ticket it names, or every dispatch when it
    /// names none (ADR 0023, 0035).
    enum AskKind as "kebab-case" { Fyi, HardStop, Consent, Secret, Pr }
}

impl AskKind {
    /// Whether an ask of this kind may name the one ticket it stops.
    pub const fn may_name_ticket(self) -> bool {
        matches!(self, Self::HardStop | Self::Consent | Self::Secret)
    }
}

vocabulary! {
    /// A ticket's size; a ticket with none counts as M.
    enum Size as "UPPERCASE" { S, M, L }
}

vocabulary! {
    /// A Card's status in a room.
    enum CardStatus as "kebab-case" { Open, Answered, Deferred, Reopened }
}

vocabulary! {
    /// Who wrote a thread entry on a Card or a Prototype.
    enum ThreadAuthor as "kebab-case" { User, Agent }
}

vocabulary! {
    /// The prototype skill's branch a Prototype was built on.
    enum PrototypeBranch as "PascalCase" {
        Logic,
        #[serde(rename = "UI")]
        #[strum(serialize = "UI")]
        Ui,
    }
}

vocabulary! {
    /// The Harness a thread runs in (ADR 0027): Claude in T3 or Codex in T3.
    /// Each value is also its Harness file's name, `harness/<harness>.md`, and
    /// the word `agent-flow harness verify <harness>` takes (HRN-1, HRN-3).
    enum Harness as "kebab-case" { ClaudeT3, CodexT3 }
}

vocabulary! {
    /// Whose model runs an agent (ADR 0028); another provider is one more variant.
    enum Provider as "kebab-case" { Anthropic, Openai }
}

vocabulary! {
    /// The verb whose operate request created a thread (RCH-9): only these
    /// two send operate requests.
    enum OperateCaller as "kebab-case" { HarnessVerify, Start }
}

vocabulary! {
    /// What kind of refusal a line is, from which the API picks its HTTP
    /// status once (RS-5, API-5).
    enum RefusalKind as "kebab-case" {
        /// The request breaks a rule of its own shape (400).
        Invalid,
        /// The request carries no valid device session: unsigned, or signed
        /// for a session that expired (401, API-8).
        Unauthorized,
        /// The caller may not do this (403).
        Forbidden,
        /// What it names does not exist (404).
        NotFound,
        /// It contradicts the current state (409).
        Conflict,
        /// Something it needs gave no answer (503).
        Unavailable,
        /// A fault of agent-flow's own (500).
        Internal,
    }
}

vocabulary! {
    /// The drill's diagnoses (ADR 0019 as amended by 0021, 0022, 0023, 0030,
    /// 0033; spec "The drill's rows"): one per row. Each has one rule in the
    /// compiler's drill (DRL-1). `TICK-MISSING` and `TICK-EXPIRING` are
    /// retired: they read in Legacy Records, and no rule emits them (DRL-4).
    enum Diagnosis as "SCREAMING-KEBAB-CASE" {
        Unknown,
        Lingering,
        Starting,
        Offline,
        ReadyUnreviewed,
        Blocked,
        RequiresAttention,
        AcceptedUnmerged,
        AwaitingMain,
        UnattendedStep,
        Stalled,
        Quiet,
        Overrun,
        OwnsMissing,
        Strayed,
        Dispatchable,
        Queued,
        Parked,
        TickMissing,
        TickExpiring,
        Ok,
    }
}

impl Diagnosis {
    /// Whether the diagnosis asks main (or an Orch) for an action. `STARTING`,
    /// `REQUIRES-ATTENTION` (it waits on a person), `QUEUED` and `OK` never do,
    /// so a drill record never lists them.
    pub const fn asks_main(self) -> bool {
        !matches!(
            self,
            Self::Starting | Self::RequiresAttention | Self::Queued | Self::Ok
        )
    }

    /// Whether the recovery ladder counts the diagnosis, so its row carries a rung.
    pub const fn on_ladder(self) -> bool {
        matches!(
            self,
            Self::Offline | Self::UnattendedStep | Self::Stalled | Self::Quiet | Self::Strayed
        )
    }

    /// Whether the diagnosis is retired: it reads in Legacy Records, and a
    /// new drill record never lists it (DRL-4).
    pub const fn is_retired(self) -> bool {
        matches!(self, Self::TickMissing | Self::TickExpiring)
    }
}

// ---------------------------------------------------------------------------
// Text newtypes

macro_rules! text_newtype {
    ($(#[$meta:meta])* $name:ident => $validate:path) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord,
            schemars::JsonSchema, ts_rs::TS,
        )]
        #[schemars(transparent)]
        #[ts(export)]
        pub struct $name(String);

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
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
            type Error = InvalidValue;
            fn try_from(text: String) -> Result<Self, InvalidValue> {
                $validate(&text)?;
                Ok(Self(text))
            }
        }

        impl TryFrom<&str> for $name {
            type Error = InvalidValue;
            fn try_from(text: &str) -> Result<Self, InvalidValue> {
                Self::try_from(text.to_owned())
            }
        }

        impl FromStr for $name {
            type Err = InvalidValue;
            fn from_str(text: &str) -> Result<Self, InvalidValue> {
                Self::try_from(text)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

fn bounded(what: &'static str, text: &str, min: usize, max: usize) -> Result<(), InvalidValue> {
    let len = text.chars().count();
    if len < min {
        return Err(if text.is_empty() {
            InvalidValue::Empty { what }
        } else {
            InvalidValue::shape(what, "longer", text)
        });
    }
    if len > max {
        return Err(InvalidValue::TooLong { what, max });
    }
    Ok(())
}

fn all_chars(
    what: &'static str,
    rule: &'static str,
    text: &str,
    ok: impl Fn(char) -> bool,
) -> Result<(), InvalidValue> {
    if text.chars().all(ok) {
        Ok(())
    } else {
        Err(InvalidValue::shape(what, rule, text))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// `[A-Za-z0-9]` then letters, digits and the `extra` characters.
fn segment_name(
    what: &'static str,
    rule: &'static str,
    text: &str,
    extra: &[char],
) -> Result<(), InvalidValue> {
    let mut chars = text.chars();
    let first_ok = chars.next().is_some_and(is_word_char);
    if first_ok && chars.all(|c| is_word_char(c) || extra.contains(&c)) {
        Ok(())
    } else {
        Err(InvalidValue::shape(what, rule, text))
    }
}

text_newtype! {
    /// One line of text: 1 to 500 characters, no newline.
    Line => validate_line
}

fn validate_line(text: &str) -> Result<(), InvalidValue> {
    bounded("a line", text, 1, 500)?;
    all_chars("a line", "one line, no newline", text, |c| {
        c != '\n' && c != '\r'
    })
}

text_newtype! {
    /// Agent-written Markdown, 1 to 20 000 characters: the safe subset the
    /// compiler parses into allowed nodes.
    MdText => validate_md_text
}

fn validate_md_text(text: &str) -> Result<(), InvalidValue> {
    bounded("a text", text, 1, 20_000)
}

text_newtype! {
    /// Agent-written Markdown that may be empty, at most 20 000 characters: a
    /// Card's body, a Prototype's note.
    MdBody => validate_md_body
}

fn validate_md_body(text: &str) -> Result<(), InvalidValue> {
    bounded("a text", text, 0, 20_000)
}

impl Default for MdBody {
    /// The empty text.
    fn default() -> Self {
        Self(String::new())
    }
}

text_newtype! {
    /// An absolute, normalised POSIX path: no `.` or `..` segment, no `//`,
    /// no trailing `/`, no control character, U+2028 or U+2029 (so it
    /// prints as one line, RS-5; matt-board refused only NUL); at most 4096
    /// characters.
    AbsPath => validate_abs_path
}

fn validate_abs_path(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a path";
    bounded(WHAT, text, 1, 4096)?;
    if !text.starts_with('/') {
        return Err(InvalidValue::shape(WHAT, "absolute", text));
    }
    all_chars(WHAT, "one line, no control character", text, |c| {
        !is_line_break(c)
    })?;
    if text != "/"
        && text[1..]
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(InvalidValue::shape(
            WHAT,
            "normalised (no '.', '..' or '//', no trailing '/')",
            text,
        ));
    }
    Ok(())
}

text_newtype! {
    /// A path inside the repo, as git names it: relative, one line, no `.`,
    /// `..` or empty segment.
    RepoPath => validate_repo_path
}

fn validate_repo_path(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a repo path";
    bounded(WHAT, text, 1, 4096)?;
    if text.starts_with('/') || text.contains(['\n', '\r', '\0']) {
        return Err(InvalidValue::shape(WHAT, "relative and one line", text));
    }
    if text
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(InvalidValue::shape(
            WHAT,
            "free of '.', '..' and empty segments",
            text,
        ));
    }
    Ok(())
}

text_newtype! {
    /// One `**Owns:**` entry of a build ticket: a repo-relative path, or a
    /// directory ending in `/`; no glob character, whitespace or comma.
    OwnedEntry => validate_owned_entry
}

fn validate_owned_entry(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an owned-file entry";
    bounded(WHAT, text, 1, 4096)?;
    if text.starts_with('/') {
        return Err(InvalidValue::shape(
            WHAT,
            "repo-relative, with no leading /",
            text,
        ));
    }
    if text.contains(['\\', '*', '?', '[', ']', '{', '}']) {
        return Err(InvalidValue::shape(
            WHAT,
            "free of '\\' and glob characters (* ? [ ] { })",
            text,
        ));
    }
    if text.contains(|c: char| c.is_whitespace() || c == ',' || c == '\0') {
        return Err(InvalidValue::shape(
            WHAT,
            "one path with no whitespace or comma (one **Owns:** line per entry)",
            text,
        ));
    }
    let body = text.strip_suffix('/').unwrap_or(text);
    if body
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(InvalidValue::shape(
            WHAT,
            "free of '.', '..' and empty segments",
            text,
        ));
    }
    Ok(())
}

impl OwnedEntry {
    /// Whether the entry is a directory (it ends in `/`).
    pub fn is_dir(&self) -> bool {
        self.0.ends_with('/')
    }
}

text_newtype! {
    /// An effort id, minted by `open`: the repo name plus the charting date,
    /// with a suffix on collision (`agent-flow-2026-12-12-2`). It names a
    /// directory and a URL segment, so it is one safe segment.
    EffortId => validate_effort_id
}

fn validate_effort_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an effort id";
    bounded(WHAT, text, 1, 128)?;
    segment_name(
        WHAT,
        "letters, digits, '.', '_' and '-'",
        text,
        &['.', '_', '-'],
    )?;
    if text.contains("..") {
        return Err(InvalidValue::shape(WHAT, "free of '..'", text));
    }
    Ok(())
}

text_newtype! {
    /// An agent's name (a room, a lane, an Orch, a Reviewer, a helper):
    /// letters, digits and `-`, starting with a letter or digit; at most 64.
    AgentName => validate_agent_name
}

fn validate_agent_name(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a name";
    bounded(WHAT, text, 1, 64)?;
    segment_name(WHAT, "letters, digits and '-'", text, &['-'])
}

text_newtype! {
    /// A room's teammate name as its Record holds it: 1 to 256 characters of
    /// any text, matt-board's own limit, so a Legacy Record keeps its shape.
    /// A new `create` requires an [`AgentName`] (the op's `check()`).
    RoomName => validate_room_name
}

fn validate_room_name(text: &str) -> Result<(), InvalidValue> {
    bounded("a room's name", text, 1, 256)
}

text_newtype! {
    /// An Explore row's option as a Record holds it: 1 to 200 characters of
    /// any text, matt-board's own limit, so a Legacy Record keeps its shape.
    /// A new write requires a [`Line`] (the patch's `check()`).
    ExploreOption => validate_explore_option
}

fn validate_explore_option(text: &str) -> Result<(), InvalidValue> {
    bounded("an Explore option", text, 1, 200)
}

text_newtype! {
    /// The id a helper's Agent call returned: letters, digits, `-` and `_`.
    AgentId => validate_agent_id
}

fn validate_agent_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an agent id";
    bounded(WHAT, text, 1, 200)?;
    all_chars(WHAT, "letters, digits, '-' and '_'", text, |c| {
        is_word_char(c) || c == '-' || c == '_'
    })
}

text_newtype! {
    /// An opaque T3 thread id for main or a Sub-session (ADR 0030).
    /// It holds 1 to 512 characters with no whitespace or control characters.
    ThreadId => validate_thread_id
}

fn validate_thread_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a thread id";
    bounded(WHAT, text, 1, 512)?;
    all_chars(
        WHAT,
        "free of whitespace and control characters",
        text,
        |c| !c.is_whitespace() && !c.is_control(),
    )
}

text_newtype! {
    /// An opaque T3 project id: the Project an effort's main belongs to
    /// (ADR 0043). T3 takes any trimmed, non-blank text (its `ProjectId`);
    /// read here like a [`ThreadId`]: 1 to 512 characters with no
    /// whitespace or control characters.
    ProjectId => validate_project_id
}

fn validate_project_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a project id";
    bounded(WHAT, text, 1, 512)?;
    all_chars(
        WHAT,
        "free of whitespace and control characters",
        text,
        |c| !c.is_whitespace() && !c.is_control(),
    )
}

text_newtype! {
    /// A Claude Code session id, which names a Claude thread's transcript.
    ClaudeSessionId => validate_claude_session_id
}

fn validate_claude_session_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a session id";
    bounded(WHAT, text, 8, 128)?;
    all_chars(WHAT, "letters, digits and '-'", text, |c| {
        is_word_char(c) || c == '-'
    })
}

text_newtype! {
    /// An Environment's id (ADR 0031): one machine with its T3 and its daemon.
    EnvironmentId => validate_environment_id
}

fn validate_environment_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an Environment id";
    bounded(WHAT, text, 1, 128)?;
    segment_name(
        WHAT,
        "letters, digits, '.', '_' and '-'",
        text,
        &['.', '_', '-'],
    )
}

text_newtype! {
    /// A model id as its provider names it (`claude-opus-5-5`, `gpt-6.2-sol`):
    /// no whitespace; at most 128 characters.
    ModelId => validate_model_id
}

fn validate_model_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a model";
    bounded(WHAT, text, 1, 128)?;
    all_chars(WHAT, "free of whitespace", text, |c| {
        !c.is_whitespace() && !c.is_control()
    })
}

text_newtype! {
    /// A pattern rule's id, as a ticket's `**Follows:**` line names it (`RS-16`).
    RuleId => validate_rule_id
}

fn validate_rule_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a rule id";
    bounded(WHAT, text, 3, 32)?;
    let shaped = text.split_once('-').is_some_and(|(prefix, number)| {
        prefix.starts_with(|c: char| c.is_ascii_uppercase())
            && prefix
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
    });
    if shaped {
        Ok(())
    } else {
        Err(InvalidValue::shape(WHAT, "like RS-16", text))
    }
}

text_newtype! {
    /// A commit SHA: 7 to 40 lowercase hex digits.
    Sha => validate_sha
}

fn validate_sha(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a SHA";
    let rule = "7 to 40 lowercase hex digits";
    let len = text.chars().count();
    if !(7..=40).contains(&len) {
        return Err(InvalidValue::shape(WHAT, rule, text));
    }
    all_chars(WHAT, rule, text, |c| {
        c.is_ascii_digit() || ('a'..='f').contains(&c)
    })
}

text_newtype! {
    /// A git branch name as a lane's address records it.
    BranchName => validate_branch_name
}

fn validate_branch_name(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a branch";
    bounded(WHAT, text, 1, 255)?;
    all_chars(WHAT, "letters, digits and . _ / + -", text, |c| {
        is_word_char(c) || matches!(c, '.' | '_' | '/' | '+' | '-')
    })?;
    if text.starts_with('-')
        || text.contains("..")
        || text.ends_with('/')
        || text.ends_with(".lock")
    {
        return Err(InvalidValue::shape(WHAT, "a name git takes", text));
    }
    Ok(())
}

text_newtype! {
    /// A Card's id within its Record (`4.5`): letters, digits, `.`, `_`, `-`.
    CardId => validate_card_id
}

fn validate_card_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a Card id";
    bounded(WHAT, text, 1, 32)?;
    segment_name(
        WHAT,
        "letters, digits, '.', '_' and '-' (like 4.5)",
        text,
        &['.', '_', '-'],
    )
}

text_newtype! {
    /// An option's letter on a Card or an ask: one capital letter.
    OptionLetter => validate_option_letter
}

fn validate_option_letter(text: &str) -> Result<(), InvalidValue> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_uppercase() => Ok(()),
        _ => Err(InvalidValue::shape("an option", "one capital letter", text)),
    }
}

text_newtype! {
    /// A decision ticket's room number, two digits or more (`05`).
    RoomNumber => validate_room_number
}

fn validate_room_number(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a room";
    let digits = text.len() >= 2 && text.chars().all(|c| c.is_ascii_digit());
    if digits && text.len() <= MAX_TICKET_DIGITS {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            WHAT,
            "a decision ticket number like 05",
            text,
        ))
    }
}

text_newtype! {
    /// An `https` URL, as `pr-open` records the effort's PR: one line, a host
    /// of letters, digits, `.` and `-` (matt-board's rule), with an optional
    /// user, port and query as a URL parser takes them, so a Legacy URL
    /// reads; at most 2048 characters. A new `pr-open` refuses a user or a
    /// query ([`HttpsUrl::may_hold_a_secret`]). A refusal names what was
    /// expected and quotes none of the URL, which may hold a token.
    HttpsUrl => validate_https_url
}

/// A URL split where [`HttpsUrl`] reads it: the authority's user part, the
/// host, the port, and whether a query follows.
struct UrlParts<'a> {
    user: Option<&'a str>,
    host: &'a str,
    port: &'a str,
    query: bool,
}

fn url_parts(text: &str) -> Option<UrlParts<'_>> {
    let scheme_ok = text
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
    let rest = text.get(8..).filter(|_| scheme_ok)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (user, host_port) = match authority.rsplit_once('@') {
        Some((user, host_port)) => (Some(user), host_port),
        None => (None, authority),
    };
    let (host, port) = host_port.split_once(':').unwrap_or((host_port, ""));
    let before_fragment = rest.split('#').next().unwrap_or_default();
    Some(UrlParts {
        user,
        host,
        port,
        query: before_fragment.contains('?'),
    })
}

fn validate_https_url(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a URL";
    bounded(WHAT, text, 1, 2048)?;
    let refused = InvalidValue::Rule {
        what: WHAT,
        rule: "an https URL with a host of letters, digits, '.' and '-'",
    };
    let Some(parts) = url_parts(text) else {
        return Err(refused);
    };
    let host_ok = !parts.host.is_empty()
        && parts
            .host
            .chars()
            .all(|c| is_word_char(c) || c == '.' || c == '-');
    let port_ok = parts.port.len() <= 5 && parts.port.chars().all(|c| c.is_ascii_digit());
    let user_ok = !parts.user.is_some_and(|u| u.contains(char::is_whitespace));
    if !host_ok || !port_ok || !user_ok || text.contains(is_line_break) {
        return Err(refused);
    }
    Ok(())
}

impl HttpsUrl {
    /// Whether the URL carries a user part or a query, where a token hides:
    /// a Legacy URL may, a new `pr-open` may not.
    pub fn may_hold_a_secret(&self) -> bool {
        url_parts(&self.0).is_some_and(|parts| parts.user.is_some() || parts.query)
    }
}

// ---------------------------------------------------------------------------
// Tickets (ADR 0004): kind plus number, never the path.

/// The most digits a ticket or room number holds: matt-board took any
/// number of digits; nine is every number a `u32` holds of that length.
pub const MAX_TICKET_DIGITS: usize = 9;

text_newtype! {
    /// A ticket's canonical id: `decision:04`, `build:36`, the number padded
    /// to two digits. [`parse_ticket`] reads the forms an agent types.
    TicketId => validate_ticket_id
}

fn validate_ticket_id(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a ticket id";
    let rule = "decision:NN or build:NN";
    let Some((kind, digits)) = text.split_once(':') else {
        return Err(InvalidValue::shape(WHAT, rule, text));
    };
    let kind_ok = kind == "decision" || kind == "build";
    let digits_ok = digits.len() >= 2
        && digits.len() <= MAX_TICKET_DIGITS
        && digits.chars().all(|c| c.is_ascii_digit());
    if !kind_ok || !digits_ok {
        return Err(InvalidValue::shape(WHAT, rule, text));
    }
    if digits.len() > 2 && digits.starts_with('0') {
        return Err(InvalidValue::shape(
            WHAT,
            "padded to exactly two digits, or more without a leading zero",
            text,
        ));
    }
    Ok(())
}

impl TicketId {
    /// The id of ticket `number` of `kind`.
    pub fn new(kind: TicketKind, number: u32) -> Self {
        Self(format!("{kind}:{number:02}"))
    }

    /// The ticket's kind.
    pub fn kind(&self) -> TicketKind {
        if self.0.starts_with("build:") {
            TicketKind::Build
        } else {
            TicketKind::Decision
        }
    }

    /// The ticket's number.
    pub fn number(&self) -> u32 {
        self.0
            .split_once(':')
            .and_then(|(_, n)| n.parse().ok())
            .unwrap_or_default()
    }

    /// How the Board shows it (ADR 0007): `04` for a decision ticket, `B6`
    /// or `B36` for a build ticket, never zero-padded.
    pub fn label(&self) -> String {
        match self.kind() {
            TicketKind::Decision => format!("{:02}", self.number()),
            TicketKind::Build => format!("B{}", self.number()),
        }
    }
}

/// A ticket as an agent types it: `04` or `decision:04` for a decision
/// ticket, `B6` or `build:06` for a build ticket, stored canonically.
pub fn parse_ticket(text: &str) -> Result<TicketId, InvalidValue> {
    let refused =
        || InvalidValue::shape("a ticket", "one of 04, B6, decision:04 or build:06", text);
    let text = text.trim();
    let (kind, digits) = if let Some(n) = text.strip_prefix("decision:") {
        (TicketKind::Decision, n)
    } else if let Some(n) = text.strip_prefix("build:") {
        (TicketKind::Build, n)
    } else if let Some(n) = text.strip_prefix(['B', 'b']) {
        (TicketKind::Build, n)
    } else {
        (TicketKind::Decision, text)
    };
    if digits.is_empty()
        || digits.len() > MAX_TICKET_DIGITS
        || !digits.chars().all(|c| c.is_ascii_digit())
    {
        return Err(refused());
    }
    let number = digits.parse().map_err(|_| refused())?;
    Ok(TicketId::new(kind, number))
}

// ---------------------------------------------------------------------------
// Writers (ADR 0004): main, an Orch, or a room.

text_newtype! {
    /// Who wrote a Record line: `main`, `orch:<name>` or `room:<NN>`.
    Writer => validate_writer
}

fn validate_writer(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a writer";
    let rule = "main, orch:<name> or room:<NN>";
    let ok = text == "main"
        || text
            .strip_prefix("orch:")
            .is_some_and(|n| validate_writer_orch(n).is_ok())
        || text
            .strip_prefix("room:")
            .is_some_and(|n| validate_room_number(n).is_ok());
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(WHAT, rule, text))
    }
}

/// An Orch's name as a writer holds it: matt-board's name pattern, at most
/// 256 characters where an [`AgentName`] stops at 64, so a Legacy writer
/// reads.
fn validate_writer_orch(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "an Orch's name";
    bounded(WHAT, text, 1, 256)?;
    segment_name(WHAT, "letters, digits and '-'", text, &['-'])
}

/// The parts of a [`Writer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriterRole<'a> {
    Main,
    Orch(&'a str),
    Room(&'a str),
}

impl Writer {
    /// Main's writer.
    pub fn main() -> Self {
        Self("main".to_owned())
    }

    /// An Orch's writer.
    pub fn orch(name: &AgentName) -> Self {
        Self(format!("orch:{name}"))
    }

    /// A room's writer.
    pub fn room(room: &RoomNumber) -> Self {
        Self(format!("room:{room}"))
    }

    /// Who the writer is.
    pub fn role(&self) -> WriterRole<'_> {
        if let Some(name) = self.0.strip_prefix("orch:") {
            WriterRole::Orch(name)
        } else if let Some(room) = self.0.strip_prefix("room:") {
            WriterRole::Room(room)
        } else {
            WriterRole::Main
        }
    }
}

text_newtype! {
    /// A drill row's subject, stored canonically: `main` (the effort's row), a
    /// ticket's id (its lane's row, a room's row, or a ticket without a
    /// lane), `orch:<name>` (an Orch's row) or `reviewer:<ticket>` (the row of
    /// a ticket's Reviewer, beside its lane's). [`DrillSubject::parse_typed`]
    /// reads the forms main types.
    DrillSubject => validate_drill_subject
}

fn validate_drill_subject(text: &str) -> Result<(), InvalidValue> {
    let ok = text == "main"
        || validate_ticket_id(text).is_ok()
        || text
            .strip_prefix("orch:")
            .is_some_and(|n| validate_agent_name(n).is_ok())
        || text
            .strip_prefix("reviewer:")
            .is_some_and(|t| validate_ticket_id(t).is_ok());
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            "a drill subject",
            "main, a ticket id, orch:<name> or reviewer:<ticket>",
            text,
        ))
    }
}

/// Whose row a [`DrillSubject`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubjectRef {
    /// The effort's row.
    Main,
    /// A ticket's row: its lane's, its room's, or the ticket's own.
    Ticket(TicketId),
    /// An Orch's row.
    Orch(AgentName),
    /// The row of a ticket's Reviewer.
    Reviewer(TicketId),
}

impl DrillSubject {
    /// The subject as main types it (`main`, `B4`, `05`, `build:04`,
    /// `orch:<name>`, `reviewer:B4`), stored canonically.
    pub fn parse_typed(text: &str) -> Result<Self, InvalidValue> {
        if text == "main" {
            return Ok(Self(text.to_owned()));
        }
        if let Some(name) = text.strip_prefix("orch:") {
            let name = AgentName::try_from(name)?;
            return Ok(Self(format!("orch:{name}")));
        }
        if let Some(ticket) = text.strip_prefix("reviewer:") {
            return parse_ticket(ticket).map(|id| Self(format!("reviewer:{id}")));
        }
        parse_ticket(text).map(|id| Self(id.0))
    }

    /// Whose row it is.
    pub fn parts(&self) -> SubjectRef {
        if self.0 == "main" {
            SubjectRef::Main
        } else if let Some(name) = self.0.strip_prefix("orch:") {
            SubjectRef::Orch(AgentName(name.to_owned()))
        } else if let Some(ticket) = self.0.strip_prefix("reviewer:") {
            SubjectRef::Reviewer(TicketId(ticket.to_owned()))
        } else {
            SubjectRef::Ticket(TicketId(self.0.clone()))
        }
    }

    /// How the drill shows it: `main`, `B4`, `orch:<name>`, `reviewer:B4`.
    pub fn label(&self) -> String {
        match self.parts() {
            SubjectRef::Main => "main".to_owned(),
            SubjectRef::Ticket(id) => id.label(),
            SubjectRef::Orch(name) => format!("orch:{name}"),
            SubjectRef::Reviewer(id) => format!("reviewer:{}", id.label()),
        }
    }
}

// ---------------------------------------------------------------------------
// Number newtypes

macro_rules! number_newtype {
    ($(#[$meta:meta])* $name:ident($int:ty) in $min:literal ..= $max:expr, $what:literal, $rule:literal) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            schemars::JsonSchema, ts_rs::TS,
        )]
        #[schemars(transparent)]
        #[ts(export)]
        pub struct $name($int);

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = <$int>::deserialize(deserializer)?;
                Self::try_from(value).map_err(serde::de::Error::custom)
            }
        }

        impl $name {
            /// The number.
            pub const fn get(self) -> $int {
                self.0
            }
        }

        impl TryFrom<$int> for $name {
            type Error = InvalidValue;
            fn try_from(value: $int) -> Result<Self, InvalidValue> {
                if ($min..=$max).contains(&value) {
                    Ok(Self(value))
                } else {
                    Err(InvalidValue::OutOfRange {
                        what: $what,
                        rule: $rule,
                        value: i64::from(value),
                    })
                }
            }
        }

        impl From<$name> for $int {
            fn from(value: $name) -> $int {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

number_newtype! {
    /// A Send's number in its room's Send log, from 1.
    SendNumber(u32) in 1..=u32::MAX, "a Send number", "a whole number from 1"
}

number_newtype! {
    /// An ask's number in its effort: its place among main's `ask-open`
    /// writes, from 1. The ask log, `ANSWER <ask>` and `secret take` name it.
    AskNumber(u32) in 1..=u32::MAX, "an ask number", "a whole number from 1"
}

number_newtype! {
    /// A line's number in the ask log, from 1.
    AskLogNumber(u32) in 1..=u32::MAX, "an ask log number", "a whole number from 1"
}

number_newtype! {
    /// The Round a Card was asked in, from 1.
    RoundNumber(u32) in 1..=u32::MAX, "a Round", "a whole number from 1"
}

number_newtype! {
    /// A Prototype's version, from 1, bumped on each revision.
    PrototypeVersion(u32) in 1..=u32::MAX, "a Prototype version", "a whole number from 1"
}

number_newtype! {
    /// A rung of the recovery ladder: 1 the row's own action, 2 a re-spawn,
    /// 3 a hard stop to Bernardo.
    Rung(u8) in 1..=3, "a rung", "1, 2 or 3"
}

number_newtype! {
    /// The drill's result code (VRB-14): 0 nothing to act on, 1 something to
    /// act on, 2 it could not answer in full.
    DrillCode(u8) in 0..=2, "a drill code", "0, 1 or 2"
}

/// UTC epoch milliseconds: every stamp the command or the daemon writes.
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
    ts_rs::TS,
)]
#[ts(export, type = "number")]
pub struct EpochMs(pub u64);

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use super::*;

    /// Each newtype takes its good values and refuses its bad ones with one line.
    /// A URL refusal names what was expected and quotes none of the URL,
    /// which may hold a token; a user part or a query is where one hides.
    #[test]
    fn a_url_refusal_quotes_none_of_it() {
        for bad in [
            "http://SECRET@github.com/x",
            "https://SECRET host/x",
            "https://github.com:SECRET/x",
            "https://github.com/SECRET\n",
            "ftp://SECRET",
        ] {
            let err = HttpsUrl::try_from(bad).unwrap_err().to_string();
            assert_eq!(
                err, "a URL is an https URL with a host of letters, digits, '.' and '-'",
                "{bad}"
            );
        }
        let table = [
            ("https://github.com/o/r/pull/28", false),
            ("https://github.com/o/r/pull/28#issuecomment-1", false),
            ("https://github.com:8443/o/r/pull/28", false),
            ("https://user:token@github.com/o/r/pull/28", true),
            ("https://token@github.com", true),
            ("https://github.com/o/r/pull/28?token=x", true),
            ("https://github.com?x", true),
        ];
        for (url, secret) in table {
            assert_eq!(
                HttpsUrl::try_from(url).unwrap().may_hold_a_secret(),
                secret,
                "{url}"
            );
        }
    }

    #[test]
    fn newtypes_take_good_values_and_refuse_bad_ones_with_one_line() {
        type Check = fn(&str) -> Result<(), InvalidValue>;
        let table: &[(&str, Check, &[&str], &[&str])] = &[
            (
                "Line",
                |t| Line::try_from(t).map(drop),
                &["a", "one line"],
                &["", "two\nlines", "cr\r"],
            ),
            (
                "MdText",
                |t| MdText::try_from(t).map(drop),
                &["**bold**\n\ntext"],
                &[""],
            ),
            (
                "MdBody",
                |t| MdBody::try_from(t).map(drop),
                &["", "text"],
                &[],
            ),
            (
                "AbsPath",
                |t| AbsPath::try_from(t).map(drop),
                &["/", "/home/u/repo", "/a/.b"],
                &[
                    "",
                    "rel/path",
                    "/a/../b",
                    "/a/./b",
                    "/a//b",
                    "/a/",
                    "/a\0b",
                    "/a\nb",
                    "/a\tb",
                    "/a\u{1b}[2Jb",
                    "/a\u{2028}b",
                    "/a\u{2029}b",
                ],
            ),
            (
                "RepoPath",
                |t| RepoPath::try_from(t).map(drop),
                &["crates/schema/src/lib.rs", ".github/x"],
                &["", "/abs", "a/../b", "a//b", "a/./b", "a\nb"],
            ),
            (
                "OwnedEntry",
                |t| OwnedEntry::try_from(t).map(drop),
                &["crates/schema/src/lib.rs", "web/src/generated/"],
                &[
                    "", "/abs", "a/*.rs", "a b", "a,b", "a\\b", "a//b", "../x", "{a}",
                ],
            ),
            (
                "EffortId",
                |t| EffortId::try_from(t).map(drop),
                &["agent-flow-2026-12-12", "x.y_z-2"],
                &["", "-lead", "a..b", "a/b", "a b"],
            ),
            (
                "AgentName",
                |t| AgentName::try_from(t).map(drop),
                &["Lane-36-Schema-records", "main"],
                &["", "-x", "a_b", "a b", "a:b"],
            ),
            (
                "RoomName",
                |t| RoomName::try_from(t).map(drop),
                // matt-board's z.string().min(1).max(256)
                &["Tech-09", "Room 09 (any text)"],
                &[""],
            ),
            (
                "ExploreOption",
                |t| ExploreOption::try_from(t).map(drop),
                // matt-board's z.string().min(1).max(200)
                &["T3", "two\nlines"],
                &[""],
            ),
            (
                "AgentId",
                |t| AgentId::try_from(t).map(drop),
                &["a1b2-c_3"],
                &["", "a b", "a/b"],
            ),
            (
                "ThreadId",
                |t| ThreadId::try_from(t).map(drop),
                &[
                    "3f2bb4a8-27cc-4e93-9d16-f8237cce3824",
                    "mcp:37ab7f37-f79e-4e39-92d2-2030381fb2ed",
                    "mcp:launch:37ab7f37f79e4e3992d22030381fb2ed",
                    "thread:delegated-task:command%3Amcp%3A0c1d2e3f-1a2b-4c3d-8e4f-5a6b7c8d9e0f%3Adelegate-task%3Agreenhouse-1a2b3c4d-room-03",
                    "thread:subagent:37ab7f37f79e4e39",
                    "thread:project:634a8c4d-9377-4e39-92d2-2030381fb2ed",
                    "a/b?#",
                    &"é".repeat(512),
                ],
                &[
                    "",
                    "a b",
                    "a\tb",
                    "a\nb",
                    "a\u{a0}b",
                    "a\0b",
                    "a\u{7f}b",
                    "a\u{9f}b",
                    &"a".repeat(513),
                ],
            ),
            (
                "ProjectId",
                |t| ProjectId::try_from(t).map(drop),
                &[
                    "5bed3e46-c66d-4e2c-b9a0-6b6659ea7f78",
                    "project:agent-flow",
                    &"é".repeat(512),
                ],
                &[
                    "",
                    " 5bed3e46",
                    "5bed3e46 ",
                    "a b",
                    "a\tb",
                    "a\nb",
                    "a\u{a0}b",
                    "a\0b",
                    "a\u{7f}b",
                    &"a".repeat(513),
                ],
            ),
            (
                "ClaudeSessionId",
                |t| ClaudeSessionId::try_from(t).map(drop),
                &["9f998988-34c7-4a67-a897-5ad68572aec3"],
                &["short", "has space here"],
            ),
            (
                "EnvironmentId",
                |t| EnvironmentId::try_from(t).map(drop),
                &["example-box"],
                &["", "-x", "a b"],
            ),
            (
                "ModelId",
                |t| ModelId::try_from(t).map(drop),
                &["claude-opus-5-5", "gpt-6.2-sol", "claude-opus-4-6[1m]"],
                &["", "two words"],
            ),
            (
                "RuleId",
                |t| RuleId::try_from(t).map(drop),
                &["RS-16", "OP-1", "DRL-4", "CHIP-10"],
                &["", "rs-16", "RS16", "RS-", "-16", "RS-1a"],
            ),
            (
                "Sha",
                |t| Sha::try_from(t).map(drop),
                &["a777e4e", "0613969abcdef"],
                &["abc", "A777E4E", "g777e4e"],
            ),
            (
                "BranchName",
                |t| BranchName::try_from(t).map(drop),
                &["feat/36", "feat/agent-flow-phase-1"],
                &["", "-x", "a..b", "a/", "a.lock", "a b"],
            ),
            (
                "CardId",
                |t| CardId::try_from(t).map(drop),
                &["4.5", "R1"],
                &["", ".x", "a b"],
            ),
            (
                "OptionLetter",
                |t| OptionLetter::try_from(t).map(drop),
                &["A", "Z"],
                &["", "a", "AB"],
            ),
            (
                "RoomNumber",
                |t| RoomNumber::try_from(t).map(drop),
                &["05", "123", "123456789"],
                &["5", "ab", "", "1234567890"],
            ),
            (
                "HttpsUrl",
                |t| HttpsUrl::try_from(t).map(drop),
                // matt-board's z.url took a user and a port, and any scheme case
                &[
                    "https://github.com/o/r/pull/28",
                    "https://git.example.com:8443/o/r/pull/2",
                    "https://user:token@git.example.com/o/r",
                    "https://github.com/o/r/pull/28?token=x",
                    "HTTPS://github.com/o/r/pull/28",
                    "https://github.com",
                ],
                &[
                    "http://github.com/x",
                    "https://",
                    "https://a b/c",
                    "ftp://x",
                    "https://host:80a/x",
                    "https://:443/x",
                    "https://[::1]/x",
                    "https://github.com/x\ny",
                    "https://github.com/x\u{2028}y",
                    "https://a user@github.com/x",
                ],
            ),
            (
                "TicketId",
                |t| TicketId::try_from(t).map(drop),
                &["decision:04", "build:36", "build:100", "build:123456789"],
                &[
                    "04",
                    "B36",
                    "build:4",
                    "build:004",
                    "room:04",
                    "build:",
                    "build:1234567890",
                ],
            ),
            (
                "Writer",
                |t| Writer::try_from(t).map(drop),
                &[
                    "main",
                    "orch:Group-A",
                    "room:05",
                    "orch:A-name-longer-than-sixty-four-characters-as-matt-board-took-it",
                ],
                &["", "lane:x", "orch:", "room:5", "Main"],
            ),
            (
                "DrillSubject",
                |t| DrillSubject::try_from(t).map(drop),
                &[
                    "main",
                    "build:04",
                    "decision:05",
                    "orch:G-1",
                    "reviewer:build:04",
                ],
                &["B4", "lane", "reviewer:B4", "orch:-x"],
            ),
        ];
        for (name, check, good, bad) in table {
            for text in *good {
                assert!(
                    check(text).is_ok(),
                    "{name} refused {text:?}: {:?}",
                    check(text)
                );
            }
            for text in *bad {
                let err = check(text).expect_err(&format!("{name} took {text:?}"));
                assert_eq!(err.to_string().lines().count(), 1, "{name}: {err}");
            }
        }
    }

    #[test]
    fn a_delegated_thread_id_can_span_129_characters() {
        let id = "thread:delegated-task:command%3Amcp%3A0c1d2e3f-1a2b-4c3d-8e4f-5a6b7c8d9e0f%3Adelegate-task%3Agreenhouse-1a2b3c4d-reviewer-room-03";
        assert_eq!(id.len(), 129);
        assert_eq!(ThreadId::try_from(id).unwrap().as_str(), id);
    }

    /// A refused newtype reaches serde as its one line.
    #[test]
    fn a_bad_value_is_refused_through_serde_with_its_line() {
        let err = serde_json::from_str::<TicketId>("\"B4\"").unwrap_err();
        assert_eq!(
            err.to_string(),
            "a ticket id is decision:NN or build:NN, not \"B4\""
        );
        let id: TicketId = serde_json::from_str("\"build:36\"").unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"build:36\"");
    }

    /// The forms an agent types read as the canonical id; anything else is refused.
    #[test]
    fn a_typed_ticket_reads_canonically() {
        let table = [
            ("04", "decision:04"),
            ("4", "decision:04"),
            ("decision:4", "decision:04"),
            ("B6", "build:06"),
            ("b36", "build:36"),
            ("build:06", "build:06"),
            ("B100", "build:100"),
        ];
        for (typed, canonical) in table {
            assert_eq!(parse_ticket(typed).unwrap().as_str(), canonical, "{typed}");
        }
        for bad in ["", "B", "x4", "build:-1", "decision:", "B1234567890"] {
            assert!(parse_ticket(bad).is_err(), "{bad}");
        }
        let id = parse_ticket("B36").unwrap();
        assert_eq!((id.kind(), id.number()), (TicketKind::Build, 36));
        // ADR 0007: a build ticket's label is never zero-padded; a decision
        // ticket's is two digits or more.
        let labels = [
            ("B6", "B6"),
            ("build:06", "B6"),
            ("B36", "B36"),
            ("B123", "B123"),
            ("4", "04"),
            ("decision:04", "04"),
            ("123", "123"),
        ];
        for (typed, label) in labels {
            assert_eq!(parse_ticket(typed).unwrap().label(), label, "{typed}");
        }
    }

    /// Drill subjects read as main types them, and say whose row they are.
    #[test]
    fn a_typed_drill_subject_reads_canonically() {
        let table = [
            ("main", "main", SubjectRef::Main),
            (
                "B4",
                "build:04",
                SubjectRef::Ticket(TicketId::try_from("build:04").unwrap()),
            ),
            (
                "05",
                "decision:05",
                SubjectRef::Ticket(TicketId::try_from("decision:05").unwrap()),
            ),
            (
                "orch:Group-A",
                "orch:Group-A",
                SubjectRef::Orch(AgentName::try_from("Group-A").unwrap()),
            ),
            (
                "reviewer:B4",
                "reviewer:build:04",
                SubjectRef::Reviewer(TicketId::try_from("build:04").unwrap()),
            ),
        ];
        for (typed, stored, parts) in table {
            let subject = DrillSubject::parse_typed(typed).unwrap();
            assert_eq!(subject.as_str(), stored);
            assert_eq!(subject.parts(), parts);
            assert_eq!(DrillSubject::try_from(stored).unwrap(), subject);
        }
        assert_eq!(
            DrillSubject::parse_typed("reviewer:B4").unwrap().label(),
            "reviewer:B4"
        );
        for bad in ["lane", "orch:", "reviewer:x", "room:05"] {
            assert!(DrillSubject::parse_typed(bad).is_err(), "{bad}");
        }
    }

    /// A writer names main, an Orch or a room.
    #[test]
    fn a_writer_names_its_role() {
        let table = [
            ("main", WriterRole::Main),
            ("orch:Group-A", WriterRole::Orch("Group-A")),
            ("room:05", WriterRole::Room("05")),
        ];
        for (text, role) in table {
            assert_eq!(Writer::try_from(text).unwrap().role(), role);
        }
    }

    /// Each vocabulary writes its values as the spec and the journals do.
    #[test]
    fn every_vocabulary_writes_its_values_as_written_in_the_spec() {
        assert_eq!(words::<TicketKind>(), ["decision", "build"]);
        assert_eq!(
            words::<TicketState>(),
            [
                "open",
                "claimed",
                "resolved",
                "dropped",
                "working",
                "blocked",
                "ready",
                "accepted",
                "merged",
                "cancelled",
                "superseded"
            ]
        );
        assert_eq!(words::<RoomStatus>(), ["waiting", "working", "resolved"]);
        assert_eq!(words::<RoomKind>(), ["grilling", "prototype"]);
        assert_eq!(words::<RoomType>(), ["domain", "technical", "experience"]);
        assert_eq!(
            words::<AgentRole>(),
            ["room", "helper", "orch", "lane", "reviewer"]
        );
        assert_eq!(
            words::<AskKind>(),
            ["fyi", "hard-stop", "consent", "secret", "pr"]
        );
        assert_eq!(words::<Size>(), ["S", "M", "L"]);
        assert_eq!(
            words::<CardStatus>(),
            ["open", "answered", "deferred", "reopened"]
        );
        assert_eq!(words::<ThreadAuthor>(), ["user", "agent"]);
        assert_eq!(words::<PrototypeBranch>(), ["Logic", "UI"]);
        assert_eq!(words::<Harness>(), ["claude-t3", "codex-t3"]);
        assert_eq!(words::<Provider>(), ["anthropic", "openai"]);
        assert_eq!(
            words::<RefusalKind>(),
            [
                "invalid",
                "unauthorized",
                "forbidden",
                "not-found",
                "conflict",
                "unavailable",
                "internal"
            ]
        );
        // T3's own values at the wire's tag, v0.1.15: the colours in its
        // declared order (`packages/contracts/src/project.ts`,
        // `ProjectIconColor`), the order its monogram colour hash indexes;
        // the Machine kinds as `ENVIRONMENT_MACHINE_KINDS`
        // (`packages/contracts/src/environment.ts`).
        assert_eq!(
            words::<ProjectIconColor>(),
            [
                "gray", "red", "orange", "amber", "yellow", "lime", "green", "emerald", "teal",
                "cyan", "sky", "blue", "indigo", "violet", "purple", "fuchsia", "pink", "rose",
            ]
        );
        assert_eq!(
            words::<MachineKind>(),
            [
                "server",
                "cloud",
                "linux",
                "desktop",
                "laptop",
                "mac-mini",
                "mac-studio"
            ]
        );
        assert_eq!(
            words::<TicketType>(),
            ["research", "build", "domain", "technical", "experience"]
        );
        assert_eq!(
            words::<ProjectMarkKind>(),
            ["image", "lucide", "emoji", "monogram", "folder"]
        );
        // The serde form is the strum form, for every variant.
        for v in MachineKind::VARIANTS {
            let json = serde_json::to_string(v).unwrap();
            assert_eq!(json, format!("\"{v}\""));
            assert_eq!(serde_json::from_str::<MachineKind>(&json).unwrap(), *v);
        }
        for v in AskKind::VARIANTS {
            let json = serde_json::to_string(v).unwrap();
            assert_eq!(json, format!("\"{v}\""));
            assert_eq!(serde_json::from_str::<AskKind>(&json).unwrap(), *v);
        }
        for v in PrototypeBranch::VARIANTS {
            assert_eq!(serde_json::to_string(v).unwrap(), format!("\"{v}\""));
        }
    }

    /// `Diagnosis` holds every row of spec "The drill's rows", the two retired ones marked.
    #[test]
    fn diagnosis_holds_every_row_of_the_spec() {
        // Spec "The drill's rows": lanes, tickets without a lane, rooms, Orchs,
        // Reviewers, the effort, and the retired two.
        let lanes = [
            "UNKNOWN",
            "LINGERING",
            "STARTING",
            "OFFLINE",
            "READY-UNREVIEWED",
            "BLOCKED",
            "REQUIRES-ATTENTION",
            "ACCEPTED-UNMERGED",
            "AWAITING-MAIN",
            "UNATTENDED-STEP",
            "STALLED",
            "QUIET",
            "OVERRUN",
            "OWNS-MISSING",
            "STRAYED",
            "OK",
        ];
        let tickets = ["OWNS-MISSING", "DISPATCHABLE", "QUEUED"];
        let rooms = [
            "REQUIRES-ATTENTION",
            "OFFLINE",
            "STALLED",
            "AWAITING-MAIN",
            "LINGERING",
            "OK",
        ];
        let orchs_and_reviewers = ["REQUIRES-ATTENTION", "AWAITING-MAIN", "LINGERING"];
        let effort = ["REQUIRES-ATTENTION", "PARKED"];
        let retired = ["TICK-MISSING", "TICK-EXPIRING"];
        let all = words::<Diagnosis>();
        for row in lanes
            .iter()
            .chain(&tickets)
            .chain(&rooms)
            .chain(&orchs_and_reviewers)
            .chain(&effort)
            .chain(&retired)
        {
            assert!(all.contains(row), "{row} is missing");
            let d: Diagnosis = serde_json::from_str(&format!("\"{row}\"")).unwrap();
            assert_eq!(d.is_retired(), retired.contains(row), "{row}");
        }
        assert_eq!(all.len(), 21);
    }

    /// Which diagnoses ask main for an action, and which the ladder counts (ADR 0019).
    #[test]
    fn diagnosis_says_whether_it_asks_main_and_whether_the_ladder_counts_it() {
        let silent = ["STARTING", "REQUIRES-ATTENTION", "QUEUED", "OK"];
        let ladder = ["OFFLINE", "UNATTENDED-STEP", "STALLED", "QUIET", "STRAYED"];
        for d in Diagnosis::VARIANTS {
            let word: &str = (*d).into();
            assert_eq!(d.asks_main(), !silent.contains(&word), "{word}");
            assert_eq!(d.on_ladder(), ladder.contains(&word), "{word}");
        }
    }

    /// A state fits its ticket kind; SHA states and detaching states are as ADR 0004 lists.
    #[test]
    fn a_state_fits_its_kind() {
        use TicketKind::{Build, Decision};
        let table = [
            (TicketState::Open, true, true, false, false),
            (TicketState::Claimed, true, false, false, false),
            (TicketState::Resolved, true, false, false, true),
            (TicketState::Dropped, true, false, false, false),
            (TicketState::Working, false, true, false, false),
            (TicketState::Blocked, false, true, false, false),
            (TicketState::Ready, false, true, true, false),
            (TicketState::Accepted, false, true, true, false),
            (TicketState::Merged, false, true, true, true),
            (TicketState::Cancelled, false, true, false, true),
            (TicketState::Superseded, false, true, false, false),
        ];
        for (state, decision, build, sha, detaches) in table {
            assert_eq!(state.fits(Decision), decision, "{state}");
            assert_eq!(state.fits(Build), build, "{state}");
            assert_eq!(state.needs_sha(), sha, "{state}");
            assert_eq!(state.detaches(), detaches, "{state}");
        }
    }

    /// Number newtypes keep their range.
    #[test]
    fn number_newtypes_keep_their_range() {
        assert!(Rung::try_from(0).is_err());
        assert!(Rung::try_from(4).is_err());
        assert_eq!(Rung::try_from(3).unwrap().get(), 3);
        assert!(DrillCode::try_from(3).is_err());
        assert!(SendNumber::try_from(0).is_err());
        let err = serde_json::from_str::<AskNumber>("0").unwrap_err();
        assert_eq!(err.to_string(), "an ask number is a whole number from 1");
    }
}
