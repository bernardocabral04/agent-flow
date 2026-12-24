//! The event stream and the lazy compile (API-6; RS-8).
//!
//! **The stream.** One SSE stream per page and Environment ([`stream`]),
//! opened on a ticket from `events-ticket`: `ready` first, then one `change`
//! per topic that changed (an [`EventMessage`]), and a `heartbeat` every
//! [`HEARTBEAT`] on the daemon's clock. A stream that falls behind gets
//! `ready` again: re-fetch what the page shows.
//!
//! **What changes.** The daemon acts only on a file-system event or a T3
//! push (RS-8); of T3's pushes, only one that moves a fact some reader
//! reads (ticket 43). The store's watcher reports each state file it touched;
//! [`agent_flow_store::watcher::StateFile::topics`] maps every kind to its
//! topics (journals, the Send log and staged items, the ask log, display and
//! the settled fact, the PR fact, the watch state, the Harness result, pairing and
//! push settings). A folder made is looked at once more when it is watched,
//! its state files told again ([`look_again`]; ticket 60). The reach says
//! T3's facts moved through [`t3_changed`]. Both arrive on one inbox,
//! handled in order by [`serve`], each batch its own task (RS-6): the
//! efforts whose threads a file may name anew (a Status Record, a room's
//! Record, an effort's folder) have their names read again
//! (`crate::facts::rename`), the held models are compiled again, then each
//! topic is published once per batch. A batch also marks each compile in
//! flight it touches stale (every one, on lost events or T3's facts), so that compile
//! runs again before it holds a model; and a read that a batch touching its
//! effort overtook (it began between the read's start and the end of its
//! subscribe) publishes its effort and rooms, so the page reads them again,
//! unless only T3's facts overtook it and its effort was held throughout:
//! the facts batch publishes that effort when its model changed, so a facts
//! move that changes no model sets off no read.
//!
//! **The lazy compile.** An effort's model is held only while a browser
//! subscribes to it, or while an alarm rule needs it. A live `effort` read
//! is the effort's *open* ([`open_effort`]): it calls
//! [`crate::pr_watch::on_open`] and [`crate::push::acknowledge`], and, when
//! the device has a stream open, subscribes the effort until that device's
//! streams all close (a `room` read subscribes its effort too, with no
//! hook). A page opens what it shows again on each `ready`. Its model is compiled on subscribe and on each
//! change to it; an effort with no subscriber is never compiled on a change.
//! A `room` read compiles its own effort only: its strip takes the other
//! efforts' items from the held models and the last home read (before the
//! daemon's first home read, it reads home once to fill them).
//! When its last subscriber leaves, [`crate::watchdog::needs_compile`] is
//! asked before the model is dropped, and asked again on each later change
//! while it answers `true`. A Legacy effort is therefore compiled for its
//! own view only when it is opened. `home` takes its Settled row from the
//! read the store keeps of it ([`agent_flow_store::legacy::home_row`]):
//! one read in the daemon's life, again only when its files change.
//!
//! **What stands is not compiled again** (ticket 53). A compile is kept with
//! what it read: the stamps of the effort's files, the watchdog's rows and
//! alarm of it, and the state of its own threads and the shell-wide T3
//! facts, as digests ([`Read`]); a tool call on a thread, which T3 pushes
//! most, changes none of them. While all of it is unchanged, a held model is not compiled
//! again, whoever's thread moved, and the `effort`, `room` and `home` reads
//! show it: the clock moves nothing else of a live model but its moment and
//! its ETA, and each read works its ETA out anew. `home` keeps each effort's
//! row of the last home read the same way ([`KeptRow`]), a few kilobytes
//! where its model holds hundreds, while a stream is open; the last one's
//! end drops them. An alarm that time alone raises is the watchdog's: it
//! writes it to its file, which the next look at the effort reads.
//!
//! **One compile at a time** ([`turn`]; ticket 53): the reads here, the
//! watchdog's pass and the lane count, each the read of an effort's whole
//! Records, run one after the other in the order they asked. A `home` read
//! lets whoever waits run between two efforts, and what an alarm waits for
//! waits at most [`TURN_WAIT`] each time. A Send's compile
//! (`crate::send`) and the names a batch reads before it publishes
//! (`crate::facts::rename`) take no turn.
//!
//! **For later tickets.** [`changes`] is the in-process change
//! subscription: every topic the streams get, in the same order.
//! [`t3_facts`] is the T3 facts now, so no answer path compiles.
//!
//! Ported from matt-board's `server/src/events`.

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_compiler::compile::Sources;
use agent_flow_compiler::eta::Learned;
use agent_flow_compiler::graph::one_line;
use agent_flow_compiler::home::{
    EffortRow, HomeInputs, LegacyRow, effort_row, environment_attention, home,
};
use agent_flow_schema::model::{AttentionItem, BrokenEffort, EffortModel, Home, RoomView};
use agent_flow_schema::routes::{
    DeviceId, EVENT_CHANGE, EVENT_HEARTBEAT, EVENT_READY, EventMessage, EventTopic,
};
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::vocab::{EffortId, EnvironmentId, EpochMs, RoomNumber};
use agent_flow_store::instance::Instance;
use agent_flow_store::live::{
    Compiled, LiveRefused, Reads, Seen, compile_live, effort_model, effort_sources, live_room,
    row_now,
};
use agent_flow_store::watcher::{Change, StateFile, StateWatcher, watch};
use agent_flow_store::{display, sources};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use tokio::sync::{broadcast, mpsc, oneshot, watch as tokio_watch};

use crate::api::Refusal;
use crate::facts::FactsIndex;
use crate::session::Caller;
use crate::{Base, Daemon, StartError};

/// How often an open stream hears a heartbeat (a named deadline, RS-8).
pub const HEARTBEAT: Duration = Duration::from_secs(15);

/// The heartbeat's deadline name, armed only while a stream is open.
pub const HEARTBEAT_DEADLINE: &str = "events-heartbeat";

/// How many topics a slow subscriber may fall behind before it is told to
/// re-read everything (`ready` again on a stream, `Lagged` in-process).
pub const CHANGES_BACKLOG: usize = 1024;

/// The slow compile's deadline names, `:<n>` each (a test instance's knob).
pub const SLOW_COMPILE_DEADLINE: &str = "events-slow-compile";

/// What [`serve`] handles, in order.
#[derive(Debug)]
enum Input {
    /// The store's watcher saw a state file change, or lost events.
    File(Change),
    /// The reach's T3 facts changed; `environment` when T3's answer or
    /// version moved too.
    Facts { environment: bool },
}

