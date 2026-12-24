//! The room Record fold (ADR 0003, 0013): the Record at moment `t` is the sum
//! of its writes with `at <= t`. The same fold checks a write before `store`
//! appends it (the whole merged Record must pass [`RoomRecord::check`]) and
//! replays a journal on read, so a write the command would refuse is refused
//! on read too.
//!
//! The patch engine keeps grill-with-ui's rules (research 02), typed for the
//! schema's own Record:
//!
//! - `null` deletes a key: the field returns to its default (a Card's
//!   recommendation, answer, explore table or Resolution fields; the
//!   Record's resolution or Prototype; the Prototype's capture branch);
//! - every other key merges one level deep: a key given replaces it, a key
//!   left out is unchanged;
//! - `cards` is keyed by id: a known id merges its fields, a new id adds a
//!   Card (it needs its Round and title; every other field takes its
//!   default), appended in the order first written;
//! - a Card's `thread` and the Prototype's `feedback` only append.
//!
//! An explicit time never wins: a patch carries none, and every time is the
//! write's `at`: thread and feedback entries, an explore table, `since`
//! whenever the status changes, and the Prototype's `versionAt` whenever its
//! version changes.
//!
//! A `create` starts the Record or, for a re-launched room, stamps its new
//! name, thread, model and RESOLVED file and keeps every Card; it never
//! changes the room's kind, nor a type once set. A `patch` must come from the
//! thread the Record's address names (a re-launched room runs `room create`
//! first); it never lowers `handled`, never moves a resolved room back and
//! never lowers the Prototype's version. A Legacy line carries no address,
//! and its thread is unknown: it is never compared.
//!
//! Broken lines (ADR 0002): a line that fails re-validation, or that the
//! fold refuses, breaks the Cards it names until a later line that folds
//! names the Card again; a line naming no Card breaks the room until a later
//! line folds (ADR 0004: the latest write stands).
//!
//! What a room applies (ADR 0009) is read here too: [`pending_sends`], every
//! Send above the Record's handled mark, and [`send_body_for`], the one formatter
//! of a Send's text, which delivery dispatches and `room pending` prints.
//!
//! Ported from matt-board's `server/src/compiler/fold-room.ts` and the broken
//! lines of `server/src/compiler/rooms.ts`.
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

use std::collections::BTreeMap;

use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::logs::{SendAction, SendLogLine};
use agent_flow_schema::model::{CardSendState, CardView, OutstandingSend, RoomRecordView};
use agent_flow_schema::room_record::{
    AnswerChoice, AnswerVia, Card, CardPatch, Explore, Prototype, PrototypePatch, RecordedAnswer,
    ResolutionAdr, RoomOp, RoomPatch, RoomRecord, RoomResolution, RoomWrite, ThreadEntry,
};
use agent_flow_schema::vocab::{
    AbsPath, CardId, CardStatus, EffortId, EpochMs, Line, MdBody, RoomNumber, RoomStatus,
    SendNumber, ThreadAuthor, TicketId, TicketKind, Writer,
};
use agent_flow_schema::words;
use serde_json::Value;

use crate::compile::{Entry, RoomSource};
use crate::fold_status::BrokenLine;

/// One room's Record, folded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedRoom {
    /// The effort.
    pub effort: EffortId,
    /// The room's number, its decision ticket's.
    pub room: RoomNumber,
    /// `room:<NN>`.
    pub writer: Writer,
    /// The Record as folded; `None` until its `create`.
    pub record: Option<RoomRecord>,
    /// How many writes were folded.
    pub writes: u32,
    /// The time of the last write folded.
    pub last_at: Option<EpochMs>,
}

impl FoldedRoom {
    /// A room with nothing folded yet.
    pub fn empty(effort: EffortId, room: RoomNumber) -> Self {
        let writer = Writer::room(&room);
        Self {
            effort,
            room,
            writer,
            record: None,
            writes: 0,
            last_at: None,
        }
    }

    /// The room's decision ticket.
    pub fn ticket(&self) -> TicketId {
        room_ticket(&self.room)
    }
}

/// A room's decision ticket.
pub fn room_ticket(room: &RoomNumber) -> TicketId {
    TicketId::new(
        TicketKind::Decision,
        room.as_str().parse().unwrap_or_default(),
    )
}

/// One line merged into a Card one level deep.
fn merge_card(card: &mut Card, patch: &CardPatch, at: EpochMs) {
    if let Some(round) = patch.round {
        card.round = round;
    }
    if let Some(title) = &patch.title {
        card.title = title.clone();
    }
    if let Some(body) = &patch.body {
        card.body = body.clone();
    }
    if let Some(options) = &patch.options {
        card.options = options.clone();
    }
    if let Some(recommendation) = &patch.recommendation {
        card.recommendation = recommendation.clone();
    }
    if let Some(depends_on) = &patch.depends_on {
        card.depends_on = depends_on.clone();
    }
    if let Some(status) = patch.status {
        card.status = status;
    }
    if let Some(thread) = &patch.thread {
        card.thread.extend(thread.iter().map(|e| ThreadEntry {
            who: e.who,
            text: e.text.clone(),
            at,
        }));
    }
    if let Some(answer) = &patch.answer {
        card.answer = answer.clone();
    }
    if let Some(updated) = patch.updated {
        card.updated = updated;
    }
    if let Some(durable) = patch.durable {
        card.durable = durable;
    }
    if let Some(explore) = &patch.explore {
        card.explore = explore.as_ref().map(|e| Explore {
            rows: e.rows.clone(),
            at,
        });
    }
    if let Some(resolution) = &patch.resolution {
        card.resolution = resolution.clone();
    }
}

/// Cards keyed by id: a known id merges, a new id (with its Round and
/// title) is appended with every other field at its default.
fn patch_cards(cards: &mut Vec<Card>, list: &[CardPatch], at: EpochMs) -> Result<(), String> {
    for p in list {
        if let Some(card) = cards.iter_mut().find(|c| c.id == p.id) {
            merge_card(card, p, at);
            continue;
        }
        let (Some(round), Some(title)) = (p.round, p.title.clone()) else {
            let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
            let ids = if ids.is_empty() {
                "none yet".to_owned()
            } else {
                ids.join(", ")
            };
            let missing = match (p.round.is_none(), p.title.is_none()) {
                (true, true) => "round and title",
                (true, false) => "round",
                _ => "title",
            };
            return Err(format!(
                "no Card {} in the Record (ids: {ids}); a new Card needs {missing}",
                p.id
            ));
        };
        let mut card = Card::new(p.id.clone(), round, title);
        merge_card(&mut card, p, at);
        cards.push(card);
    }
    Ok(())
}

