//! The Send pipeline (ADR 0003, 0009, 0030; spec "The Send pipeline"):
//! staging, the gates, one Send in flight, delivery to a room's thread
//! through the T3 reach, and the crash-recovery pass over logged,
//! undelivered Sends.
//!
//! [`stage`] is the one function the `staged` route calls, and [`send`] the
//! one the `send` route calls (API-4). Each reads the room's live view
//! (`store::live::live_room`, with the reach's T3 facts) and asks the
//! compiler's gate (`compiler::staged`), so the Send button and the refusal
//! never disagree; store then writes under its lock, where the number, the
//! revision and the base are checked again.
//!
//! - **Staging** replaces the room's staged set at the next revision
//!   (`store::staged::write_staged`; the last edit wins). It is refused for a
//!   credential-looking text, on a read-only room (`legacy` on a Legacy
//!   effort), for an item the Record cannot take, and `stale-revision` for a
//!   write built on items already sent.
//! - **A Send** passes the credential matcher and the Send gate, then is
//!   logged, numbered, before anything is dispatched
//!   (`store::send_log::log_send`, which marks the staged set sent and
//!   clears it). A clear that fails is logged and changes nothing: the set
//!   reads as sent. The route answers once the Send is logged, `queued`
//!   when the room cannot take it now; delivery follows in the room's run,
//!   its `delivered` on the event stream.
//! - **Delivery** ([`kick`]): each room's run is a task of its own, one at
//!   a time per room (so no Send is dispatched twice at once) and rooms in
//!   parallel (so a slow T3 answer for one room holds back no other); a
//!   change while a room's run is going has it run once more. While the
//!   reach answers and the room
//!   takes a Send (live, not read-only, and its Record waiting, or working
//!   with its thread idle or for 5 minutes already), each queued Send is
//!   read back from the Send log (`store::send_log::logged_send`) and only
//!   that line is dispatched, headed by `dispatch_text` with the body `room
//!   pending` prints (`fold_room::send_body_for`; RCH-4, ADR 0009), to the
//!   room's thread as its Record names it now, in number order, each after
//!   T3 accepted the one before. `delivered N` is appended when T3 accepts it.
//!   Delivery stays at least once: a Send T3 accepted whose `delivered` line did
//!   not land is dispatched again, and a doubled message changes nothing,
//!   since a room applies only what `room pending` prints (ADR 0009).
//! - **The queue** is the Send log alone. [`Sends`] keeps only the rooms
//!   whose log may hold a queued Send, so a change knows which rooms to try
//!   again. [`serve`] builds it at start from every Send log
//!   (`store::send_log::undelivered_rooms`: the crash-recovery pass), then
//!   tries those rooms on every change the event stream publishes: a file
//!   the room's Send needs changed, or T3's facts moved (a room's thread
//!   back, the reach answering again). So a Send to an offline room waits in
//!   the log and goes when the room is back (RS-8: no timer).
//!
//! No log line holds a Send's actions, Bernardo's words or a Record's text
//! (RS-11): a line names the effort, the room and the number; a T3 refusal
//! is named by its method and tag, and a room view that does not compile by
//! its kind. A failed delivery is logged once per room, and again
//! only when its line changes (EXE-5).
//!
//! Ported from matt-board's `server/src/send/pipeline.ts` and the delivery
//! of `server/src/mod/hub.ts`, rewritten onto the T3 reach.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use agent_flow_compiler::compile::CompileError;
use agent_flow_compiler::fold_room::send_body_for;
use agent_flow_compiler::staged::{
    GateInputs, SendRefused, gate_of, room_gate, send_gate, stage_check,
};
use agent_flow_schema::model::{RoomStatusView, RoomView};
use agent_flow_schema::routes::{
    ErrorCode, SendRequest, SendResponse, StagedWriteRequest, StagedWriteResponse,
};
use agent_flow_schema::vocab::{EffortId, EpochMs, RoomNumber, SendNumber};
use agent_flow_store::instance::Instance;
use agent_flow_store::live::{LiveRefused, live_room};
use agent_flow_store::send_log::{
    NewSend, SendLogRefused, log_delivered, log_send, logged_send, undelivered_rooms,
};
use agent_flow_store::staged::{StagedRefused, write_staged};
use agent_flow_t3::{Dispatch, T3Error, dispatch_text};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use crate::api::Refusal;
use crate::{Base, Daemon, StartError};

/// A room, by effort and number.
type RoomKey = (EffortId, RoomNumber);