/// Who subscribes to what, and the models held.
#[derive(Debug, Default)]
struct Subscriptions {
    /// Each device's open streams.
    streams: BTreeMap<DeviceId, usize>,
    /// The efforts each device opened while it had a stream open, until
    /// its streams all close.
    interest: BTreeMap<DeviceId, BTreeSet<EffortId>>,
    /// The models compiled and held, by effort.
    held: BTreeMap<EffortId, Arc<Held>>,
    /// Home's row of each effort of this agent-flow, as the last home read
    /// compiled it; none while no stream is open.
    rows: BTreeMap<EffortId, Arc<KeptRow>>,
    /// The efforts whose compile for holding is in flight, or waits its turn.
    compiling: BTreeSet<EffortId>,
    /// In flight, and changed since that compile began: compile again.
    stale: BTreeSet<EffortId>,
    /// How many inbox batches have begun, each batch's number.
    generation: u64,
    /// The last batch that touched each effort: named it in a topic.
    touched: BTreeMap<EffortId, u64>,
    /// The last batch that touched every effort (lost events, T3's facts,
    /// a file every effort reads).
    touched_every: u64,
    /// The last batch whose files touched every effort (lost events, a
    /// file every effort reads): [`Self::touched_every`] without T3's facts.
    files_every: u64,
    /// The models held when T3's facts first moved since the last facts
    /// batch began: what that batch tells a changed model by, though a
    /// compile in between already read the new facts.
    facts_baseline: Option<BTreeMap<EffortId, Arc<Held>>>,
}

/// What a compile of an effort read, told without reading it again: a
/// reader that finds it unchanged shows what it compiled then (ticket 53).
#[derive(Debug, Clone)]
struct Read {
    /// Of the Instance.
    seen: Seen,
    /// The threads the effort's Records name.
    named: crate::facts::Named,
    /// Of T3's facts: the shell-wide ones and those threads' state.
    facts: crate::facts::FactsRead,
}

impl Read {
    /// What a compile of `sources` over T3's `facts` reads, `seen` taken
    /// before they were read.
    fn of(sources: &Sources, seen: Seen, facts: &T3Facts) -> Self {
        let named = crate::facts::Named::of(sources);
        Self {
            seen,
            facts: FactsIndex::uncounted(facts).read_by_compile(&named),
            named,
        }
    }

    /// Whether a compile of `effort` now, over T3's `facts`, would read what
    /// this one read. A thread its Records name since is a file changed.
    fn stands(&self, effort: &EffortId, facts: &FactsIndex<'_>, reads: &Reads<'_>) -> bool {
        facts.read_by_compile(&self.named) == self.facts
            && Seen::now(effort, reads).is_ok_and(|seen| seen == self.seen)
    }
}

/// An effort's model as it is held: compiled live with no device's choices,
/// and what that compile read; `None` for a Legacy effort, whose files are
/// matt-board's and which is compiled at each read.
#[derive(Debug)]
struct Held {
    compiled: Compiled,
    read: Option<Read>,
}

impl Held {
    /// Whether a compile of it now would read what its own read.
    fn stands(&self, facts: &FactsIndex<'_>, reads: &Reads<'_>) -> bool {
        self.read
            .as_ref()
            .is_some_and(|read| read.stands(&self.compiled.model.effort, facts, reads))
    }
}

/// Home's row of an effort, kept between two home reads: what its compile
/// read, and what its ETA reads.
#[derive(Debug)]
struct KeptRow {
    row: EffortRow,
    own: Arc<Learned>,
    read: Read,
}

impl Subscriptions {
    /// Whether a device with an open stream opened `effort`.
    fn subscribed(&self, effort: &EffortId) -> bool {
        self.interest.iter().any(|(device, efforts)| {
            efforts.contains(effort) && self.streams.get(device).is_some_and(|n| *n > 0)
        })
    }

    /// Whether a batch after batch `since` touched `effort`.
    fn touched_since(&self, effort: &EffortId, since: u64) -> bool {
        self.touched_every > since || self.touched.get(effort).is_some_and(|at| *at > since)
    }

    /// Whether a batch after batch `since` touched `effort` through a file,
    /// not only through T3's facts.
    fn files_touched_since(&self, effort: &EffortId, since: u64) -> bool {
        self.files_every > since || self.touched.get(effort).is_some_and(|at| *at > since)
    }

    /// Numbers a change that touches `efforts` (or every effort, through
    /// `files` or T3's `facts`): a batch as it begins, or T3's facts as they
    /// move. Marks each touched compile in flight stale, since it read
    /// before this change.
    fn touch(&mut self, efforts: BTreeSet<EffortId>, files: bool, facts: bool) {
        self.generation += 1;
        let batch = self.generation;
        if files || facts {
            self.touched_every = batch;
        }
        if files {
            self.files_every = batch;
        }
        for effort in efforts {
            self.touched.insert(effort, batch);
        }
        let stale: Vec<EffortId> = self
            .compiling
            .iter()
            .filter(|effort| self.touched_since(effort, batch - 1))
            .cloned()
            .collect();
        self.stale.extend(stale);
    }

    /// Every stream open, across devices.
    fn open_streams(&self) -> usize {
        self.streams.values().sum()
    }

    /// The held efforts with their rooms, as the watcher's fan-out takes them.
    fn held_rooms(&self) -> agent_flow_store::watcher::Held {
        self.held
            .iter()
            .map(|(effort, held)| (effort.clone(), rooms_of(&held.compiled.model)))
            .collect()
    }
}

/// The subscribers, the compiled models they hold, the T3 facts last
/// published (to tell what moved) and
/// the watcher.
pub struct Events {
    subscriptions: Mutex<Subscriptions>,
    /// Held by the compile that runs ([`turn`]).
    compiles: Arc<tokio::sync::Mutex<()>>,
    /// Held by the `home` read that runs ([`HomeTurn`]): one at a time, each
    /// finding what the one before kept.
    homes: Arc<tokio::sync::Mutex<()>>,
    published: Mutex<Option<Published>>,
    /// What the last home read kept for a room's strip; `None` until a
    /// home read (or a room read standing in for one) ran.
    strip: Mutex<Option<KeptStrip>>,
    changes: broadcast::Sender<EventTopic>,
    beats: tokio_watch::Sender<u64>,
    inbox: mpsc::UnboundedSender<Input>,
    receiver: Mutex<Option<mpsc::UnboundedReceiver<Input>>>,
    /// How many compiles a test instance slowed, to name each deadline.
    slowed: AtomicU64,
    watcher: StateWatcher,
}

