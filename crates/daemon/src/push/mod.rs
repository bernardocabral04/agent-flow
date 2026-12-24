//! Pushes (ADR 0020, 0035, 0039; spec "Pushes"; PSH-1 to PSH-7): the
//! compiler's pure push plan decides; [`web_push`] sends Normal pushes and
//! [`pushover`] Emergency ones, both on the one `crate::outbound` client.
//!
//! **What it plans over.** The watchdog compiles every watched effort in its
//! passes and hands each model here ([`hand_over`]), its `alarm` the one the
//! pass decided (none for an alarm from before the watchdog's first start,
//! never pushed for that spell). An alarm kept from before a daemon start is
//! planned for only once the watchdog has judged its effort past the start
//! grace, and has looked at every effort since: the push deadline is due as
//! the grace ends too, and the watchdog may clear the alarm (ticket 71). What
//! was pushed for one held out is kept meanwhile. An effort with nothing
//! waiting is not held, and a held model keeps only what the plan reads
//! (RS-9). Each hand over plans, as do the watchdog once it has looked at
//! every effort past the grace, and the push deadline ([`PUSH_DEADLINE`],
//! RS-8): the next moment the plan may change with no other event (the start
//! grace's end, an alarm's gathering, an escalation, a push not sent tried
//! again, a device's quiet hours ending), armed through [`crate::deadlines`].
//!
//! **A plan.** One at a time, under the plan lock: the devices paired now
//! with their push settings, the efforts an Allowed device's presence shows
//! visible, what was pushed and when each effort was last opened (the
//! watchdog's kept state), the daemon's start and now go to `plan_pushes`;
//! every push it decides is kept as sent at once, so no later plan decides
//! it again. The lock is then let go and the pushes are sent, all at once,
//! on their own task: a pass that hands over never waits on a service.
//! When they answer, their outcomes are kept under the lock again: a push
//! not sent is owed and tried again a minute on (the plan's `PUSH_RETRY`),
//! and an alarm's `push not sent: <reason>` is set or cleared through the
//! watchdog (PSH-6): set by a push that was not sent, cleared by one sent
//! for it. A push skipped (its effort on screen, or no device taking
//! pushes) says nothing, since its Emergency still comes.
//!
//! **Acknowledging.** Opening the effort on an Allowed device, a paired
//! device the gate let through, acknowledges: the event stream calls
//! [`acknowledge`] with the model the open served, which keeps the open
//! only when that model shows an item begun since the open kept
//! ([`acknowledges`]): an open acknowledges what it showed, never an alarm
//! raised after it. Any other open changes no push, and writing the
//! watchdog's kept state recompiles every held effort and tells every page
//! to read its effort again, which is an open: kept each time, a page and
//! the daemon read and wrote in a loop (ticket 97).
//!
//! **Logs** (RS-11): one line per push sent or not sent, naming where it
//! went and how many items, a debug line per plan (`pushes: planned`) and
//! per batch sent (`pushes: sent`); never a key, an endpoint or a payload.

pub mod pushover;
pub mod web_push;

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};

use agent_flow_compiler::pushes::{
    Opened, PlannedPush, PushDevice, PushInputs, PushTarget, Urgency, acknowledges, kept_pushes,
    next_push_at, plan_pushes,
};
use agent_flow_schema::error::Reason;
use agent_flow_schema::model::EffortModel;
use agent_flow_schema::push::{B64Url, PushPayload, PushSubscription};
use agent_flow_schema::routes::DeviceId;
use agent_flow_schema::vocab::{EffortId, EpochMs, Line};
use agent_flow_store::push_keys::{vapid_key, vapid_public_key};
use agent_flow_store::push_settings::read_device_push_settings;

use crate::session::Caller;
use crate::{Base, Daemon, StartError};

/// The push deadline: the next moment the plan may change.
pub const PUSH_DEADLINE: &str = "push";

/// One effort the plan reads, as the watchdog last compiled it.
#[derive(Debug)]
struct Held {
    model: EffortModel,
    /// The pass that handed it over judged its alarm: it ran past the start
    /// grace.
    judged: bool,
}

/// The efforts the plan reads, and the VAPID public key `push-settings`
/// answers with.
#[derive(Debug, Default)]
pub struct Pushes {
    efforts: Mutex<BTreeMap<EffortId, Held>>,
    plan: tokio::sync::Mutex<()>,
    vapid_public_key: Option<B64Url>,
}

