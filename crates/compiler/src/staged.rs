//! A room's staged items against its Cards, its Send status and the Send
//! gate (ADR 0003; spec "The Send pipeline"), as pure functions:
//!
//! - **"Card changed since you staged this"** ([`changed_items`]): each
//!   staged item keeps a snapshot of its Card as staged ([`card_snapshot`]);
//!   an item whose Card has since changed is flagged with the fields that
//!   changed and the Card as staged (its trees), until it is kept (staged
//!   again against the Card now) or dropped. A Card the Record no longer
//!   holds changed in every field.
//! - **The Send status** ([`send_status`]): the Send log read as the room
//!   view shows it. A number logged twice counts once, at its first line. A
//!   Send N is *outstanding* while N is above the Record's handled mark, and
//!   *queued* while it is outstanding with no `delivered` line: handling
//!   takes precedence over delivery.
//! - **The Send gate**, in one place ([`room_gate`]): the room view's `open`
//!   flag (the Send button) and the `send` route's refusal both come from it,
//!   so they never disagree. In order: not a Legacy effort; a readable
//!   Record; not read-only (resolved, on a `dropped` ticket, in a Finished
//!   effort); no earlier Send queued (one Send in flight); then the Record
//!   says waiting with every earlier Send handled, or says working while its
//!   thread is idle (live only) or for [`SEND_UNLOCK`] already, so a room
//!   that forgets to acknowledge cannot lock Bernardo out.
//! - **A Send** ([`send_gate`]), beyond the room's gate: the staged texts
//!   pass the credential matcher ([`find_credential`]); the number Bernardo
//!   expects is the next free one; the staged revision he sees is the one
//!   stored, so he sends exactly what he sees; no staged item is flagged
//!   changed; something is staged; and the set stands against the Record
//!   ([`invalid_staged`]), since a stored set may not have come through
//!   staging. It gives the Send's actions ([`staged_actions`]).
//! - **Staging** ([`stage_check`]): the credential matcher, the read-only
//!   rooms, a readable Record and [`invalid_staged`]. The base revision is
//!   checked where the set is stored, under its lock (`store::staged`).
//!
//! Every refusal is one line with its code ([`SendRefused`]). Bernardo's own
//! text is plain text by rule: it is never parsed, and no refusal quotes it.
//!
//! Ported from matt-board's `server/src/compiler/staged.ts`,
//! `server/src/compiler/sends.ts`, `server/src/send/gate.ts` and
//! `schema/src/credential.ts`. The idle unlock (matt-board's, ADR 0008) now
//! reads the room's T3 thread, and ADR 0003's 5-minute unlock is back beside
//! it (spec "The Send pipeline").
//!
//! Contains code from grill-with-ui (https://github.com/jasonku09/grill-with-ui,
//! commit daafa1e), under this notice:
//!
//! MIT License
//!
//! Copyright (c) 2026 Jason Ku
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::logs::{SendAction, SendLogLine};
use agent_flow_schema::model::{
    CardSnapshot, CardView, ChangedItem, ChangedWas, MdOption, MdRecommendation, ReadOnlyReason,
    RoomSendStatus, RoomStatusView, RoomView, SendState, SnapshotField, StagedItemKind,
    StagedItems,
};
use agent_flow_schema::room_record::{AnswerChoice, Card, RoomRecord};
use agent_flow_schema::routes::{ErrorCode, SendRequest};
use agent_flow_schema::vocab::{CardId, EpochMs, RefusalKind, RoomKind, RoomStatus, SendNumber};
use agent_flow_schema::words::read_only_word;

use strum::VariantArray as _;

use crate::markdown::{LinkContext, parse};

/// The Send unlock (ADR 0003; a named default): a room whose Record has said
/// working this long takes a Send again, so a room that forgets to
/// acknowledge cannot lock Bernardo out.
pub const SEND_UNLOCK: Duration = Duration::from_secs(5 * 60);

/// The most thread replies staged on one Card.
pub const MAX_REPLIES: usize = 100;
/// The most Prototype feedback entries staged.
pub const MAX_PROTO: usize = 100;
/// The most Cards one Wrap up covers.
pub const MAX_WRAP: usize = 200;
/// The most actions one Send carries.
pub const MAX_ACTIONS: usize = 500;

// ---------------------------------------------------------------------------
// Refusals

/// Why a staging write or a Send is refused (RS-5): one line each, quoting
/// none of Bernardo's text, with its code ([`SendRefused::code`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendRefused {
    /// A staged text looks like a credential (ADR 0005).
    #[error(
        "this looks like a credential (it starts like {prefix}): a room's Send never carries a secret; give it in a terminal"
    )]
    Credential {
        /// The prefix it starts like.
        prefix: &'static str,
    },
    /// A Legacy effort is read-only for good (ADR 0032).
    #[error("the effort is a Legacy effort, read-only for good: its rooms take no Send")]
    Legacy,
    /// The room has no Record that folds.
    #[error("the room has no readable Record")]
    NoRecord,
    /// The room's Cards are read-only.
    #[error("the room is read-only: {}", read_only_word(*reason))]
    ReadOnly {
        /// Why.
        reason: ReadOnlyReason,
    },
    /// An earlier Send is logged and not delivered (one Send in flight).
    #[error("Send #{queued} is still queued: the room has not handled it, so Send #{next} waits")]
    Queued {
        /// The queued Send.
        queued: SendNumber,
        /// The next free number.
        next: SendNumber,
    },
    /// The Record says waiting with an earlier Send not handled.
    #[error("the room has not handled Send #{n} yet")]
    Unhandled {
        /// The lowest Send not handled.
        n: SendNumber,
    },
    /// The Record says working, its thread is not idle, and the unlock has
    /// not come.
    #[error(
        "the room is working: Send unlocks when its Record says waiting, its thread is idle, or after {} minutes of working",
        SEND_UNLOCK.as_secs() / 60
    )]
    Working,
    /// The number Bernardo expects is not the next free one.
    #[error("the next Send is #{next}, not #{expected}: reload the room")]
    Expected {
        /// The next free number.
        next: SendNumber,
        /// The number expected.
        expected: SendNumber,
    },
    /// The staged revision Bernardo sees is not the one stored.
    #[error("the staged items changed (revision {stored}, not {seen}): reload the room")]
    StaleRevision {
        /// The revision stored.
        stored: u32,
        /// The revision he sees.
        seen: u32,
    },
    /// Staged items whose Card changed since they were staged.
    #[error("{}", changed_line(*count))]
    Changed {
        /// How many.
        count: usize,
    },
    /// Nothing is staged.
    #[error("nothing is staged")]
    Nothing,
    /// The staged set breaks a rule of the Record or of its own shape.
    #[error("{0}")]
    Invalid(String),
    /// The room's Record names no thread to send to.
    #[error("the room's Record names no thread to send to")]
    NoThread,
}