impl std::fmt::Debug for Events {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let subscriptions = self.lock();
        f.debug_struct("Events")
            .field("streams", &subscriptions.open_streams())
            .field("held", &subscriptions.held.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Events {
    fn lock(&self) -> MutexGuard<'_, Subscriptions> {
        self.subscriptions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn published(&self) -> MutexGuard<'_, Option<Published>> {
        self.published
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn strip(&self) -> MutexGuard<'_, Option<KeptStrip>> {
        self.strip
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Builds the state and starts the watcher before anything listens; a
/// watcher that cannot start refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Events, StartError> {
    let (inbox, receiver) = mpsc::unbounded_channel();
    let sender = inbox.clone();
    let watcher = watch(base.instance, move |change| {
        let _ = sender.send(Input::File(change));
    })
    .map_err(|err| StartError::new("events", err.to_string()))?;
    let (changes, _) = broadcast::channel(CHANGES_BACKLOG);
    let (beats, _) = tokio_watch::channel(0);
    Ok(Events {
        subscriptions: Mutex::new(Subscriptions::default()),
        compiles: Arc::default(),
        homes: Arc::default(),
        published: Mutex::new(None),
        strip: Mutex::default(),
        changes,
        beats,
        inbox,
        receiver: Mutex::new(Some(receiver)),
        slowed: AtomicU64::new(0),
        watcher,
    })
}

/// Its own long-running work: the inbox, one batch at a time, each batch
/// its own task, so a panic ends that batch only (RS-6).
pub async fn serve(daemon: Arc<Daemon>) {
    let receiver = daemon
        .events
        .receiver
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let Some(mut receiver) = receiver else {
        return;
    };
    while let Some(first) = receiver.recv().await {
        let mut batch = vec![first];
        while let Ok(more) = receiver.try_recv() {
            batch.push(more);
        }
        if crate::spawn_task(handle(Arc::clone(&daemon), batch))
            .await
            .is_err()
        {
            tracing::warn!("events: a batch of changes failed");
        }
    }
}

// ---------------------------------------------------------------------------
// The in-process interface

/// The in-process change subscription (for the Send pipeline's queued Send
/// and the watchdog's rings, tickets 55 and 62): every topic the streams
/// get, in the same order, each once per batch. On `Lagged`, re-read
/// whatever you hold.
pub fn changes(daemon: &Daemon) -> broadcast::Receiver<EventTopic> {
    daemon.events.changes.subscribe()
}

/// The reach's hook (ticket 50): T3's facts moved (after each shell
/// update, and when the reach goes silent). It reads them from the reach;
/// when what a reader reads of them moved (`crate::facts::FactsRead`: the
/// shell-wide facts and the threads the efforts name, never a thread of
/// T3's no effort names; ticket 43), every effort is touched at once (a
/// read or compile in flight is told, though an earlier batch still runs),
/// the held models are compiled again, and each effort whose model changed
/// since the facts moved is published with its rooms, with home, and with
/// the Environment when T3's answer or version moved. Also the watchdog's,
/// when a pass read names the daemon did not know: a thread of them that T3
/// showed before counts as moved now (ticket 60).
pub fn t3_changed(daemon: &Arc<Daemon>) {
    let facts = Published::of(&t3_facts(daemon), &crate::facts::named(daemon, None));
    let moved = {
        let mut published = daemon.events.published();
        let moved = match published.as_ref() {
            None => Some(true),
            Some(before) if before.facts == facts.facts => None,
            Some(before) => {
                Some(before.answers != facts.answers || before.t3_version != facts.t3_version)
            }
        };
        *published = Some(facts);
        moved
    };
    if let Some(environment) = moved {
        // Touched now, not when the batch runs: a read or a compile from
        // here on may read the new facts while an earlier batch still runs.
        {
            let mut subscriptions = daemon.events.lock();
            subscriptions.touch(BTreeSet::new(), false, true);
            if subscriptions.facts_baseline.is_none() {
                subscriptions.facts_baseline = Some(subscriptions.held.clone());
            }
        }
        tracing::debug!(environment, "events: t3 facts moved");
        let _ = daemon.events.inbox.send(Input::Facts { environment });
    }
}

/// What the stream keeps of the T3 facts last published, to tell what
/// moved: what the readers read of them, as digests, never the facts
/// (`crate::facts::FactsRead`), and the two of them that move the
/// Environment.
#[derive(Debug)]
struct Published {
    /// The facts the readers read, of the threads the efforts name (ticket
    /// 43: a thread of T3's no effort names moves nothing), without the
    /// moment they were read, nor the OpenAI lane count: no compile output
    /// reads the count, and it moves on any effort's Records change, so a
    /// count move recompiles no held model (RS-8).
    facts: crate::facts::FactsRead,
    /// Whether T3 answered.
    answers: bool,
    /// T3's version.
    t3_version: Option<agent_flow_schema::vocab::Line>,
}

impl Published {
    /// What is kept of `facts`, of the threads `named` names.
    fn of(facts: &T3Facts, named: &crate::facts::Named) -> Published {
        Published {
            facts: crate::facts::FactsRead::uncounted(facts, named),
            answers: facts.answers,
            t3_version: facts.t3_version.clone(),
        }
    }
}

/// The T3 facts now, for a compile: [`crate::facts::t3_facts`], the reach's
/// with the T3 version and the Environment's OpenAI lane count.
pub fn t3_facts(daemon: &Daemon) -> T3Facts {
    crate::facts::t3_facts(daemon)
}

/// The efforts whose model is held now.
pub fn held_efforts(daemon: &Daemon) -> BTreeSet<EffortId> {
    daemon.events.lock().held.keys().cloned().collect()
}

/// What is held of `effort`, if a subscriber or an alarm rule holds it.
fn held(daemon: &Daemon, effort: &EffortId) -> Option<Arc<Held>> {
    daemon.events.lock().held.get(effort).cloned()
}

// ---------------------------------------------------------------------------
// The reads

/// `effort`: the model as `caller`'s device sees it, replayed at `at`, or
/// live, which is the effort's open (see the module doc).
pub async fn open_effort(
    daemon: &Arc<Daemon>,
    caller: &Caller,
    effort: &EffortId,
    at: Option<EpochMs>,
) -> Result<EffortModel, Refusal> {
    let turn = turn(daemon).await;
    let since = began(daemon, effort);
    let facts = t3_facts(daemon);
    let device = caller.device.clone();
    let held = held(daemon, effort).filter(|_| at.is_none());
    let model = blocking(daemon, turn, {
        let effort = effort.clone();
        move |instance, _| {
            let reads = Reads::of(instance);
            match held.filter(|held| held.stands(&FactsIndex::uncounted(&facts), &reads)) {
                Some(held) => (held.compiled.shown(device.as_ref(), &reads), Compiles::None),
                None => {
                    tracing::debug!(effort = %effort, why = "open", "events: read compiles");
                    let model = effort_model(instance, &effort, Some(&facts), at, device.as_ref());
                    (model, Compiles::Some)
                }
            }
        }
    })
    .await?;
    slow_compile(daemon, "open", Some(effort)).await;
    let model = model.map_err(refused)?;
    if at.is_none() {
        crate::pr_watch::on_open(daemon, effort);
        crate::push::acknowledge(daemon, effort, caller, &model);
        subscribe(daemon, caller, effort, since, rooms_of(&model)).await;
    }
    Ok(model)
}

/// When a read of an effort began: how many inbox batches had begun, for
/// it to tell a change landed while it compiled, and whether a model of
/// the effort was held, which every facts batch compiles again and
/// publishes when it changed.
#[derive(Debug, Clone, Copy)]
struct Began {
    generation: u64,
    held: bool,
}

/// When a read of `effort` begins.
fn began(daemon: &Daemon, effort: &EffortId) -> Began {
    let subscriptions = daemon.events.lock();
    Began {
        generation: subscriptions.generation,
        held: subscriptions.held.contains_key(effort),
    }
}

/// `caller`'s device shows `effort` with its `shown` rooms, read `since`:
/// while it has a stream open, the effort is subscribed, and compiled now
/// if nothing holds it. When a later batch touched the effort before that
/// compile ended, the read may show what came before the change, and
/// nothing held fanned it out to the page: the effort and its rooms (shown
/// and held) are published, so the page reads them again. A read overtaken
/// only by T3's facts, of an effort held from before the read to its end,
/// publishes nothing: the facts batch compiles that held model again and
/// publishes the effort and its rooms when it changed, so a facts move
/// that changes no model sets off no read (ticket 40). A device with no
/// stream subscribes nothing: its page opens the effort again on the
/// stream's `ready`.
async fn subscribe(
    daemon: &Arc<Daemon>,
    caller: &Caller,
    effort: &EffortId,
    since: Began,
    shown: Vec<RoomNumber>,
) {
    let Some(device) = &caller.device else {
        return;
    };
    let compile = {
        let mut subscriptions = daemon.events.lock();
        if subscriptions
            .streams
            .get(device)
            .is_none_or(|open| *open == 0)
        {
            return;
        }
        subscriptions
            .interest
            .entry(device.clone())
            .or_default()
            .insert(effort.clone());
        !subscriptions.held.contains_key(effort)
    };
    if compile {
        // A put-away effort's threads are named once a page holds it, before
        // its compile reads the facts, so a move from then on is read.
        crate::facts::name_held(daemon, effort).await;
        compile_held(daemon, effort, "subscribe").await;
    }
    let missed = {
        let subscriptions = daemon.events.lock();
        let held_throughout = since.held && !compile;
        let overtaken = if held_throughout {
            subscriptions.files_touched_since(effort, since.generation)
        } else {
            subscriptions.touched_since(effort, since.generation)
        };
        overtaken.then(|| {
            subscriptions
                .held
                .get(effort)
                .map(|held| rooms_of(&held.compiled.model))
        })
    };
    if let Some(held_rooms) = missed {
        let mut rooms = shown;
        rooms.extend(held_rooms.unwrap_or_default());
        rooms.sort();
        rooms.dedup();
        publish(daemon, effort_topics(effort, &rooms).into_iter().collect());
    }
}

/// `home`: every effort of this Environment, in the compiler's order, each
/// compiled on this request unless what an earlier read compiled of it
/// stands (see the module doc). It keeps what a room's strip reads of it.
pub async fn read_home(daemon: &Arc<Daemon>, caller: &Caller) -> Result<Home, Refusal> {
    let home = home_now(daemon, caller).await;
    slow_compile(daemon, "home", None).await;
    home
}

/// Home compiled now for `caller`, keeping what a room's strip reads of it.
async fn home_now(daemon: &Arc<Daemon>, caller: &Caller) -> Result<Home, Refusal> {
    let one = Arc::clone(&daemon.events.homes).lock_owned().await;
    let turn = HomeTurn {
        turn: turn(daemon).await,
        _one: one,
    };
    let facts = t3_facts(daemon);
    let device = caller.device.clone();
    let environment = daemon.identity.environment.clone();
    let now = daemon.deadlines.now();
    // A running blocking task cannot be aborted: let it observe a dropped
    // request between efforts.
    let waiting = Arc::new(());
    let request = Arc::downgrade(&waiting);
    let kept = {
        let subscriptions = daemon.events.lock();
        Kept {
            held: subscriptions.held.clone(),
            rows: subscriptions.rows.clone(),
        }
    };
    let home = blocking(daemon, turn, move |instance, turn| {
        let home = compile_home(
            instance,
            &facts,
            &environment,
            device.as_ref(),
            now,
            &kept,
            || {
                turn.pass();
                request.upgrade().is_none()
            },
        );
        (home, Compiles::Some)
    })
    .await?;
    let HomeRead { home, strip, rows } = home?;
    *daemon.events.strip() = Some(strip);
    let mut subscriptions = daemon.events.lock();
    if subscriptions.open_streams() > 0 {
        subscriptions.rows = rows;
    }
    drop(subscriptions);
    Ok(home)
}

/// `room`: one room's live view, its "you are here" strip over this
/// Environment's items. It subscribes its effort as `effort` does,
/// but is no open: no hook is called. It compiles its own effort only: the
/// strip's items come from the models held and, for an effort none holds,
/// from the last home read ([`strip_items`]), which home's own reads keep
/// current (a `home` topic reaches the room's page too). Before the
/// daemon's first home read, it reads home first, once, to fill them.
pub async fn read_room(
    daemon: &Arc<Daemon>,
    caller: &Caller,
    effort: &EffortId,
    room: &RoomNumber,
) -> Result<RoomView, Refusal> {
    if daemon.events.strip().is_none() {
        home_now(daemon, caller).await?;
    }
    let turn = turn(daemon).await;
    let since = began(daemon, effort);
    let facts = t3_facts(daemon);
    let items = strip_items(daemon);
    let shown = vec![room.clone()];
    let (id, room) = (effort.clone(), room.clone());
    let held = held(daemon, effort);
    let view = blocking(daemon, turn, move |instance, _| {
        let reads = Reads::of(instance);
        let standing = held.filter(|held| held.stands(&FactsIndex::uncounted(&facts), &reads));
        if let Some(view) =
            standing.and_then(|held| held.compiled.room(&room, &items, &reads).transpose())
        {
            return (view.map_err(refused), Compiles::None);
        }
        tracing::debug!(effort = %id, why = "room", "events: read compiles");
        let view = live_room(instance, &id, &room, Some(&facts), &items);
        (view.map_err(refused), Compiles::Some)
    })
    .await?;
    slow_compile(daemon, "room", Some(effort)).await;
    let view = view?;
    // A room is shown inside its effort: it subscribes the effort too.
    subscribe(daemon, caller, effort, since, shown).await;
    Ok(view)
}

/// Home, compiled now from every effort of this agent-flow discovery finds
/// (see [`compile_efforts`]), and what a room's strip keeps of it.
fn compile_home(
    instance: &Instance,
    facts: &T3Facts,
    environment: &EnvironmentId,
    device: Option<&DeviceId>,
    now: EpochMs,
    kept: &Kept,
    cancelled: impl FnMut() -> bool,
) -> Result<HomeRead, Refusal> {
    let Efforts {
        efforts,
        legacy,
        broken,
        rows,
        ids: _,
    } = compile_efforts(instance, facts, environment, kept, cancelled)?;
    let sidebar_folded = device.is_some_and(|device| display::sidebar_folded(instance, device));
    let home = home(&HomeInputs {
        now,
        environment,
        efforts: &efforts,
        legacy: &legacy,
        broken: &broken,
        sidebar_folded,
    });
    let strip = KeptStrip {
        items: environment_attention(&efforts),
        order: home
            .efforts
            .iter()
            .map(|card| card.effort.clone())
            .collect(),
    };
    Ok(HomeRead { home, strip, rows })
}

/// What a home read gives: home itself, what a room's strip keeps of it, and
/// the rows the next home read may show again.
struct HomeRead {
    home: Home,
    strip: KeptStrip,
    rows: BTreeMap<EffortId, Arc<KeptRow>>,
}

/// What a home read finds kept of the efforts: the models held, and the
/// rows of the home read before.
struct Kept {
    held: BTreeMap<EffortId, Arc<Held>>,
    rows: BTreeMap<EffortId, Arc<KeptRow>>,
}

/// What a room's strip keeps of the last home read: the Environment's
/// items, and the cards' order, which breaks a tie between two items.
#[derive(Debug, Default, Clone)]
struct KeptStrip {
    items: Vec<AttentionItem>,
    order: Vec<EffortId>,
}

/// The items a room's strip counts and jumps to, as home's
/// `environment_attention` orders them: each held effort's from its held
/// model (none when it is put away), every other effort's as the last home
/// read kept them; longest waiting first, a tie in the cards' order.
fn strip_items(daemon: &Daemon) -> Vec<AttentionItem> {
    let held: Vec<Arc<Held>> = daemon.events.lock().held.values().cloned().collect();
    let held: Vec<&EffortModel> = held.iter().map(|held| &held.compiled.model).collect();
    let kept = daemon.events.strip().clone().unwrap_or_default();
    let mut items: Vec<AttentionItem> = kept
        .items
        .into_iter()
        .filter(|item| !held.iter().any(|model| model.effort == item.effort))
        .collect();
    items.extend(
        held.iter()
            .filter(|model| !put_away(model))
            .flat_map(|model| model.attention.iter().cloned()),
    );
    let rank = |effort: &EffortId| {
        kept.order
            .iter()
            .position(|e| e == effort)
            .unwrap_or(kept.order.len())
    };
    items.sort_by_cached_key(|item| (item.since, rank(&item.effort)));
    items
}

/// On the Settled shelf, whose items wait on no one: settled, abandoned or
/// Legacy (home's rule, `agent_flow_compiler::home`).
fn put_away(model: &EffortModel) -> bool {
    let flags = &model.flags;
    flags.legacy || flags.settled.is_some() || flags.abandoned.is_some()
}

/// What [`compile_efforts`] found.
#[derive(Default)]
struct Efforts {
    /// Each effort of this agent-flow that compiles, as home reads it.
    efforts: Vec<EffortRow>,
    /// The ids of the efforts of this agent-flow, broken ones included.
    ids: Vec<EffortId>,
    /// The same rows, to keep for the next home read.
    rows: BTreeMap<EffortId, Arc<KeptRow>>,
    /// Each Legacy effort's Settled row, as the store keeps it.
    legacy: Vec<LegacyRow>,
    /// Each effort that does not compile, with why.
    broken: Vec<BrokenEffort>,
}

/// Every effort of this agent-flow discovery finds, each as home reads it
/// now, with each Legacy effort's Settled row as the store keeps it (no
/// journal of it read on this request unless its files changed); an effort
/// that does not compile is listed broken with why. One effort's Records at
/// a time are read, and only those of an effort neither whose kept row nor
/// whose held model stands ([`Efforts::add`]). `cancelled` is asked before
/// each effort. Home reads them, and keeps their items for a room's strip.
fn compile_efforts(
    instance: &Instance,
    facts: &T3Facts,
    environment: &EnvironmentId,
    kept: &Kept,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Efforts, Refusal> {
    let from = HomeFrom {
        facts,
        index: FactsIndex::uncounted(facts),
        environment,
        kept,
        reads: Reads::of(instance),
    };
    let mut found = Efforts::default();
    let folders = sources::effort_folders(instance);
    for effort in folders.map_err(|err| Refusal::of_kind(err.kind(), err))? {
        if cancelled() {
            return Err(Refusal::internal());
        }
        found.add(effort, &from);
    }
    for effort in &sources::legacy_besides(instance, &found.ids) {
        if cancelled() {
            return Err(Refusal::internal());
        }
        match from.reads.legacy_row(effort) {
            Some(Ok(row)) => found.legacy.push(row),
            Some(Err(why)) => found.broken.push(why),
            None => {}
        }
    }
    Ok(found)
}

/// What a home read reads each effort from.
struct HomeFrom<'a> {
    facts: &'a T3Facts,
    index: FactsIndex<'a>,
    environment: &'a EnvironmentId,
    kept: &'a Kept,
    reads: Reads<'a>,
}

impl HomeFrom<'_> {
    /// The row that stands for `effort`: the one kept, or the held model's.
    fn standing(&self, effort: &EffortId) -> Option<Arc<KeptRow>> {
        let kept = self.kept.rows.get(effort);
        if let Some(kept) = kept.filter(|kept| kept.read.stands(effort, &self.index, &self.reads)) {
            return Some(Arc::clone(kept));
        }
        let held = self.kept.held.get(effort)?;
        if !held.stands(&self.index, &self.reads) {
            return None;
        }
        Some(Arc::new(KeptRow {
            row: effort_row(&held.compiled.model, self.environment),
            own: Arc::clone(&held.compiled.own),
            read: held.read.clone()?,
        }))
    }

    /// `effort`'s row, compiled now from `sources`, `seen` taken before they
    /// were read.
    fn compiled(&self, sources: Sources, seen: Seen) -> Result<KeptRow, LiveRefused> {
        tracing::debug!(effort = %sources.effort, why = "home", "events: read compiles");
        let read = Read::of(&sources, seen, self.facts);
        let compiled = compile_live(sources, Some(self.facts), &self.reads)?;
        Ok(KeptRow {
            row: effort_row(&compiled.model, self.environment),
            own: compiled.own,
            read,
        })
    }
}

impl Efforts {
    /// Adds what home shows of `effort` now, when its folder holds one. The
    /// row that stands is shown again, its ETA worked out now, with no Record
    /// read; else its Records are read and compiled, held no longer than
    /// that.
    fn add(&mut self, effort: EffortId, from: &HomeFrom<'_>) {
        let refused = |err: LiveRefused| {
            // An empty reason, which none is, has no line to show.
            Some(BrokenEffort {
                effort: effort.clone(),
                error: one_line(&err.to_string()).ok()?,
                since: None,
            })
        };
        let shown = if let Some(kept) = from.standing(&effort) {
            row_now(&kept.row, &kept.own, &from.reads)
                .map(|row| (row, kept))
                .map_err(refused)
        } else {
            let seen = Seen::now(&effort, &from.reads);
            let sources = match sources::read_folder(from.reads.instance(), &effort) {
                None => return,
                Some(sources) => sources.map_err(Some),
            };
            sources.and_then(|sources| {
                seen.map_err(LiveRefused::from)
                    .and_then(|seen| from.compiled(sources, seen))
                    .map(|kept| (kept.row.clone(), Arc::new(kept)))
                    .map_err(refused)
            })
        };
        match shown {
            Ok((row, kept)) => {
                self.efforts.push(row);
                self.rows.insert(effort.clone(), kept);
            }
            Err(why) => self.broken.extend(why),
        }
        self.ids.push(effort);
    }
}

/// `effort` compiled live to be held, with what the compile read.
fn compile_to_hold(
    effort: &EffortId,
    facts: &T3Facts,
    reads: &Reads<'_>,
) -> Result<Held, LiveRefused> {
    let seen = Seen::now(effort, reads)?;
    let sources = effort_sources(reads.instance(), effort)?;
    let read = Read::of(&sources, seen, facts);
    let compiled = compile_live(sources, Some(facts), reads)?;
    let read = (!compiled.model.flags.legacy).then_some(read);
    Ok(Held { compiled, read })
}

/// The turn to compile: one compile runs at a time, in the order they
/// asked. The daemon's one malloc arena (`crates/cli/src/verbs/daemon.rs`)
/// makes compiles that overlap wait on its lock for each allocation, and
/// their transients add up: four at once took three times the CPU and held
/// 36 MB where one holds 13 MB (ticket 53). A reader takes it before it reads
/// T3's facts, so what it compiles is as fresh as its turn.
pub struct Turn {
    compiles: Arc<tokio::sync::Mutex<()>>,
    /// `None` when it went ahead without it ([`turn_soon`]).
    held: Option<tokio::sync::OwnedMutexGuard<()>>,
}

/// The longest what an alarm waits for waits for its turn ([`turn_soon`]).
/// A `home` read passes the turn between two efforts, but one effort's step
/// can be long: the daemon's first ETA reads every finished effort, and a
/// range is worked out over all of them.
pub const TURN_WAIT: Duration = Duration::from_millis(250);

/// Waits for the turn to compile, as a page's read does. A request dropped
/// meanwhile gives up its place.
async fn turn(daemon: &Daemon) -> Turn {
    let compiles = Arc::clone(&daemon.events.compiles);
    let held = Some(Arc::clone(&compiles).lock_owned().await);
    Turn { compiles, held }
}

/// The turn, for what an alarm waits for: the watchdog's pass, the lane
/// count its drill reads, and a held model's compile, which a batch's topics
/// follow. After [`TURN_WAIT`] it goes ahead beside whatever still runs, so
/// no long read, nor one that never returns, holds an alarm up.
pub async fn turn_soon(daemon: &Daemon) -> Turn {
    let compiles = Arc::clone(&daemon.events.compiles);
    let asked = Arc::clone(&compiles).lock_owned();
    let held = tokio::time::timeout(TURN_WAIT, asked).await.ok();
    Turn { compiles, held }
}

/// A `home` read's turn: the daemon's one such read at a time holds it, so
/// at most one thread of the small blocking pool ever waits in
/// [`Self::pass`], and the compile it waits for finds another.
struct HomeTurn {
    turn: Turn,
    /// [`Events::homes`].
    _one: tokio::sync::OwnedMutexGuard<()>,
}

impl HomeTurn {
    /// Lets each compile that waits run first: the lock goes to whoever
    /// waits for it before this one takes it back. The first `home` of a
    /// daemon reads every Legacy effort: a read calls it between two efforts.
    fn pass(&mut self) {
        self.turn.held = None;
        self.turn.held = Some(Arc::clone(&self.turn.compiles).blocking_lock_owned());
    }
}

/// Whether a read compiled an effort, or showed what stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compiles {
    None,
    Some,
}

