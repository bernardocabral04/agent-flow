//! The push plan (PSH-1; ADR 0020, 0035; spec "Pushes"): which pushes go, to
//! which device and when, decided by one pure function, [`plan_pushes`],
//! over the efforts' Requires attention, each device's push settings,
//! presence and quiet hours, what was already pushed, and now. The daemon's
//! senders only send; [`next_push_at`] says when the plan may change with no
//! other event, and [`kept_pushes`] what the daemon keeps of it.
//!
//! **The events table** (ADR 0035). A push is born when something starts to
//! Require attention, plus any thread, a lane's included, that starts
//! waiting on a permission prompt in T3:
//!
//! | Event | Push |
//! |---|---|
//! | A room starts waiting (it opened, or a new Round after a Send) | Normal |
//! | An FYI ask | Normal |
//! | A hard stop, a Consent ask, a Secret Card | Normal; Emergency if no Allowed device opens the effort within 30 min |
//! | The PR is ready (the hand-back, a `pr` ask) | Normal |
//! | A thread waiting on a permission prompt | Normal, never escalating |
//! | Main down, Drill late | Normal; Emergency after 30 min unseen, at any hour |
//! | A merge, a finished effort, an Offline environment, any lane event | nothing |
//!
//! A room with a Send of Bernardo's outstanding (queued, or with the room
//! until it handles it) Requires no attention, so it is never pushed (ADR
//! 0046; CHIP-17): its Round is pushed once the room handles the Send and
//! waits again.
//!
//! An item is the attention item at its start (`<id>@<since>`), so a room's
//! new Round is a new push and an alarm raised again as the same alarm (its
//! first `since` kept) is not. The alarm is the model's `alarm`, which the
//! watchdog hands in as it decided it (and leaves out an alarm that stands
//! from before its first start: never pushed for that spell).
//!
//! **Who gets it.** A Normal push goes by Web Push to every device that
//! takes pushes (opted in, with a subscription). Nobody gets it while an
//! Allowed device's presence shows its effort visible: the item is kept as
//! on screen and never pushed Normal (the Emergency clock runs anyway). With
//! no device taking pushes it is kept as reaching no device. A device that
//! starts taking pushes later gets nothing already pushed to another. An
//! Emergency push goes once by Pushover, carrying only the effort's title, a
//! one-line reason and the link, never anything from a Card.
//!
//! **Quiet hours** (per device). They hold that device's Normal pushes,
//! alarms aside. When they end, the device gets one summary, `N things wait
//! for you`, linking to home, of the items held for it that still
//! wait; nothing when none does.
//!
//! **Escalation.** A hard stop, a Consent ask or a Secret Card that no
//! Allowed device opened since it began becomes Emergency
//! [`EMERGENCY_AFTER`] after it began, except while every device that takes
//! pushes is in its quiet hours; its 30 minutes then restart when the first
//! leaves them. An alarm becomes Emergency [`EMERGENCY_AFTER`] unseen, at
//! any hour. Opening the effort on an Allowed device acknowledges what the
//! open could show: an alarm only while it stood, from when the watchdog
//! last raised it (which may come after its `since`) or in an earlier stand
//! of the same alarm (an open then still holds, ADR 0020's anti-spam rules);
//! any other item from its `since` ([`alarm_acknowledged`]).
//!
//! **ADR 0020's anti-spam rules.** One push per alarm (an item is pushed
//! once per device, and Emergency once). Alarms that start within
//! [`PUSH_GATHERING`] of each other share one push: the Normal push goes
//! [`PUSH_GATHERING`] after the first not yet pushed, for every one standing
//! then, and alarms escalating within [`PUSH_GATHERING`] of each other share
//! one Emergency. Nothing is pushed when an item clears, and nothing in the
//! first [`DAEMON_START_GRACE`] after a daemon start. What was pushed is
//! kept while its item waits, and [`SAME_ALARM`] after it stops, so a
//! restart never repeats a push and an alarm that returns is not pushed
//! again.
//!
//! **A push not sent** (the service refused it, did not answer, or has no
//! keys) stays owed: it is tried again [`PUSH_RETRY`] after, to the same
//! place, while its item waits and no Allowed device opened its effort
//! since it could be shown, never more often. One sent is never sent again.
//! The daemon keeps each push as sent when the plan decides it, and marks
//! what its sender said ([`mark_outcome`]). A restart between the two (ADR
//! 0020: it neither repeats nor forgets) leaves a Normal push sent, at most
//! once, and an Emergency owed, at least once: an Emergency is kept as
//! awaiting its answer, and one still awaiting when the daemon starts is
//! read as not sent ([`after_restart`]).
//!
//! Every time it uses is a named default: the schema's (`push.rs`), and
//! [`PUSH_RETRY`].
//!
//! Ported from matt-board's `server/src/watch/watchdog.ts` (the alarms'
//! pushes); the rest is new in agent-flow (ADR 0035).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use agent_flow_schema::model::{
    Alarm, AlarmKind, AttentionSubject, BannerKind, EffortModel, MdBlock, MdInline, MdRoot,
};
use agent_flow_schema::push::{
    DAEMON_START_GRACE, EMERGENCY_AFTER, PUSH_GATHERING, PageLink, PushPayload, QuietHours,
    SAME_ALARM, emergency, normal,
};
use agent_flow_schema::routes::DeviceId;
use agent_flow_schema::vocab::{AskKind, EffortId, EpochMs, Line};
use agent_flow_schema::words::{
    PERMISSION_PROMPT, ask_kind_word, banner_title, quiet_summary_text,
};
use serde::{Deserialize, Serialize};

use crate::graph::one_line;

/// How long after a push not sent it is tried again (main's ruling on
/// ticket 64; matt-board's `51-pushes` tried again once a minute).
pub const PUSH_RETRY: Duration = Duration::from_secs(60);

/// One device paired with this Environment, as the push plan reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushDevice {
    /// The device.
    pub device: DeviceId,
    /// It takes pushes: opted in, with a Web Push subscription.
    pub takes_pushes: bool,
    /// Its quiet hours.
    pub quiet: Option<QuietHours>,
}

/// Where a push went.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PushTarget {
    /// A device, by Web Push (Normal).
    Device(DeviceId),
    /// Pushover (Emergency).
    Pushover,
}

/// One item's push as the watchdog keeps it: what it was for, where it
/// went (`None`: nowhere, kept so it is never pushed), when, how urgent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    /// The item, `<attention id>@<since>`.
    pub item: String,
    /// Where it went; `None` when nothing was sent (on screen, or no device).
    pub to: Option<PushTarget>,
    /// When.
    pub at: EpochMs,
    /// How urgent it was.
    pub urgency: Urgency,
    /// Since when its item no longer waits; it is forgotten
    /// [`SAME_ALARM`] after.
    #[serde(default)]
    pub gone_since: Option<EpochMs>,
    /// Its sender said it was not sent: it is owed, and tried again
    /// [`PUSH_RETRY`] after `at`.
    #[serde(default)]
    pub not_sent: bool,
    /// An Emergency decided whose answer has not come yet.
    #[serde(default)]
    pub awaiting: bool,
}

/// How urgent a push is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Urgency {
    /// By Web Push.
    Normal,
    /// By Pushover.
    Emergency,
}

/// Why nothing is sent for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// An Allowed device showed its effort visible when it started.
    OnScreen,
    /// No device takes pushes.
    NoDevice,
}

/// One decision of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedPush {
    /// A push to send now.
    Send {
        /// Where.
        to: PushTarget,
        /// Normal or Emergency.
        urgency: Urgency,
        /// The items it is for.
        items: Vec<String>,
        /// The efforts whose alarm it is for.
        alarms: Vec<EffortId>,
        /// What it carries.
        payload: PushPayload,
    },
    /// Nothing to send, kept so the items are never pushed Normal.
    Skip {
        /// The items.
        items: Vec<String>,
        /// The efforts whose alarm they are.
        alarms: Vec<EffortId>,
        /// Why.
        why: Skip,
    },
}

impl PlannedPush {
    /// The items it is for.
    pub fn items(&self) -> &[String] {
        match self {
            PlannedPush::Send { items, .. } | PlannedPush::Skip { items, .. } => items,
        }
    }

    /// The efforts whose alarm it is for.
    pub fn alarms(&self) -> &[EffortId] {
        match self {
            PlannedPush::Send { alarms, .. } | PlannedPush::Skip { alarms, .. } => alarms,
        }
    }
}

/// When an Allowed device last opened an effort, and the effort's standing
/// alarm as the open is read against it: the open acknowledges the alarm
/// only if it came while the alarm stood ([`alarm_acknowledged`];
/// [`acknowledges`] reads the same rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The effort.
    pub effort: EffortId,
    /// When.
    pub at: EpochMs,
    /// The effort's standing alarm, as the watchdog keeps it; `None` when
    /// none stands.
    pub alarm: Option<StandingAlarm>,
}

/// What the watchdog keeps of one effort that a new open is read against
/// ([`acknowledges`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptOpen {
    /// When an Allowed device last opened it, as kept; `None`: never.
    pub opened: Option<EpochMs>,
    /// Its standing alarm, as the watchdog keeps it; `None` when none
    /// stands.
    pub alarm: Option<StandingAlarm>,
}

/// What the watchdog keeps of a standing alarm that an open is read against
/// ([`alarm_acknowledged`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingAlarm {
    /// When the watchdog last raised it: for the same alarm raised again,
    /// then.
    pub raised_at: EpochMs,
    /// An Allowed device's open acknowledged it while it stood, before it
    /// last cleared (the watchdog notes it as the alarm clears).
    pub acknowledged: bool,
}

/// Whether an alarm dated `since` (`alarm`, as the watchdog keeps it) is
/// acknowledged by an open at `open` (ADR 0020, 0035: an open acknowledges
/// only what it showed): one that came while the alarm stood, at or after
/// its last raise and its `since`, or one made in an earlier stand of the
/// same alarm (`acknowledged`), which holds when it is raised again (ADR
/// 0020's anti-spam rules: one alarm, pushed once). An open in the gap
/// after it cleared never showed it. Pure.
///
/// The one rule read by [`acknowledges`], by the plan's `opened_since`, and
/// by the watchdog as an alarm clears, with the open it kept by then: one
/// kept before the clear that came at or after the raise came while the
/// alarm stood.
pub fn alarm_acknowledged(alarm: StandingAlarm, since: EpochMs, open: Option<EpochMs>) -> bool {
    alarm.acknowledged || open.is_some_and(|open| open >= alarm.raised_at.max(since))
}

/// What the push plan reads.
#[derive(Debug, Clone, Copy)]
pub struct PushInputs<'a> {
    /// Every watched effort's model, its Requires attention included, its
    /// `alarm` the watchdog's.
    pub efforts: &'a [EffortModel],
    /// Every device paired with this Environment.
    pub devices: &'a [PushDevice],
    /// The efforts an Allowed device's presence shows visible now.
    pub visible: &'a [EffortId],
    /// When an Allowed device last opened each effort.
    pub opened: &'a [Opened],
    /// What was already pushed.
    pub pushed: &'a [Pushed],
    /// When the daemon started.
    pub started_at: EpochMs,
    /// The daemon's clock.
    pub now: EpochMs,
}