impl SendRefused {
    /// The refusal's code, as the route answers it.
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::Credential { .. } => ErrorCode::Credential,
            Self::Legacy => ErrorCode::Legacy,
            Self::ReadOnly { .. } => ErrorCode::ReadOnly,
            Self::NoRecord
            | Self::Queued { .. }
            | Self::Unhandled { .. }
            | Self::Working
            | Self::Expected { .. }
            | Self::Nothing
            | Self::NoThread => ErrorCode::SendGate,
            Self::StaleRevision { .. } => ErrorCode::StaleRevision,
            Self::Changed { .. } => ErrorCode::ChangedItem,
            Self::Invalid(_) => ErrorCode::Invalid,
        }
    }

    /// The refusal's kind, from which the API picks its status (API-5).
    pub const fn kind(&self) -> RefusalKind {
        self.code().kind()
    }
}

/// The changed-items refusal's line.
fn changed_line(count: usize) -> String {
    if count == 1 {
        "1 staged item's Card changed since staged: keep or drop it".to_owned()
    } else {
        format!("{count} staged items' Cards changed since staged: keep or drop them")
    }
}

// ---------------------------------------------------------------------------
// The credential matcher (ADR 0005)

/// The prefixes, as ADR 0005 lists them.
pub const CREDENTIAL_PREFIXES: [&str; 7] = [
    "sk-",
    "ghp_",
    "github_pat_",
    "AKIA",
    "xox",
    "glpat-",
    PEM_PREFIX,
];

/// A PEM key header, `-----BEGIN <words> KEY`, as the matcher names it.
const PEM_PREFIX: &str = "-----BEGIN … KEY";

/// The word prefixes, longest first where one starts another.
const WORD_PREFIXES: [&str; 6] = ["github_pat_", "sk-", "ghp_", "AKIA", "xox", "glpat-"];

/// The earliest credential-looking match in `text`: its prefix. Prefixes
/// only, never entropy, so a commit SHA passes; each prefix counts only at
/// the start of a word (after anything but a letter, digit or `_`), so
/// `task-list` or `risk-based` never trip it. The PEM header must end its
/// words in `KEY` (a certificate header is no key). Pure.
pub fn find_credential(text: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    let mut keep = |at: usize, prefix: &'static str| {
        if best.is_none_or(|(earliest, _)| at < earliest) {
            best = Some((at, prefix));
        }
    };
    for prefix in WORD_PREFIXES {
        if let Some(at) = text
            .match_indices(prefix)
            .map(|(at, _)| at)
            .find(|at| word_start(text, *at))
        {
            keep(at, prefix);
        }
    }
    if let Some(at) = text
        .match_indices("-----BEGIN ")
        .map(|(at, _)| at)
        .find(|at| pem_key(&text[at + "-----BEGIN ".len()..]))
    {
        keep(at, PEM_PREFIX);
    }
    best.map(|(_, prefix)| prefix)
}

/// The first credential-looking match across `texts`.
pub fn credential_in<'a>(texts: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    texts.into_iter().find_map(find_credential)
}

/// Whether `at` starts a word of `text`.
fn word_start(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
}

/// Whether `rest` (after `-----BEGIN `) is `(<WORD> )*KEY` not followed by
/// a letter or digit, each word upper-case letters and digits.
fn pem_key(rest: &str) -> bool {
    let mut rest = rest;
    loop {
        let len = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit()))
            .unwrap_or(rest.len());
        if len == 0 {
            return false;
        }
        let (word, after) = rest.split_at(len);
        if word == "KEY" {
            return true;
        }
        match after.strip_prefix(' ') {
            Some(next) => rest = next,
            None => return false,
        }
    }
}

/// Every text the staged set carries: text answers, thread replies,
/// Prototype feedback.
pub fn staged_texts(items: &StagedItems) -> Vec<&str> {
    let mut out = Vec::new();
    for staged in items.cards.values() {
        if let Some(answer) = &staged.answer
            && let AnswerChoice::Text { text } = &answer.choice
        {
            out.push(text.as_str());
        }
        out.extend(staged.replies.iter().map(|r| r.text.as_str()));
    }
    out.extend(items.proto.iter().map(|t| t.as_str()));
    out
}

// ---------------------------------------------------------------------------
// Snapshots and changed items

/// A Card as an item is staged against it: what "Card changed since you
/// staged this" compares. Pure.
pub fn card_snapshot(card: &Card) -> CardSnapshot {
    CardSnapshot {
        round: card.round,
        title: card.title.clone(),
        body: card.body.clone(),
        options: card.options.clone(),
        recommendation: card.recommendation.clone(),
        status: card.status,
        resolution: card.resolution.clone(),
    }
}