/// A compile on the blocking pool (RS-7), in its `turn`: an effort's model,
/// home or a room's view, read from the store. The turn ends once the
/// compile does, though the request that asked is gone. What it allocated on
/// the way and freed goes back to the system before it answers
/// (`agent_flow_store::memory`; RS-9): a compile reads whole Records to
/// keep a model, and glibc would hold that peak for the daemon's life.
/// `read` says whether it compiled: one that showed what stands has no peak.
async fn blocking<G, T, F>(daemon: &Daemon, mut turn: G, read: F) -> Result<T, Refusal>
where
    G: Send + 'static,
    F: FnOnce(&Instance, &mut G) -> (T, Compiles) + Send + 'static,
    T: Send + 'static,
{
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || {
        let (read, compiles) = read(&instance, &mut turn);
        if compiles == Compiles::Some {
            agent_flow_store::memory::release_freed();
        }
        read
    })
    .await
    .map_err(|_| Refusal::internal())
}

/// On a test instance that slows compiles (the Instance's knob), a compile
/// that has read its sources takes that long more on the daemon's clock, a
/// named deadline, so a change can land while it runs. A real instance never
/// waits here.
async fn slow_compile(daemon: &Daemon, what: &'static str, effort: Option<&EffortId>) {
    let Some(slow) = daemon.instance.slow_compile() else {
        return;
    };
    let n = daemon.events.slowed.fetch_add(1, Ordering::Relaxed);
    let (done, wait) = oneshot::channel();
    daemon.deadlines.arm_after(
        format!("{SLOW_COMPILE_DEADLINE}:{n}"),
        slow,
        |_| async move {
            let _ = done.send(());
        },
    );
    tracing::debug!(what, effort = ?effort, "events: slow compile");
    let _ = wait.await;
}