/// The rooms whose Send log may hold a queued Send, and each room's
/// delivery run.
#[derive(Debug, Default)]
pub struct Sends {
    /// Rooms to try again on the next change.
    queued: Mutex<BTreeSet<RoomKey>>,
    /// The rooms whose delivery runs now: one run at a time per room, so no
    /// Send is dispatched twice at once, and every room in a task of its
    /// own, so a slow room holds back no other.
    runs: Mutex<BTreeMap<RoomKey, Run>>,
    /// The last delivery failure logged per room (EXE-5).
    logged: Mutex<BTreeMap<RoomKey, String>>,
}

/// A room's delivery run.
#[derive(Debug, Default)]
struct Run {
    /// A change came while it ran: it runs once more when it ends.
    again: bool,
}

impl Sends {
    fn queue(&self, key: RoomKey) {
        lock(&self.queued).insert(key);
    }

    fn settle(&self, key: &RoomKey) {
        lock(&self.queued).remove(key);
        lock(&self.logged).remove(key);
    }

    fn rooms(&self) -> Vec<RoomKey> {
        lock(&self.queued).iter().cloned().collect()
    }
}

/// Clears a room's run if its task ends without doing so (a panic, RS-6),
/// so the next change starts it again.
struct Running {
    daemon: Arc<Daemon>,
    key: RoomKey,
    armed: bool,
}

impl Running {
    /// The run ended and cleared itself.
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.armed {
            lock(&self.daemon.sends.runs).remove(&self.key);
        }
    }
}

/// Starts room `key`'s delivery run as a task of its own; when one runs
/// already, it runs once more when it ends, so a Send logged meanwhile is
/// not missed.
pub fn kick(daemon: &Arc<Daemon>, key: RoomKey) {
    {
        let mut runs = lock(&daemon.sends.runs);
        if let Some(run) = runs.get_mut(&key) {
            run.again = true;
            return;
        }
        runs.insert(key.clone(), Run::default());
    }
    let mut running = Running {
        daemon: Arc::clone(daemon),
        key,
        armed: true,
    };
    crate::spawn_task(async move {
        let daemon = Arc::clone(&running.daemon);
        loop {
            let (effort, room) = &running.key;
            deliver_room(&daemon, effort, room).await;
            let mut runs = lock(&daemon.sends.runs);
            match runs.get_mut(&running.key) {
                Some(run) if run.again => run.again = false,
                _ => {
                    runs.remove(&running.key);
                    drop(runs);
                    running.disarm();
                    break;
                }
            }
        }
    });
}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Sends, StartError> {
    let _ = base;
    Ok(Sends::default())
}