/// The Prototype merged one level deep, or started (it needs its question,
/// branch, file and version).
fn patch_prototype(
    current: Option<&Prototype>,
    patch: &PrototypePatch,
    at: EpochMs,
) -> Result<Prototype, String> {
    let mut out = match current {
        Some(p) => p.clone(),
        None => {
            let (Some(question), Some(branch), Some(file), Some(version)) = (
                patch.question.clone(),
                patch.branch,
                patch.file.clone(),
                patch.version,
            ) else {
                let missing: Vec<&str> = [
                    ("question", patch.question.is_none()),
                    ("branch", patch.branch.is_none()),
                    ("file", patch.file.is_none()),
                    ("version", patch.version.is_none()),
                ]
                .into_iter()
                .filter_map(|(name, absent)| absent.then_some(name))
                .collect();
                return Err(format!("a new Prototype needs {}", missing.join(", ")));
            };
            Prototype {
                question,
                branch,
                file,
                version,
                version_at: at,
                note: MdBody::default(),
                feedback: Vec::new(),
                capture_branch: None,
            }
        }
    };
    if let (Some(current), Some(version)) = (current, patch.version) {
        if version < current.version {
            return Err(format!(
                "the Prototype's version only goes up (it is {}, not {version})",
                current.version
            ));
        }
        if version != current.version {
            out.version_at = at;
        }
    }
    if let Some(question) = &patch.question {
        out.question = question.clone();
    }
    if let Some(branch) = patch.branch {
        out.branch = branch;
    }
    if let Some(file) = &patch.file {
        out.file = file.clone();
    }
    if let Some(version) = patch.version {
        out.version = version;
    }
    if let Some(note) = &patch.note {
        out.note = note.clone();
    }
    if let Some(feedback) = &patch.feedback {
        out.feedback.extend(feedback.iter().map(|e| ThreadEntry {
            who: e.who,
            text: e.text.clone(),
            at,
        }));
    }
    if let Some(capture) = &patch.capture_branch {
        out.capture_branch = capture.clone();
    }
    Ok(out)
}

/// The patch applied to a copy of the Record, or why not.
fn apply_patch(record: &RoomRecord, patch: &RoomPatch, at: EpochMs) -> Result<RoomRecord, String> {
    let mut out = record.clone();
    if let Some(status) = patch.status
        && status != record.status
    {
        if record.status == RoomStatus::Resolved {
            return Err(format!(
                "room {} is resolved: its status never changes again",
                record.ticket.label()
            ));
        }
        out.status = status;
        out.since = at;
    }
    if let Some(handled) = patch.handled {
        if handled < record.handled {
            return Err(format!(
                "handled only goes up (it is {}, not {handled})",
                record.handled
            ));
        }
        out.handled = handled;
    }
    if let Some(resolution) = &patch.resolution {
        out.resolution = resolution.clone();
    }
    if let Some(cards) = &patch.cards {
        patch_cards(&mut out.cards, cards, at)?;
    }
    if let Some(prototype) = &patch.prototype {
        out.prototype = match prototype {
            None => None,
            Some(p) => Some(patch_prototype(record.prototype.as_ref(), p, at)?),
        };
    }
    Ok(out)
}

/// Check `write` against the folded Record and apply it: `Ok` when applied,
/// else the one-line reason, the Record unchanged.
pub fn apply_room_write(folded: &mut FoldedRoom, write: &RoomWrite) -> Result<(), WriteRefused> {
    if write.effort != folded.effort {
        return Err(WriteRefused::conflict(format!(
            "the write names effort {}, not {}",
            write.effort, folded.effort
        )));
    }
    if write.writer != folded.writer {
        return Err(WriteRefused::conflict(format!(
            "a write by {} in {}'s Record",
            write.writer, folded.writer
        )));
    }
    let room = folded.room.clone();
    let next = match &write.op {
        RoomOp::Create(op) => match &folded.record {
            None => RoomRecord {
                ticket: op.ticket.clone(),
                name: op.name.clone(),
                kind: op.kind,
                room_type: op.room_type,
                status: RoomStatus::Working,
                since: write.at,
                handled: 0,
                address: op.address.clone(),
                agent: op.agent.clone(),
                resolved_path: op.resolved_path.clone(),
                resolution: None,
                cards: Vec::new(),
                prototype: None,
            },
            Some(current) => {
                if current.kind != op.kind {
                    return Err(WriteRefused::conflict(format!(
                        "room {room} is a {} room: a create never changes its kind",
                        current.kind
                    )));
                }
                if let (Some(was), Some(now)) = (current.room_type, op.room_type)
                    && was != now
                {
                    return Err(WriteRefused::conflict(format!(
                        "room {room} is a {was} room: a create never changes its type"
                    )));
                }
                RoomRecord {
                    name: op.name.clone(),
                    room_type: op.room_type.or(current.room_type),
                    address: op.address.clone(),
                    agent: op.agent.clone().or_else(|| current.agent.clone()),
                    resolved_path: op.resolved_path.clone(),
                    ..current.clone()
                }
            }
        },
        RoomOp::Patch(op) => {
            let Some(current) = &folded.record else {
                return Err(WriteRefused::conflict(format!(
                    "room {room} has no Record yet: its first write is room create"
                )));
            };
            if let (Some(own), Some(from)) = (&current.address, &op.address)
                && own.thread_id != from.thread_id
            {
                return Err(WriteRefused::conflict(format!(
                    "room {room}'s Record belongs to {} on thread {}; a re-launched room runs room create first",
                    current.name, own.thread_id
                )));
            }
            apply_patch(current, &op.patch, write.at).map_err(WriteRefused::conflict)?
        }
    };
    next.check()?;
    folded.record = Some(next);
    folded.writes += 1;
    folded.last_at = Some(write.at);
    Ok(())
}

/// A room's Record folded at a moment, with what its broken lines break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomFold {
    /// The Record as folded.
    pub folded: FoldedRoom,
    /// Every line it could not take, in file order.
    pub broken: Vec<BrokenLine>,
    /// Each Card whose latest naming line is broken: that line.
    pub broken_cards: BTreeMap<String, BrokenLine>,
    /// The room's latest line when it is broken (a line naming no Card).
    pub broken_room: Option<BrokenLine>,
    /// When the room last recorded each Card's answer: the `at` of the
    /// write that last changed it.
    pub answered_at: BTreeMap<CardId, EpochMs>,
}