/// One push to send. No `Debug` of its content: it holds a subscription
/// and a payload.
pub struct Push {
    /// What it carries.
    pub payload: PushPayload,
    /// A Normal push's subscription; none for Pushover.
    pub subscription: Option<PushSubscription>,
}

impl fmt::Debug for Push {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Push(…)")
    }
}

/// What a sender did: sent, or not sent and why in one line. A sender never
/// returns an error and never panics (PSH-2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushOutcome {
    /// The service took it.
    Sent,
    /// It was not sent: why, in one line (a [`Reason`] is one by
    /// construction), naming the cause, never a credential or a body.
    NotSent(Reason),
}

/// What a plan does to an alarm's `push not sent`: clears it (a push for
/// the alarm was sent) or sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotSentMark {
    /// A push for the alarm was sent.
    Clear,
    /// Its push was not sent: why.
    Set(Line),
}

/// The words of a push not sent whose reason came empty.
const NOT_SENT: &str = "the push was not sent";

/// Not sent, because `reason`.
pub(crate) fn not_sent(reason: &str) -> PushOutcome {
    PushOutcome::NotSent(Reason::from(reason))
}

/// Builds the state before anything listens: the VAPID key pair, made on
/// the first start; an `Err` (the key file unreadable) refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Pushes, StartError> {
    let instance = base.instance.clone();
    let key = match tokio::task::spawn_blocking(move || vapid_key(&instance)).await {
        Ok(Ok(key)) => key,
        Ok(Err(err)) => return Err(StartError::new("pushes", err.to_string())),
        Err(_) => return Err(StartError::new("pushes", "the VAPID key was not made")),
    };
    let public = B64Url::try_from(vapid_public_key(&key))
        .map_err(|_| StartError::new("pushes", "the VAPID public key is not base64url"))?;
    Ok(Pushes {
        vapid_public_key: Some(public),
        ..Pushes::default()
    })
}

/// This Environment's VAPID public key; `None` only before the start.
pub fn public_key(daemon: &Daemon) -> Option<B64Url> {
    daemon.push.vapid_public_key.clone()
}

/// Its own long-running work: none. Plans run on a hand-over and at the
/// push deadline.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// The push acknowledgement hook: `caller`, let through by the gate, opened
/// `effort` on the Board and was served `served`, which acknowledges its
/// pushes. Only a paired device's request acknowledges, and the open is
/// kept only when `served` shows an item begun since the open kept
/// ([`acknowledges`]): what the open did not show, it does not acknowledge.
pub fn acknowledge(daemon: &Arc<Daemon>, effort: &EffortId, caller: &Caller, served: &EffortModel) {
    if caller.device.is_none() {
        return;
    }
    let at = daemon.deadlines.now();
    let kept =
        crate::watchdog::note_opened(daemon, effort, at, |kept| acknowledges(served, kept, at));
    tracing::debug!(hook = "push::acknowledge", effort = %effort, kept, "opened");
}

/// The watchdog's hand-over: `effort` as its pass compiled it (`None`:
/// nothing waits in it), its alarm `judged` by that pass or only kept, then a
/// plan.
pub(crate) async fn hand_over(
    daemon: &Arc<Daemon>,
    effort: &EffortId,
    model: Option<EffortModel>,
    judged: bool,
) {
    {
        let mut efforts = lock(&daemon.push.efforts);
        match model.filter(|m| m.alarm.is_some() || !m.attention.is_empty()) {
            Some(model) => {
                let model = trimmed(model);
                efforts.insert(effort.clone(), Held { model, judged });
            }
            None => {
                efforts.remove(effort);
            }
        }
    }
    plan(daemon).await;
}

/// The model with only what the plan reads.
fn trimmed(model: EffortModel) -> EffortModel {
    let mut model = EffortModel {
        moments: Vec::new(),
        nodes: Vec::new(),
        edges: Vec::new(),
        lanes: Vec::new(),
        groups: Vec::new(),
        stages: Vec::new(),
        rooms: Vec::new(),
        asks: Vec::new(),
        banners: Vec::new(),
        folded_banners: Vec::new(),
        broken: Vec::new(),
        next: None,
        eta: None,
        liveness: None,
        main_line: None,
        ..model
    };
    for item in &mut model.attention {
        if let agent_flow_schema::model::AttentionSubject::Room { room } = &mut item.subject {
            room.open_cards.clear();
        }
    }
    model
}