/// The pushes to send now, and the items kept as not pushed. Pure.
pub fn plan_pushes(inputs: &PushInputs<'_>) -> Vec<PlannedPush> {
    let now = inputs.now;
    if now < later(inputs.started_at, DAEMON_START_GRACE) {
        return Vec::new();
    }
    let waiting = waiting(inputs.efforts);
    let devices: Vec<&PushDevice> = inputs.devices.iter().filter(|d| d.takes_pushes).collect();
    let mut out = Vec::new();

    // Normal pushes, alarms aside: per device, held in its quiet hours.
    let mut summaries: BTreeMap<&DeviceId, Vec<&Waiting<'_>>> = BTreeMap::new();
    for w in waiting.iter().filter(|w| !w.is_alarm()) {
        let entries = entries(inputs.pushed, &w.key);
        if entries.iter().any(|e| e.to.is_none()) {
            continue;
        }
        // Never sent anywhere: on screen or with no device, it never will be.
        if !entries.iter().any(|e| !e.not_sent)
            && let Some(why) = skip(inputs, &devices, w)
        {
            out.push(PlannedPush::Skip {
                items: vec![w.key.clone()],
                alarms: Vec::new(),
                why,
            });
            continue;
        }
        // Sent somewhere before: still, no Normal push or summary while a
        // device shows its effort (ADR 0035).
        if inputs.visible.contains(&w.model.effort) {
            continue;
        }
        for d in &devices {
            let target = PushTarget::Device(d.device.clone());
            let retry = match target_state(inputs, w, &target) {
                TargetState::Never => false,
                TargetState::RetryAt(at) if at <= now => true,
                TargetState::Done | TargetState::RetryAt(_) => continue,
            };
            let quiet = d.quiet.as_ref();
            if quiet.is_some_and(|q| is_quiet(q, now)) {
                continue;
            }
            if quiet
                .and_then(|q| last_end(q, now))
                .is_some_and(|end| end > w.since)
            {
                summaries.entry(&d.device).or_default().push(w);
            } else if (entries.is_empty() || retry)
                && let Some(payload) = w.normal()
            {
                out.push(PlannedPush::Send {
                    to: target,
                    urgency: Urgency::Normal,
                    items: vec![w.key.clone()],
                    alarms: Vec::new(),
                    payload,
                });
            }
        }
    }
    for (device, held) in summaries {
        if let Some(payload) = summary(&held) {
            out.push(PlannedPush::Send {
                to: PushTarget::Device(device.clone()),
                urgency: Urgency::Normal,
                items: held.iter().map(|w| w.key.clone()).collect(),
                alarms: Vec::new(),
                payload,
            });
        }
    }

    // The alarms' Normal push: gathered, at any hour. Only alarms never
    // pushed gather, PUSH_GATHERING after the first of them.
    let fresh: Vec<&Waiting<'_>> = waiting
        .iter()
        .filter(|w| w.is_alarm() && entries(inputs.pushed, &w.key).is_empty())
        .collect();
    if fresh
        .iter()
        .map(|w| w.since)
        .min()
        .is_some_and(|first| now >= later(first, PUSH_GATHERING))
    {
        let mut rest = Vec::new();
        for w in fresh {
            match skip(inputs, &devices, w) {
                Some(Skip::OnScreen) => out.push(PlannedPush::Skip {
                    items: vec![w.key.clone()],
                    alarms: vec![w.model.effort.clone()],
                    why: Skip::OnScreen,
                }),
                _ => rest.push(w),
            }
        }
        let items: Vec<String> = rest.iter().map(|w| w.key.clone()).collect();
        let alarms: Vec<EffortId> = rest.iter().map(|w| w.model.effort.clone()).collect();
        if !rest.is_empty() && devices.is_empty() {
            out.push(PlannedPush::Skip {
                items,
                alarms,
                why: Skip::NoDevice,
            });
        } else if let Some(payload) = alarms_normal(&rest) {
            for d in &devices {
                out.push(PlannedPush::Send {
                    to: PushTarget::Device(d.device.clone()),
                    urgency: Urgency::Normal,
                    items: items.clone(),
                    alarms: alarms.clone(),
                    payload: payload.clone(),
                });
            }
        }
    }
    // One not sent to a device: tried again to that device at its own
    // moment, apart from any gathering.
    for d in &devices {
        let target = PushTarget::Device(d.device.clone());
        let owed: Vec<&Waiting<'_>> = waiting
            .iter()
            .filter(|w| {
                w.is_alarm()
                    && matches!(
                        target_state(inputs, w, &target),
                        TargetState::RetryAt(at) if at <= now
                    )
            })
            .collect();
        if let Some(payload) = alarms_normal(&owed) {
            out.push(PlannedPush::Send {
                to: target,
                urgency: Urgency::Normal,
                items: owed.iter().map(|w| w.key.clone()).collect(),
                alarms: owed.iter().map(|w| w.model.effort.clone()).collect(),
                payload,
            });
        }
    }

    // Emergency pushes.
    let mut alarms_due: Vec<(&Waiting<'_>, EpochMs)> = Vec::new();
    for (w, due) in escalations(inputs, &waiting, &devices) {
        if w.is_alarm() {
            alarms_due.push((w, due));
        } else if now >= due
            && let Some(payload) = emergency_of(&[w], now)
        {
            out.push(PlannedPush::Send {
                to: PushTarget::Pushover,
                urgency: Urgency::Emergency,
                items: vec![w.key.clone()],
                alarms: Vec::new(),
                payload,
            });
        }
    }
    if alarms_due.iter().any(|(_, due)| *due <= now) {
        let gathered: Vec<&Waiting<'_>> = alarms_due
            .iter()
            .filter(|(_, due)| *due <= later(now, PUSH_GATHERING))
            .map(|(w, _)| *w)
            .collect();
        if let Some(payload) = emergency_of(&gathered, now) {
            out.push(PlannedPush::Send {
                to: PushTarget::Pushover,
                urgency: Urgency::Emergency,
                items: gathered.iter().map(|w| w.key.clone()).collect(),
                alarms: gathered.iter().map(|w| w.model.effort.clone()).collect(),
                payload,
            });
        }
    }
    out
}

/// The next moment after `now` the plan may change with no other event: the
/// start grace's end, an alarm's gathering, an escalation, a push not sent
/// tried again, or a device's quiet hours ending. `None` when nothing waits for time. Pure.
pub fn next_push_at(inputs: &PushInputs<'_>) -> Option<EpochMs> {
    let now = inputs.now;
    let waiting = waiting(inputs.efforts);
    if waiting.is_empty() {
        return None;
    }
    let grace_end = later(inputs.started_at, DAEMON_START_GRACE);
    if now < grace_end {
        return Some(grace_end);
    }
    let devices: Vec<&PushDevice> = inputs.devices.iter().filter(|d| d.takes_pushes).collect();
    let mut next: Vec<EpochMs> = Vec::new();
    if let Some(first) = waiting
        .iter()
        .filter(|w| w.is_alarm() && entries(inputs.pushed, &w.key).is_empty())
        .map(|w| w.since)
        .min()
    {
        next.push(later(first, PUSH_GATHERING));
    }
    next.extend(escalations(inputs, &waiting, &devices).map(|(_, due)| due));
    for w in &waiting {
        for d in &devices {
            if let TargetState::RetryAt(at) =
                target_state(inputs, w, &PushTarget::Device(d.device.clone()))
            {
                next.push(at);
            }
        }
    }
    next.extend(
        devices
            .iter()
            .filter_map(|d| d.quiet.as_ref())
            .filter_map(|q| next_end(q, now)),
    );
    next.into_iter().filter(|at| *at > now).min()
}

/// What is kept of the pushes after `planned` was decided: every push kept,
/// each planned one added at `now` as sent (a try replacing the same place's
/// pushes not sent), each whose item no longer waits marked since when, and
/// each [`SAME_ALARM`] past that forgotten. Pure.
pub fn kept_pushes(inputs: &PushInputs<'_>, planned: &[PlannedPush]) -> Vec<Pushed> {
    let now = inputs.now;
    let waiting: BTreeSet<String> = waiting(inputs.efforts).into_iter().map(|w| w.key).collect();
    let mut kept = inputs.pushed.to_vec();
    for push in planned {
        let (to, urgency) = match push {
            PlannedPush::Send { to, urgency, .. } => (Some(to.clone()), *urgency),
            PlannedPush::Skip { .. } => (None, Urgency::Normal),
        };
        for item in push.items() {
            if to.is_some() {
                kept.retain(|e| !(e.not_sent && &e.item == item && e.to == to));
            }
            kept.push(Pushed {
                item: item.clone(),
                to: to.clone(),
                at: now,
                urgency,
                gone_since: None,
                not_sent: false,
                awaiting: to == Some(PushTarget::Pushover),
            });
        }
    }
    for entry in &mut kept {
        if waiting.contains(&entry.item) {
            entry.gone_since = None;
        } else if entry.gone_since.is_none() {
            entry.gone_since = Some(now);
        }
    }
    kept.retain(|e| {
        e.gone_since
            .is_none_or(|gone| now < later(gone, SAME_ALARM))
    });
    kept
}

/// Keeps what the sender of `push`, decided at `at`, said: no longer
/// awaiting, and when not `sent`, owed and tried again [`PUSH_RETRY`]
/// after. Pure.
pub fn mark_outcome(pushed: &mut [Pushed], push: &PlannedPush, at: EpochMs, sent: bool) {
    let PlannedPush::Send { to, items, .. } = push else {
        return;
    };
    for entry in pushed {
        if entry.at == at && entry.to.as_ref() == Some(to) && items.contains(&entry.item) {
            entry.awaiting = false;
            entry.not_sent |= !sent;
        }
    }
}

/// What a starting daemon keeps of the pushes it read: each Emergency
/// still awaiting its answer read as not sent, so it is tried again; the
/// items it was for. Pure.
pub fn after_restart(pushed: &mut [Pushed]) -> Vec<String> {
    let mut items = Vec::new();
    for entry in pushed.iter_mut().filter(|e| e.awaiting) {
        entry.awaiting = false;
        entry.not_sent = true;
        items.push(entry.item.clone());
    }
    items
}

/// Whether an Allowed device's open of `model`'s effort at `at` acknowledges
/// something the kept open (`kept.opened`) did not: an item that waits,
/// shown by `at` and not by the kept open ([`shown_by`]: an alarm from its
/// raise, any other item from its `since`). Pure.
///
/// The plan reads an open by the same rule (`opened_since`), so an open
/// that acknowledges nothing new changes no push, and the daemon keeps it
/// only when this says so: writing the watchdog's kept state makes every
/// page read its effort again, itself an open (ticket 97).
pub fn acknowledges(model: &EffortModel, kept: KeptOpen, at: EpochMs) -> bool {
    waiting(std::slice::from_ref(model)).iter().any(|w| {
        shown_by(w, kept.alarm, at)
            && kept
                .opened
                .is_none_or(|opened| !shown_by(w, kept.alarm, opened))
    })
}

/// The item an effort's alarm is, as pushes are kept for it.
pub fn alarm_item(effort: &EffortId, alarm: &Alarm) -> String {
    format!("{effort}/alarm/{}@{}", alarm.kind, alarm.since.0)
}

// ---------------------------------------------------------------------------
// What waits

/// What an item is, as the plan reads it.
#[derive(Debug, Clone, Copy)]
enum What<'a> {
    /// A room waiting for a Send: its Card's title and its room.
    Room { title: &'a MdRoot, label: &'a str },
    /// A room with no open Card: its ticket's title.
    RoomTicket { title: &'a Line, label: &'a str },
    /// One of main's open asks.
    Ask {
        kind: AskKind,
        title: Option<&'a Line>,
    },
    /// A thread waiting on a permission prompt.
    Prompt,
    /// The standing alarm.
    Alarm(&'a Alarm),
}

/// One item that waits.
#[derive(Debug, Clone)]
struct Waiting<'a> {
    key: String,
    model: &'a EffortModel,
    since: EpochMs,
    what: What<'a>,
}