/// A store refusal as the route's: its kind picks the code (API-5).
fn refused(err: LiveRefused) -> Refusal {
    Refusal::of_kind(err.kind(), err)
}

// ---------------------------------------------------------------------------
// The lazy compile

/// Compiles `effort`'s live model with no device's choices and holds it
/// while a subscriber or an alarm rule still wants it; a model that does
/// not compile drops what was held. A change to it while the compile runs
/// (an inbox batch marks it stale) compiles it again before anything is
/// held, so the model held is never older than the last
/// change; a second caller meanwhile only marks it stale. When what is held
/// stands, it compiles nothing and holds it still. Logs one debug
/// line per compile.
async fn compile_held(daemon: &Arc<Daemon>, effort: &EffortId, why: &'static str) {
    {
        let mut subscriptions = daemon.events.lock();
        if !subscriptions.compiling.insert(effort.clone()) {
            subscriptions.stale.insert(effort.clone());
            return;
        }
    }
    loop {
        let turn = turn_soon(daemon).await;
        // What moved while it waited is what it is about to read.
        daemon.events.lock().stale.remove(effort);
        let facts = t3_facts(daemon);
        let held = held(daemon, effort);
        let compiled = blocking(daemon, turn, {
            let effort = effort.clone();
            move |instance, _| {
                let reads = Reads::of(instance);
                if held.is_some_and(|held| held.stands(&FactsIndex::uncounted(&facts), &reads)) {
                    return (Ok(None), Compiles::None);
                }
                let compiled = compile_to_hold(&effort, &facts, &reads);
                (compiled.map(Some), Compiles::Some)
            }
        })
        .await;
        slow_compile(daemon, "held", Some(effort)).await;
        let mut subscriptions = daemon.events.lock();
        let wanted = subscriptions.subscribed(effort) || subscriptions.held.contains_key(effort);
        let again = subscriptions.stale.remove(effort) && wanted;
        match compiled {
            // What is held stands.
            Ok(Ok(None)) => {}
            Ok(Ok(Some(model))) => {
                tracing::debug!(effort = %effort, why, "events: compiled");
                if wanted && !again {
                    subscriptions.held.insert(effort.clone(), Arc::new(model));
                }
            }
            Ok(Err(err)) => {
                tracing::debug!(effort = %effort, why, error = %err, "events: compile refused");
                if !again {
                    subscriptions.held.remove(effort);
                }
            }
            Err(refusal) => {
                tracing::debug!(effort = %effort, why, error = %refusal, "events: compile refused");
                if !again {
                    subscriptions.held.remove(effort);
                }
            }
        }
        if !again {
            subscriptions.compiling.remove(effort);
            subscriptions.stale.remove(effort);
            return;
        }
    }
}

