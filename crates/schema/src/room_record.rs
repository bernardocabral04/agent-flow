//! The room Record (ADR 0003, 0013): one journal per room, keyed by its
//! decision ticket, written only by the room through `agent-flow room
//! create|patch`.
//!
//! A room writes a patch, never a whole Record. The fold (compiler) applies
//! patches: `null` deletes a key; top-level keys merge one level deep;
//! `cards` is keyed by Card id and each Card's fields merge one level deep;
//! a Card's `thread` and the Prototype's `feedback` are append-only. The whole
//! merged Record must pass [`RoomRecord::check`] before the write is
//! appended.
//!
//! Times: an agent never passes one (OP-7). The write's `at` is the time of
//! every thread entry and explore table it adds; `since` is the `at` of the
//! write that last changed `status`; a Prototype's `versionAt` is the `at` of
//! the write that set its `version`.

use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::WriteRefused;
use crate::journal::{AgentModel, RecordAddress, Write};
use crate::vocab::{
    AbsPath, AgentName, CardId, CardStatus, EpochMs, ExploreOption, Line, MdBody, MdText,
    OptionLetter, PrototypeBranch, PrototypeVersion, RoomKind, RoomName, RoomStatus, RoomType,
    RoundNumber, SendNumber, ThreadAuthor, TicketId, TicketKind, WriterRole,
};

/// A patch field that tells "absent" (unchanged) from `null` (deleted):
/// `None` absent, `Some(None)` null, `Some(Some(v))` set.
pub type Patched<T> = Option<Option<T>>;

/// Reads a present field, `null` included, as `Some`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

// ---------------------------------------------------------------------------
// Card parts

/// What an answer chose: the room's recommendation, an option, or text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum AnswerChoice {
    /// Accept the recommendation.
    Accept,
    /// One lettered option.
    Option {
        /// The option's letter.
        option: OptionLetter,
    },
    /// Bernardo's own words.
    Text {
        /// What he wrote.
        text: MdText,
    },
}

/// Where a recorded answer came from: Send N; the room's own recommendation
/// taken under the Wrap up in Send N; or typed in the room's conversation
/// (matt-board's "via transcript" reads as this).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum AnswerVia {
    /// Send N.
    Send {
        /// The Send's number.
        n: SendNumber,
    },
    /// The Wrap up in Send N.
    WrapUp {
        /// The Send's number.
        n: SendNumber,
    },
    /// Typed in the room's conversation.
    Conversation,
}

/// A Card's recorded answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct RecordedAnswer {
    /// Accept the recommendation, an option, or text.
    pub choice: AnswerChoice,
    /// The Send number, or via conversation.
    pub via: AnswerVia,
}

/// One lettered option on a Card or an ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct CardOption {
    /// The option's letter: A, B, C …
    pub letter: OptionLetter,
    /// What the option says.
    pub text: MdText,
}

/// A recommendation on a Card or an ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct Recommendation {
    /// The recommended option, or `null` for a text recommendation.
    pub option: Option<OptionLetter>,
    /// The recommendation in words.
    pub text: MdText,
    /// Why.
    pub why: MdText,
}

/// One entry of a Card's thread or a Prototype's feedback, as folded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ThreadEntry {
    /// Who wrote it: user or agent.
    pub who: ThreadAuthor,
    /// What they wrote.
    pub text: MdText,
    /// The `at` of the write that added it.
    pub at: EpochMs,
}

/// A thread entry as a room patches it: the write's `at` is its time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreadEntryInput {
    /// Who wrote it: user or agent.
    pub who: ThreadAuthor,
    /// What they wrote.
    pub text: MdText,
}

/// One row of an explore table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ExploreRow {
    /// The option the row weighs: one line on a new write (the patch's
    /// `check()`), any text on a Legacy one.
    pub option: ExploreOption,
    /// Its pros.
    pub pros: MdBody,
    /// Its cons.
    pub cons: MdBody,
}

/// The pros/cons table an explore request asked for, as folded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct Explore {
    /// 1 to 26 rows.
    pub rows: Vec<ExploreRow>,
    /// The `at` of the write that set it.
    pub at: EpochMs,
}

/// An explore table as a room patches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExploreInput {
    /// 1 to 26 rows.
    pub rows: Vec<ExploreRow>,
}