impl Waiting<'_> {
    fn is_alarm(&self) -> bool {
        matches!(self.what, What::Alarm(_))
    }

    /// Whether it may become Emergency.
    fn escalates(&self) -> bool {
        match self.what {
            What::Alarm(_) => true,
            What::Ask { kind, .. } => {
                matches!(kind, AskKind::HardStop | AskKind::Consent | AskKind::Secret)
            }
            _ => false,
        }
    }

    /// Its Normal push: the Card's title under the effort's title.
    fn normal(&self) -> Option<PushPayload> {
        let title = match self.what {
            What::Room { title, .. } => plain(title),
            What::RoomTicket { title, .. } => title.to_string(),
            What::Ask { title: Some(t), .. } => t.to_string(),
            What::Ask { kind, title: None } => ask_kind_word(kind).to_owned(),
            What::Prompt => PERMISSION_PROMPT.to_owned(),
            What::Alarm(alarm) => alarm_word(alarm.kind).to_owned(),
        };
        let link = match self.what {
            What::Room { label, .. } | What::RoomTicket { label, .. } => {
                effort_link(self.model, Some(label))
            }
            _ => effort_link(self.model, None),
        };
        Some(normal(
            &line_or(&title, "Something waits for you")?,
            &effort_title(self.model)?,
            link?,
        ))
    }

    /// What it is, in Emergency's few words: `hard stop`, `Main down`.
    fn word(&self) -> &'static str {
        match self.what {
            What::Alarm(alarm) => alarm_word(alarm.kind),
            What::Ask { kind, .. } => ask_kind_word(kind),
            What::Room { .. } | What::RoomTicket { .. } => "room",
            What::Prompt => PERMISSION_PROMPT,
        }
    }
}

/// Every item that waits in a watched effort, in effort order then each
/// effort's longest-waiting-first order.
fn waiting(efforts: &[EffortModel]) -> Vec<Waiting<'_>> {
    let mut out = Vec::new();
    for model in efforts {
        let flags = &model.flags;
        if flags.legacy
            || flags.finished.is_some()
            || flags.abandoned.is_some()
            || flags.settled.is_some()
        {
            continue;
        }
        if let Some(alarm) = &model.alarm {
            out.push(Waiting {
                key: alarm_item(&model.effort, alarm),
                model,
                since: alarm.since,
                what: What::Alarm(alarm),
            });
        }
        for item in &model.attention {
            let what = match &item.subject {
                AttentionSubject::Room { room } => match &room.next_card {
                    Some(card) => What::Room {
                        title: &card.title,
                        label: &room.label,
                    },
                    None => What::RoomTicket {
                        title: &room.title,
                        label: &room.label,
                    },
                },
                AttentionSubject::Ask {
                    ask_kind, title, ..
                } => What::Ask {
                    kind: *ask_kind,
                    title: title.as_ref(),
                },
                AttentionSubject::Prompt { .. } => What::Prompt,
                // The alarm is the model's own, as the watchdog decided it.
                AttentionSubject::Down { .. } | AttentionSubject::Late { .. } => continue,
            };
            out.push(Waiting {
                key: format!("{}@{}", item.id, item.since.0),
                model,
                since: item.since,
                what,
            });
        }
    }
    out
}

/// Every push kept for `item`.
fn entries<'a>(pushed: &'a [Pushed], item: &str) -> Vec<&'a Pushed> {
    pushed.iter().filter(|p| p.item == item).collect()
}

/// Where an item stands with one place it may be pushed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetState {
    /// Nothing was pushed there.
    Never,
    /// Sent there, or not sent and acknowledged since: owed nothing.
    Done,
    /// Not sent there: tried again at this moment.
    RetryAt(EpochMs),
}

/// Where `w` stands with `target`.
fn target_state(inputs: &PushInputs<'_>, w: &Waiting<'_>, target: &PushTarget) -> TargetState {
    let mine: Vec<&Pushed> = inputs
        .pushed
        .iter()
        .filter(|p| p.item == w.key && p.to.as_ref() == Some(target))
        .collect();
    let Some(last) = mine.iter().map(|p| p.at).max() else {
        return TargetState::Never;
    };
    if mine.iter().any(|p| !p.not_sent) || opened_since(inputs, w) {
        TargetState::Done
    } else {
        TargetState::RetryAt(later(last, PUSH_RETRY))
    }
}

/// Whether an Allowed device opened `w`'s effort since it could be shown
/// ([`shown_by`]).
fn opened_since(inputs: &PushInputs<'_>, w: &Waiting<'_>) -> bool {
    inputs
        .opened
        .iter()
        .any(|o| o.effort == w.model.effort && shown_by(w, o.alarm, o.at))
}

/// Whether an open at `open` could show `w`, and so acknowledges it (ADR
/// 0020, 0035: an open acknowledges only what it showed). An alarm only
/// while it stood ([`alarm_acknowledged`]), never from its `since` alone,
/// which may come before its raise (Drill late's limit, Main down's); with
/// no standing alarm kept, from its `since`. Any other item from its
/// `since`.
fn shown_by(w: &Waiting<'_>, alarm: Option<StandingAlarm>, open: EpochMs) -> bool {
    match (w.what, alarm) {
        (What::Alarm(_), Some(alarm)) => alarm_acknowledged(alarm, w.since, Some(open)),
        _ => open >= w.since,
    }
}

/// Why an item not yet pushed gets no Normal push at all: its effort is on
/// an Allowed device's screen, or no device takes pushes.
fn skip(inputs: &PushInputs<'_>, devices: &[&PushDevice], w: &Waiting<'_>) -> Option<Skip> {
    if inputs.visible.contains(&w.model.effort) {
        Some(Skip::OnScreen)
    } else if devices.is_empty() {
        Some(Skip::NoDevice)
    } else {
        None
    }
}

/// Each item that may still become Emergency, unseen and not yet pushed
/// Emergency, with when it does. A hard stop's escalation waits while every
/// device that takes pushes is quiet, and counts from when the first left.
fn escalations<'a, 'b>(
    inputs: &'b PushInputs<'_>,
    waiting: &'b [Waiting<'a>],
    devices: &'b [&PushDevice],
) -> impl Iterator<Item = (&'b Waiting<'a>, EpochMs)> + 'b {
    let now = inputs.now;
    let all_quiet = !devices.is_empty()
        && devices
            .iter()
            .all(|d| d.quiet.as_ref().is_some_and(|q| is_quiet(q, now)));
    let quiet_ended = all_quiet_ended(devices, now);
    waiting.iter().filter_map(move |w| {
        if !w.escalates() || opened_since(inputs, w) {
            return None;
        }
        match target_state(inputs, w, &PushTarget::Pushover) {
            TargetState::Done => return None,
            // Not sent: tried again, an alarm at any hour.
            TargetState::RetryAt(at) => return (w.is_alarm() || !all_quiet).then_some((w, at)),
            TargetState::Never => {}
        }
        if w.is_alarm() {
            return Some((w, later(w.since, EMERGENCY_AFTER)));
        }
        if all_quiet {
            return None;
        }
        let from = quiet_ended.map_or(w.since, |ended| ended.max(w.since));
        Some((w, later(from, EMERGENCY_AFTER)))
    })
}

// ---------------------------------------------------------------------------
// What a push says