/// Drops each of `efforts` no subscriber holds, once the watchdog says no
/// alarm rule needs it.
fn release(daemon: &Daemon, efforts: impl IntoIterator<Item = EffortId>) {
    for effort in efforts {
        let unwanted = {
            let subscriptions = daemon.events.lock();
            subscriptions.held.contains_key(&effort) && !subscriptions.subscribed(&effort)
        };
        if unwanted && !crate::watchdog::needs_compile(daemon, &effort) {
            daemon.events.lock().held.remove(&effort);
            tracing::debug!(effort = %effort, "events: model dropped");
        }
    }
}

/// One batch of the inbox: number it and mark each compile in flight it
/// touches stale (every one, on lost events or T3's facts), compile the
/// held models it touches, then publish each topic once.
async fn handle(daemon: Arc<Daemon>, batch: Vec<Input>) {
    let daemon = &daemon;
    let mut topics: BTreeSet<EventTopic> = BTreeSet::new();
    let mut recompile: BTreeSet<EffortId> = BTreeSet::new();
    let mut facts_changed = false;
    // Whose threads the batch may name anew: read before it compiles.
    let mut renamed: Option<BTreeSet<EffortId>> = Some(BTreeSet::new());
    let (held_rooms, held_before) = {
        let mut subscriptions = daemon.events.lock();
        let held_rooms = subscriptions.held_rooms();
        let mut every = false;
        for input in batch {
            match input {
                Input::File(Change::File(file)) => {
                    every |= every_effort_reads(&file);
                    if let (Some(renamed), Some(effort)) = (renamed.as_mut(), names_threads(&file))
                    {
                        renamed.insert(effort.clone());
                    }
                    for topic in file.topics(&held_rooms) {
                        if let EventTopic::Effort { effort } = &topic
                            && held_rooms.contains_key(effort)
                        {
                            recompile.insert(effort.clone());
                        }
                        topics.insert(topic);
                    }
                }
                Input::File(Change::Made(dir)) => {
                    crate::spawn_task(look_again(Arc::clone(daemon), dir));
                }
                Input::File(Change::Lost) => {
                    every = true;
                    renamed = None;
                    topics.extend([EventTopic::Home, EventTopic::Environment]);
                    recompile.extend(held_rooms.keys().cloned());
                    for (effort, rooms) in &held_rooms {
                        topics.extend(effort_topics(effort, rooms));
                    }
                }
                Input::Facts { environment } => {
                    facts_changed = true;
                    recompile.extend(held_rooms.keys().cloned());
                    if environment {
                        topics.insert(EventTopic::Environment);
                    }
                }
            }
        }
        let named = topics.iter().filter_map(effort_of).cloned().collect();
        subscriptions.touch(named, every, facts_changed);
        let mut before = subscriptions.held.clone();
        if facts_changed {
            // A model compiled since the facts moved is no baseline.
            before.extend(subscriptions.facts_baseline.take().unwrap_or_default());
        }
        (held_rooms, before)
    };
    if renamed.as_ref().is_none_or(|efforts| !efforts.is_empty()) {
        crate::facts::rename(daemon, renamed).await;
    }
    if facts_changed {
        // T3's facts reach home's cards, whichever efforts are held.
        topics.insert(EventTopic::Home);
    }
    // Held but no longer subscribed: the watchdog decides before a compile.
    release(daemon, recompile.clone());
    for effort in &recompile {
        if held(daemon, effort).is_none() {
            continue;
        }
        compile_held(daemon, effort, "change").await;
        if facts_changed {
            let after = held(daemon, effort);
            let before = held_before.get(effort);
            if changed(before, after.as_ref()) {
                let rooms = held_rooms.get(effort).cloned().unwrap_or_default();
                topics.extend(effort_topics(effort, &rooms));
            }
        }
    }
    publish(daemon, topics);
}