/// A Resolution card's ADR: its title, or "no ADR, terms only".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum ResolutionAdr {
    /// An ADR with this title.
    Adr {
        /// The ADR's title.
        title: Line,
    },
    /// No ADR, terms only.
    TermsOnly,
}

/// The fields only the Resolution card carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ResolutionCardFields {
    /// The decision in one paragraph.
    pub decision: MdText,
    /// The ADR title, or "no ADR, terms only".
    pub adr: ResolutionAdr,
    /// The terms it settles.
    pub terms: Vec<Line>,
    /// After Wrap up: what the room assumed.
    pub assumptions: Vec<MdText>,
}

/// One Card, as folded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct Card {
    /// The Card's id in its Record.
    pub id: CardId,
    /// The Round it was asked in.
    pub round: RoundNumber,
    /// Its title.
    pub title: MdText,
    /// Its body.
    pub body: MdBody,
    /// Lettered options, at most 26.
    pub options: Vec<CardOption>,
    /// The room's recommendation: option, text and why.
    pub recommendation: Option<Recommendation>,
    /// Ids of Cards this one depends on.
    pub depends_on: Vec<CardId>,
    /// Open, answered, deferred or reopened.
    pub status: CardStatus,
    /// Append-only: who, text, at.
    pub thread: Vec<ThreadEntry>,
    /// The recorded answer, with its Send number or via conversation.
    pub answer: Option<RecordedAnswer>,
    /// The recommendation changed since Bernardo last looked.
    pub updated: bool,
    /// ADR-worthy.
    pub durable: bool,
    /// The pros/cons table an explore request asked for.
    pub explore: Option<Explore>,
    /// Set only on the Resolution card.
    pub resolution: Option<ResolutionCardFields>,
}

impl Card {
    /// A new Card: what its first patch gives (id, Round, title), every
    /// other field at its default.
    pub fn new(id: CardId, round: RoundNumber, title: MdText) -> Self {
        Self {
            id,
            round,
            title,
            body: MdBody::default(),
            options: Vec::new(),
            recommendation: None,
            depends_on: Vec::new(),
            status: CardStatus::Open,
            thread: Vec::new(),
            answer: None,
            updated: false,
            durable: false,
            explore: None,
            resolution: None,
        }
    }
}

/// A room's Prototype, as folded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct Prototype {
    /// The question it answers.
    pub question: MdText,
    /// The prototype skill's Logic or UI branch.
    pub branch: PrototypeBranch,
    /// The one self-contained file.
    pub file: AbsPath,
    /// Bumped on each revision; the Board reloads on a bump.
    pub version: PrototypeVersion,
    /// The `at` of the write that set this version (never patched).
    pub version_at: EpochMs,
    /// The note for this version.
    pub note: MdBody,
    /// Append-only Prototype feedback.
    pub feedback: Vec<ThreadEntry>,
    /// At resolution: the throwaway branch holding the file.
    pub capture_branch: Option<Line>,
}

/// How a resolved room resolved: its ADR, or terms only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum RoomResolution {
    /// The ADR it wrote.
    Adr {
        /// The ADR file.
        path: AbsPath,
    },
    /// No ADR, terms only.
    TermsOnly,
}

// ---------------------------------------------------------------------------
// The folded Record

/// A room Record, folded from its journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RoomRecord {
    /// `decision:NN`: the room is keyed by it.
    pub ticket: TicketId,
    /// The room's name: an [`AgentName`] on a new `create` (its `check()`),
    /// any text matt-board took on a Legacy one.
    pub name: RoomName,
    /// Grilling or prototype.
    pub kind: RoomKind,
    /// What the room decides; `null` before one is set.
    #[serde(rename = "type")]
    pub room_type: Option<RoomType>,
    /// Waiting, working or resolved.
    pub status: RoomStatus,
    /// When status last changed (the write's `at`).
    pub since: EpochMs,
    /// The last Send number the room handled; 0 for none.
    pub handled: u32,
    /// The room's thread, as `create` stamped it; `null` on a Legacy room.
    pub address: Option<RecordAddress>,
    /// The room's provider and model; `null` on a Legacy room.
    pub agent: Option<AgentModel>,
    /// The room's RESOLVED file.
    pub resolved_path: AbsPath,
    /// At resolution: the ADR path, or terms only.
    pub resolution: Option<RoomResolution>,
    /// The Cards, in the order first written.
    pub cards: Vec<Card>,
    /// A prototype room's Prototype.
    pub prototype: Option<Prototype>,
}