/// Its own long-running work: the crash-recovery pass, then delivery on
/// every change (see the module doc). Each room's delivery runs as a task
/// of its own ([`kick`]), so a panic ends that run only (RS-6), and this
/// loop never waits on T3.
pub async fn serve(daemon: Arc<Daemon>) {
    // Subscribed before the pass reads, so no change after it is missed.
    let mut changes = crate::events::changes(&daemon);
    let found = blocking(&daemon, undelivered_rooms)
        .await
        .unwrap_or_default();
    if !found.is_empty() {
        tracing::info!(rooms = found.len(), "send: rooms with undelivered Sends");
    }
    for key in found {
        daemon.sends.queue(key);
    }
    pass(&daemon);
    loop {
        match changes.recv().await {
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
        // One pass for every change already waiting.
        while let Ok(_) | Err(TryRecvError::Lagged(_)) = changes.try_recv() {}
        pass(&daemon);
    }
}

/// Starts every queued room's delivery run (see [`kick`]).
fn pass(daemon: &Arc<Daemon>) {
    for key in daemon.sends.rooms() {
        kick(daemon, key);
    }
}

// ---------------------------------------------------------------------------
// The routes' functions

/// Replaces room `room`'s staged items in `effort` with `request`'s, written
/// on its base revision (see the module doc).
pub async fn stage(
    daemon: &Arc<Daemon>,
    effort: EffortId,
    room: RoomNumber,
    request: StagedWriteRequest,
) -> Result<StagedWriteResponse, Refusal> {
    let view = room_view(daemon, &effort, &room).await?;
    stage_check(&view, &request.items).map_err(|err| gate_refusal(&err))?;
    let StagedWriteRequest { base, items } = request;
    blocking(daemon, {
        let (effort, room) = (effort.clone(), room.clone());
        move |instance| write_staged(instance, &effort, &room, base, items)
    })
    .await?
    .map_err(|err| staged_refusal(&err))?;
    let after = room_view(daemon, &effort, &room).await?;
    Ok(StagedWriteResponse {
        staged: after.staged,
        changed: after.changed,
    })
}

/// Sends room `room`'s staged items in `effort` as Send `request.expected`,
/// then tries delivery at once (see the module doc).
pub async fn send(
    daemon: &Arc<Daemon>,
    effort: EffortId,
    room: RoomNumber,
    request: SendRequest,
) -> Result<SendResponse, Refusal> {
    let view = room_view(daemon, &effort, &room).await?;
    let actions =
        send_gate(&view, &request, daemon.deadlines.now()).map_err(|err| gate_refusal(&err))?;
    let address = view
        .record
        .as_ref()
        .and_then(|record| record.address.clone())
        .ok_or_else(|| gate_refusal(&SendRefused::NoThread))?;
    let new = NewSend {
        n: request.expected,
        revision: request.revision,
        address,
        actions,
    };
    let logged = blocking(daemon, {
        let (effort, room) = (effort.clone(), room.clone());
        move |instance| log_send(instance, &effort, &room, new)
    })
    .await?
    .map_err(|err| log_refusal(&err))?;
    let n = logged.n;
    if let Some(why) = &logged.not_cleared {
        tracing::warn!(effort = %effort, room = %room, n = %n, error = %why,
            "send logged; its staged items were not cleared");
    }
    tracing::info!(effort = %effort, room = %room, n = %n, "send logged");
    // Queued while the room cannot take it now; delivery follows, its
    // `delivered` on the event stream.
    let queued = daemon.reach.client().is_none() || takes(&view, daemon.deadlines.now()).is_none();
    daemon.sends.queue((effort.clone(), room.clone()));
    kick(daemon, (effort, room));
    Ok(SendResponse { n, queued })
}

// ---------------------------------------------------------------------------
// Delivery

/// Delivers room `room`'s queued Sends in `effort`, in number order, while
/// the reach answers and the room takes a Send (see the module doc). The
/// room stays queued until its log holds no queued Send, or it can never
/// take one (gone, or read-only). Only its run calls it ([`kick`]).
async fn deliver_room(daemon: &Arc<Daemon>, effort: &EffortId, room: &RoomNumber) {
    let key = (effort.clone(), room.clone());
    // Queued until this run settles it: every exit that does not (no reach,
    // a room that cannot take a Send now, a failure) leaves the room for the
    // next change, though an earlier run settled it while a Send was logged.
    daemon.sends.queue(key.clone());
    let Some(client) = daemon.reach.client() else {
        return;
    };
    let view = match live_view(daemon, effort, room).await {
        Ok(Ok(view)) => view,
        // Gone: no effort or no room by that name, so nothing to deliver.
        Ok(Err(
            LiveRefused::NoEffort { .. } | LiveRefused::Compile(CompileError::NoRoom { .. }),
        )) => {
            daemon.sends.settle(&key);
            return;
        }
        // Its kind alone: a compile's line may quote a Record's text (RS-11).
        Ok(Err(err)) => {
            let why = format!("the room's view did not compile ({})", err.kind());
            return failed(daemon, &key, None, &why);
        }
        Err(_) => return failed(daemon, &key, None, "internal error"),
    };
    if view.read_only.is_some() {
        daemon.sends.settle(&key);
        return;
    }
    let queued: Vec<SendNumber> = view
        .sends
        .sends
        .iter()
        .filter(|s| s.queued)
        .map(|s| s.n)
        .collect();
    if queued.is_empty() {
        daemon.sends.settle(&key);
        return;
    }
    let Some(thread) = takes(&view, daemon.deadlines.now()) else {
        return;
    };
    for n in queued {
        let read = blocking(daemon, {
            let key = key.clone();
            move |instance| logged_send(instance, &key.0, &key.1, n)
        })
        .await;
        let logged = match read {
            Ok(Ok(logged)) if logged.delivered.is_none() => logged,
            Ok(Ok(_)) => continue,
            Ok(Err(err)) => return failed(daemon, &key, Some(n), &err.to_string()),
            Err(_) => return failed(daemon, &key, Some(n), "internal error"),
        };
        let text = dispatch_text(Dispatch::Send {
            number: n,
            body: &send_body_for(logged.at, &logged.actions, view.record.as_ref()),
        });
        if let Err(err) = client.dispatch(&thread, &text).await {
            return failed(daemon, &key, Some(n), &untold(&err));
        }
        let landed = blocking(daemon, {
            let key = key.clone();
            move |instance| log_delivered(instance, &key.0, &key.1, n)
        })
        .await;
        match landed {
            Ok(Ok(_)) => {
                lock(&daemon.sends.logged).remove(&key);
                tracing::info!(effort = %effort, room = %room, n = %n, "send delivered");
            }
            Ok(Err(err)) => return failed(daemon, &key, Some(n), &err.to_string()),
            Err(_) => return failed(daemon, &key, Some(n), "internal error"),
        }
    }
    daemon.sends.settle(&key);
}

/// The room's thread, when the room takes a Send now: live, and its gate
/// open but for the Sends it already has (the queued one is this one).
fn takes(view: &RoomView, now: EpochMs) -> Option<agent_flow_schema::vocab::ThreadId> {
    let live = matches!(
        view.status,
        Some(RoomStatusView::Waiting { .. } | RoomStatusView::Working { .. })
    );
    let gate = GateInputs {
        queued: None,
        outstanding: None,
        ..gate_of(view, now)
    };
    if !live || room_gate(&gate).is_err() {
        return None;
    }
    view.record
        .as_ref()
        .and_then(|record| record.address.as_ref())
        .map(|address| address.thread_id.clone())
}

/// A delivery that failed: the Send stays queued, and the line is logged
/// once per room until it changes (EXE-5).
fn failed(daemon: &Daemon, key: &RoomKey, n: Option<SendNumber>, why: &str) {
    let n = n.map_or_else(|| "-".to_owned(), |n| n.to_string());
    let line = format!("Send #{n}: {why}");
    let first = lock(&daemon.sends.logged).insert(key.clone(), line.clone()) != Some(line);
    if first {
        tracing::warn!(effort = %key.0, room = %key.1, n = %n, error = %why,
            "send not delivered; it stays queued");
    }
}

/// A failed dispatch in one line that cannot quote the text dispatched: a
/// refusal by T3's method and tag alone, since its message is T3's own words.
fn untold(err: &T3Error) -> String {
    match err {
        T3Error::Refused { method, tag, .. } => format!("T3 refused {method}: {tag}"),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Reads and refusals

/// The room's live view now, with the reach's T3 facts.
async fn room_view(
    daemon: &Arc<Daemon>,
    effort: &EffortId,
    room: &RoomNumber,
) -> Result<RoomView, Refusal> {
    live_view(daemon, effort, room)
        .await?
        .map_err(|err| Refusal::of_kind(err.kind(), err))
}

/// The room's live view now, or the store's refusal.
async fn live_view(
    daemon: &Arc<Daemon>,
    effort: &EffortId,
    room: &RoomNumber,
) -> Result<Result<RoomView, LiveRefused>, Refusal> {
    let facts = crate::events::t3_facts(daemon);
    let (effort, room) = (effort.clone(), room.clone());
    blocking(daemon, move |instance| {
        live_room(instance, &effort, &room, Some(&facts), &[])
    })
    .await
}

/// Runs a store call on the blocking pool (RS-7).
async fn blocking<T: Send + 'static>(
    daemon: &Daemon,
    call: impl FnOnce(&Instance) -> T + Send + 'static,
) -> Result<T, Refusal> {
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || call(&instance))
        .await
        .map_err(|_| Refusal::internal())
}

/// The gate's refusal as the route answers it: its own code.
fn gate_refusal(err: &SendRefused) -> Refusal {
    Refusal::new(err.code(), err.to_string())
}

/// A staging write's refusal: a base built on a Send is `stale-revision`.
fn staged_refusal(err: &StagedRefused) -> Refusal {
    match err {
        StagedRefused::SentBase { .. } => Refusal::new(ErrorCode::StaleRevision, err.to_string()),
        other => Refusal::of_kind(other.kind(), other),
    }
}

/// The Send log's refusal: a number taken is the Send gate's, a revision
/// changed `stale-revision`, a Legacy effort `legacy`.
fn log_refusal(err: &SendLogRefused) -> Refusal {
    let code = match err {
        SendLogRefused::Taken { .. } => ErrorCode::SendGate,
        SendLogRefused::StaleRevision { .. } => ErrorCode::StaleRevision,
        SendLogRefused::Legacy { .. } => ErrorCode::Legacy,
        other => return Refusal::of_kind(other.kind(), other),
    };
    Refusal::new(code, err.to_string())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