/// The second look at a folder made after the watch began: its state files
/// are told once more, so what was written before `notify` watched it is
/// read (`agent_flow_store::watcher`; ticket 60).
async fn look_again(daemon: Arc<Daemon>, made: std::path::PathBuf) {
    let looking = Arc::clone(&daemon);
    let look = move || looking.events.watcher.look_again(&made);
    match tokio::task::spawn_blocking(look).await {
        Ok(files) => {
            for file in files {
                let _ = daemon.events.inbox.send(Input::File(Change::File(file)));
            }
        }
        Err(_) => tracing::warn!("events: a new folder was not looked at again"),
    }
}

/// Publishes each topic once, to every stream and in-process subscriber.
fn publish(daemon: &Daemon, topics: BTreeSet<EventTopic>) {
    for topic in topics {
        let _ = daemon.events.changes.send(topic);
    }
}

/// The effort a topic names, if any.
fn effort_of(topic: &EventTopic) -> Option<&EffortId> {
    match topic {
        EventTopic::Effort { effort }
        | EventTopic::Room { effort, .. }
        | EventTopic::Staged { effort, .. } => Some(effort),
        EventTopic::Home | EventTopic::Environment => None,
    }
}

/// Whether every effort's model, or a device's view of it, reads `file`
/// (its topics fan out to every effort held, so name no effort that is not).
fn every_effort_reads(file: &StateFile) -> bool {
    matches!(
        file,
        StateFile::Display | StateFile::WatchState | StateFile::HarnessResult
    )
}