/// One plan: decided and kept under the plan lock, then sent outside it,
/// on its own task: a watchdog pass that hands over never waits on a
/// service.
pub(crate) async fn plan(daemon: &Arc<Daemon>) {
    let (at, sends) = decide(daemon).await;
    if !sends.is_empty() {
        let daemon = Arc::clone(daemon);
        drop(crate::spawn_task(async move {
            deliver(&daemon, at, sends).await
        }));
    }
}

/// One push to send, as the plan decided it.
struct Outgoing {
    /// The decision (always a `Send`).
    push: PlannedPush,
    /// A Normal push's subscription.
    subscription: Option<PushSubscription>,
}

/// Every held model; and, while an alarm waits for the watchdog to judge it
/// past the start grace, what the plan decides over: the same without it.
fn held_models(daemon: &Daemon) -> (Vec<EffortModel>, Option<Vec<EffortModel>>) {
    let looked = crate::watchdog::grace_passed(daemon);
    let held = lock(&daemon.push.efforts);
    let waits = |held: &Held| !(looked && held.judged) && held.model.alarm.is_some();
    let all = held.values().map(|held| held.model.clone()).collect();
    let judged = held.values().any(waits).then(|| {
        held.values()
            .map(|held| {
                let mut model = held.model.clone();
                if waits(held) {
                    model.alarm = None;
                }
                model
            })
            .collect()
    });
    (all, judged)
}

/// Decides, keeps every push decided as sent, arms the push deadline:
/// when, and what to send.
async fn decide(daemon: &Arc<Daemon>) -> (EpochMs, Vec<Outgoing>) {
    let _one = daemon.push.plan.lock().await;
    let now = daemon.deadlines.now();
    let (efforts, judged) = held_models(daemon);
    let settings = {
        let instance = daemon.instance.clone();
        tokio::task::spawn_blocking(move || read_device_push_settings(&instance))
            .await
            .unwrap_or_default()
    };
    let paired = daemon.sessions.devices(now);
    let mut subscriptions: BTreeMap<DeviceId, PushSubscription> = BTreeMap::new();
    let devices: Vec<PushDevice> = paired
        .iter()
        .map(|p| {
            let entry = settings.get(&p.device);
            let subscription = entry
                .filter(|e| e.settings.opt_in && !e.expired)
                .and_then(|e| e.settings.subscription.clone());
            if let Some(subscription) = &subscription {
                subscriptions.insert(p.device.clone(), subscription.clone());
            }
            PushDevice {
                device: p.device.clone(),
                takes_pushes: subscription.is_some(),
                quiet: entry.and_then(|e| e.settings.quiet_hours.clone()),
            }
        })
        .collect();
    let visible: Vec<EffortId> = efforts
        .iter()
        .map(|m| m.effort.clone())
        .filter(|e| crate::presence::visible(daemon, e))
        .collect();
    let kept = crate::watchdog::push_state(daemon);
    let opened: Vec<Opened> = kept.opened;
    let inputs = PushInputs {
        efforts: judged.as_deref().unwrap_or(&efforts),
        devices: &devices,
        visible: &visible,
        opened: &opened,
        pushed: &kept.pushed,
        started_at: kept.started_at,
        now,
    };
    let planned = plan_pushes(&inputs);
    let pushed = kept_pushes(
        &PushInputs {
            efforts: &efforts,
            ..inputs
        },
        &planned,
    );
    let next = next_push_at(&PushInputs {
        pushed: &pushed,
        ..inputs
    });
    crate::watchdog::note_pushes(daemon, pushed).await;
    arm(daemon, next);
    // A push skipped (its effort on screen, or no device takes pushes) is
    // kept as decided and says nothing: the Emergency still comes.
    let sends: Vec<Outgoing> = planned
        .into_iter()
        .filter_map(|push| match &push {
            PlannedPush::Send { to, .. } => {
                let subscription = match to {
                    PushTarget::Device(device) => subscriptions.get(device).cloned(),
                    PushTarget::Pushover => None,
                };
                Some(Outgoing { push, subscription })
            }
            PlannedPush::Skip { .. } => None,
        })
        .collect();
    tracing::debug!(
        sends = sends.len(),
        efforts = efforts.len(),
        devices = devices.iter().filter(|d| d.takes_pushes).count(),
        "pushes: planned"
    );
    (now, sends)
}