/// The most Cards one Record holds.
pub const MAX_CARDS: usize = 200;
/// The most options one Card holds.
pub const MAX_OPTIONS: usize = 26;
/// The most Cards one Card depends on.
pub const MAX_DEPENDS_ON: usize = 50;
/// The most rows one explore table holds.
pub const MAX_EXPLORE_ROWS: usize = 26;

impl RoomRecord {
    /// The rules the whole merged Record keeps, checked before a patch is
    /// appended: the first broken one, as one line.
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.cards.len() > MAX_CARDS {
            return Err(WriteRefused::invalid(
                "cards",
                format!("a room holds at most {MAX_CARDS} Cards"),
            ));
        }
        let mut ids = BTreeSet::new();
        for card in &self.cards {
            if !ids.insert(card.id.as_str()) {
                return Err(WriteRefused::invalid(
                    "cards",
                    format!("Card {} twice", card.id),
                ));
            }
        }
        for card in &self.cards {
            check_card(card, &ids)?;
        }
        match (self.status, &self.resolution) {
            (RoomStatus::Resolved, None) => {
                return Err(WriteRefused::invalid(
                    "resolution",
                    "a resolved room names its ADR or terms only",
                ));
            }
            (RoomStatus::Waiting | RoomStatus::Working, Some(_)) => {
                return Err(WriteRefused::invalid(
                    "resolution",
                    "only a resolved room has a resolution",
                ));
            }
            _ => {}
        }
        if self.kind == RoomKind::Grilling && self.prototype.is_some() {
            return Err(WriteRefused::invalid(
                "prototype",
                "only a prototype room has a Prototype",
            ));
        }
        Ok(())
    }
}

fn check_card(card: &Card, ids: &BTreeSet<&str>) -> Result<(), WriteRefused> {
    let at = |what: &str| format!("Card {}: {what}", card.id);
    if card.options.len() > MAX_OPTIONS {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!("at most {MAX_OPTIONS} options")),
        ));
    }
    if card.depends_on.len() > MAX_DEPENDS_ON {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!("depends on at most {MAX_DEPENDS_ON} Cards")),
        ));
    }
    if let Some(missing) = card.depends_on.iter().find(|d| !ids.contains(d.as_str())) {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!("no Card {missing}")),
        ));
    }
    let letters: BTreeSet<&str> = card.options.iter().map(|o| o.letter.as_str()).collect();
    if letters.len() != card.options.len() {
        return Err(WriteRefused::invalid(
            "cards",
            at("an option letter is used once"),
        ));
    }
    if let Some(option) = card.recommendation.as_ref().and_then(|r| r.option.as_ref())
        && !letters.contains(option.as_str())
    {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!("its recommendation names no option {option}")),
        ));
    }
    if let Some(RecordedAnswer {
        choice: AnswerChoice::Option { option },
        ..
    }) = &card.answer
        && !letters.contains(option.as_str())
    {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!("its answer names no option {option}")),
        ));
    }
    if let Some(explore) = &card.explore
        && (explore.rows.is_empty() || explore.rows.len() > MAX_EXPLORE_ROWS)
    {
        return Err(WriteRefused::invalid(
            "cards",
            at(&format!(
                "an explore table has 1 to {MAX_EXPLORE_ROWS} rows"
            )),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The patch, as a room writes it (stdin or --file): no field outside the
// schema, and no time anywhere.

/// One Card in a patch, keyed by id. A new id adds a Card (it needs `round`
/// and `title`); a known id merges the fields given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CardPatch {
    /// The Card's id.
    pub id: CardId,
    /// The Round it is asked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<RoundNumber>,
    /// Its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<MdText>,
    /// Its body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<MdBody>,
    /// Lettered options; replaces the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<CardOption>>,
    /// The recommendation; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub recommendation: Patched<Recommendation>,
    /// Ids of Cards this one depends on; replaces the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depends_on: Option<Vec<CardId>>,
    /// Open, answered, deferred or reopened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<CardStatus>,
    /// Appended to the thread, at most 100 entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<Vec<ThreadEntryInput>>,
    /// The recorded answer; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub answer: Patched<RecordedAnswer>,
    /// The recommendation changed since Bernardo last looked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<bool>,
    /// ADR-worthy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durable: Option<bool>,
    /// The explore table; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub explore: Patched<ExploreInput>,
    /// The Resolution card's fields; `null` deletes them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub resolution: Patched<ResolutionCardFields>,
}

/// The Prototype in a patch. A new Prototype needs `question`, `branch`,
/// `file` and `version`; `versionAt` is stamped.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrototypePatch {
    /// The question it answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<MdText>,
    /// The prototype skill's Logic or UI branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<PrototypeBranch>,
    /// The one self-contained file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<AbsPath>,
    /// Bumped on each revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<PrototypeVersion>,
    /// The note for this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<MdBody>,
    /// Appended to the feedback, at most 100 entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<Vec<ThreadEntryInput>>,
    /// At resolution: the throwaway branch holding the file; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub capture_branch: Patched<Line>,
}

/// A room's patch.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoomPatch {
    /// Waiting, working or resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<RoomStatus>,
    /// The last Send number the room handled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handled: Option<u32>,
    /// At resolution: the ADR path, or terms only; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub resolution: Patched<RoomResolution>,
    /// Cards keyed by id, at most 200 per patch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<CardPatch>>,
    /// The Prototype; `null` deletes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub prototype: Patched<PrototypePatch>,
}