/// The alarms' shared Normal push.
fn alarms_normal(alarms: &[&Waiting<'_>]) -> Option<PushPayload> {
    Some(match alarms {
        [] => return None,
        [one] => {
            let reason = match one.what {
                What::Alarm(alarm) => alarm.reason.to_string(),
                _ => String::new(),
            };
            normal(
                &line_or(one.word(), "Alarm")?,
                &line_or(
                    &format!("{}: {reason}", title_text(one.model)),
                    one.model.effort.as_str(),
                )?,
                effort_link(one.model, None)?,
            )
        }
        many => normal(
            &line_or(
                &format!("Main down or Drill late on {} efforts", many.len()),
                "Alarms",
            )?,
            &titles(many)?,
            home_link()?,
        ),
    })
}

/// An Emergency push: only the effort's title, a one-line reason (`hard
/// stop for 30 min`) and the link; for several alarms, how many and each
/// effort's title and reason, linking home.
fn emergency_of(items: &[&Waiting<'_>], now: EpochMs) -> Option<PushPayload> {
    let reason = |w: &Waiting<'_>| {
        format!(
            "{} for {} min",
            w.word(),
            now.0.saturating_sub(w.since.0) / 60_000
        )
    };
    Some(match items {
        [one] => emergency(
            &effort_title(one.model)?,
            &line_or(&reason(one), "waiting")?,
            effort_link(one.model, None)?,
        ),
        many => {
            let body: Vec<String> = many
                .iter()
                .map(|w| format!("{} on {}", reason(w), title_text(w.model)))
                .collect();
            emergency(
                &line_or(&format!("{} efforts need you", many.len()), "Efforts")?,
                &line_or(&body.join(" · "), "waiting")?,
                home_link()?,
            )
        }
    })
}

/// The summary at the end of a device's quiet hours.
fn summary(held: &[&Waiting<'_>]) -> Option<PushPayload> {
    let count = u32::try_from(held.len()).unwrap_or(u32::MAX);
    Some(normal(
        &line_or(&quiet_summary_text(count), "Things wait for you")?,
        &titles(held)?,
        home_link()?,
    ))
}

/// The distinct effort titles of `items`, in order, as one line.
fn titles(items: &[&Waiting<'_>]) -> Option<Line> {
    let mut seen = BTreeSet::new();
    let names: Vec<String> = items
        .iter()
        .map(|w| title_text(w.model))
        .filter(|t| seen.insert(t.clone()))
        .collect();
    line_or(&names.join(", "), "agent-flow")
}

/// The alarm's word: `Main down`, `Drill late`.
const fn alarm_word(kind: AlarmKind) -> &'static str {
    match kind {
        AlarmKind::MainDown => banner_title(BannerKind::MainDown),
        AlarmKind::DrillLate => banner_title(BannerKind::DrillLate),
    }
}

/// The effort's name as a line (PSH-5), its id when it has none.
fn effort_title(model: &EffortModel) -> Option<Line> {
    line_or(
        model.name.as_deref().unwrap_or_default(),
        model.effort.as_str(),
    )
}

/// The effort's title as text.
fn title_text(model: &EffortModel) -> String {
    effort_title(model).map_or_else(|| model.effort.to_string(), |t| t.to_string())
}

/// `text` as a line, else `fallback`'s.
fn line_or(text: &str, fallback: &str) -> Option<Line> {
    one_line(text).or_else(|_| one_line(fallback)).ok()
}

/// The effort's page, or one of its rooms'.
fn effort_link(model: &EffortModel, room: Option<&str>) -> Option<PageLink> {
    let mut path = match &model.environment {
        Some(env) => format!("/e/{env}/{}", model.effort),
        None => format!("/e/{}", model.effort),
    };
    if let Some(room) = room {
        path.push_str("/rooms/");
        path.push_str(room);
    }
    PageLink::try_from(path).ok().or_else(home_link)
}

/// Home, where each effort's items wait.
fn home_link() -> Option<PageLink> {
    PageLink::try_from("/").ok()
}

/// A Card title's Markdown as one line of plain text.
fn plain(root: &MdRoot) -> String {
    let mut out = String::new();
    for block in &root.children {
        if !out.is_empty() {
            out.push(' ');
        }
        block_text(block, &mut out);
    }
    out
}

fn block_text(block: &MdBlock, out: &mut String) {
    match block {
        MdBlock::Paragraph { children } | MdBlock::Heading { children, .. } => {
            inline_text(children, out);
        }
        MdBlock::Code { value, .. } => out.push_str(value),
        MdBlock::List { children, .. } => {
            for item in children {
                for block in &item.children {
                    block_text(block, out);
                }
            }
        }
        MdBlock::Blockquote { children } => {
            for block in children {
                block_text(block, out);
            }
        }
        _ => {}
    }
}

fn inline_text(inlines: &[MdInline], out: &mut String) {
    for inline in inlines {
        match inline {
            MdInline::Text { value } | MdInline::InlineCode { value } => out.push_str(value),
            MdInline::Break => out.push(' '),
            MdInline::Emphasis { children }
            | MdInline::Strong { children }
            | MdInline::Link { children, .. } => inline_text(children, out),
            MdInline::Image { alt, .. } => out.push_str(alt),
        }
    }
}

// ---------------------------------------------------------------------------
// Quiet hours

/// `at` plus `after`, saturating.
fn later(at: EpochMs, after: Duration) -> EpochMs {
    let after = u64::try_from(after.as_millis()).unwrap_or(u64::MAX);
    EpochMs(at.0.saturating_add(after))
}

/// How many days before `at`'s the quiet windows start: a window that
/// began the day before may still run, and the last one that ended may
/// have begun the day before that.
const QUIET_DAYS_BEFORE: usize = 2;

/// The quiet windows around `at`, from [`QUIET_DAYS_BEFORE`] days before to
/// the day after, each `[start, end)` in epoch ms. Hours from and to the
/// same minute are none.
fn windows(quiet: &QuietHours, at: EpochMs) -> Vec<(u64, u64)> {
    let (Some(from), Some(to)) = (clock(quiet.from.as_str()), clock(quiet.to.as_str())) else {
        return Vec::new();
    };
    if from == to {
        return Vec::new();
    }
    let Ok(zone) = jiff::tz::TimeZone::get(quiet.zone.as_str()) else {
        return Vec::new();
    };
    let Ok(stamp) = jiff::Timestamp::from_millisecond(i64::try_from(at.0).unwrap_or(i64::MAX))
    else {
        return Vec::new();
    };
    let today = stamp.to_zoned_datetime(zone.clone()).date();
    let moment = |date: jiff::civil::Date, (hour, minute): (i8, i8)| {
        date.at(hour, minute, 0, 0)
            .to_zoned_datetime(zone.clone())
            .ok()
            .and_then(|z| u64::try_from(z.timestamp().as_millisecond()).ok())
    };
    let mut days = vec![today];
    for _ in 0..QUIET_DAYS_BEFORE {
        if let Some(day) = days.first().and_then(|d| d.yesterday().ok()) {
            days.insert(0, day);
        }
    }
    if let Ok(day) = today.tomorrow() {
        days.push(day);
    }
    days.into_iter()
        .filter_map(|day| {
            let end_day = if to > from {
                Some(day)
            } else {
                day.tomorrow().ok()
            }?;
            Some((moment(day, from)?, moment(end_day, to)?))
        })
        .filter(|(start, end)| start < end)
        .collect()
}

/// `HH:MM` as hours and minutes.
fn clock(text: &str) -> Option<(i8, i8)> {
    let (hours, minutes) = text.split_once(':')?;
    Some((hours.parse().ok()?, minutes.parse().ok()?))
}

/// Whether `at` is inside the quiet hours.
fn is_quiet(quiet: &QuietHours, at: EpochMs) -> bool {
    windows(quiet, at)
        .iter()
        .any(|(start, end)| *start <= at.0 && at.0 < *end)
}

/// When the quiet hours last ended, at or before `at`.
fn last_end(quiet: &QuietHours, at: EpochMs) -> Option<EpochMs> {
    windows(quiet, at)
        .into_iter()
        .map(|(_, end)| end)
        .filter(|end| *end <= at.0)
        .max()
        .map(EpochMs)
}

/// When the quiet hours `at` is inside end.
fn next_end(quiet: &QuietHours, at: EpochMs) -> Option<EpochMs> {
    windows(quiet, at)
        .into_iter()
        .filter(|(start, end)| *start <= at.0 && at.0 < *end)
        .map(|(_, end)| end)
        .min()
        .map(EpochMs)
}

/// When every device that takes pushes was last all in quiet hours together,
/// and the first left them, at or before `now`; `None` for never in the
/// last two days.
fn all_quiet_ended(devices: &[&PushDevice], now: EpochMs) -> Option<EpochMs> {
    if devices.is_empty() {
        return None;
    }
    let all_quiet = |at: u64| {
        devices
            .iter()
            .all(|d| d.quiet.as_ref().is_some_and(|q| is_quiet(q, EpochMs(at))))
    };
    let mut ends: Vec<u64> = devices
        .iter()
        .filter_map(|d| d.quiet.as_ref())
        .flat_map(|q| windows(q, now))
        .map(|(_, end)| end)
        .filter(|end| *end <= now.0)
        .collect();
    ends.sort_unstable();
    ends.dedup();
    ends.into_iter()
        .rev()
        .find(|end| all_quiet(end.saturating_sub(1)) && !all_quiet(*end))
        .map(EpochMs)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use std::collections::BTreeMap;

    use agent_flow_schema::model::{
        ActWhere, AlarmRule, AttentionItem, AttentionRoom, CardHead, Finished,
    };
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{
        AskNumber, CardId, HttpsUrl, RoomKind, RoomNumber, ThreadId, TicketId, Writer,
    };
    use serde_json::json;

    use super::*;
    use crate::compile::{
        DeviceDisplay, Entry, Moment, PrFact, SettledFact, Sources, StatusSource, compile, links_of,
    };
    use crate::markdown::parse;

    const MIN: u64 = 60_000;
    /// The daemon started here; its grace ends at 3 min.
    const START: u64 = 1_765_500_000_000;
    /// Well past the start grace.
    const T: u64 = START + 60 * MIN;

    /// A live model of a bare effort `id`.
    fn model(id: &str) -> EffortModel {
        let write: StatusWrite = serde_json::from_value(json!({
            "v": 2, "at": 1, "effort": id, "writer": "main", "op": {
                "verb": "open", "repoRoot": format!("/home/b/{id}"),
                "scratchDir": format!("/home/b/{id}/.scratch/e"), "environment": "box",
                "main": { "harness": "claude-t3", "threadId": format!("t-main-{id}") }
            }
        }))
        .unwrap();
        let sources = Sources {
            effort: EffortId::try_from(id).unwrap(),
            main: StatusSource {
                writer: Writer::main(),
                journal: vec![Entry::read(1, write)],
            },
            orchs: Vec::new(),
            rooms: Vec::new(),
            asks: Vec::new(),
            pr: PrFact::default(),
            settled: SettledFact::default(),
            display: DeviceDisplay::default(),
            watch: None,
            harness: Vec::new(),
            secret_paths: BTreeMap::new(),
        };
        compile(&sources, None, Moment::Live { now: EpochMs(100) }).unwrap()
    }

    fn line(text: &str) -> Line {
        Line::try_from(text).unwrap()
    }

    /// What waits in an effort, for a row.
    #[derive(Clone)]
    enum Item {
        Ask(u32, AskKind, u64),
        Room(&'static str, u64),
        Prompt(&'static str, u64),
        Alarm(AlarmKind, u64),
    }

    /// A standing alarm last raised at `raised`.
    fn standing(raised: u64, acknowledged: bool) -> StandingAlarm {
        StandingAlarm {
            raised_at: EpochMs(raised),
            acknowledged,
        }
    }

    /// Effort `id` with `items` waiting.
    fn effort(id: &str, items: &[Item]) -> EffortModel {
        let mut m = model(id);
        for item in items {
            match item {
                Item::Alarm(kind, since) => {
                    m.alarm = Some(Alarm {
                        kind: *kind,
                        rule: (*kind == AlarmKind::DrillLate).then_some(AlarmRule::Ticket),
                        since: EpochMs(*since),
                        reason: line("main has been down for 3 min"),
                        push_not_sent: None,
                    });
                }
                Item::Ask(n, kind, since) => m.attention.push(AttentionItem {
                    id: format!("{id}/ask/{n}"),
                    effort: m.effort.clone(),
                    effort_title: id.to_owned(),
                    since: EpochMs(*since),
                    act_where: ActWhere::Board,
                    subject: AttentionSubject::Ask {
                        ask: AskNumber::try_from(*n).unwrap(),
                        ask_kind: *kind,
                        ticket: None,
                        title: Some(line("Which store?")),
                    },
                }),
                Item::Room(room, since) => m.attention.push(AttentionItem {
                    id: format!("{id}/room/{room}"),
                    effort: m.effort.clone(),
                    effort_title: id.to_owned(),
                    since: EpochMs(*since),
                    act_where: ActWhere::Board,
                    subject: AttentionSubject::Room {
                        room: AttentionRoom {
                            room: RoomNumber::try_from(*room).unwrap(),
                            ticket: TicketId::try_from(format!("decision:{room}")).unwrap(),
                            label: (*room).to_owned(),
                            title: line("Pick the store"),
                            name: None,
                            kind: RoomKind::Grilling,
                            room_type: None,
                            agent: None,
                            next_card: Some(CardHead {
                                id: CardId::try_from("c1").unwrap(),
                                title: parse("Which **store**?", &links_of(&m)),
                            }),
                            open_cards: Vec::new(),
                            prototype: None,
                            offline: false,
                        },
                    },
                }),
                Item::Prompt(thread, since) => m.attention.push(AttentionItem {
                    id: format!("{id}/prompt/{thread}"),
                    effort: m.effort.clone(),
                    effort_title: id.to_owned(),
                    since: EpochMs(*since),
                    act_where: ActWhere::T3,
                    subject: AttentionSubject::Prompt {
                        thread: agent_flow_schema::model::PromptThread {
                            role: None,
                            name: None,
                            ticket: None,
                            thread: ThreadId::try_from(*thread).unwrap(),
                            t3: None,
                        },
                    },
                }),
            }
        }
        m
    }

    /// A device id (43 characters) named `name`.
    fn dev(name: &str) -> DeviceId {
        DeviceId::try_from(format!("{name:_<43}")).unwrap()
    }

    fn device(id: &str, quiet: Option<(&str, &str)>) -> PushDevice {
        PushDevice {
            device: dev(id),
            takes_pushes: true,
            quiet: quiet.map(|(from, to)| {
                serde_json::from_value(json!({ "from": from, "to": to, "zone": "UTC" })).unwrap()
            }),
        }
    }

    fn pushed(item: &str, to: Option<&str>, urgency: Urgency) -> Pushed {
        Pushed {
            item: item.to_owned(),
            to: to.map(|t| {
                if t == "pushover" {
                    PushTarget::Pushover
                } else {
                    PushTarget::Device(dev(t))
                }
            }),
            at: EpochMs(START),
            urgency,
            gone_since: None,
            not_sent: false,
            awaiting: false,
        }
    }

    /// One row's world.
    #[derive(Clone, Default)]
    struct World {
        efforts: Vec<EffortModel>,
        devices: Vec<PushDevice>,
        visible: Vec<&'static str>,
        opened: Vec<(&'static str, u64)>,
        /// Each effort's standing alarm, as the watchdog keeps it.
        alarms: Vec<(&'static str, StandingAlarm)>,
        pushed: Vec<Pushed>,
        started_at: u64,
        now: u64,
    }

    impl World {
        fn new(now: u64) -> World {
            World {
                devices: vec![device("phone", None)],
                started_at: START,
                now,
                ..World::default()
            }
        }

        fn with(mut self, id: &str, items: &[Item]) -> World {
            self.efforts.push(effort(id, items));
            self
        }

        fn run<T>(&self, f: impl FnOnce(&PushInputs<'_>) -> T) -> T {
            let visible: Vec<EffortId> = self
                .visible
                .iter()
                .map(|e| EffortId::try_from(*e).unwrap())
                .collect();
            let opened: Vec<Opened> = self
                .opened
                .iter()
                .map(|(e, at)| Opened {
                    effort: EffortId::try_from(*e).unwrap(),
                    at: EpochMs(*at),
                    alarm: self
                        .alarms
                        .iter()
                        .find(|(r, _)| r == e)
                        .map(|(_, alarm)| *alarm),
                })
                .collect();
            f(&PushInputs {
                efforts: &self.efforts,
                devices: &self.devices,
                visible: &visible,
                opened: &opened,
                pushed: &self.pushed,
                started_at: EpochMs(self.started_at),
                now: EpochMs(self.now),
            })
        }

        fn plan(&self) -> Vec<PlannedPush> {
            self.run(plan_pushes)
        }
    }

    /// Each decision as `<to> <urgency> <items>`, or `skip <why> <items>`.
    fn shown(plan: &[PlannedPush]) -> Vec<String> {
        plan.iter()
            .map(|p| match p {
                PlannedPush::Send {
                    to, urgency, items, ..
                } => {
                    let to = match to {
                        PushTarget::Device(d) => d.as_str().trim_end_matches('_').to_owned(),
                        PushTarget::Pushover => "pushover".to_owned(),
                    };
                    let urgency = match urgency {
                        Urgency::Normal => "normal",
                        Urgency::Emergency => "emergency",
                    };
                    format!("{to} {urgency} {}", items.join(","))
                }
                PlannedPush::Skip { items, why, .. } => {
                    format!("skip {why:?} {}", items.join(","))
                }
            })
            .collect()
    }

    /// The events table (ADR 0035): what is born pushed, at which level,
    /// and what never is.
    #[test]
    fn the_events_table() {
        let a = |n| format!("a/ask/{n}@{T}");
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            (
                "a room starting to wait is pushed Normal",
                World::new(T).with("a", &[Item::Room("04", T)]),
                vec![format!("phone normal a/room/04@{T}")],
            ),
            (
                "a new Round is a new push",
                World {
                    pushed: vec![pushed(
                        &format!("a/room/04@{T}"),
                        Some("phone"),
                        Urgency::Normal,
                    )],
                    ..World::new(T + MIN).with("a", &[Item::Room("04", T + MIN)])
                },
                vec![format!("phone normal a/room/04@{}", T + MIN)],
            ),
            (
                "every ask kind is pushed Normal at first",
                World::new(T).with(
                    "a",
                    &[
                        Item::Ask(1, AskKind::Fyi, T),
                        Item::Ask(2, AskKind::HardStop, T),
                        Item::Ask(3, AskKind::Consent, T),
                        Item::Ask(4, AskKind::Secret, T),
                        Item::Ask(5, AskKind::Pr, T),
                    ],
                ),
                (1..=5).map(|n| format!("phone normal {}", a(n))).collect(),
            ),
            (
                "a thread waiting on a permission prompt is pushed Normal",
                World::new(T).with("a", &[Item::Prompt("t-lane", T)]),
                vec![format!("phone normal a/prompt/t-lane@{T}")],
            ),
            (
                "an alarm waits for the gathering",
                World::new(T + MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)]),
                vec![],
            ),
            (
                "an alarm is pushed Normal once the gathering passed",
                World::new(T + 2 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)]),
                vec![format!("phone normal a/alarm/main-down@{T}")],
            ),
            (
                "nothing for an item already pushed",
                World {
                    pushed: vec![pushed(&a(1), Some("phone"), Urgency::Normal)],
                    ..World::new(T + MIN).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
                },
                vec![],
            ),
            (
                "nothing in the start grace",
                World::new(START + 2 * MIN).with("a", &[Item::Room("04", START)]),
                vec![],
            ),
            (
                "a finished effort pushes nothing",
                {
                    let mut w = World::new(T).with("a", &[Item::Room("04", T)]);
                    w.efforts[0].flags.finished = Some(Finished {
                        at: EpochMs(T),
                        url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
                    });
                    w
                },
                vec![],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }
    }

    /// Who gets it: every device that takes pushes, nobody while an Allowed
    /// device shows the effort, and nobody later who joined after.
    #[test]
    fn presence_and_devices() {
        let key = format!("a/room/04@{T}");
        let two = || World {
            devices: vec![device("phone", None), device("ipad", None)],
            ..World::new(T).with("a", &[Item::Room("04", T)])
        };
        let mac = PushDevice {
            takes_pushes: false,
            ..device("mac", None)
        };
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            (
                "each device that takes pushes",
                two(),
                vec![format!("phone normal {key}"), format!("ipad normal {key}")],
            ),
            (
                "not a device that does not",
                World {
                    devices: vec![device("phone", None), mac.clone()],
                    ..two()
                },
                vec![format!("phone normal {key}")],
            ),
            (
                "nobody while the effort is on an Allowed device's screen",
                World {
                    visible: vec!["a"],
                    ..two()
                },
                vec![format!("skip OnScreen {key}")],
            ),
            (
                "another effort on screen changes nothing",
                World {
                    visible: vec!["b"],
                    ..two()
                },
                vec![format!("phone normal {key}"), format!("ipad normal {key}")],
            ),
            (
                "no device takes pushes",
                World {
                    devices: vec![mac],
                    ..two()
                },
                vec![format!("skip NoDevice {key}")],
            ),
            (
                "on screen once is never pushed Normal",
                World {
                    pushed: vec![pushed(&key, None, Urgency::Normal)],
                    ..two()
                },
                vec![],
            ),
            (
                "a device that joined after gets nothing already pushed",
                World {
                    pushed: vec![pushed(&key, Some("phone"), Urgency::Normal)],
                    ..two()
                },
                vec![],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }
    }

    /// Quiet hours hold a device's Normal pushes, alarms aside, and end
    /// with one summary of what still waits.
    #[test]
    fn quiet_hours_and_their_summary() {
        // T is 01:40 UTC; quiet from 23:00 to 07:00 crosses midnight.
        let night = Some(("23:00", "07:00"));
        let morning = T + 6 * 60 * MIN; // 07:40 UTC
        let held = World {
            devices: vec![device("phone", night), device("mac", None)],
            ..World::new(T).with("a", &[Item::Room("04", T), Item::Ask(1, AskKind::Fyi, T)])
        };
        let room = format!("a/room/04@{T}");
        let ask = format!("a/ask/1@{T}");
        let sent_to_mac = vec![
            pushed(&room, Some("mac"), Urgency::Normal),
            pushed(&ask, Some("mac"), Urgency::Normal),
        ];
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            (
                "held on the quiet device, sent to the other",
                held.clone(),
                vec![format!("mac normal {room}"), format!("mac normal {ask}")],
            ),
            (
                "still held in the quiet hours",
                World {
                    now: T + 60 * MIN,
                    pushed: sent_to_mac.clone(),
                    ..held.clone()
                },
                vec![],
            ),
            (
                "one summary when they end, of every item held",
                World {
                    now: morning,
                    pushed: sent_to_mac.clone(),
                    ..held.clone()
                },
                vec![format!("phone normal {room},{ask}")],
            ),
            (
                "no summary of what a device shows (ADR 0035)",
                World {
                    now: morning,
                    pushed: sent_to_mac.clone(),
                    visible: vec!["a"],
                    ..held.clone()
                },
                vec![],
            ),
            (
                "no summary when nothing held still waits",
                World {
                    now: morning,
                    pushed: sent_to_mac.clone(),
                    efforts: vec![effort("a", &[])],
                    ..held.clone()
                },
                vec![],
            ),
            (
                "an item born after they end is pushed on its own",
                World {
                    now: morning,
                    devices: vec![device("phone", night)],
                    ..World::new(morning).with("a", &[Item::Room("04", morning - MIN)])
                },
                vec![format!("phone normal a/room/04@{}", morning - MIN)],
            ),
            (
                "an alarm is not held",
                World {
                    devices: vec![device("phone", night)],
                    ..World::new(T + 2 * MIN).with("a", &[Item::Alarm(AlarmKind::DrillLate, T)])
                },
                vec![format!("phone normal a/alarm/drill-late@{T}")],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }
        let plan = World {
            now: morning,
            pushed: sent_to_mac,
            ..held
        }
        .plan();
        let PlannedPush::Send { payload, .. } = &plan[0] else {
            panic!("a summary: {plan:?}");
        };
        assert_eq!(payload.title.as_str(), "2 things wait for you");
        assert_eq!(payload.link.as_str(), "/");
    }

    /// Escalation: a hard stop, a Consent ask or a Secret Card unseen 30
    /// minutes, an alarm unseen 30 minutes at any hour; held while every
    /// push device is quiet, restarting when the first leaves; opening the
    /// effort acknowledges.
    #[test]
    fn escalation_and_its_quiet_hours_hold() {
        let night = Some(("23:00", "07:00"));
        let morning = T + (5 * 60 + 20) * MIN; // 07:00 UTC
        let normal_sent = |items: &[String]| -> Vec<Pushed> {
            items
                .iter()
                .map(|i| pushed(i, Some("phone"), Urgency::Normal))
                .collect()
        };
        let stops = [
            Item::Ask(1, AskKind::HardStop, T),
            Item::Ask(2, AskKind::Consent, T),
            Item::Ask(3, AskKind::Secret, T),
            Item::Ask(4, AskKind::Fyi, T),
            Item::Ask(5, AskKind::Pr, T),
            Item::Prompt("t-lane", T),
        ];
        let keys: Vec<String> = (1..=5)
            .map(|n| format!("a/ask/{n}@{T}"))
            .chain([format!("a/prompt/t-lane@{T}")])
            .collect();
        let at = |now: u64| World {
            pushed: normal_sent(&keys),
            ..World::new(now).with("a", &stops)
        };
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            ("not before 30 min", at(T + 30 * MIN - 1), vec![]),
            (
                "each stop at 30 min, its own push; never an FYI, a PR or a prompt",
                at(T + 30 * MIN),
                (1..=3)
                    .map(|n| format!("pushover emergency a/ask/{n}@{T}"))
                    .collect(),
            ),
            (
                "opened since it began: acknowledged",
                World {
                    opened: vec![("a", T + 10 * MIN)],
                    ..at(T + 30 * MIN)
                },
                vec![],
            ),
            (
                "opened before it began acknowledges nothing",
                World {
                    opened: vec![("a", T - 1)],
                    ..at(T + 30 * MIN)
                },
                (1..=3)
                    .map(|n| format!("pushover emergency a/ask/{n}@{T}"))
                    .collect(),
            ),
            (
                "on screen, the Emergency clock runs anyway",
                World {
                    visible: vec!["a"],
                    ..at(T + 30 * MIN)
                },
                (1..=3)
                    .map(|n| format!("pushover emergency a/ask/{n}@{T}"))
                    .collect(),
            ),
            (
                "Emergency once",
                World {
                    pushed: [
                        normal_sent(&keys),
                        vec![pushed(&keys[0], Some("pushover"), Urgency::Emergency)],
                    ]
                    .concat(),
                    ..at(T + 40 * MIN)
                },
                vec![
                    format!("pushover emergency a/ask/2@{T}"),
                    format!("pushover emergency a/ask/3@{T}"),
                ],
            ),
            (
                "a stop does not escalate while every push device is quiet",
                World {
                    devices: vec![device("phone", night), device("ipad", night)],
                    ..at(T + 60 * MIN)
                },
                vec![],
            ),
            (
                "one awake device is enough",
                World {
                    devices: vec![device("phone", night), device("ipad", None)],
                    pushed: [normal_sent(&keys), vec![]].concat(),
                    ..World::new(T + 30 * MIN).with("a", &[Item::Ask(1, AskKind::HardStop, T)])
                },
                vec![format!("pushover emergency a/ask/1@{T}")],
            ),
            (
                "its 30 minutes restart when the first device leaves them",
                World {
                    devices: vec![device("phone", night)],
                    ..at(morning + 30 * MIN - 1)
                },
                vec![],
            ),
            (
                "and it escalates 30 minutes after",
                World {
                    devices: vec![device("phone", night)],
                    ..at(morning + 30 * MIN)
                },
                (1..=3)
                    .map(|n| format!("pushover emergency a/ask/{n}@{T}"))
                    .collect(),
            ),
            (
                "an alarm escalates at any hour",
                World {
                    devices: vec![device("phone", night)],
                    pushed: vec![pushed(
                        &format!("a/alarm/main-down@{T}"),
                        Some("phone"),
                        Urgency::Normal,
                    )],
                    ..World::new(T + 30 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                },
                vec![format!("pushover emergency a/alarm/main-down@{T}")],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }
        // An Emergency says the effort, a one-line reason and the link: nothing from a Card.
        let plan = at(T + 30 * MIN).plan();
        let PlannedPush::Send { payload, .. } = &plan[0] else {
            panic!("an Emergency: {plan:?}");
        };
        assert_eq!(payload.title.as_str(), "a");
        assert_eq!(payload.body.as_str(), "hard stop for 30 min");
        assert_eq!(payload.link.as_str(), "/e/box/a");
        assert!(!format!("{payload:?}").contains("Which store?"));
    }

    /// ADR 0020's anti-spam rules: alarms within the gathering share one
    /// push, Normal and Emergency; one push per alarm; nothing on clearing.
    #[test]
    fn the_anti_spam_rules() {
        let down = |e: &str, at: u64| format!("{e}/alarm/main-down@{at}");
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            (
                "alarms within 2 min share one Normal push",
                World::new(T + 2 * MIN)
                    .with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                    .with("b", &[Item::Alarm(AlarmKind::MainDown, T + 90_000)]),
                vec![format!(
                    "phone normal {},{}",
                    down("a", T),
                    down("b", T + 90_000)
                )],
            ),
            (
                "an alarm after the shared push waits for its own gathering",
                World {
                    pushed: vec![pushed(&down("a", T), Some("phone"), Urgency::Normal)],
                    ..World::new(T + 4 * MIN)
                        .with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                        .with("b", &[Item::Alarm(AlarmKind::MainDown, T + 3 * MIN)])
                },
                vec![],
            ),
            (
                "alarms escalating within 2 min share one Emergency",
                World {
                    pushed: vec![
                        pushed(&down("a", T), Some("phone"), Urgency::Normal),
                        pushed(&down("b", T + MIN), Some("phone"), Urgency::Normal),
                    ],
                    ..World::new(T + 30 * MIN)
                        .with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                        .with("b", &[Item::Alarm(AlarmKind::MainDown, T + MIN)])
                },
                vec![format!(
                    "pushover emergency {},{}",
                    down("a", T),
                    down("b", T + MIN)
                )],
            ),
            (
                "nothing when an alarm clears",
                World {
                    pushed: vec![pushed(&down("a", T), Some("phone"), Urgency::Normal)],
                    ..World::new(T + 31 * MIN).with("a", &[])
                },
                vec![],
            ),
            (
                "an alarm with no push device is kept as reaching none",
                World {
                    devices: vec![],
                    ..World::new(T + 2 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                },
                vec![format!("skip NoDevice {}", down("a", T))],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }
    }

    /// `item` pushed to `to` at `at`, as its sender said: sent or not.
    fn tried(item: &str, to: &str, urgency: Urgency, at: u64, sent: bool) -> Pushed {
        Pushed {
            at: EpochMs(at),
            not_sent: !sent,
            ..pushed(item, Some(to), urgency)
        }
    }

    /// A push not sent stays owed: tried again a minute after, to the same
    /// place, while its item waits and nobody opened its effort since; one
    /// sent never again (main's ruling on ticket 64; from
    /// test/seam1/51-pushes.test.ts: "tried again once a minute until one
    /// is sent").
    #[test]
    fn a_push_not_sent_is_tried_again() {
        let ask = format!("a/ask/1@{T}");
        let down = format!("a/alarm/main-down@{T}");
        let two = |w: World| World {
            devices: vec![device("phone", None), device("tablet", None)],
            ..w
        };
        let rows: Vec<(&str, World, Vec<String>)> = vec![
            (
                "a Normal push not sent waits a minute",
                World {
                    pushed: vec![tried(&ask, "phone", Urgency::Normal, T, false)],
                    ..World::new(T + MIN - 1).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
                },
                vec![],
            ),
            (
                "then is tried again, to the device it missed only",
                two(World {
                    pushed: vec![
                        tried(&ask, "phone", Urgency::Normal, T, false),
                        tried(&ask, "tablet", Urgency::Normal, T, true),
                    ],
                    ..World::new(T + MIN).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
                }),
                vec![format!("phone normal {ask}")],
            ),
            (
                "an alarm's Normal push not sent is tried again to that device",
                two(World {
                    pushed: vec![
                        tried(&down, "phone", Urgency::Normal, T + 2 * MIN, false),
                        tried(&down, "tablet", Urgency::Normal, T + 2 * MIN, true),
                    ],
                    ..World::new(T + 3 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                }),
                vec![format!("phone normal {down}")],
            ),
            (
                "an Emergency not sent waits a minute",
                World {
                    pushed: vec![
                        tried(&down, "phone", Urgency::Normal, T + 2 * MIN, true),
                        tried(&down, "pushover", Urgency::Emergency, T + 30 * MIN, false),
                    ],
                    ..World::new(T + 31 * MIN - 1).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                },
                vec![],
            ),
            (
                "then is tried again",
                World {
                    pushed: vec![
                        tried(&down, "phone", Urgency::Normal, T + 2 * MIN, true),
                        tried(&down, "pushover", Urgency::Emergency, T + 30 * MIN, false),
                    ],
                    ..World::new(T + 31 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                },
                vec![format!("pushover emergency {down}")],
            ),
            (
                "an Emergency sent is never sent again",
                World {
                    pushed: vec![
                        tried(&down, "phone", Urgency::Normal, T + 2 * MIN, true),
                        tried(&down, "pushover", Urgency::Emergency, T + 30 * MIN, true),
                    ],
                    ..World::new(T + 50 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                },
                vec![],
            ),
            (
                "not tried again once the effort was opened",
                World {
                    pushed: vec![
                        tried(&ask, "phone", Urgency::Normal, T, true),
                        tried(&ask, "pushover", Urgency::Emergency, T + 30 * MIN, false),
                    ],
                    opened: vec![("a", T + 30 * MIN + 1)],
                    ..World::new(T + 32 * MIN).with("a", &[Item::Ask(1, AskKind::HardStop, T)])
                },
                vec![],
            ),
            (
                "an alarm's retry goes alone, at its own moment",
                World {
                    pushed: vec![tried(&down, "phone", Urgency::Normal, T + 2 * MIN, false)],
                    ..World::new(T + 3 * MIN)
                        .with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                        .with("b", &[Item::Alarm(AlarmKind::MainDown, T + 150_000)])
                },
                vec![format!("phone normal {down}")],
            ),
            (
                "and the new alarms gather apart, 2 min after the first of them",
                World {
                    pushed: vec![tried(&down, "phone", Urgency::Normal, T + 3 * MIN, true)],
                    ..World::new(T + 270_000)
                        .with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
                        .with("b", &[Item::Alarm(AlarmKind::MainDown, T + 150_000)])
                        .with("c", &[Item::Alarm(AlarmKind::MainDown, T + 210_000)])
                },
                vec![format!(
                    "phone normal b/alarm/main-down@{},c/alarm/main-down@{}",
                    T + 150_000,
                    T + 210_000
                )],
            ),
            (
                "a summary not sent is tried again as a summary",
                World {
                    devices: vec![device("phone", Some(("00:00", "02:00")))],
                    pushed: vec![
                        tried(&ask, "phone", Urgency::Normal, T + 20 * MIN, false),
                        tried(
                            &format!("a/ask/2@{T}"),
                            "phone",
                            Urgency::Normal,
                            T + 20 * MIN,
                            false,
                        ),
                    ],
                    ..World::new(T + 21 * MIN).with(
                        "a",
                        &[Item::Ask(1, AskKind::Fyi, T), Item::Ask(2, AskKind::Fyi, T)],
                    )
                },
                vec![format!("phone normal {ask},a/ask/2@{T}")],
            ),
            (
                "a Normal push not sent is held by quiet hours",
                World {
                    devices: vec![device("phone", Some(("01:45", "03:00")))],
                    pushed: vec![tried(&ask, "phone", Urgency::Normal, T, false)],
                    ..World::new(T + 10 * MIN).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
                },
                vec![],
            ),
            (
                "and goes when they end, in the summary",
                World {
                    devices: vec![device("phone", Some(("01:45", "03:00")))],
                    pushed: vec![tried(&ask, "phone", Urgency::Normal, T, false)],
                    ..World::new(T + 80 * MIN).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
                },
                vec![format!("phone normal {ask}")],
            ),
            (
                "a hard stop's Emergency not sent waits while every device is quiet",
                World {
                    devices: vec![device("phone", Some(("00:00", "23:59")))],
                    pushed: vec![
                        tried(&ask, "phone", Urgency::Normal, T, true),
                        tried(&ask, "pushover", Urgency::Emergency, T + 30 * MIN, false),
                    ],
                    ..World::new(T + 32 * MIN).with("a", &[Item::Ask(1, AskKind::HardStop, T)])
                },
                vec![],
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(shown(&world.plan()), want, "{what}");
        }

        // The next push: the try a minute after.
        let owed = World {
            pushed: vec![
                tried(&down, "phone", Urgency::Normal, T + 2 * MIN, false),
                tried(&down, "pushover", Urgency::Emergency, T + 30 * MIN, true),
            ],
            ..World::new(T + 2 * MIN + 1).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
        };
        assert_eq!(owed.run(next_push_at), Some(EpochMs(T + 3 * MIN)));

        // Kept: a try replaces the place's push not sent, kept as sent until
        // its sender says otherwise.
        let world = World {
            pushed: vec![tried(&ask, "phone", Urgency::Normal, T, false)],
            ..World::new(T + MIN).with("a", &[Item::Ask(1, AskKind::Fyi, T)])
        };
        let plan = world.plan();
        let mut kept = world.run(|i| kept_pushes(i, &plan));
        assert_eq!(
            kept,
            vec![tried(&ask, "phone", Urgency::Normal, T + MIN, true)]
        );
        mark_outcome(&mut kept, &plan[0], EpochMs(T + MIN), false);
        assert_eq!(
            kept,
            vec![tried(&ask, "phone", Urgency::Normal, T + MIN, false)]
        );
        // A mark for another moment's try changes nothing.
        mark_outcome(&mut kept, &plan[0], EpochMs(T), true);
        assert_eq!(
            kept,
            vec![tried(&ask, "phone", Urgency::Normal, T + MIN, false)]
        );
    }

    /// An Emergency is at least once, a Normal push at most once: an
    /// Emergency decided is kept awaiting its answer, and one still awaiting
    /// when the daemon starts is owed and tried after the start grace; a
    /// Normal push decided stays sent (main's ruling on ticket 64; ADR 0020's
    /// "neither repeats nor forgets").
    #[test]
    fn a_restart_owes_an_emergency_still_awaiting_and_no_normal_push() {
        let down = format!("a/alarm/main-down@{T}");
        let world = World {
            pushed: vec![tried(&down, "phone", Urgency::Normal, T + 2 * MIN, true)],
            ..World::new(T + 30 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
        };
        let plan = world.plan();
        let mut kept = world.run(|i| kept_pushes(i, &plan));
        assert!(
            kept.iter()
                .any(|e| e.to == Some(PushTarget::Pushover) && e.awaiting && !e.not_sent),
            "{kept:?}"
        );
        // Answered: no longer awaiting, sent.
        let mut answered = kept.clone();
        mark_outcome(&mut answered, &plan[0], EpochMs(T + 30 * MIN), true);
        assert!(answered.iter().all(|e| !e.awaiting && !e.not_sent));
        assert!(after_restart(&mut answered).is_empty());

        // The daemon stopped before the answer: owed after the start.
        assert_eq!(after_restart(&mut kept), vec![down.clone()]);
        let started = T + 40 * MIN;
        let restarted = World {
            pushed: kept.clone(),
            started_at: started,
            ..World::new(started + 3 * MIN - 1).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
        };
        assert_eq!(
            shown(&restarted.plan()),
            Vec::<String>::new(),
            "the start grace"
        );
        let after_grace = World {
            now: started + 3 * MIN,
            ..restarted
        };
        assert_eq!(
            shown(&after_grace.plan()),
            vec![format!("pushover emergency {down}")]
        );
        // The Normal push it read stays sent.
        assert!(
            kept.iter()
                .any(|e| e.urgency == Urgency::Normal && !e.not_sent)
        );
    }

    /// What is kept: each push added, an item gone marked, forgotten
    /// 30 minutes after; the same alarm returning within them is not pushed
    /// again.
    #[test]
    fn what_is_kept() {
        let key = format!("a/alarm/main-down@{T}");
        let world = World::new(T + 2 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)]);
        let plan = world.plan();
        let kept = world.run(|i| kept_pushes(i, &plan));
        assert_eq!(
            kept,
            vec![Pushed {
                item: key.clone(),
                to: Some(PushTarget::Device(dev("phone"))),
                at: EpochMs(T + 2 * MIN),
                urgency: Urgency::Normal,
                gone_since: None,
                not_sent: false,
                awaiting: false,
            }]
        );
        // It clears: marked gone, kept 30 minutes.
        let cleared = World {
            pushed: kept,
            ..World::new(T + 10 * MIN).with("a", &[])
        };
        let kept = cleared.run(|i| kept_pushes(i, &[]));
        assert_eq!(kept[0].gone_since, Some(EpochMs(T + 10 * MIN)));
        // It returns as the same alarm within them: not pushed again, no longer gone.
        let back = World {
            pushed: kept.clone(),
            ..World::new(T + 20 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
        };
        assert_eq!(shown(&back.plan()), Vec::<String>::new());
        assert_eq!(back.run(|i| kept_pushes(i, &[]))[0].gone_since, None);
        // Gone 30 minutes: forgotten.
        let later_on = World {
            pushed: kept,
            ..World::new(T + 40 * MIN).with("a", &[])
        };
        assert!(later_on.run(|i| kept_pushes(i, &[])).is_empty());
    }

    /// When the plan may change with no other event.
    #[test]
    fn the_next_push() {
        let night = Some(("23:00", "07:00"));
        let morning = T + (5 * 60 + 20) * MIN; // 07:00 UTC
        let rows: Vec<(&str, World, Option<u64>)> = vec![
            ("nothing waits", World::new(T), None),
            (
                "the start grace's end",
                World::new(START + MIN).with("a", &[Item::Room("04", START)]),
                Some(START + 3 * MIN),
            ),
            (
                "an alarm's gathering",
                World::new(T + MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)]),
                Some(T + 2 * MIN),
            ),
            (
                "a stop's escalation",
                World {
                    pushed: vec![pushed(
                        &format!("a/ask/1@{T}"),
                        Some("phone"),
                        Urgency::Normal,
                    )],
                    ..World::new(T + MIN).with("a", &[Item::Ask(1, AskKind::HardStop, T)])
                },
                Some(T + 30 * MIN),
            ),
            (
                "a quiet device's hours ending",
                World {
                    devices: vec![device("phone", night)],
                    ..World::new(T).with("a", &[Item::Room("04", T)])
                },
                Some(morning),
            ),
            (
                "nothing for an acknowledged stop already pushed Normal",
                World {
                    opened: vec![("a", T + MIN)],
                    pushed: vec![pushed(
                        &format!("a/ask/1@{T}"),
                        Some("phone"),
                        Urgency::Normal,
                    )],
                    ..World::new(T + 2 * MIN).with("a", &[Item::Ask(1, AskKind::HardStop, T)])
                },
                None,
            ),
        ];
        for (what, world, want) in rows {
            assert_eq!(world.run(next_push_at), want.map(EpochMs), "{what}");
        }
    }

    /// A Normal push carries the Card's title under the effort's, linking
    /// to the room or the effort.
    #[test]
    fn what_a_normal_push_says() {
        let rows: Vec<(Item, &str, &str)> = vec![
            (Item::Room("04", T), "Which store?", "/e/box/a/rooms/04"),
            (
                Item::Ask(1, AskKind::HardStop, T),
                "Which store?",
                "/e/box/a",
            ),
            (Item::Prompt("t-1", T), PERMISSION_PROMPT, "/e/box/a"),
        ];
        for (item, title, link) in rows {
            let plan = World::new(T).with("a", &[item]).plan();
            let PlannedPush::Send { payload, .. } = &plan[0] else {
                panic!("a push: {plan:?}");
            };
            assert_eq!(payload.title.as_str(), title);
            assert_eq!(payload.body.as_str(), "a");
            assert_eq!(payload.link.as_str(), link);
        }
    }

    #[test]
    fn an_open_acknowledges_only_an_item_begun_since_the_kept_open_and_by_it() {
        // Ticket 97: an open is kept (watchdog.json written) only when it
        // acknowledges something the kept open did not; a write makes every
        // page read its effort again, which is an open.
        let finished = {
            let mut m = effort("a", &[Item::Room("04", T)]);
            m.flags.finished = Some(Finished {
                at: EpochMs(T),
                url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
            });
            m
        };
        let rows: Vec<(&str, EffortModel, Option<u64>, u64, bool)> = vec![
            (
                "nothing kept, an item waits",
                effort("a", &[Item::Room("04", T)]),
                None,
                T + MIN,
                true,
            ),
            (
                "kept since the item began: nothing new",
                effort("a", &[Item::Room("04", T)]),
                Some(T + MIN),
                T + 2 * MIN,
                false,
            ),
            (
                "kept as the item began: acknowledged already (opened >= since)",
                effort("a", &[Item::Ask(1, AskKind::HardStop, T)]),
                Some(T),
                T + MIN,
                false,
            ),
            (
                "kept before the item began",
                effort("a", &[Item::Ask(1, AskKind::HardStop, T)]),
                Some(T - 1),
                T + MIN,
                true,
            ),
            (
                "a new item since the kept open",
                effort(
                    "a",
                    &[
                        Item::Room("04", T),
                        Item::Ask(2, AskKind::Fyi, T + 10 * MIN),
                    ],
                ),
                Some(T + 5 * MIN),
                T + 11 * MIN,
                true,
            ),
            (
                "the alarm counts",
                effort("a", &[Item::Alarm(AlarmKind::MainDown, T + 10 * MIN)]),
                Some(T + 5 * MIN),
                T + 11 * MIN,
                true,
            ),
            (
                "an item begun after the open is not acknowledged by it",
                effort("a", &[Item::Room("04", T + 20 * MIN)]),
                Some(T + 5 * MIN),
                T + 11 * MIN,
                false,
            ),
            ("nothing waits", effort("a", &[]), None, T, false),
            (
                "a finished effort waits for nothing",
                finished,
                None,
                T + MIN,
                false,
            ),
        ];
        for (what, model, kept, at, want) in rows {
            assert_eq!(
                acknowledges(
                    &model,
                    KeptOpen {
                        opened: kept.map(EpochMs),
                        alarm: None,
                    },
                    EpochMs(at)
                ),
                want,
                "{what}"
            );
        }
    }

    #[test]
    fn an_open_acknowledges_an_alarm_only_from_its_raise_and_any_other_item_from_its_since() {
        // Ticket 99 (ADR 0020, "Opening the effort is the acknowledgement";
        // ADR 0035): an open acknowledges only what it could show. An alarm
        // is shown from when the watchdog raised it, which may come after its
        // `since` (Drill late's limit, Main down's), so an open in between
        // never showed it. Every other item is shown from its `since`.
        // `acknowledges` and the plan's `opened_since` read the same rule.
        let alarm = |kind| effort("a", &[Item::Alarm(kind, T)]);
        let rows: Vec<(&str, EffortModel, Option<u64>, u64, bool)> = vec![
            (
                "Drill late: an open after its since, before its raise, never showed it",
                alarm(AlarmKind::DrillLate),
                Some(T + 2 * MIN),
                T + MIN,
                false,
            ),
            (
                "Main down: the same",
                alarm(AlarmKind::MainDown),
                Some(T + 2 * MIN),
                T + MIN,
                false,
            ),
            (
                "an open after its raise showed it",
                alarm(AlarmKind::DrillLate),
                Some(T + 2 * MIN),
                T + 3 * MIN,
                true,
            ),
            (
                "an open as it was raised showed it (open >= raised)",
                alarm(AlarmKind::MainDown),
                Some(T + 2 * MIN),
                T + 2 * MIN,
                true,
            ),
            (
                "an alarm with no raise known: from its since",
                alarm(AlarmKind::DrillLate),
                None,
                T,
                true,
            ),
            (
                "an ask keeps its since, whatever the alarm's raise",
                effort("a", &[Item::Ask(1, AskKind::Consent, T)]),
                Some(T + 2 * MIN),
                T + MIN,
                true,
            ),
            (
                "a room keeps its since",
                effort("a", &[Item::Room("04", T + MIN)]),
                Some(T),
                T + MIN - 1,
                false,
            ),
        ];
        let after = T + 10 * MIN;
        for (what, model, raised, open, want) in rows {
            let raised = raised.map(|raised| standing(raised, false));
            let w = &waiting(std::slice::from_ref(&model))[0];
            let opened = [Opened {
                effort: model.effort.clone(),
                at: EpochMs(open),
                alarm: raised,
            }];
            let world = World::new(after);
            let seen = world.run(|inputs| {
                opened_since(
                    &PushInputs {
                        opened: &opened,
                        ..*inputs
                    },
                    w,
                )
            });
            assert_eq!(seen, want, "opened_since: {what}");
            let first = KeptOpen {
                opened: None,
                alarm: raised,
            };
            assert_eq!(
                acknowledges(&model, first, EpochMs(open)),
                want,
                "the first open: {what}"
            );
            // Kept, an open shows something new later only when it did not.
            let kept = KeptOpen {
                opened: Some(EpochMs(open)),
                alarm: raised,
            };
            assert_eq!(
                acknowledges(&model, kept, EpochMs(after)),
                !want,
                "an open after the kept one: {what}"
            );
        }

        // The plan: an alarm opened after its since but before its raise
        // still goes Emergency at 30 min; opened after its raise, it does not.
        let down = format!("a/alarm/main-down@{T}");
        let at = |open: u64| World {
            opened: vec![("a", open)],
            alarms: vec![("a", standing(T + 3 * MIN, false))],
            pushed: vec![pushed(&down, Some("phone"), Urgency::Normal)],
            ..World::new(T + 30 * MIN).with("a", &[Item::Alarm(AlarmKind::MainDown, T)])
        };
        assert_eq!(
            shown(&at(T + 2 * MIN).plan()),
            vec![format!("pushover emergency {down}")],
            "opened before its raise"
        );
        assert!(at(T + 4 * MIN).plan().is_empty(), "opened after its raise");
    }

    #[test]
    fn an_alarm_raised_again_is_acknowledged_only_by_an_open_made_while_it_stood() {
        // Ticket 100 (fix-forward of 99; ADR 0020, "Opening the effort is
        // the acknowledgement" and "an alarm that clears and comes back
        // within 30 min is the same alarm"; ADR 0035): an open acknowledges
        // an alarm only if it stood when the open came, at or after a raise
        // and before the clear after it. One made while it stood still holds
        // when it is raised again. The alarm: dated T, raised at T+2m,
        // cleared at T+5m, raised again at T+8m as the same alarm. The
        // watchdog notes as it clears whether the open it kept then
        // acknowledged it (`alarm_acknowledged`); the plan's `opened_since`
        // and `acknowledges` read the same rule after the raise again.
        let (since, first, cleared, again) = (T, T + 2 * MIN, T + 5 * MIN, T + 8 * MIN);
        let model = effort("a", &[Item::Alarm(AlarmKind::DrillLate, since)]);
        let w = &waiting(std::slice::from_ref(&model))[0];
        // The alarm raised again, `open` the open the watchdog kept when it
        // cleared, if it came by then.
        let raised_again = |open: Option<u64>| {
            let kept = open.filter(|open| *open <= cleared).map(EpochMs);
            standing(
                again,
                alarm_acknowledged(standing(first, false), EpochMs(since), kept),
            )
        };
        let after = T + 20 * MIN;
        let rows: [(&str, u64, bool); 6] = [
            ("an open before its first raise", first - MIN, false),
            ("an open as it was first raised", first, true),
            ("an open while it first stood", first + MIN, true),
            ("an open in the cleared gap", cleared + MIN, false),
            ("an open as it was raised again", again, true),
            ("an open after the raise again", again + MIN, true),
        ];
        for (what, open, want) in rows {
            let alarm = raised_again(Some(open));
            let opened = [Opened {
                effort: model.effort.clone(),
                at: EpochMs(open),
                alarm: Some(alarm),
            }];
            let seen = World::new(after).run(|inputs| {
                opened_since(
                    &PushInputs {
                        opened: &opened,
                        ..*inputs
                    },
                    w,
                )
            });
            assert_eq!(seen, want, "opened_since: {what}");
            let first_open = KeptOpen {
                opened: None,
                alarm: Some(alarm),
            };
            assert_eq!(
                acknowledges(&model, first_open, EpochMs(open)),
                want,
                "the first open: {what}"
            );
            // Kept, a later open acknowledges the alarm only when it did not
            // (ticket 97's loop guard).
            let kept = KeptOpen {
                opened: Some(EpochMs(open)),
                alarm: Some(alarm),
            };
            assert_eq!(
                acknowledges(&model, kept, EpochMs(after)),
                !want,
                "an open after the kept one: {what}"
            );
        }

        // An open while it first stood, then one kept in the cleared gap
        // for another item: the acknowledgement holds after the raise again.
        let alarm = raised_again(Some(first + MIN));
        assert!(alarm.acknowledged);
        assert!(alarm_acknowledged(
            alarm,
            EpochMs(since),
            Some(EpochMs(cleared + MIN))
        ));

        // The plan: the alarm pushed Normal, its effort last opened in the
        // gap. Emergency at 30 min, unless an open while it first stood
        // acknowledged it.
        let late = format!("a/alarm/drill-late@{since}");
        let at = |alarm: StandingAlarm| World {
            opened: vec![("a", cleared + MIN)],
            alarms: vec![("a", alarm)],
            pushed: vec![pushed(&late, Some("phone"), Urgency::Normal)],
            ..World::new(since + 30 * MIN).with("a", &[Item::Alarm(AlarmKind::DrillLate, since)])
        };
        assert_eq!(
            shown(&at(raised_again(None)).plan()),
            vec![format!("pushover emergency {late}")],
            "never opened while it stood"
        );
        assert!(
            at(raised_again(Some(first + MIN))).plan().is_empty(),
            "opened while it first stood"
        );
    }

    #[test]
    fn quiet_windows() {
        let q: QuietHours =
            serde_json::from_value(json!({ "from": "23:00", "to": "07:00", "zone": "UTC" }))
                .unwrap();
        // T is 2025-12-12 01:40 UTC.
        assert!(is_quiet(&q, EpochMs(T)));
        assert!(!is_quiet(&q, EpochMs(T + 6 * 60 * MIN)));
        assert_eq!(
            next_end(&q, EpochMs(T)),
            Some(EpochMs(T + (5 * 60 + 20) * MIN))
        );
        assert_eq!(
            last_end(&q, EpochMs(T + 6 * 60 * MIN)),
            Some(EpochMs(T + (5 * 60 + 20) * MIN))
        );
        let tokyo: QuietHours =
            serde_json::from_value(json!({ "from": "22:00", "to": "23:00", "zone": "Asia/Tokyo" }))
                .unwrap();
        // 01:40 UTC is 10:40 in Tokyo.
        assert!(!is_quiet(&tokyo, EpochMs(T)));
        assert!(is_quiet(&tokyo, EpochMs(T + 12 * 60 * MIN)));
        let none: QuietHours =
            serde_json::from_value(json!({ "from": "07:00", "to": "07:00", "zone": "UTC" }))
                .unwrap();
        assert!(!is_quiet(&none, EpochMs(T)));
    }
}