/// The fields of `card` that differ from `snapshot`, in [`SnapshotField`]'s
/// order. Pure.
pub fn changed_fields(snapshot: &CardSnapshot, card: &Card) -> Vec<SnapshotField> {
    let now = card_snapshot(card);
    let checks = [
        (SnapshotField::Round, snapshot.round != now.round),
        (SnapshotField::Title, snapshot.title != now.title),
        (SnapshotField::Body, snapshot.body != now.body),
        (SnapshotField::Options, snapshot.options != now.options),
        (
            SnapshotField::Recommendation,
            snapshot.recommendation != now.recommendation,
        ),
        (SnapshotField::Status, snapshot.status != now.status),
        (
            SnapshotField::Resolution,
            snapshot.resolution != now.resolution,
        ),
    ];
    checks
        .into_iter()
        .filter_map(|(field, changed)| changed.then_some(field))
        .collect()
}

/// The staged Card ids in `order` (the Record's Card order), then any it
/// does not hold, sorted.
fn staged_order<'a>(ids: impl IntoIterator<Item = &'a CardId>, order: &[&CardId]) -> Vec<CardId> {
    let position: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let mut ids: Vec<&CardId> = ids.into_iter().collect();
    ids.sort_by(|a, b| {
        let x = position.get(a.as_str()).copied().unwrap_or(usize::MAX);
        let y = position.get(b.as_str()).copied().unwrap_or(usize::MAX);
        x.cmp(&y).then_with(|| a.as_str().cmp(b.as_str()))
    });
    ids.into_iter().cloned().collect()
}

/// One staged item: its Card, which item, a reply's index, and the Card as
/// staged.
struct Item<'a> {
    card: CardId,
    item: StagedItemKind,
    index: Option<u32>,
    snapshot: &'a CardSnapshot,
}

/// Every staged item with its snapshot, in the order a Send carries them:
/// per Card (in `order`) its answer, thread replies, defer, reopen and
/// explore; then each Card the Wrap up takes.
fn items_of<'a>(items: &'a StagedItems, order: &[&CardId]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for id in staged_order(items.cards.keys(), order) {
        let Some(staged) = items.cards.get(&id) else {
            continue;
        };
        let mut push = |item, index, snapshot| {
            out.push(Item {
                card: id.clone(),
                item,
                index,
                snapshot,
            });
        };
        if let Some(answer) = &staged.answer {
            push(StagedItemKind::Answer, None, &answer.snapshot);
        }
        for (i, reply) in staged.replies.iter().enumerate() {
            push(
                StagedItemKind::Reply,
                Some(u32::try_from(i).unwrap_or(u32::MAX)),
                &reply.snapshot,
            );
        }
        if let Some(defer) = &staged.defer {
            push(StagedItemKind::Defer, None, &defer.snapshot);
        }
        if let Some(reopen) = &staged.reopen {
            push(StagedItemKind::Reopen, None, &reopen.snapshot);
        }
        if let Some(explore) = &staged.explore {
            push(StagedItemKind::Explore, None, &explore.snapshot);
        }
    }
    if let Some(wrap) = &items.wrap {
        for id in staged_order(wrap.cards.keys(), order) {
            if let Some(snapshot) = wrap.cards.get(&id) {
                out.push(Item {
                    card: id,
                    item: StagedItemKind::Wrap,
                    index: None,
                    snapshot,
                });
            }
        }
    }
    out
}

/// The staged items whose Card changed since they were staged, each with
/// the fields that changed and the Card as staged (its trees), in the order
/// a Send carries them. A Card the Record no longer holds changed in every
/// field. Pure.
pub fn changed_items(items: &StagedItems, cards: &[Card], links: &LinkContext) -> Vec<ChangedItem> {
    let order: Vec<&CardId> = cards.iter().map(|c| &c.id).collect();
    let by_id: BTreeMap<&str, &Card> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    items_of(items, &order)
        .into_iter()
        .filter_map(
            |Item {
                 card,
                 item,
                 index,
                 snapshot,
             }| {
                let fields = match by_id.get(card.as_str()) {
                    Some(now) => changed_fields(snapshot, now),
                    None => SnapshotField::VARIANTS.to_vec(),
                };
                (!fields.is_empty()).then(|| ChangedItem {
                    card,
                    item,
                    index,
                    fields,
                    was: was(snapshot, links),
                })
            },
        )
        .collect()
}

/// A snapshot's prose as trees.
fn was(snapshot: &CardSnapshot, links: &LinkContext) -> ChangedWas {
    ChangedWas {
        title: parse(snapshot.title.as_str(), links),
        body: parse(snapshot.body.as_str(), links),
        options: snapshot
            .options
            .iter()
            .map(|o| MdOption {
                letter: o.letter.clone(),
                text: parse(o.text.as_str(), links),
            })
            .collect(),
        recommendation: snapshot.recommendation.as_ref().map(|r| MdRecommendation {
            text: parse(r.text.as_str(), links),
            why: parse(r.why.as_str(), links),
        }),
    }
}

// ---------------------------------------------------------------------------
// The staged set against the Record