/// The most entries one patch appends to one thread or to the feedback.
pub const MAX_PATCH_ENTRIES: usize = 100;

impl RoomPatch {
    /// The rules a patch keeps alone, before it is merged.
    pub fn check(&self) -> Result<(), WriteRefused> {
        let cards = self.cards.as_deref().unwrap_or_default();
        if cards.len() > MAX_CARDS {
            return Err(WriteRefused::invalid(
                "cards",
                format!("a patch carries at most {MAX_CARDS} Cards"),
            ));
        }
        let long_thread = cards
            .iter()
            .filter_map(|c| c.thread.as_ref())
            .any(|t| t.len() > MAX_PATCH_ENTRIES);
        let long_feedback = self
            .prototype
            .as_ref()
            .and_then(|p| p.as_ref())
            .and_then(|p| p.feedback.as_ref())
            .is_some_and(|f| f.len() > MAX_PATCH_ENTRIES);
        if long_thread || long_feedback {
            return Err(WriteRefused::invalid(
                "thread",
                format!("a patch appends at most {MAX_PATCH_ENTRIES} entries"),
            ));
        }
        let loose_option = cards
            .iter()
            .filter_map(|c| c.explore.as_ref().and_then(|e| e.as_ref()))
            .flat_map(|e| &e.rows)
            .any(|row| Line::try_from(row.option.as_str()).is_err());
        if loose_option {
            return Err(WriteRefused::invalid(
                "explore",
                "an Explore row's option is one line",
            ));
        }
        Ok(())
    }
}

/// The patch rules, as the docs print them.
pub const PATCH_RULES: [&str; 6] = [
    "null deletes a key",
    "top-level keys merge one level deep; a key you leave out is unchanged",
    "cards are keyed by id: a new id adds a Card (id, round and title; every other field has a default), a known id merges the fields you give",
    "thread and Prototype feedback entries are appended, never replaced",
    "never pass a time (at, since): the command stamps every write",
    "the whole merged Record must validate, or the write is refused with one line and the journal is unchanged",
];

// ---------------------------------------------------------------------------
// Ops, as journalled

/// `room create`: the room's first act.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RoomCreateOp {
    /// The room's thread, stamped from its environment. Absent only on a
    /// Legacy line (a matt-board journal read through the upgraders).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<RecordAddress>,
    /// The room's provider and model. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentModel>,
    /// `decision:NN`, the room's own ticket.
    pub ticket: TicketId,
    /// The room's name: an [`AgentName`] on a new `create` (its `check()`),
    /// any text matt-board took on a Legacy one.
    pub name: RoomName,
    /// Grilling or prototype.
    pub kind: RoomKind,
    /// What the room decides; absent on a re-spawn that keeps its type.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub room_type: Option<RoomType>,
    /// The room's RESOLVED file.
    pub resolved_path: AbsPath,
}

/// `room patch`: a patch to the room's Record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoomPatchOp {
    /// The writer's thread, stamped; the Record keeps the address `create`
    /// stamped. Absent only on a Legacy line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<RecordAddress>,
    /// The patch.
    pub patch: RoomPatch,
}