/// Arms the push deadline at `next`, or cancels it.
fn arm(daemon: &Arc<Daemon>, next: Option<EpochMs>) {
    match next {
        Some(at) if daemon.deadlines.armed(PUSH_DEADLINE) == Some(at) => {}
        Some(at) => daemon.deadlines.arm(PUSH_DEADLINE, at, fire),
        None => {
            daemon.deadlines.cancel(PUSH_DEADLINE);
        }
    }
}

/// Sends the pushes decided at `at`, all at once and under no lock, then
/// keeps each outcome under the plan lock: an Emergency no longer awaiting
/// its answer, a push not sent owed, and each
/// alarm's `push not sent` set or cleared (PSH-6). After one not sent, a
/// plan arms its try a minute on.
async fn deliver(daemon: &Arc<Daemon>, at: EpochMs, sends: Vec<Outgoing>) {
    let outcomes = futures_util::future::join_all(sends.iter().map(|o| send(daemon, o))).await;
    let failed = {
        let _one = daemon.push.plan.lock().await;
        // Each alarm's push not sent: cleared by any push sent for it, else
        // the last reason.
        let mut marks: BTreeMap<EffortId, NotSentMark> = BTreeMap::new();
        let mut kept: Vec<(&PlannedPush, bool)> = Vec::new();
        for (outgoing, outcome) in sends.iter().zip(outcomes) {
            kept.push((&outgoing.push, outcome == PushOutcome::Sent));
            let mark = match outcome {
                PushOutcome::Sent => NotSentMark::Clear,
                PushOutcome::NotSent(reason) => {
                    // A reason is one line by construction; an empty one
                    // says so in general words, never taken for a push sent.
                    match Line::try_from(reason.as_str()).or_else(|_| Line::try_from(NOT_SENT)) {
                        Ok(line) => NotSentMark::Set(line),
                        Err(_) => continue,
                    }
                }
            };
            for effort in outgoing.push.alarms() {
                // A push sent for the alarm clears it, whatever else failed.
                if marks.get(effort) != Some(&NotSentMark::Clear) {
                    marks.insert(effort.clone(), mark.clone());
                }
            }
        }
        let failed = kept.iter().filter(|(_, sent)| !sent).count();
        crate::watchdog::note_outcomes(daemon, at, &kept, marks).await;
        tracing::debug!(
            sent = sends.len() - failed,
            not_sent = failed,
            "pushes: sent"
        );
        failed
    };
    if failed > 0 {
        fire(Arc::clone(daemon)).await;
    }
}

/// What the push deadline runs: a plan.
fn fire(daemon: Arc<Daemon>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move { plan(&daemon).await })
}

/// Sends one planned push and logs it.
async fn send(daemon: &Arc<Daemon>, outgoing: &Outgoing) -> PushOutcome {
    let PlannedPush::Send {
        to,
        urgency,
        items,
        payload,
        ..
    } = &outgoing.push
    else {
        return PushOutcome::Sent;
    };
    let push = Push {
        payload: payload.clone(),
        subscription: outgoing.subscription.clone(),
    };
    let (service, outcome) = match to {
        PushTarget::Device(_) => (
            "web push",
            web_push::send(&daemon.outbound, &daemon.instance, &push).await,
        ),
        PushTarget::Pushover => (
            "pushover",
            pushover::send(&daemon.outbound, &daemon.instance, &push).await,
        ),
    };
    let urgency = match urgency {
        Urgency::Normal => "normal",
        Urgency::Emergency => "emergency",
    };
    let items = items.len();
    match &outcome {
        PushOutcome::Sent => tracing::info!(to = service, urgency, items, "push sent"),
        PushOutcome::NotSent(reason) => {
            tracing::warn!(to = service, urgency, items, reason = %reason, "push not sent");
        }
    }
    outcome
}

/// The no-longer-watched effort leaves the plan.
pub(crate) fn forget(daemon: &Daemon, effort: &EffortId) {
    lock(&daemon.push.efforts).remove(effort);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