/// Why a staged set cannot stand against the room's Record, or `None`:
/// every item names a Card the Record holds (`held`, in its order); an
/// option answer is an option of the Card as staged; accepting needs the
/// recommendation it staged against, except on the Resolution card, where
/// accepting accepts the resolution itself; Wrap up covers 1 to
/// [`MAX_WRAP`] Cards, each with the recommendation it takes; Prototype
/// feedback needs a prototype room; and no list runs past its cap. Pure.
pub fn invalid_staged(items: &StagedItems, kind: RoomKind, held: &[&CardId]) -> Option<String> {
    let held: BTreeSet<&str> = held.iter().map(|id| id.as_str()).collect();
    let wrap = items.wrap.as_ref().map(|w| &w.cards);
    let named = items
        .cards
        .keys()
        .chain(wrap.into_iter().flat_map(BTreeMap::keys));
    for id in named {
        if !held.contains(id.as_str()) {
            return Some(format!("the room's Record holds no Card {id}"));
        }
    }
    for (id, staged) in &items.cards {
        if let Some(answer) = &staged.answer {
            match &answer.choice {
                AnswerChoice::Option { option }
                    if !answer.snapshot.options.iter().any(|o| &o.letter == option) =>
                {
                    return Some(format!("Card {id} offers no option {option}"));
                }
                AnswerChoice::Accept
                    if answer.snapshot.recommendation.is_none()
                        && answer.snapshot.resolution.is_none() =>
                {
                    return Some(format!("Card {id} has no recommendation to accept"));
                }
                _ => {}
            }
        }
        if staged.replies.len() > MAX_REPLIES {
            return Some(format!(
                "Card {id} has {} thread replies staged; at most {MAX_REPLIES}",
                staged.replies.len()
            ));
        }
    }
    if let Some(wrap) = wrap {
        if wrap.is_empty() {
            return Some("Wrap up covers no Card".to_owned());
        }
        if wrap.len() > MAX_WRAP {
            return Some(format!(
                "Wrap up covers {} Cards; at most {MAX_WRAP}",
                wrap.len()
            ));
        }
        if let Some(id) = wrap
            .iter()
            .find_map(|(id, s)| s.recommendation.is_none().then_some(id))
        {
            return Some(format!(
                "Wrap up cannot take a recommendation on Card {id}: it has none"
            ));
        }
    }
    if !items.proto.is_empty() && kind != RoomKind::Prototype {
        return Some("Prototype feedback needs a prototype room".to_owned());
    }
    if items.proto.len() > MAX_PROTO {
        return Some(format!(
            "{} Prototype feedback entries are staged; at most {MAX_PROTO}",
            items.proto.len()
        ));
    }
    None
}

/// The actions a Send of the staged set carries, in `order` (the Record's
/// Card order): per Card its answer, thread replies, defer, reopen and
/// explore; then Wrap up (the Cards it covers); then each Prototype
/// feedback. Pure.
pub fn staged_actions(items: &StagedItems, order: &[&CardId]) -> Vec<SendAction> {
    let mut out = Vec::new();
    for card in staged_order(items.cards.keys(), order) {
        let Some(staged) = items.cards.get(&card) else {
            continue;
        };
        if let Some(answer) = &staged.answer {
            out.push(SendAction::Answer {
                card: card.clone(),
                answer: answer.choice.clone(),
            });
        }
        out.extend(staged.replies.iter().map(|r| SendAction::Thread {
            card: card.clone(),
            text: r.text.clone(),
        }));
        if staged.defer.is_some() {
            out.push(SendAction::Defer { card: card.clone() });
        }
        if staged.reopen.is_some() {
            out.push(SendAction::Reopen { card: card.clone() });
        }
        if staged.explore.is_some() {
            out.push(SendAction::Explore { card: card.clone() });
        }
    }
    if let Some(wrap) = &items.wrap {
        let cards = staged_order(wrap.cards.keys(), order);
        if !cards.is_empty() {
            out.push(SendAction::WrapUp { cards });
        }
    }
    out.extend(
        items
            .proto
            .iter()
            .map(|text| SendAction::PrototypeFeedback { text: text.clone() }),
    );
    out
}

// ---------------------------------------------------------------------------
// The Send status and the gate

/// What a room's Send status is read from.
#[derive(Debug, Clone, Copy)]
pub struct SendInputs<'a> {
    /// The room's Send log, in order.
    pub log: &'a [SendLogLine],
    /// The room's Record now; `None` when its `create` is missing or broken.
    pub record: Option<&'a RoomRecord>,
    /// Why its Cards are read-only, if they are.
    pub read_only: Option<ReadOnlyReason>,
    /// Its thread is offline (live only): Sends queue.
    pub offline: bool,
    /// Its thread is idle though its Record says working (live only).
    pub idle: bool,
    /// The daemon's clock.
    pub now: EpochMs,
}

/// What the room's gate reads: the room's side of the Send gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateInputs {
    /// Why its Cards are read-only, if they are.
    pub read_only: Option<ReadOnlyReason>,
    /// Its Record's status, since when, and its handled mark; `None` when
    /// it has no Record that folds.
    pub record: Option<(RoomStatus, EpochMs, u32)>,
    /// The queued Send, if one is.
    pub queued: Option<SendNumber>,
    /// The lowest Send not handled, if one is.
    pub outstanding: Option<SendNumber>,
    /// The next free number.
    pub next: SendNumber,
    /// Its thread is idle though its Record says working (live only).
    pub idle: bool,
    /// The daemon's clock.
    pub now: EpochMs,
}

/// Whether the room takes a Send now, whatever is staged (see the module
/// doc): `Ok`, or why not. Pure.
pub fn room_gate(gate: &GateInputs) -> Result<(), SendRefused> {
    if gate.read_only == Some(ReadOnlyReason::Legacy) {
        return Err(SendRefused::Legacy);
    }
    let Some((status, since, _)) = gate.record else {
        return Err(SendRefused::NoRecord);
    };
    if let Some(reason) = gate.read_only {
        return Err(SendRefused::ReadOnly { reason });
    }
    if let Some(queued) = gate.queued {
        return Err(SendRefused::Queued {
            queued,
            next: gate.next,
        });
    }
    match status {
        RoomStatus::Waiting => match gate.outstanding {
            Some(n) => Err(SendRefused::Unhandled { n }),
            None => Ok(()),
        },
        RoomStatus::Working if gate.idle || gate.now >= unlocks_at(since) => Ok(()),
        RoomStatus::Working => Err(SendRefused::Working),
        RoomStatus::Resolved => Err(SendRefused::ReadOnly {
            reason: ReadOnlyReason::Resolved,
        }),
    }
}

/// When a room working since `since` takes a Send again ([`SEND_UNLOCK`]).
pub fn unlocks_at(since: EpochMs) -> EpochMs {
    let unlock = u64::try_from(SEND_UNLOCK.as_millis()).unwrap_or(u64::MAX);
    EpochMs(since.0.saturating_add(unlock))
}