/// A room Record op.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "verb", rename_all = "kebab-case")]
pub enum RoomOp {
    /// The room's first act: create its Record.
    Create(RoomCreateOp),
    /// Apply a patch to the Record.
    Patch(RoomPatchOp),
}

/// One room Record journal line.
pub type RoomWrite = Write<RoomOp>;

impl RoomCreateOp {
    /// The rules a new `create` keeps alone (OP-3).
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.ticket.kind() != TicketKind::Decision {
            return Err(WriteRefused::invalid(
                "ticket",
                "a room's ticket is a decision ticket",
            ));
        }
        if AgentName::try_from(self.name.as_str()).is_err() {
            return Err(WriteRefused::invalid(
                "name",
                "a room's name is letters, digits and '-', at most 64",
            ));
        }
        let Some(address) = &self.address else {
            return Err(WriteRefused::invalid("address", "run it from a T3 thread"));
        };
        address.check()?;
        if self.agent.is_none() {
            return Err(WriteRefused::invalid(
                "agent",
                "a room records its provider and model",
            ));
        }
        Ok(())
    }
}

impl RoomOp {
    /// The rules a new write of the op keeps alone (OP-3).
    pub fn check(&self) -> Result<(), WriteRefused> {
        match self {
            Self::Create(op) => op.check(),
            Self::Patch(op) => op.check(),
        }
    }
}

impl RoomPatchOp {
    /// A new `patch` carries its thread, and the patch keeps its own rules.
    pub fn check(&self) -> Result<(), WriteRefused> {
        let Some(address) = &self.address else {
            return Err(WriteRefused::invalid("address", "run it from a T3 thread"));
        };
        address.check()?;
        self.patch.check()
    }
}