/// The effort whose threads `file` may name anew (`crate::facts::Named`):
/// a Status Record's, a room Record's or an effort folder's.
const fn names_threads(file: &StateFile) -> Option<&EffortId> {
    match file {
        StateFile::EffortFolder { effort }
        | StateFile::StatusRecord { effort, .. }
        | StateFile::RoomRecord { effort, .. } => Some(effort),
        _ => None,
    }
}

/// A model's rooms.
fn rooms_of(model: &EffortModel) -> Vec<RoomNumber> {
    model.rooms.iter().map(|room| room.room.clone()).collect()
}

/// An effort's topic and each of its rooms'.
fn effort_topics(effort: &EffortId, rooms: &[RoomNumber]) -> Vec<EventTopic> {
    let mut topics = vec![EventTopic::Effort {
        effort: effort.clone(),
    }];
    topics.extend(rooms.iter().map(|room| EventTopic::Room {
        effort: effort.clone(),
        room: room.clone(),
    }));
    topics
}

/// Whether two live models differ in more than the moment they were
/// compiled. The ETA's moment is that moment too, and so are its figures,
/// each measured from it, which move as the clock does: its text, parts and
/// stall still count (ticket 40: a facts move that changes no model
/// publishes none).
fn changed(before: Option<&Arc<Held>>, after: Option<&Arc<Held>>) -> bool {
    let moment_free = |model: &EffortModel| {
        let mut model = model.clone();
        model.at = EpochMs(0);
        model.range.end = EpochMs(0);
        if let Some(eta) = &mut model.eta {
            eta.at = EpochMs(0);
            eta.likely = None;
            eta.optimistic = None;
            eta.pessimistic = None;
        }
        model
    };
    match (before, after) {
        (Some(before), Some(after)) => {
            !Arc::ptr_eq(before, after)
                && moment_free(&before.compiled.model) != moment_free(&after.compiled.model)
        }
        (None, None) => false,
        _ => true,
    }
}

// ---------------------------------------------------------------------------
// The stream

/// The `events` route: `caller`'s stream. While it is open, its device's
/// `effort` and `room` reads subscribe; the heartbeat runs while any
/// stream is.
pub async fn stream(daemon: &Arc<Daemon>, caller: &Caller) -> Result<Response, Refusal> {
    // A ticket route always carries the device that minted its ticket.
    let Some(device) = caller.device.clone() else {
        return Err(Refusal::internal());
    };
    let changes = daemon.events.changes.subscribe();
    let mut beats = daemon.events.beats.subscribe();
    beats.mark_unchanged();
    let first = {
        let mut subscriptions = daemon.events.lock();
        let first = subscriptions.open_streams() == 0;
        *subscriptions.streams.entry(device.clone()).or_default() += 1;
        first
    };
    let feed = Feed {
        ready: true,
        changes,
        beats,
        leave: Leave {
            daemon: Arc::clone(daemon),
            device,
        },
    };
    if first {
        arm_heartbeat(daemon);
    }
    Ok(Sse::new(futures_util::stream::unfold(feed, next_event)).into_response())
}

/// One open stream: whether `ready` is still to send, what it listens to,
/// and its leave on drop.
struct Feed {
    ready: bool,
    changes: broadcast::Receiver<EventTopic>,
    beats: tokio_watch::Receiver<u64>,
    leave: Leave,
}

/// The stream's next event: `ready`, then each `change` and `heartbeat` as
/// it comes; `ready` again after falling behind. The stream ends at the
/// first event after its device's session was revoked or lapsed.
async fn next_event(mut feed: Feed) -> Option<(Result<Event, Infallible>, Feed)> {
    if feed.ready {
        feed.ready = false;
        return Some((Ok(ready()), feed));
    }
    let event = tokio::select! {
        topic = feed.changes.recv() => match topic {
            Ok(topic) => {
                // A topic always serialises; were it not to, the page reconnects.
                let data = serde_json::to_string(&EventMessage { topic }).ok()?;
                Event::default().event(EVENT_CHANGE).data(data)
            }
            Err(broadcast::error::RecvError::Lagged(_)) => ready(),
            Err(broadcast::error::RecvError::Closed) => return None,
        },
        beat = feed.beats.changed() => {
            beat.ok()?;
            Event::default().event(EVENT_HEARTBEAT).data("{}")
        }
    };
    let daemon = &feed.leave.daemon;
    if !daemon
        .sessions
        .alive(&feed.leave.device, daemon.deadlines.now())
    {
        return None;
    }
    Some((Ok(event), feed))
}

/// `ready`: re-fetch what the page shows.
fn ready() -> Event {
    Event::default().event(EVENT_READY).data("{}")
}

/// Arms the next heartbeat.
fn arm_heartbeat(daemon: &Daemon) {
    daemon
        .deadlines
        .arm_after(HEARTBEAT_DEADLINE, HEARTBEAT, |daemon| async move {
            daemon
                .events
                .beats
                .send_modify(|beat| *beat = beat.wrapping_add(1));
            if daemon.events.lock().open_streams() > 0 {
                arm_heartbeat(&daemon);
            }
        });
}

/// A stream's end: its device leaves; the last stream stops the heartbeat.
struct Leave {
    daemon: Arc<Daemon>,
    device: DeviceId,
}

impl Drop for Leave {
    fn drop(&mut self) {
        let (left, none_open) = {
            let mut subscriptions = self.daemon.events.lock();
            let open = subscriptions
                .streams
                .entry(self.device.clone())
                .or_default();
            *open = open.saturating_sub(1);
            let left = if *open == 0 {
                subscriptions.streams.remove(&self.device);
                subscriptions
                    .interest
                    .remove(&self.device)
                    .unwrap_or_default()
            } else {
                BTreeSet::new()
            };
            let none_open = subscriptions.open_streams() == 0;
            if none_open {
                subscriptions.rows.clear();
            }
            (left, none_open)
        };
        if none_open {
            self.daemon.deadlines.cancel(HEARTBEAT_DEADLINE);
        }
        release(&self.daemon, left);
    }
}