/// The Card ids a patch names, read loosely from a broken line's raw JSON.
fn cards_in_raw(raw: Option<&Value>) -> Vec<String> {
    let Some(cards) = raw
        .and_then(|r| r.pointer("/op/patch/cards"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut ids: Vec<String> = cards
        .iter()
        .filter_map(|c| c.get("id").and_then(Value::as_str))
        .filter(|id| agent_flow_schema::vocab::CardId::try_from(*id).is_ok())
        .map(str::to_owned)
        .collect();
    ids.dedup();
    ids
}

/// The Card ids a write names.
fn cards_in(write: &RoomWrite) -> Vec<String> {
    match &write.op {
        RoomOp::Patch(op) => op
            .patch
            .cards
            .iter()
            .flatten()
            .map(|c| c.id.to_string())
            .collect(),
        RoomOp::Create(_) => Vec::new(),
    }
}

/// Fold a room's Record up to moment `t` (inclusive; the whole journal when
/// `None`), with the lines it could not take and what they break.
pub fn fold_room(source: &RoomSource, effort: &EffortId, t: Option<EpochMs>) -> RoomFold {
    let mut folded = FoldedRoom::empty(effort.clone(), source.room.clone());
    let mut broken = Vec::new();
    let mut broken_cards: BTreeMap<String, BrokenLine> = BTreeMap::new();
    let mut broken_room: Option<BrokenLine> = None;
    let mut answered_at: BTreeMap<CardId, EpochMs> = BTreeMap::new();
    let within = |at: EpochMs| t.is_none_or(|t| at <= t);
    for entry in &source.record {
        let (named, failed) = match entry {
            Entry::Read { line, read } => {
                if !within(read.write.at) {
                    continue;
                }
                let named = cards_in(&read.write);
                let before = answers(folded.record.as_ref());
                let failed = apply_room_write(&mut folded, &read.write)
                    .err()
                    .map(|refused| BrokenLine {
                        line: *line,
                        error: refused.to_string(),
                        at: Some(read.write.at),
                    });
                for (id, answer) in answers(folded.record.as_ref()) {
                    if answer.is_some() && before.get(&id) != Some(&answer) {
                        answered_at.insert(id, read.write.at);
                    }
                }
                (named, failed)
            }
            Entry::Broken {
                line,
                error,
                at,
                raw,
            } => {
                if !at.is_none_or(within) {
                    continue;
                }
                let failed = BrokenLine {
                    line: *line,
                    error: error.clone(),
                    at: *at,
                };
                (cards_in_raw(raw.as_ref()), Some(failed))
            }
        };
        match failed {
            Some(line) => {
                broken.push(line.clone());
                if named.is_empty() {
                    broken_room = Some(line);
                } else {
                    for card in named {
                        broken_cards.insert(card, line.clone());
                    }
                }
            }
            None => {
                broken_room = None;
                for card in named {
                    broken_cards.remove(&card);
                }
            }
        }
    }
    RoomFold {
        folded,
        broken,
        broken_cards,
        broken_room,
        answered_at,
    }
}

/// Each Card's recorded answer.
fn answers(record: Option<&RoomRecord>) -> BTreeMap<CardId, Option<RecordedAnswer>> {
    record
        .map(|r| {
            r.cards
                .iter()
                .map(|c| (c.id.clone(), c.answer.clone()))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Outstanding Sends and each Card's Send state (ADR 0046)

/// One Send as the log holds it: its first line, and when it was delivered.
struct LoggedSend<'a> {
    n: SendNumber,
    at: EpochMs,
    actions: &'a [SendAction],
    delivered: Option<EpochMs>,
}

/// Every Send logged by moment `t` (the whole log when `None`), once each
/// (a number's first line), in number order, with its first `delivered`
/// line by then.
fn logged_sends(log: &[Entry<SendLogLine>], t: Option<EpochMs>) -> Vec<LoggedSend<'_>> {
    let within = |at: EpochMs| t.is_none_or(|t| at <= t);
    let mut sends: BTreeMap<u32, LoggedSend<'_>> = BTreeMap::new();
    let mut delivered: BTreeMap<u32, EpochMs> = BTreeMap::new();
    for entry in log {
        let Entry::Read { read, .. } = entry else {
            continue;
        };
        match &read.write {
            SendLogLine::Send { n, at, actions, .. } if within(*at) => {
                sends.entry(n.get()).or_insert(LoggedSend {
                    n: *n,
                    at: *at,
                    actions,
                    delivered: None,
                });
            }
            SendLogLine::Delivered { n, at, .. } if within(*at) => {
                delivered.entry(n.get()).or_insert(*at);
            }
            SendLogLine::Send { .. } | SendLogLine::Delivered { .. } => {}
        }
    }
    sends
        .into_values()
        .map(|s| LoggedSend {
            delivered: delivered.get(&s.n.get()).copied(),
            ..s
        })
        .collect()
}

/// The room's outstanding Send at moment `t` (the whole log when `None`):
/// the lowest Send above its handled mark, queued until it is delivered,
/// then with the room until the room handles it (CHIP-17).
pub fn outstanding_send(
    log: &[Entry<SendLogLine>],
    handled: u32,
    t: Option<EpochMs>,
) -> Option<OutstandingSend> {
    logged_sends(log, t)
        .into_iter()
        .find(|s| s.n.get() > handled)
        .map(|s| OutstandingSend {
            n: s.n,
            delivered: s.delivered,
        })
}

/// Whether a Send's actions name a Card, and the answer they carry on it
/// (a Wrap up takes the recommendation on each Card it covers).
fn send_on(actions: &[SendAction], card: &CardId) -> Option<Option<AnswerChoice>> {
    let mut named = false;
    let mut answer = None;
    for action in actions {
        match action {
            SendAction::Answer { card: c, answer: a } if c == card => {
                named = true;
                answer = Some(a.clone());
            }
            SendAction::WrapUp { cards } if cards.contains(card) => {
                named = true;
                answer = Some(AnswerChoice::Accept);
            }
            SendAction::Thread { card: c, .. }
            | SendAction::Defer { card: c }
            | SendAction::Reopen { card: c }
            | SendAction::Explore { card: c }
                if c == card =>
            {
                named = true;
            }
            SendAction::Answer { .. }
            | SendAction::WrapUp { .. }
            | SendAction::Thread { .. }
            | SendAction::Defer { .. }
            | SendAction::Reopen { .. }
            | SendAction::Explore { .. }
            | SendAction::PrototypeFeedback { .. } => {}
        }
    }
    named.then_some(answer)
}

/// A Card's Send state (ADR 0046), from the Send log and the Record, in
/// this order:
///
/// - sent: a Send above the handled mark names it (the lowest), with the
///   answer it carries on it, queued until delivered; never in a read-only
///   room, which never handles it. On an answered Card only a Send that
///   carries an answer or a Reopen counts: a thread entry leaves his answer
///   taken in;
/// - answered: continued in the first Card of a later Round that depends on
///   it; else taken in, when its answer came by a Send, at the time the
///   room recorded it (`answered_at`); an answer typed in the room's
///   conversation has none;
/// - open or reopened: asked back on the last handled Send that carried an
///   answer to it, unless a later handled Send reopened it, with the room's
///   thread entries on it since that Send;
/// - none otherwise.
pub fn card_send_state(
    record: &RoomRecord,
    answered_at: &BTreeMap<CardId, EpochMs>,
    log: &[Entry<SendLogLine>],
    card: &Card,
    read_only: bool,
) -> Option<CardSendState> {
    let sends = logged_sends(log, None);
    let naming =
        |s: &LoggedSend<'_>| send_on(s.actions, &card.id).map(|a| (s.n, s.at, s.delivered, a));
    let reopens = |s: &LoggedSend<'_>| {
        s.actions
            .iter()
            .any(|a| matches!(a, SendAction::Reopen { card: c } if c == &card.id))
    };
    let answered = card.status == CardStatus::Answered;
    if let Some((n, _, delivered, answer)) = sends
        .iter()
        .filter(|s| !read_only && s.n.get() > record.handled)
        .find_map(|s| {
            naming(s).filter(|(_, _, _, answer)| !answered || answer.is_some() || reopens(s))
        })
    {
        return Some(CardSendState::Sent {
            n,
            delivered,
            answer,
        });
    }
    match card.status {
        CardStatus::Answered => {
            if let Some(next) = record
                .cards
                .iter()
                .find(|c| c.round > card.round && c.depends_on.contains(&card.id))
            {
                return Some(CardSendState::ContinuedIn {
                    card: next.id.clone(),
                });
            }
            let n = match card.answer.as_ref()?.via {
                AnswerVia::Send { n } | AnswerVia::WrapUp { n } => n,
                AnswerVia::Conversation => return None,
            };
            Some(CardSendState::TakenIn {
                n,
                at: *answered_at.get(&card.id)?,
            })
        }
        CardStatus::Open | CardStatus::Reopened => {
            let mut handled = sends.iter().rev().filter(|s| s.n.get() <= record.handled);
            let (n, at, answer) = handled.find_map(|s| {
                if reopens(s) {
                    return Some(None);
                }
                match naming(s) {
                    Some((n, at, _, Some(answer))) => Some(Some((n, at, answer))),
                    Some(_) | None => None,
                }
            })??;
            let thread_new = card
                .thread
                .iter()
                .filter(|e| e.who == ThreadAuthor::Agent && e.at > at)
                .count();
            Some(CardSendState::AskedBack {
                n,
                answer,
                thread_new: u32::try_from(thread_new).unwrap_or(u32::MAX),
            })
        }
        CardStatus::Deferred => None,
    }
}

/// A Send a room has not handled yet: what `room pending` prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSend {
    /// Its number in the room.
    pub n: SendNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// What it carries.
    pub actions: Vec<SendAction>,
}

/// Every Send in the room's log above its `handled` mark, once each (a
/// number's first line), in number order: what the room applies (ADR 0009,
/// grill-with-ui's seq/handled replay). A broken line and a `delivered`
/// line carry no Send. Ported from matt-board's
/// `server/src/compiler/sends.ts` (`pendingSends`).
pub fn pending_sends(log: &[Entry<SendLogLine>], handled: u32) -> Vec<PendingSend> {
    let mut out: BTreeMap<u32, PendingSend> = BTreeMap::new();
    for entry in log {
        let Entry::Read { read, .. } = entry else {
            continue;
        };
        let SendLogLine::Send { n, at, actions, .. } = &read.write else {
            continue;
        };
        if n.get() > handled {
            out.entry(n.get()).or_insert_with(|| PendingSend {
                n: *n,
                at: *at,
                actions: actions.clone(),
            });
        }
    }
    out.into_values().collect()
}

/// A Send's body as the room reads it, after its `SEND N · from Bernardo on
/// the Board · created by agent-flow · ` head: `<k> action(s) · <ISO time>`,
/// then one line per action in the order the Send carries them. Bernardo's
/// text is printed as he wrote it; a line break in it continues on a line
/// indented by two spaces, so every action starts at the margin. The one
/// formatter of a Send's text (ADR 0009): delivery dispatches it, and `room
/// pending` prints it. Ported from matt-board's `schema/src/send-format.ts`.
///
/// An accept on the room's Resolution card reads `resolution accepted`
/// (Bernardo, 2026-12-15); `record` is the room as its view shows it.
pub fn send_body_for(
    at: EpochMs,
    actions: &[SendAction],
    record: Option<&RoomRecordView>,
) -> String {
    let resolution = |id: &CardId| {
        record.is_some_and(|r| {
            r.cards.iter().any(|c| {
                matches!(c, CardView::Card { card, .. } if &card.id == id && card.resolution.is_some())
            })
        })
    };
    send_text(at, actions, &resolution)
}

/// [`send_body_for`], with which Cards are the Resolution card.
fn send_text(at: EpochMs, actions: &[SendAction], resolution: &dyn Fn(&CardId) -> bool) -> String {
    let k = actions.len();
    let mut lines = vec![format!(
        "{k} action{} · {}",
        if k == 1 { "" } else { "s" },
        iso_time(at)
    )];
    lines.extend(actions.iter().map(|a| send_action(a, resolution)));
    lines.join("\n")
}

/// One action as one readable entry.
fn send_action(action: &SendAction, resolution: &dyn Fn(&CardId) -> bool) -> String {
    match action {
        SendAction::Answer { card, answer } => {
            let what = match answer {
                AnswerChoice::Accept if resolution(card) => {
                    words::ANSWER_RESOLUTION_ACCEPTED.to_owned()
                }
                AnswerChoice::Accept => words::ANSWER_ACCEPT.to_owned(),
                AnswerChoice::Option { option } => format!("answer: option {option}"),
                AnswerChoice::Text { text } => {
                    format!("answer (text): {}", indented(text.as_str()))
                }
            };
            format!("{card} · {what}")
        }
        SendAction::Thread { card, text } => {
            format!("{card} · thread: {}", indented(text.as_str()))
        }
        SendAction::Defer { card } => format!("{card} · defer"),
        SendAction::Reopen { card } => format!("{card} · reopen"),
        SendAction::Explore { card } => format!("{card} · explore: fill a pros/cons table"),
        SendAction::WrapUp { cards } => {
            let cards: Vec<&str> = cards.iter().map(CardId::as_str).collect();
            format!(
                "wrap up · take your recommendation on {}, then post your Resolution card",
                cards.join(", ")
            )
        }
        SendAction::PrototypeFeedback { text } => {
            format!("prototype feedback: {}", indented(text.as_str()))
        }
    }
}

/// Bernardo's text, each line after the first indented by two spaces.
fn indented(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .collect::<Vec<_>>()
        .join("\n  ")
}

/// A time as UTC ISO 8601 with milliseconds (`2026-09-30T09:05:00.000Z`).
fn iso_time(at: EpochMs) -> String {
    i64::try_from(at.0)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map_or_else(
            || at.0.to_string(),
            |t| t.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        )
}

/// A resolved room's ADR: the path its Record names and the title its
/// Resolution card gives.
pub fn room_adr(record: &RoomRecord) -> Option<(AbsPath, Option<Line>)> {
    if record.status != RoomStatus::Resolved {
        return None;
    }
    let Some(RoomResolution::Adr { path }) = &record.resolution else {
        return None;
    };
    let title =
        record
            .cards
            .iter()
            .rev()
            .find_map(|c| match c.resolution.as_ref().map(|r| &r.adr) {
                Some(ResolutionAdr::Adr { title }) => Some(title.clone()),
                Some(ResolutionAdr::TermsOnly) | None => None,
            });
    Some((path.clone(), title))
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

    use super::*;

    fn effort() -> EffortId {
        EffortId::try_from("e-2026-12-12").unwrap()
    }

    /// A room Record write from `[writer, at, op]`.
    fn room_write(line: &Value) -> RoomWrite {
        let write = json!({ "v": 2, "at": line[1], "effort": "e-2026-12-12", "writer": line[0], "op": line[2] });
        serde_json::from_value(write).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    fn create(at: u64, thread: &str) -> Value {
        json!(["room:04", at, {
            "verb": "create",
            "address": { "harness": "claude-t3", "threadId": thread },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": "decision:04", "name": "room-4", "kind": "grilling", "type": "technical",
            "resolvedPath": "/r/.scratch/RESOLVED-04.md"
        }])
    }

    fn patch(at: u64, thread: &str, patch: Value) -> Value {
        json!(["room:04", at, {
            "verb": "patch",
            "address": { "harness": "claude-t3", "threadId": thread },
            "patch": patch
        }])
    }

    fn fold(lines: &[Value]) -> (FoldedRoom, Option<String>) {
        let mut folded = FoldedRoom::empty(effort(), RoomNumber::try_from("04").unwrap());
        let mut last = None;
        for line in lines {
            last = apply_room_write(&mut folded, &room_write(line))
                .err()
                .map(|e| e.to_string());
        }
        (folded, last)
    }

    /// The patch engine's rules: null deletes, keys merge one level deep,
    /// Cards are keyed by id, threads append with the write's time, and
    /// `since` moves only with the status. Ported from matt-board's
    /// test/seam1/05-rooms.test.ts.
    #[test]
    fn patches_merge_by_the_engine_rules() {
        let (folded, refused) = fold(&[
            create(1, "t-r"),
            patch(
                2,
                "t-r",
                json!({ "status": "waiting", "cards": [
                { "id": "1", "round": 1, "title": "First?", "options": [
                    { "letter": "A", "text": "yes" }, { "letter": "B", "text": "no" }
                ], "recommendation": { "option": "A", "text": "yes", "why": "simple" },
                  "thread": [{ "who": "agent", "text": "asking" }] }
            ] }),
            ),
            patch(
                3,
                "t-r",
                json!({ "handled": 1, "cards": [
                { "id": "1", "recommendation": null, "thread": [{ "who": "user", "text": "hm" }],
                  "explore": { "rows": [{ "option": "A", "pros": "p", "cons": "c" }] } },
                { "id": "2", "round": 2, "title": "Second?" }
            ] }),
            ),
        ]);
        assert_eq!(refused, None);
        let record = folded.record.unwrap();
        assert_eq!(
            (record.status, record.since, record.handled),
            (RoomStatus::Waiting, EpochMs(2), 1)
        );
        assert_eq!(record.cards.len(), 2);
        let first = &record.cards[0];
        assert_eq!(first.recommendation, None);
        assert_eq!(first.options.len(), 2);
        assert_eq!(
            first
                .thread
                .iter()
                .map(|e| (e.text.as_str(), e.at.0))
                .collect::<Vec<_>>(),
            [("asking", 2), ("hm", 3)]
        );
        assert_eq!(first.explore.as_ref().map(|e| e.at), Some(EpochMs(3)));
        assert_eq!(record.cards[1].status, CardStatus::Open);
        assert_eq!(folded.writes, 3);
    }

    /// A re-launched room's create stamps its new thread and keeps every
    /// Card; a patch from another thread is refused. Ported from matt-board's
    /// test/seam1/05-rooms.test.ts ("a re-spawned room keeps its Cards").
    #[test]
    fn a_relaunch_keeps_the_cards_and_moves_the_thread() {
        let (folded, refused) = fold(&[
            create(1, "t-old"),
            patch(
                2,
                "t-old",
                json!({ "cards": [{ "id": "1", "round": 1, "title": "Q" }] }),
            ),
            create(3, "t-new"),
            patch(4, "t-new", json!({ "status": "waiting" })),
        ]);
        assert_eq!(refused, None);
        let record = folded.record.unwrap();
        assert_eq!(record.cards.len(), 1);
        assert_eq!(record.address.unwrap().thread_id.as_str(), "t-new");
        assert_eq!(record.status, RoomStatus::Waiting);
    }

    /// Each refusal is one line and leaves the Record unchanged. Ported
    /// from matt-board's test/seam1/05-rooms.test.ts and
    /// 24-resolution-accept.test.ts.
    #[test]
    fn each_refusal_is_one_line_and_changes_nothing() {
        let resolved = patch(
            5,
            "t-r",
            json!({ "status": "resolved", "resolution": { "kind": "terms-only" } }),
        );
        let table: Vec<(Vec<Value>, &str)> = vec![
            (
                vec![patch(1, "t-r", json!({}))],
                "room 04 has no Record yet: its first write is room create",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(2, "t-other", json!({ "status": "waiting" })),
                ],
                "room 04's Record belongs to room-4 on thread t-r; a re-launched room runs room create first",
            ),
            (
                vec![
                    create(1, "t-r"),
                    resolved.clone(),
                    patch(6, "t-r", json!({ "status": "working" })),
                ],
                "room 04 is resolved: its status never changes again",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(2, "t-r", json!({ "handled": 3 })),
                    patch(3, "t-r", json!({ "handled": 2 })),
                ],
                "handled only goes up (it is 3, not 2)",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(2, "t-r", json!({ "cards": [{ "id": "9", "body": "x" }] })),
                ],
                "no Card 9 in the Record (ids: none yet); a new Card needs round and title",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(2, "t-r", json!({ "prototype": { "question": "q" } })),
                ],
                "a new Prototype needs branch, file, version",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(2, "t-r", json!({ "status": "resolved" })),
                ],
                "resolution: a resolved room names its ADR or terms only",
            ),
            (
                vec![
                    create(1, "t-r"),
                    patch(
                        2,
                        "t-r",
                        json!({ "cards": [{ "id": "1", "round": 1, "title": "t", "dependsOn": ["7"] }] }),
                    ),
                ],
                "cards: Card 1: no Card 7",
            ),
            (
                vec![create(1, "t-r"), {
                    let mut c = create(2, "t-r");
                    c[2]["kind"] = json!("prototype");
                    c
                }],
                "room 04 is a grilling room: a create never changes its kind",
            ),
            (
                vec![create(1, "t-r"), {
                    let mut c = create(2, "t-r");
                    c[2]["type"] = json!("domain");
                    c
                }],
                "room 04 is a technical room: a create never changes its type",
            ),
            (
                vec![{
                    let mut c = create(1, "t-r");
                    c[0] = json!("room:05");
                    c
                }],
                "a write by room:05 in room:04's Record",
            ),
        ];
        for (lines, expected) in table {
            let (before, _) = fold(&lines[..lines.len() - 1]);
            let (after, refused) = fold(&lines);
            assert_eq!(refused.as_deref(), Some(expected), "{lines:?}");
            assert_eq!(before, after, "{expected}");
        }
    }

    /// The Prototype starts with its four fields, stamps `versionAt` when
    /// the version moves, never goes down, and its feedback appends.
    /// Ported from matt-board's test/seam1/26-prototype (fold half).
    #[test]
    fn the_prototype_versions_only_go_up() {
        let mut c = create(1, "t-r");
        c[2]["kind"] = json!("prototype");
        let proto = json!({ "question": "Which layout?", "branch": "UI", "file": "/r/p.html", "version": 1 });
        // After the first Prototype: the later patches, and (version,
        // versionAt, feedback, note) or the refusal.
        type Outcome = Result<(u32, u64, usize, &'static str), &'static str>;
        type Got = Result<(u32, u64, usize, String), String>;
        let table: Vec<(Vec<Value>, Outcome)> = vec![
            (
                vec![
                    patch(
                        3,
                        "t-r",
                        json!({ "prototype": { "note": "tweak", "feedback": [{ "who": "user", "text": "bigger" }] } }),
                    ),
                    patch(4, "t-r", json!({ "prototype": { "version": 2 } })),
                ],
                Ok((2, 4, 1, "tweak")),
            ),
            (
                vec![
                    patch(3, "t-r", json!({ "prototype": { "version": 3 } })),
                    patch(4, "t-r", json!({ "prototype": { "version": 2 } })),
                ],
                Err("the Prototype's version only goes up (it is 3, not 2)"),
            ),
        ];
        for (i, (later, expected)) in table.into_iter().enumerate() {
            let mut lines = vec![c.clone(), patch(2, "t-r", json!({ "prototype": proto }))];
            lines.extend(later);
            let (folded, refused) = fold(&lines);
            let got: Got = match refused {
                Some(refusal) => Err(refusal),
                None => {
                    let p = folded.record.unwrap().prototype.unwrap();
                    Ok((
                        p.version.get(),
                        p.version_at.0,
                        p.feedback.len(),
                        p.note.to_string(),
                    ))
                }
            };
            let expected: Got = expected
                .map(|(v, at, f, note)| (v, at, f, note.to_owned()))
                .map_err(str::to_owned);
            assert_eq!(got, expected, "row {i}");
        }
    }

    /// A broken line breaks the Cards it names until a later line that
    /// folds names them; a line naming none breaks the room until a later
    /// line folds. Ported from matt-board's test/seam1/06-revalidate.test.ts
    /// ("a broken room line").
    #[test]
    fn broken_lines_break_their_cards_until_healed() {
        let source = RoomSource {
            room: RoomNumber::try_from("04").unwrap(),
            record: vec![
                Entry::read(1, room_write(&create(1, "t-r"))),
                Entry::read(
                    2,
                    room_write(&patch(
                        2,
                        "t-r",
                        json!({ "cards": [
                    { "id": "1", "round": 1, "title": "Q1" }, { "id": "2", "round": 1, "title": "Q2" }
                ] }),
                    )),
                ),
                Entry::Broken {
                    line: 3,
                    error: "cards: bad".to_owned(),
                    at: Some(EpochMs(3)),
                    raw: Some(
                        json!({ "op": { "patch": { "cards": [{ "id": "1" }, { "id": "2" }] } } }),
                    ),
                },
                Entry::Broken {
                    line: 4,
                    error: "not JSON".to_owned(),
                    at: Some(EpochMs(4)),
                    raw: None,
                },
                Entry::read(
                    5,
                    room_write(&patch(
                        5,
                        "t-r",
                        json!({ "cards": [{ "id": "2", "body": "fixed" }] }),
                    )),
                ),
            ],
            sends: Vec::new(),
        };
        // At each moment: broken lines, the broken Cards, the broken room's line.
        type Case = (Option<u64>, usize, Vec<&'static str>, Option<u32>);
        let table: [Case; 3] = [
            (Some(2), 0, vec![], None),
            (Some(4), 2, vec!["1", "2"], Some(4)),
            (None, 2, vec!["1"], None),
        ];
        for (moment, broken, cards, room) in table {
            let fold = fold_room(&source, &effort(), moment.map(EpochMs));
            let got = (
                fold.broken.len(),
                fold.broken_cards
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                fold.broken_room.map(|b| b.line),
            );
            assert_eq!(got, (broken, cards, room), "at {moment:?}");
        }
    }

    /// A Send log line from JSON.
    fn send_log(line: Value) -> SendLogLine {
        serde_json::from_value(line.clone()).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    fn sent(n: u32, at: u64, actions: Value) -> Entry<SendLogLine> {
        Entry::read(
            n,
            send_log(json!({ "type": "send", "v": 2, "n": n, "at": at,
                "address": { "harness": "codex-t3", "threadId": "t-r" }, "actions": actions })),
        )
    }

    /// Every Send above the handled mark, once each, in number order; a
    /// `delivered` or broken line carries none. Ported from matt-board's
    /// test/seam1/07-send.test.ts ("a queued Send and replay through room
    /// pending").
    #[test]
    fn pending_sends_are_those_above_handled_once_each_in_number_order() {
        let defer = |card: &str| json!([{ "kind": "defer", "card": card }]);
        let log = vec![
            sent(3, 30, defer("3")),
            sent(1, 10, defer("1")),
            Entry::read(
                3,
                send_log(json!({ "type": "delivered", "v": 2, "n": 1, "at": 11 })),
            ),
            sent(2, 20, defer("2")),
            sent(1, 12, defer("1b")),
            Entry::Broken {
                line: 6,
                error: "not JSON".to_owned(),
                at: None,
                raw: None,
            },
        ];
        // (handled, the numbers and times printed)
        let table: [(u32, Vec<(u32, u64)>); 4] = [
            (0, vec![(1, 10), (2, 20), (3, 30)]),
            (1, vec![(2, 20), (3, 30)]),
            (3, vec![]),
            (9, vec![]),
        ];
        for (handled, expected) in table {
            let got: Vec<(u32, u64)> = pending_sends(&log, handled)
                .iter()
                .map(|s| (s.n.get(), s.at.0))
                .collect();
            assert_eq!(got, expected, "handled {handled}");
        }
    }

    fn delivered(n: u32, at: u64) -> Entry<SendLogLine> {
        Entry::read(
            n,
            send_log(json!({ "type": "delivered", "v": 2, "n": n, "at": at })),
        )
    }

    /// Room 04's source from its Record's lines and its Send log.
    fn source(lines: &[Value], sends: Vec<Entry<SendLogLine>>) -> RoomSource {
        RoomSource {
            room: RoomNumber::try_from("04").unwrap(),
            record: lines
                .iter()
                .enumerate()
                .map(|(i, l)| Entry::read(u32::try_from(i).unwrap() + 1, room_write(l)))
                .collect(),
            sends,
        }
    }

    /// A room's outstanding Send: the lowest Send above its handled mark,
    /// queued until its `delivered` line, then with the room; none once the
    /// room handled it; a moment sees only the lines logged by then.
    #[test]
    fn a_rooms_outstanding_send() {
        let defer = json!([{ "kind": "defer", "card": "1" }]);
        let log = vec![
            sent(1, 10, defer.clone()),
            delivered(1, 12),
            sent(2, 20, defer.clone()),
        ];
        // (handled, moment, the Send and when it was delivered)
        type Row = (u32, Option<u64>, Option<(u32, Option<u64>)>);
        let table: [Row; 6] = [
            (0, None, Some((1, Some(12)))),
            (0, Some(11), Some((1, None))),
            (0, Some(9), None),
            (1, None, Some((2, None))),
            (2, None, None),
            (5, None, None),
        ];
        for (handled, moment, expected) in table {
            let got = outstanding_send(&log, handled, moment.map(EpochMs))
                .map(|s| (s.n.get(), s.delivered.map(|d| d.0)));
            assert_eq!(got, expected, "handled {handled} at {moment:?}");
        }
    }

    /// Each Card's Send state (ADR 0046), from the Send log and the Record:
    /// sent while a Send the room has not handled carries it (queued, then
    /// with the room); taken in once the room records the answer, when it
    /// recorded it; asked back when the last handled Send naming it carried
    /// an answer the room did not take in, with the room's thread entries
    /// since that Send; continued in the Card of a later Round that depends
    /// on it; none otherwise.
    #[test]
    fn each_cards_send_state() {
        let asked = || {
            patch(
                2,
                "t-r",
                json!({ "status": "waiting", "cards": [
                    { "id": "1", "round": 1, "title": "First?", "options": [
                        { "letter": "A", "text": "yes" }, { "letter": "B", "text": "no" } ] },
                    { "id": "2", "round": 1, "title": "Second?" }
                ] }),
            )
        };
        let b = json!({ "kind": "option", "option": "B" });
        let answer_b = json!([{ "kind": "answer", "card": "1", "answer": b }]);
        let took_b = |at: u64| {
            patch(
                at,
                "t-r",
                json!({ "handled": 1, "cards": [{ "id": "1", "status": "answered",
                    "answer": { "choice": b, "via": { "kind": "send", "n": 1 } } }] }),
            )
        };
        let option_b = AnswerChoice::Option {
            option: agent_flow_schema::vocab::OptionLetter::try_from("B").unwrap(),
        };
        let n = |n: u32| SendNumber::try_from(n).unwrap();
        let id = |c: &str| CardId::try_from(c).unwrap();
        type Row = (
            &'static str,
            Vec<Value>,
            Vec<Entry<SendLogLine>>,
            &'static str,
            Option<CardSendState>,
        );
        let table: Vec<Row> = vec![
            (
                "no Send",
                vec![create(1, "t-r"), asked()],
                vec![],
                "1",
                None,
            ),
            (
                "sent, queued",
                vec![create(1, "t-r"), asked()],
                vec![sent(1, 10, answer_b.clone())],
                "1",
                Some(CardSendState::Sent {
                    n: n(1),
                    delivered: None,
                    answer: Some(option_b.clone()),
                }),
            ),
            (
                "sent, with the room",
                vec![create(1, "t-r"), asked()],
                vec![sent(1, 10, answer_b.clone()), delivered(1, 11)],
                "1",
                Some(CardSendState::Sent {
                    n: n(1),
                    delivered: Some(EpochMs(11)),
                    answer: Some(option_b.clone()),
                }),
            ),
            (
                "sent by a Wrap up: the recommendation",
                vec![create(1, "t-r"), asked()],
                vec![sent(
                    1,
                    10,
                    json!([{ "kind": "wrap-up", "cards": ["1", "2"] }]),
                )],
                "2",
                Some(CardSendState::Sent {
                    n: n(1),
                    delivered: None,
                    answer: Some(AnswerChoice::Accept),
                }),
            ),
            (
                "sent with a thread entry alone",
                vec![create(1, "t-r"), asked()],
                vec![sent(
                    1,
                    10,
                    json!([{ "kind": "thread", "card": "2", "text": "why?" }]),
                )],
                "2",
                Some(CardSendState::Sent {
                    n: n(1),
                    delivered: None,
                    answer: None,
                }),
            ),
            (
                "another Card's Send",
                vec![create(1, "t-r"), asked()],
                vec![sent(1, 10, answer_b.clone())],
                "2",
                None,
            ),
            (
                "taken in",
                vec![create(1, "t-r"), asked(), took_b(20)],
                vec![sent(1, 10, answer_b.clone()), delivered(1, 11)],
                "1",
                Some(CardSendState::TakenIn {
                    n: n(1),
                    at: EpochMs(20),
                }),
            ),
            (
                "taken in, the time it was recorded, not a later write's",
                vec![
                    create(1, "t-r"),
                    asked(),
                    took_b(20),
                    patch(
                        30,
                        "t-r",
                        json!({ "cards": [{ "id": "1", "durable": true }] }),
                    ),
                ],
                vec![sent(1, 10, answer_b.clone())],
                "1",
                Some(CardSendState::TakenIn {
                    n: n(1),
                    at: EpochMs(20),
                }),
            ),
            (
                "asked back: the room's entries since the Send",
                vec![
                    create(1, "t-r"),
                    patch(
                        2,
                        "t-r",
                        json!({ "status": "waiting", "cards": [
                            { "id": "1", "round": 1, "title": "First?",
                              "thread": [{ "who": "agent", "text": "before" }] }
                        ] }),
                    ),
                    patch(
                        20,
                        "t-r",
                        json!({ "handled": 1, "cards": [{ "id": "1", "thread": [
                            { "who": "user", "text": "B, because" },
                            { "who": "agent", "text": "B contradicts 03" }
                        ] }] }),
                    ),
                ],
                vec![sent(1, 10, answer_b.clone()), delivered(1, 11)],
                "1",
                Some(CardSendState::AskedBack {
                    n: n(1),
                    answer: option_b.clone(),
                    thread_new: 1,
                }),
            ),
            (
                "reopened by a later Send: no trace",
                vec![
                    create(1, "t-r"),
                    asked(),
                    took_b(20),
                    patch(
                        40,
                        "t-r",
                        json!({ "handled": 2, "cards": [{ "id": "1", "status": "reopened" }] }),
                    ),
                ],
                vec![
                    sent(1, 10, answer_b.clone()),
                    sent(2, 30, json!([{ "kind": "reopen", "card": "1" }])),
                ],
                "1",
                None,
            ),
            (
                "continued in a later Round",
                vec![
                    create(1, "t-r"),
                    asked(),
                    took_b(20),
                    patch(
                        20,
                        "t-r",
                        json!({ "cards": [{ "id": "3.1", "round": 2, "title": "Then?",
                            "dependsOn": ["1"] }] }),
                    ),
                ],
                vec![sent(1, 10, answer_b.clone())],
                "1",
                Some(CardSendState::ContinuedIn { card: id("3.1") }),
            ),
            (
                "a thread entry sent on a Card already taken in: still taken in",
                vec![create(1, "t-r"), asked(), took_b(20)],
                vec![
                    sent(1, 10, answer_b.clone()),
                    sent(
                        2,
                        30,
                        json!([{ "kind": "thread", "card": "1", "text": "and C?" }]),
                    ),
                ],
                "1",
                Some(CardSendState::TakenIn {
                    n: n(1),
                    at: EpochMs(20),
                }),
            ),
            (
                "a thread entry sent on a followed-up Card: still continued",
                vec![
                    create(1, "t-r"),
                    asked(),
                    took_b(20),
                    patch(
                        20,
                        "t-r",
                        json!({ "cards": [{ "id": "3.1", "round": 2, "title": "Then?",
                            "dependsOn": ["1"] }] }),
                    ),
                ],
                vec![
                    sent(1, 10, answer_b.clone()),
                    sent(
                        2,
                        30,
                        json!([{ "kind": "thread", "card": "1", "text": "and C?" }]),
                    ),
                ],
                "1",
                Some(CardSendState::ContinuedIn { card: id("3.1") }),
            ),
            (
                "a Reopen sent on an answered Card: sent, no answer",
                vec![create(1, "t-r"), asked(), took_b(20)],
                vec![
                    sent(1, 10, answer_b.clone()),
                    sent(2, 30, json!([{ "kind": "reopen", "card": "1" }])),
                ],
                "1",
                Some(CardSendState::Sent {
                    n: n(2),
                    delivered: None,
                    answer: None,
                }),
            ),
            (
                "a new answer sent on an answered Card: sent",
                vec![create(1, "t-r"), asked(), took_b(20)],
                vec![
                    sent(1, 10, answer_b.clone()),
                    sent(
                        2,
                        30,
                        json!([{ "kind": "reopen", "card": "1" },
                            { "kind": "answer", "card": "1", "answer": b }]),
                    ),
                ],
                "1",
                Some(CardSendState::Sent {
                    n: n(2),
                    delivered: None,
                    answer: Some(option_b.clone()),
                }),
            ),
            (
                "answered in the room's conversation",
                vec![
                    create(1, "t-r"),
                    asked(),
                    patch(
                        20,
                        "t-r",
                        json!({ "cards": [{ "id": "1", "status": "answered",
                            "answer": { "choice": b, "via": { "kind": "conversation" } } }] }),
                    ),
                ],
                vec![],
                "1",
                None,
            ),
        ];
        let state = |lines: &[Value], log: &[Entry<SendLogLine>], card: &str, read_only| {
            let fold = fold_room(&source(lines, Vec::new()), &effort(), None);
            assert!(fold.broken.is_empty(), "{card}: {:?}", fold.broken);
            let record = fold.folded.record.as_ref().unwrap();
            let card = record.cards.iter().find(|c| c.id == id(card)).unwrap();
            card_send_state(record, &fold.answered_at, log, card, read_only)
        };
        for (name, lines, log, card, expected) in table {
            assert_eq!(state(&lines, &log, card, false), expected, "{name}");
        }

        // Asked back, then only a thread entry in a later handled Send: the
        // trace stays on the Send that carried his answer, and the room's
        // entries count from it.
        let asked_twice = [
            create(1, "t-r"),
            asked(),
            patch(
                20,
                "t-r",
                json!({ "handled": 1, "cards": [{ "id": "1", "thread": [{ "who": "agent", "text": "Why B?" }] }] }),
            ),
            patch(
                40,
                "t-r",
                json!({ "handled": 2, "cards": [{ "id": "1", "thread": [
                    { "who": "user", "text": "Because." }, { "who": "agent", "text": "And then?" }
                ] }] }),
            ),
        ];
        let log = vec![
            sent(1, 10, answer_b.clone()),
            sent(
                2,
                30,
                json!([{ "kind": "thread", "card": "1", "text": "Because." }]),
            ),
        ];
        assert_eq!(
            state(&asked_twice, &log, "1", false),
            Some(CardSendState::AskedBack {
                n: n(1),
                answer: option_b.clone(),
                thread_new: 2,
            })
        );

        // A read-only room never handles its Send: no Card shows it sent.
        let lines = [create(1, "t-r"), asked()];
        let log = vec![sent(1, 10, answer_b.clone())];
        assert_eq!(state(&lines, &log, "1", true), None);
    }

    /// A Send's body: the count and the time, then one line per action, a
    /// line break in Bernardo's text continued indented. Ported from
    /// matt-board's schema/src/send-format.ts.
    #[test]
    fn a_sends_body_is_one_line_per_action() {
        let at = 1_759_223_100_000; // 2025-09-30T09:05:00.000Z
        let table: [(Value, &str); 4] = [
            (
                json!([{ "kind": "defer", "card": "4.4" }]),
                "1 action · 2025-09-30T09:05:00.000Z\n4.4 · defer",
            ),
            (
                json!([
                    { "kind": "answer", "card": "4.1", "answer": { "kind": "accept" } },
                    { "kind": "answer", "card": "4.2", "answer": { "kind": "option", "option": "A" } },
                    { "kind": "answer", "card": "4.3", "answer": { "kind": "text", "text": "One\r\ntwo" } },
                ]),
                "3 actions · 2025-09-30T09:05:00.000Z\n4.1 · answer: accept your recommendation\n4.2 · answer: option A\n4.3 · answer (text): One\n  two",
            ),
            (
                json!([
                    { "kind": "thread", "card": "4.1", "text": "a\nb" },
                    { "kind": "reopen", "card": "4.3" },
                    { "kind": "explore", "card": "4.5" },
                ]),
                "3 actions · 2025-09-30T09:05:00.000Z\n4.1 · thread: a\n  b\n4.3 · reopen\n4.5 · explore: fill a pros/cons table",
            ),
            (
                json!([
                    { "kind": "wrap-up", "cards": ["4.4", "4.5"] },
                    { "kind": "prototype-feedback", "text": "Louder." },
                ]),
                "2 actions · 2025-09-30T09:05:00.000Z\nwrap up · take your recommendation on 4.4, 4.5, then post your Resolution card\nprototype feedback: Louder.",
            ),
        ];
        for (actions, expected) in table {
            let actions: Vec<SendAction> = serde_json::from_value(actions).unwrap();
            assert_eq!(send_body_for(EpochMs(at), &actions, None), expected);
        }
    }

    /// An accept on the Resolution card reads `resolution accepted`; an
    /// accept on an ordinary Card still takes the recommendation, whatever
    /// the Resolution card's id (Bernardo, 2026-12-15).
    #[test]
    fn accepting_the_resolution_card_reads_resolution_accepted() {
        let at = 1_759_223_100_000; // 2025-09-30T09:05:00.000Z
        let resolution = |id: &str| {
            json!({ "id": id, "round": 2, "title": "Resolve", "resolution": {
                "decision": "Done.", "adr": { "kind": "terms-only" }, "terms": [], "assumptions": [] } })
        };
        let accept =
            |card: &str| json!({ "kind": "answer", "card": card, "answer": { "kind": "accept" } });
        // (the Record's Cards, the Send's actions, its lines after the head)
        let table: [(Value, Value, &str); 3] = [
            (
                json!([{ "id": "4.1", "round": 1, "title": "Q?" }, resolution("R")]),
                json!([accept("R")]),
                "R · answer: resolution accepted",
            ),
            (
                json!([{ "id": "4.1", "round": 1, "title": "Q?" }, resolution("R2")]),
                json!([accept("4.1"), accept("R2")]),
                "4.1 · answer: accept your recommendation\nR2 · answer: resolution accepted",
            ),
            (
                json!([{ "id": "R", "round": 1, "title": "Not the Resolution card" }]),
                json!([accept("R")]),
                "R · answer: accept your recommendation",
            ),
        ];
        for (cards, actions, expected) in table {
            let (folded, refused) =
                fold(&[create(1, "t-r"), patch(2, "t-r", json!({ "cards": cards }))]);
            assert_eq!(refused, None);
            let record = folded.record.unwrap();
            let actions: Vec<SendAction> = serde_json::from_value(actions).unwrap();
            let resolution = |id: &CardId| {
                record
                    .cards
                    .iter()
                    .any(|c| &c.id == id && c.resolution.is_some())
            };
            let body = send_text(EpochMs(at), &actions, &resolution);
            let lines: Vec<&str> = body.splitn(2, '\n').collect();
            assert_eq!(lines[1], expected);
        }
    }

    /// A resolved room's ADR is the path its Record names, titled by its
    /// Resolution card. Ported from matt-board's
    /// test/seam1/24-resolution-accept.test.ts.
    #[test]
    fn a_resolved_room_names_its_adr() {
        let (folded, _) = fold(&[
            create(1, "t-r"),
            patch(
                2,
                "t-r",
                json!({ "cards": [{ "id": "R", "round": 1, "title": "Resolution",
                "resolution": { "decision": "We do X", "adr": { "kind": "adr", "title": "Do X" }, "terms": [], "assumptions": [] } }] }),
            ),
            patch(
                3,
                "t-r",
                json!({ "status": "resolved", "resolution": { "kind": "adr", "path": "/r/docs/adr/0042-x.md" } }),
            ),
        ]);
        let record = folded.record.unwrap();
        let (path, title) = room_adr(&record).unwrap();
        assert_eq!(path.as_str(), "/r/docs/adr/0042-x.md");
        assert_eq!(title.map(|t| t.to_string()), Some("Do X".to_owned()));
    }
}