/// The rules a new room write keeps alone: only its room writes it, a
/// `create` names the room's own ticket, and the op's own [`RoomOp::check`].
pub fn check_room_write(write: &RoomWrite) -> Result<(), WriteRefused> {
    let WriterRole::Room(room) = write.writer.role() else {
        return Err(WriteRefused::NotTheRoom);
    };
    if let RoomOp::Create(op) = &write.op
        && room.parse::<u32>().ok() != Some(op.ticket.number())
    {
        return Err(WriteRefused::invalid(
            "ticket",
            "a room's ticket is its own number",
        ));
    }
    write.op.check()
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

    const ADDRESS: &str =
        r#"{ "harness": "claude-t3", "threadId": "1e45c16f-e91a-4803-8455-21ee850e71f4" }"#;

    fn address() -> Value {
        serde_json::from_str(ADDRESS).unwrap()
    }

    fn line(writer: &str, op: Value) -> Value {
        json!({ "v": 2, "at": 1_797_000_000_000_u64, "effort": "agent-flow-2026-12-12", "writer": writer, "op": op })
    }

    fn every_op() -> Vec<Value> {
        vec![
            json!({ "verb": "create", "address": address(), "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": "decision:09", "name": "Tech-09-How-the-daemon-sees", "kind": "grilling", "type": "technical",
                "resolvedPath": "/home/u/agent-flow/.scratch/x/RESOLVED-09.md" }),
            json!({ "verb": "patch", "address": address(), "patch": {
                "status": "waiting", "handled": 2,
                "cards": [
                    { "id": "9.1", "round": 1, "title": "Where liveness comes from", "body": "Two ways.",
                      "options": [{ "letter": "A", "text": "T3" }, { "letter": "B", "text": "the Mod" }],
                      "recommendation": { "option": "A", "text": "T3", "why": "the Mod retires" },
                      "dependsOn": [], "thread": [{ "who": "agent", "text": "Asked." }], "durable": true,
                      "explore": { "rows": [{ "option": "T3", "pros": "one path", "cons": "" }] } },
                    { "id": "9.2", "answer": { "choice": { "kind": "option", "option": "A" }, "via": { "kind": "conversation" } },
                      "recommendation": null, "status": "answered" }],
                "prototype": { "question": "Does it read?", "branch": "UI", "file": "/p/ROOM-09.html", "version": 2,
                    "note": "v2", "feedback": [{ "who": "user", "text": "ok" }], "captureBranch": null } } }),
            json!({ "verb": "patch", "address": address(), "patch": { "status": "resolved",
                "resolution": { "kind": "adr", "path": "/home/u/agent-flow/docs/adr/0030-x.md" }, "prototype": null } }),
        ]
    }

    /// Every room op parses, passes its check, and writes back the same JSON.
    #[test]
    fn every_room_op_parses_validates_and_round_trips() {
        for op in every_op() {
            let value = line("room:09", op);
            let write: RoomWrite = serde_json::from_value(value.clone()).unwrap();
            check_room_write(&write).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&write).unwrap(), value);
        }
    }

    /// An unknown field anywhere in a room op is refused with one line.
    #[test]
    fn an_unknown_field_in_a_room_op_is_refused_with_one_line() {
        let mut cases = Vec::new();
        for op in every_op() {
            let mut top = op.clone();
            top["bogus"] = json!(1);
            cases.push(top);
        }
        let mut in_card = every_op()[1].clone();
        in_card["patch"]["cards"][0]["at"] = json!(1);
        cases.push(in_card);
        let mut in_patch = every_op()[1].clone();
        in_patch["patch"]["since"] = json!(1);
        cases.push(in_patch);
        let mut in_address = every_op()[0].clone();
        in_address["address"]["profileDir"] = json!("/home/u/.claude");
        cases.push(in_address);
        for op in cases {
            let err = serde_json::from_value::<RoomWrite>(line("room:09", op.clone()))
                .unwrap_err()
                .to_string();
            assert!(err.contains("unknown field"), "{op}: {err}");
            assert_eq!(err.lines().count(), 1, "{err}");
        }
    }

    /// A patch tells a field left out (unchanged) from one set to null (deleted).
    #[test]
    fn a_patch_tells_absent_from_null() {
        let patch: RoomPatch = serde_json::from_value(
            json!({ "prototype": null, "cards": [{ "id": "1", "recommendation": null }] }),
        )
        .unwrap();
        assert_eq!(patch.prototype, Some(None));
        assert_eq!(patch.resolution, None);
        let card = &patch.cards.as_ref().unwrap()[0];
        assert_eq!(card.recommendation, Some(None));
        assert_eq!(card.answer, None);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "prototype": null, "cards": [{ "id": "1", "recommendation": null }] })
        );
    }

    /// The writer is the room itself, and a `create` names its own ticket.
    #[test]
    fn only_its_room_writes_a_room_record() {
        let create = every_op()[0].clone();
        let table = [
            ("main", Some("a room Record is written only by its room")),
            ("orch:G", Some("a room Record is written only by its room")),
            ("room:08", Some("ticket: a room's ticket is its own number")),
            ("room:09", None),
        ];
        for (writer, refusal) in table {
            let write: RoomWrite = serde_json::from_value(line(writer, create.clone())).unwrap();
            let got = check_room_write(&write).err().map(|e| e.to_string());
            assert_eq!(got.as_deref(), refusal, "{writer}");
        }
    }

    /// A new create or patch carries its thread (a Claude session id only on
    /// Claude) and the room's model; a create names a decision ticket and an
    /// agent name; an Explore option is one line.
    #[test]
    fn a_new_room_write_carries_its_address() {
        let mut no_address = every_op()[0].clone();
        no_address.as_object_mut().unwrap().remove("address");
        let mut no_agent = every_op()[0].clone();
        no_agent.as_object_mut().unwrap().remove("agent");
        let mut build = every_op()[0].clone();
        build["ticket"] = json!("build:09");
        let mut patch = every_op()[2].clone();
        patch.as_object_mut().unwrap().remove("address");
        let codex =
            json!({ "harness": "codex-t3", "threadId": "t-1", "claudeSessionId": "424b30e6-fd2a" });
        let mut codex_create = every_op()[0].clone();
        codex_create["address"] = codex.clone();
        let mut codex_patch = every_op()[2].clone();
        codex_patch["address"] = codex;
        let mut loose_name = every_op()[0].clone();
        loose_name["name"] = json!("Tech 09 (a name matt-board took)");
        let mut loose_option = every_op()[1].clone();
        loose_option["patch"]["cards"][0]["explore"]["rows"][0]["option"] = json!("T3\nor the Mod");
        let table = [
            (no_address, "address: run it from a T3 thread"),
            (no_agent, "agent: a room records its provider and model"),
            (build, "ticket: a room's ticket is a decision ticket"),
            (patch, "address: run it from a T3 thread"),
            (
                codex_create,
                "claudeSessionId: a codex-t3 thread carries no Claude session id",
            ),
            (
                codex_patch,
                "claudeSessionId: a codex-t3 thread carries no Claude session id",
            ),
            (
                loose_name,
                "name: a room's name is letters, digits and '-', at most 64",
            ),
            (loose_option, "explore: an Explore row's option is one line"),
        ];
        for (op, expected) in table {
            let parsed: RoomOp = serde_json::from_value(op).unwrap();
            assert_eq!(parsed.check().unwrap_err().to_string(), expected);
        }
    }

    fn record() -> RoomRecord {
        serde_json::from_value(json!({
            "ticket": "decision:09", "name": "Tech-09", "kind": "prototype", "type": "technical", "status": "working",
            "since": 1, "handled": 0, "address": address(), "agent": { "provider": "openai", "model": "gpt-6.2-sol" },
            "resolvedPath": "/r/RESOLVED-09.md", "resolution": null, "prototype": null,
            "cards": [
                { "id": "1", "round": 1, "title": "t", "body": "", "options": [{ "letter": "A", "text": "a" }],
                  "recommendation": { "option": "A", "text": "a", "why": "w" }, "dependsOn": [], "status": "open",
                  "thread": [], "answer": null, "updated": false, "durable": false, "explore": null, "resolution": null },
                { "id": "2", "round": 1, "title": "t", "body": "", "options": [], "recommendation": null,
                  "dependsOn": ["1"], "status": "open", "thread": [], "answer": null, "updated": false,
                  "durable": false, "explore": null, "resolution": null }]
        }))
        .unwrap()
    }

    /// The merged Record keeps its rules, each refused with one line.
    #[test]
    fn the_merged_record_keeps_its_rules() {
        assert_eq!(record().check(), Ok(()));
        type Break = fn(&mut RoomRecord);
        let table: [(Break, &str); 8] = [
            (
                |r| r.cards[1].id = r.cards[0].id.clone(),
                "cards: Card 1 twice",
            ),
            (
                |r| r.cards[1].depends_on = vec![CardId::try_from("9").unwrap()],
                "cards: Card 2: no Card 9",
            ),
            (
                |r| {
                    let o = r.cards[0].options[0].clone();
                    r.cards[0].options.push(o);
                },
                "cards: Card 1: an option letter is used once",
            ),
            (
                |r| {
                    r.cards[0].recommendation.as_mut().unwrap().option =
                        Some(OptionLetter::try_from("B").unwrap())
                },
                "cards: Card 1: its recommendation names no option B",
            ),
            (
                |r| {
                    r.cards[0].answer = Some(RecordedAnswer {
                        choice: AnswerChoice::Option {
                            option: OptionLetter::try_from("C").unwrap(),
                        },
                        via: AnswerVia::Conversation,
                    })
                },
                "cards: Card 1: its answer names no option C",
            ),
            (
                |r| r.status = RoomStatus::Resolved,
                "resolution: a resolved room names its ADR or terms only",
            ),
            (
                |r| r.resolution = Some(RoomResolution::TermsOnly),
                "resolution: only a resolved room has a resolution",
            ),
            (
                |r| {
                    r.kind = RoomKind::Grilling;
                    r.prototype = Some(Prototype {
                        question: MdText::try_from("q").unwrap(),
                        branch: PrototypeBranch::Logic,
                        file: AbsPath::try_from("/p.html").unwrap(),
                        version: PrototypeVersion::try_from(1).unwrap(),
                        version_at: EpochMs(1),
                        note: MdBody::default(),
                        feedback: Vec::new(),
                        capture_branch: None,
                    });
                },
                "prototype: only a prototype room has a Prototype",
            ),
        ];
        for (break_it, expected) in table {
            let mut r = record();
            break_it(&mut r);
            assert_eq!(r.check().unwrap_err().to_string(), expected);
        }
        let new = Card::new(
            CardId::try_from("3").unwrap(),
            RoundNumber::try_from(2).unwrap(),
            MdText::try_from("t").unwrap(),
        );
        assert_eq!(
            (new.status, new.body.as_str(), new.options.len()),
            (CardStatus::Open, "", 0)
        );
    }
}