/// The room's Send status. Pure; refused only when a Send number would
/// leave its range.
pub fn send_status(inputs: &SendInputs<'_>) -> Result<RoomSendStatus, InvalidValue> {
    let handled = inputs.record.map_or(0, |r| r.handled);
    let mut logged: BTreeMap<SendNumber, (EpochMs, &[SendAction])> = BTreeMap::new();
    let mut delivered: BTreeMap<SendNumber, EpochMs> = BTreeMap::new();
    for line in inputs.log {
        match line {
            SendLogLine::Send { n, at, actions, .. } => {
                logged.entry(*n).or_insert((*at, actions.as_slice()));
            }
            SendLogLine::Delivered { n, at, .. } => {
                delivered.entry(*n).or_insert(*at);
            }
        }
    }
    let last = logged.keys().next_back().map_or(0, |n| n.get());
    let next = SendNumber::try_from(last.checked_add(1).unwrap_or(0))?;
    let sends: Vec<SendState> = logged
        .iter()
        .map(|(n, (at, actions))| {
            let outstanding = n.get() > handled;
            let delivered = delivered.get(n).copied();
            SendState {
                n: *n,
                at: *at,
                actions: actions.to_vec(),
                cards: cards_named(actions),
                outstanding,
                queued: outstanding && delivered.is_none(),
                delivered,
            }
        })
        .collect();
    let queued = sends.iter().find(|s| s.queued).map(|s| s.n);
    let outstanding = sends.iter().find(|s| s.outstanding).map(|s| s.n);
    let gate = GateInputs {
        read_only: inputs.read_only,
        record: inputs.record.map(|r| (r.status, r.since, r.handled)),
        queued,
        outstanding,
        next,
        idle: inputs.idle,
        now: inputs.now,
    };
    let working = inputs
        .record
        .filter(|r| r.status == RoomStatus::Working && inputs.read_only.is_none());
    Ok(RoomSendStatus {
        handled,
        next,
        sends,
        queued,
        open: room_gate(&gate).is_ok(),
        unlocks_at: working.map(|r| unlocks_at(r.since)),
    })
}

/// The Cards a Send's actions name, each once, in order.
fn cards_named(actions: &[SendAction]) -> Vec<CardId> {
    let mut out: Vec<CardId> = Vec::new();
    let mut add = |card: &CardId| {
        if !out.contains(card) {
            out.push(card.clone());
        }
    };
    for action in actions {
        match action {
            SendAction::Answer { card, .. }
            | SendAction::Thread { card, .. }
            | SendAction::Defer { card }
            | SendAction::Reopen { card }
            | SendAction::Explore { card } => add(card),
            SendAction::WrapUp { cards } => cards.iter().for_each(&mut add),
            SendAction::PrototypeFeedback { .. } => {}
        }
    }
    out
}

/// The room's gate as its view shows it at `now`. Pure.
pub fn gate_of(view: &RoomView, now: EpochMs) -> GateInputs {
    GateInputs {
        read_only: view.read_only,
        record: view.record.as_ref().map(|r| (r.status, r.since, r.handled)),
        queued: view.sends.queued,
        outstanding: view.sends.sends.iter().find(|s| s.outstanding).map(|s| s.n),
        next: view.sends.next,
        idle: matches!(
            view.status,
            Some(RoomStatusView::Working { idle: true, .. })
        ),
        now,
    }
}

/// The view's Card ids, in the Record's order (a broken Card has none to
/// stage on).
pub fn card_order(view: &RoomView) -> Vec<&CardId> {
    view.record
        .iter()
        .flat_map(|r| &r.cards)
        .filter_map(|c| match c {
            CardView::Card { card, .. } => Some(&card.id),
            CardView::Broken { .. } => None,
        })
        .collect()
}

/// Whether the room view takes a staging write of `items` (see the module
/// doc); the base revision is checked where the set is stored. Pure.
pub fn stage_check(view: &RoomView, items: &StagedItems) -> Result<(), SendRefused> {
    if let Some(prefix) = credential_in(staged_texts(items)) {
        return Err(SendRefused::Credential { prefix });
    }
    match view.read_only {
        Some(ReadOnlyReason::Legacy) => return Err(SendRefused::Legacy),
        Some(reason) => return Err(SendRefused::ReadOnly { reason }),
        None => {}
    }
    let Some(record) = &view.record else {
        return Err(SendRefused::NoRecord);
    };
    match invalid_staged(items, record.kind, &card_order(view)) {
        Some(why) => Err(SendRefused::Invalid(why)),
        None => Ok(()),
    }
}

/// Whether the room view at `now` takes `request`, a Send of its staged set
/// (see the module doc): the Send's actions, or why not. Pure.
pub fn send_gate(
    view: &RoomView,
    request: &SendRequest,
    now: EpochMs,
) -> Result<Vec<SendAction>, SendRefused> {
    let items = &view.staged.items;
    if let Some(prefix) = credential_in(staged_texts(items)) {
        return Err(SendRefused::Credential { prefix });
    }
    room_gate(&gate_of(view, now))?;
    let next = view.sends.next;
    if request.expected != next {
        return Err(SendRefused::Expected {
            next,
            expected: request.expected,
        });
    }
    if request.revision != view.staged.revision {
        return Err(SendRefused::StaleRevision {
            stored: view.staged.revision,
            seen: request.revision,
        });
    }
    if !view.changed.is_empty() {
        return Err(SendRefused::Changed {
            count: view.changed.len(),
        });
    }
    let order = card_order(view);
    let actions = staged_actions(items, &order);
    if actions.is_empty() {
        return Err(SendRefused::Nothing);
    }
    let kind = view.record.as_ref().map_or(RoomKind::Grilling, |r| r.kind);
    if let Some(why) = invalid_staged(items, kind, &order) {
        return Err(SendRefused::Invalid(why));
    }
    if actions.len() > MAX_ACTIONS {
        return Err(SendRefused::Invalid(format!(
            "a Send carries at most {MAX_ACTIONS} actions, not {}",
            actions.len()
        )));
    }
    if view
        .record
        .as_ref()
        .and_then(|r| r.address.as_ref())
        .is_none()
    {
        return Err(SendRefused::NoThread);
    }
    Ok(actions)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::model::StagedSet;
    use serde_json::{Value, json};

    use super::*;

    fn card(value: Value) -> Card {
        let mut full = json!({
            "id": "4.1", "round": 1, "title": "Where?", "body": "", "options": [],
            "recommendation": null, "dependsOn": [], "status": "open", "thread": [],
            "answer": null, "updated": false, "durable": false, "explore": null,
            "resolution": null,
        });
        for (key, v) in value.as_object().unwrap() {
            full[key] = v.clone();
        }
        serde_json::from_value(full).unwrap()
    }

    fn items(value: Value) -> StagedItems {
        let mut full = json!({ "cards": {}, "proto": [], "wrap": null });
        for (key, v) in value.as_object().unwrap() {
            full[key] = v.clone();
        }
        serde_json::from_value(full).unwrap()
    }

    fn snap(card: &Card) -> Value {
        serde_json::to_value(card_snapshot(card)).unwrap()
    }

    fn id(text: &str) -> CardId {
        CardId::try_from(text).unwrap()
    }

    /// The credential matcher, one row per prefix and per near miss.
    /// From matt-board's `schema/src/credential.test.ts`.
    #[test]
    fn the_credential_matcher_finds_each_prefix_at_a_word_start_only() {
        let rows: [(&str, Option<&str>); 16] = [
            ("use sk-live0123456789abcdef", Some("sk-")),
            ("token ghp_0123456789abcdefABCDEF", Some("ghp_")),
            ("github_pat_11ABCDEFG0123456789", Some("github_pat_")),
            ("the key is AKIAIOSFODNN7EXAMPLE", Some("AKIA")),
            ("slack xoxb-1234-5678", Some("xox")),
            ("glpat-abcdefghij0123456789", Some("glpat-")),
            (
                "-----BEGIN OPENSSH PRIVATE KEY-----\nb3Bl\n-----END OPENSSH PRIVATE KEY-----",
                Some("-----BEGIN … KEY"),
            ),
            ("-----BEGIN KEY-----", Some("-----BEGIN … KEY")),
            ("-----BEGIN CERTIFICATE-----", None),
            ("-----BEGIN PRIVATE KEYS-----", None),
            ("see the task-list and risk-based notes", None),
            ("Fixed in 5169fc2a0d3e4b6c8f1a2b3c4d5e6f7a8b9c0d1e", None),
            ("mask-ed", None),
            ("my_sk-1", None),
            ("(sk-1)", Some("sk-")),
            ("xoxo sk-1", Some("xox")),
        ];
        for (text, found) in rows {
            assert_eq!(find_credential(text), found, "{text:?}");
        }
        assert_eq!(credential_in(["fine", "ghp_x"]), Some("ghp_"));
        assert_eq!(CREDENTIAL_PREFIXES.len(), 7);
    }

    /// A staged item is flagged with exactly the fields that changed, in
    /// order, with the Card as staged as trees; a Card gone changed in every
    /// field. From matt-board's `07-send.test.ts` ("a staged item whose Card
    /// changed").
    #[test]
    fn changed_items_name_each_item_and_field() {
        let links = LinkContext {
            effort: agent_flow_schema::vocab::EffortId::try_from("acme-2026-12-12").unwrap(),
            base: agent_flow_schema::vocab::AbsPath::try_from("/r").unwrap(),
            documents: Vec::new(),
        };
        let was41 = card(json!({ "id": "4.1", "recommendation":
            { "option": null, "text": "Top", "why": "First." } }));
        let was42 = card(json!({ "id": "4.2" }));
        let staged = items(json!({
            "cards": {
                "4.2": { "defer": { "snapshot": snap(&was42) }, "replies": [] },
                "4.1": { "answer": { "choice": { "kind": "accept" }, "snapshot": snap(&was41) },
                         "replies": [{ "text": "Why?", "snapshot": snap(&was41) }] },
                "9.9": { "explore": { "snapshot": snap(&was42) }, "replies": [] },
            },
            "wrap": { "cards": { "4.1": snap(&was41) } },
        }));
        let now41 = card(json!({ "id": "4.1", "body": "More.", "recommendation":
            { "option": null, "text": "Side", "why": "Less." } }));
        let cards = [now41, was42.clone()];
        let changed = changed_items(&staged, &cards, &links);
        let rows: Vec<(String, StagedItemKind, Option<u32>, Vec<SnapshotField>)> = changed
            .iter()
            .map(|c| (c.card.to_string(), c.item, c.index, c.fields.clone()))
            .collect();
        let both = vec![SnapshotField::Body, SnapshotField::Recommendation];
        assert_eq!(
            rows,
            vec![
                ("4.1".to_owned(), StagedItemKind::Answer, None, both.clone()),
                (
                    "4.1".to_owned(),
                    StagedItemKind::Reply,
                    Some(0),
                    both.clone()
                ),
                (
                    "9.9".to_owned(),
                    StagedItemKind::Explore,
                    None,
                    SnapshotField::VARIANTS.to_vec()
                ),
                ("4.1".to_owned(), StagedItemKind::Wrap, None, both),
            ]
        );
        assert_eq!(
            changed[0].was.recommendation.as_ref().map(|r| &r.why),
            Some(&parse("First.", &links))
        );
        assert!(
            changed_items(&staged, &[was41, was42], &links)
                .iter()
                .all(|c| c.card.as_str() == "9.9")
        );
    }

    /// The staged set against the Record, one rule a row. From matt-board's
    /// `07-send.test.ts` ("staging … is refused as invalid") and
    /// `24-resolution-accept.test.ts`.
    #[test]
    fn invalid_staged_names_the_first_rule_broken() {
        let rec = card(
            json!({ "id": "4.1", "options": [{ "letter": "A", "text": "Top" }],
            "recommendation": { "option": "A", "text": "Top", "why": "First." } }),
        );
        let bare = card(json!({ "id": "4.2" }));
        let resolution = card(json!({ "id": "R", "resolution": { "decision": "Done.",
            "adr": { "kind": "terms-only" }, "terms": [], "assumptions": [] } }));
        let (a, b, r) = (id("4.1"), id("4.2"), id("R"));
        let held = [&a, &b, &r];
        let rows: [(Value, RoomKind, Option<&str>); 9] = [
            (
                json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "option", "option": "A" },
                "snapshot": snap(&rec) }, "replies": [] } } }),
                RoomKind::Grilling,
                None,
            ),
            (
                json!({ "cards": { "9.9": { "defer": { "snapshot": snap(&bare) }, "replies": [] } } }),
                RoomKind::Grilling,
                Some("the room's Record holds no Card 9.9"),
            ),
            (
                json!({ "cards": { "4.1": { "answer": { "choice": { "kind": "option", "option": "C" },
                "snapshot": snap(&rec) }, "replies": [] } } }),
                RoomKind::Grilling,
                Some("Card 4.1 offers no option C"),
            ),
            (
                json!({ "cards": { "4.2": { "answer": { "choice": { "kind": "accept" },
                "snapshot": snap(&bare) }, "replies": [] } } }),
                RoomKind::Grilling,
                Some("Card 4.2 has no recommendation to accept"),
            ),
            (
                json!({ "cards": { "R": { "answer": { "choice": { "kind": "accept" },
                "snapshot": snap(&resolution) }, "replies": [] } } }),
                RoomKind::Grilling,
                None,
            ),
            (
                json!({ "wrap": { "cards": {} } }),
                RoomKind::Grilling,
                Some("Wrap up covers no Card"),
            ),
            (
                json!({ "wrap": { "cards": { "4.2": snap(&bare) } } }),
                RoomKind::Grilling,
                Some("Wrap up cannot take a recommendation on Card 4.2: it has none"),
            ),
            (
                json!({ "proto": ["Bigger."] }),
                RoomKind::Grilling,
                Some("Prototype feedback needs a prototype room"),
            ),
            (json!({ "proto": ["Bigger."] }), RoomKind::Prototype, None),
        ];
        for (value, kind, why) in rows {
            assert_eq!(
                invalid_staged(&items(value.clone()), kind, &held).as_deref(),
                why,
                "{value}"
            );
        }
    }

    /// The actions in the Record's Card order, then Wrap up, then
    /// Prototype feedback. From matt-board's `07-send.test.ts` ("room
    /// pending prints Send N … with every action").
    #[test]
    fn staged_actions_follow_the_records_card_order() {
        let c = card(json!({ "id": "4.1", "recommendation":
            { "option": null, "text": "T", "why": "W." } }));
        let s = snap(&c);
        let staged = items(json!({
            "cards": {
                "4.5": { "explore": { "snapshot": s }, "replies": [] },
                "4.10": { "defer": { "snapshot": s }, "reopen": { "snapshot": s }, "replies": [] },
                "4.1": { "answer": { "choice": { "kind": "text", "text": "Mine." }, "snapshot": s },
                         "replies": [{ "text": "Why?", "snapshot": s }] },
            },
            "wrap": { "cards": { "4.5": s, "4.1": s } },
            "proto": ["Louder."],
        }));
        let (a, b, e) = (id("4.1"), id("4.10"), id("4.5"));
        let actions = serde_json::to_value(staged_actions(&staged, &[&a, &b, &e])).unwrap();
        assert_eq!(
            actions,
            json!([
                { "kind": "answer", "card": "4.1", "answer": { "kind": "text", "text": "Mine." } },
                { "kind": "thread", "card": "4.1", "text": "Why?" },
                { "kind": "defer", "card": "4.10" },
                { "kind": "reopen", "card": "4.10" },
                { "kind": "explore", "card": "4.5" },
                { "kind": "wrap-up", "cards": ["4.1", "4.5"] },
                { "kind": "prototype-feedback", "text": "Louder." },
            ])
        );
        assert!(staged_actions(&StagedSet::default().items, &[]).is_empty());
    }

    fn record(status: &str, since: u64, handled: u32) -> RoomRecord {
        serde_json::from_value(json!({
            "ticket": "decision:04", "name": "Room-04", "kind": "grilling", "type": null,
            "status": status, "since": since, "handled": handled,
            "address": { "harness": "codex-t3", "threadId": "t-room-04" }, "agent": null,
            "resolvedPath": "/r/ROOM-04-RESOLVED.md", "resolution": null, "cards": [],
            "prototype": null,
        }))
        .unwrap()
    }

    fn log(lines: Value) -> Vec<SendLogLine> {
        serde_json::from_value(lines).unwrap()
    }

    fn send(n: u32, at: u64) -> Value {
        json!({ "type": "send", "v": 2, "n": n, "at": at,
            "address": { "harness": "codex-t3", "threadId": "t-room-04" },
            "actions": [{ "kind": "defer", "card": "4.1" }, { "kind": "wrap-up", "cards": ["4.2", "4.1"] }] })
    }

    fn delivered(n: u32, at: u64) -> Value {
        json!({ "type": "delivered", "v": 2, "n": n, "at": at })
    }

    /// A Send's state from the log: outstanding above handled, queued while
    /// outstanding with no `delivered`; a number logged twice counts once.
    /// From matt-board's `07-send.test.ts` ("the Send: logged first …", "an
    /// earlier Send delivered but not handled").
    #[test]
    fn send_status_reads_each_send_against_the_handled_mark() {
        let lines = log(json!([
            send(1, 10),
            send(2, 20),
            delivered(2, 21),
            send(2, 22),
            send(3, 30)
        ]));
        let r = record("waiting", 5, 1);
        let status = send_status(&SendInputs {
            log: &lines,
            record: Some(&r),
            read_only: None,
            offline: false,
            idle: false,
            now: EpochMs(40),
        })
        .unwrap();
        let rows: Vec<(u32, u64, bool, bool, Option<u64>)> = status
            .sends
            .iter()
            .map(|s| {
                (
                    s.n.get(),
                    s.at.0,
                    s.outstanding,
                    s.queued,
                    s.delivered.map(|d| d.0),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                (1, 10, false, false, None),
                (2, 20, true, false, Some(21)),
                (3, 30, true, true, None),
            ]
        );
        assert_eq!(status.sends[0].cards, vec![id("4.1"), id("4.2")]);
        assert_eq!((status.handled, status.next.get()), (1, 4));
        assert_eq!(status.queued.map(SendNumber::get), Some(3));
        assert!(!status.open);
        assert_eq!(status.unlocks_at, None);
    }

    /// The room's gate, one condition a row, and the 5-minute unlock. From
    /// matt-board's `07-send.test.ts` ("the Send gate, one condition at a
    /// time", "the idle unlock"), the 5-minute unlock restored (ADR 0003).
    #[test]
    fn the_room_gate_takes_one_condition_at_a_time() {
        let unlock = u64::try_from(SEND_UNLOCK.as_millis()).unwrap();
        let n = |n: u32| SendNumber::try_from(n).unwrap();
        let base = GateInputs {
            read_only: None,
            record: Some((RoomStatus::Waiting, EpochMs(1000), 0)),
            queued: None,
            outstanding: None,
            next: n(1),
            idle: false,
            now: EpochMs(1000),
        };
        let working = Some((RoomStatus::Working, EpochMs(1000), 0));
        let rows: Vec<(GateInputs, Result<(), SendRefused>)> = vec![
            (base, Ok(())),
            (
                GateInputs {
                    record: None,
                    ..base
                },
                Err(SendRefused::NoRecord),
            ),
            (
                GateInputs {
                    read_only: Some(ReadOnlyReason::Legacy),
                    record: None,
                    ..base
                },
                Err(SendRefused::Legacy),
            ),
            (
                GateInputs {
                    read_only: Some(ReadOnlyReason::Dropped),
                    ..base
                },
                Err(SendRefused::ReadOnly {
                    reason: ReadOnlyReason::Dropped,
                }),
            ),
            (
                GateInputs {
                    record: Some((RoomStatus::Resolved, EpochMs(1), 0)),
                    ..base
                },
                Err(SendRefused::ReadOnly {
                    reason: ReadOnlyReason::Resolved,
                }),
            ),
            (
                GateInputs {
                    queued: Some(n(1)),
                    next: n(2),
                    idle: true,
                    record: working,
                    ..base
                },
                Err(SendRefused::Queued {
                    queued: n(1),
                    next: n(2),
                }),
            ),
            (
                GateInputs {
                    outstanding: Some(n(1)),
                    next: n(2),
                    ..base
                },
                Err(SendRefused::Unhandled { n: n(1) }),
            ),
            (
                GateInputs {
                    record: working,
                    ..base
                },
                Err(SendRefused::Working),
            ),
            (
                GateInputs {
                    record: working,
                    now: EpochMs(1000 + unlock - 1),
                    ..base
                },
                Err(SendRefused::Working),
            ),
            (
                GateInputs {
                    record: working,
                    now: EpochMs(1000 + unlock),
                    ..base
                },
                Ok(()),
            ),
            (
                GateInputs {
                    record: working,
                    idle: true,
                    ..base
                },
                Ok(()),
            ),
            (
                GateInputs {
                    record: working,
                    idle: true,
                    outstanding: Some(n(1)),
                    ..base
                },
                Ok(()),
            ),
        ];
        for (gate, expected) in rows {
            assert_eq!(room_gate(&gate), expected, "{gate:?}");
        }
        assert_eq!(unlocks_at(EpochMs(1000)), EpochMs(1000 + unlock));
    }

    /// Each refusal's code and one line. From matt-board's `send/gate.ts`.
    #[test]
    fn each_refusal_has_its_code_and_one_line() {
        let n = |n: u32| SendNumber::try_from(n).unwrap();
        let rows = [
            (
                SendRefused::Credential { prefix: "sk-" },
                ErrorCode::Credential,
                "this looks like a credential (it starts like sk-): a room's Send never carries a secret; give it in a terminal",
            ),
            (
                SendRefused::Legacy,
                ErrorCode::Legacy,
                "the effort is a Legacy effort, read-only for good: its rooms take no Send",
            ),
            (
                SendRefused::ReadOnly {
                    reason: ReadOnlyReason::Resolved,
                },
                ErrorCode::ReadOnly,
                "the room is read-only: resolved",
            ),
            (
                SendRefused::ReadOnly {
                    reason: ReadOnlyReason::Dropped,
                },
                ErrorCode::ReadOnly,
                "the room is read-only: dropped",
            ),
            (
                SendRefused::Queued {
                    queued: n(1),
                    next: n(2),
                },
                ErrorCode::SendGate,
                "Send #1 is still queued: the room has not handled it, so Send #2 waits",
            ),
            (
                SendRefused::Unhandled { n: n(1) },
                ErrorCode::SendGate,
                "the room has not handled Send #1 yet",
            ),
            (
                SendRefused::Expected {
                    next: n(1),
                    expected: n(2),
                },
                ErrorCode::SendGate,
                "the next Send is #1, not #2: reload the room",
            ),
            (
                SendRefused::StaleRevision { stored: 3, seen: 2 },
                ErrorCode::StaleRevision,
                "the staged items changed (revision 3, not 2): reload the room",
            ),
            (
                SendRefused::Changed { count: 1 },
                ErrorCode::ChangedItem,
                "1 staged item's Card changed since staged: keep or drop it",
            ),
            (
                SendRefused::Changed { count: 2 },
                ErrorCode::ChangedItem,
                "2 staged items' Cards changed since staged: keep or drop them",
            ),
            (
                SendRefused::Nothing,
                ErrorCode::SendGate,
                "nothing is staged",
            ),
            (
                SendRefused::Invalid("x".to_owned()),
                ErrorCode::Invalid,
                "x",
            ),
        ];
        for (refused, code, line) in rows {
            assert_eq!((refused.code(), refused.to_string().as_str()), (code, line));
            assert_eq!(refused.kind(), code.kind());
        }
    }
}
