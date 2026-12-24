//! The watchdog (ADR 0020, 0023, 0030; spec "The watchdog"): Main down and
//! Drill late over every effort the Environment holds, the ring through
//! [`crate::ring`], its named deadlines through [`crate::deadlines`]. What it
//! rang, raised and pushed is kept beside the display state
//! (`agent_flow_store::watch_state`), never as a Record. Each pass hands
//! the effort's model, its alarm as decided, to the push plan
//! ([`crate::push`]), whose pushes and `push not sent` lines it keeps.
//!
//! **What it watches.** Every effort in the efforts directory, from its
//! `open` until it is Finished, abandoned or settled; a Legacy effort is
//! never listed. An effort that stops being watched is forgotten, with
//! every deadline it armed. The watchdog compiles each watched effort in
//! its own passes (RS-8: an alarm rule needs it), so [`needs_compile`]
//! never asks the event stream to keep a model nobody subscribes to.
//!
//! **When it looks** (RS-8: only on a T3 push, a file-system event or a
//! request, and at its named deadlines). One effort is looked at again when
//! a change names it (`events::changes`); every effort when a shell-wide
//! T3 fact moved, when the in-process changes lagged, at start and when the
//! start grace ends. When only threads the efforts name moved, one look
//! over every watched effort finds those whose own threads or files moved
//! since their last pass, and only they are passed ([`moved_since_passed`]);
//! a thread of T3's no effort names moves nothing
//! (`crate::facts::FactsRead`; ticket 43). What the clock alone moves has a
//! deadline of its own, whoever's threads move. A pass whose Records name
//! other threads than the daemon knew of has T3's facts told again
//! (`crate::facts::named_by_pass`): one that T3 showed meanwhile moved
//! nothing then, and is looked at now (ticket 60). Otherwise a look is a
//! pass: the effort's sources read and compiled with the T3 facts now, its
//! Records folded once for the drill, each lane's worktree read through
//! `git`, the drill run, then [`decide`]. One pass runs at a time, each its
//! own task (RS-6).
//!
//! **The drill** runs only in the build, from the first dispatch (a lane or
//! an Orch attached) to the hand-back (main's NEXT opens `RELIEVED`, where
//! the drill gives the effort's row only). Its rows are kept with the
//! watchdog's own two "since" times: since when the diagnosis has held
//! (carried while it holds; a new one starts at the drill's own `since`),
//! and since when the row has asked for an action without a break, from the
//! pass that first found it asking, whatever its state dates from. Rows are
//! taken only while T3 answers and main is linked: a fact the watchdog could
//! not read changes nothing it kept.
//!
//! **Whose a row is.** A row of a build ticket main delegated to an Orch (its
//! lane's, the ticket's own, its Reviewer's) is that Orch's: it rings the
//! Orch and never counts toward Drill late, which is main's alone (ADR 0030).
//! Every other row (the effort's, a room's, an Orch's own, a ticket main
//! kept) is main's.
//!
//! **The alarms**, at most one per effort; Main down and Drill late never
//! together:
//! - *Main down*: main has been down ([`MAIN_DOWN_ALARM`]), counted from the
//!   later of when it went down and the daemon's start. When it went down is
//!   the model's moment, or, when the model names none, when a pass first
//!   found it down, never the current pass. A main T3 never showed is down
//!   since the reach's view began, or since a pass first found it, the
//!   later: an effort opened after the view began waits its 3 minutes too
//!   (ticket 49). Cleared when main is
//!   linked. Always watched, build or not.
//! - *Drill late, the ticket rule*: one of main's rows has asked for an
//!   action without a break for its limit, [`DRILL_LATE_ACTION`] when the
//!   action gets someone moving, [`DRILL_LATE_QUEUED`] for queued work
//!   ([`late_after`]), counted from the later of its asking and when main
//!   could last act: its last link (main cannot act while it is down), or
//!   the end of the last silence (it waited on Bernardo). A silence shorter
//!   than [`SAME_ALARM`] leaves the count of what was late before it, a row
//!   that asks on and an unanswered ring, and of nothing else (ticket 71).
//!   It holds whatever main is doing. A row that asks without a break is due
//!   by the limit of the diagnosis it has now; one that turns to a limit
//!   already passed is late at once, and the alarm is dated from the pass
//!   that raises it.
//! - *Drill late, the ring rule*: [`RING_ANSWER_TIME`] after main was rung,
//!   counted from no earlier than when main could last act, as above, main
//!   has taken no turn, and a row it was rung for still asks.
//! - A standing Drill late keeps its rule while that rule holds, takes the
//!   other while only the other holds, and clears when neither does.
//!
//! **The ring** ([`crate::ring`]): when a row starts asking main (or an Orch,
//! for its Group's rows) for an action, an `UNKNOWN` row included, and the
//! recipient's latest drill record does not list it (same subject, diagnosis
//! and rung). Never while the recipient's thread is in a turn (or waits on a
//! permission prompt, or cannot be read): it drills when its turn ends, and a
//! row its drill record then lists is not rung for. At most once per
//! [`crate::ring::RING_SPACING`] per recipient; a ring held by the spacing
//! goes when it passes. A row is rung for once per start of its asking, and
//! once more when main's ring was lost to it: unanswered as the daemon
//! stopped, or sent to the thread of a main another has replaced. What main
//! did meanwhile was never seen, so that ring is neither held against it nor
//! taken as answered, until main takes a turn or is rung again (ticket 71). A
//! thread T3 shows anew after a restart, or after it left the shell, took no
//! turn by that.
//!
//! **Silences** (ADR 0020, 0023, 0030): no alarm stands and nothing rings
//! under an open `pr` or `fyi` ask, or while hard stops are open and nothing
//! is left for main to serve, read from the Records alone so it holds while
//! main is down (no other ticket has a lane or an open room, and none is
//! ready to start clear of every lane). A Consent ask or a Secret Card does
//! not silence it. From the hand-back on, and before the build, no Drill late
//! and no ring; Main down still watches (the spec's "Main down, always"; ADR
//! 0023's line on a handed-back effort is stale there).
//!
//! **The start grace** ([`DAEMON_START_GRACE`]): for its length after a
//! daemon start every kept alarm stands as kept, and nothing is raised,
//! cleared or rung (the reach is still syncing), nor is an alarm handed to
//! the push plan before the watchdog has judged its effort past the grace
//! (ticket 71). While an effort that was not read as the grace ended keeps an
//! alarm so, its read is tried again every [`UNJUDGED_RETRY`]. A silence is
//! noted in the grace, and so is main going down, once this run has seen it
//! linked or T3 shows it down: its limits count from its link again. A
//! restart alone restarts none. On the watchdog's first start here (nothing
//! kept says it ever decided, ADR 0023's ship day), a Main down for a main
//! that was down when the grace ended stands from before: never pushed for
//! that spell (it reaches no push plan), and never the same alarm as a later
//! one. The spell ends when its main links; a later lapse is a new alarm.
//!
//! **The same alarm**: an alarm of a kind that cleared within [`SAME_ALARM`]
//! is that alarm again: its first `since` stands, and with it what was pushed
//! for it; its raise is the new one. An open acknowledges an alarm only while
//! it stood ([`alarm_acknowledged`]): as an alarm clears, the watchdog notes
//! whether the open it kept came while it stood, and that holds when it is
//! raised again (ticket 100). A Drill late from before a silence as long as
//! that, or from before one no run saw open (the daemon was stopped, so it
//! may have been of any length), is over with it: what comes later is a new
//! alarm (ticket 71).
//!
//! **What the ring answer time counts from** (ticket 68): the first ring main
//! took no turn after, so a ring again for a new row does not restart it when
//! that row began asking within the first ring's answer time, when a row rung
//! for before still asks, whatever its diagnosis since, or while the ring
//! rule's alarm stands. Otherwise nothing asked main in between, and the new
//! ring counts alone. Nothing counts from before main last linked (a turn
//! taken while T3 did not answer was never seen) or before the last silence
//! ended (but for what a short silence leaves, above): a ring from before
//! with a row that still asks counts from there, whatever rings after it
//! (ticket 71), and one whose rows all ended counts no more. A pass judges
//! Drill late once its rings are sent, so an answer time that passed by then
//! is acted on in that pass; a held ring T3 took only later dates the alarm
//! from itself, for its pushes are timed from its `since`.
//!
//! **Named deadlines** (RS-8), each per effort, each a pass of that effort
//! when it fires: [`MAIN_DOWN_DEADLINE`] (the 3 minutes), [`DRILL_LATE_DEADLINE`]
//! (the next row's limit, and the ring answer time), [`RING_DEADLINE`] (a
//! ring held by the spacing), and [`THRESHOLD_DEADLINE`]: the next moment a
//! drill row of an effort in its build may cross a threshold (the spawn,
//! idle, quiet, step or steer grace, counted from any moment the facts and
//! the Records hold, or every step limit of a running step), so a row that
//! starts asking rings on time with no other event (spec choice).
//! A read that failed is tried again at the next change that names the
//! effort, and a ring T3 did not take at the next pass any event wakes (T3's
//! reconnect is one), each failure logged once. [`START_GRACE_DEADLINE`]
//! passes every effort when the grace ends, then plans the pushes; it is
//! armed again only while an alarm waits and the efforts could not be listed,
//! as [`UNJUDGED_DEADLINE`] is while its own could not be read.
//!
//! **Its own writes.** Each write of the kept state is a change the event
//! stream names for every effort it holds. A pass a change asked for first
//! stats the effort's files: when none of them and none of T3's facts moved
//! since its last pass, it stops there, so its own write costs no compile.
//!
//! **Logs** (RS-11): one line per alarm raised or cleared and per ring; a
//! pass that fails is logged once per distinct line.
//!
//! Ported from matt-board's `server/src/watch/watchdog.ts`, `pass.ts` and
//! `kept-state.ts`, without the watch tick (retired, ADR 0030) or the Mod.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_compiler::compile::{
    self, Moment, Sources, compile, fold_records, is_legacy_record,
};
use agent_flow_compiler::drill::{
    DrillFacts, DrillRecords, IDLE_GRACE, LaneFiles, QUIET_TIME, SPAWN_GRACE, STEER_GRACE,
    STEP_LIMIT, drill,
};
use agent_flow_compiler::fold_room::fold_room;
use agent_flow_compiler::fold_status::fold_status;
use agent_flow_compiler::graph::one_line;
use agent_flow_compiler::ownership::{RecordSet, agents_of, overlapping, owner_at};
use agent_flow_compiler::pushes::{
    KeptOpen, Opened, PlannedPush, Pushed, StandingAlarm, after_restart, alarm_acknowledged,
    alarm_item, mark_outcome,
};
use agent_flow_schema::model::{
    AlarmKind, AlarmRule, AskStatus, DerivedState, DrillRowView, EffortModel, Millis, ModelNode,
    TicketNode,
};
use agent_flow_schema::socket::{T3Facts, ThreadFacts, ThreadRun};
use agent_flow_schema::vocab::{
    AgentRole, AskKind, BranchName, Diagnosis, DrillSubject, EffortId, EpochMs, Line, Rung,
    SubjectRef, ThreadId, TicketId, TicketKind, TicketState, Writer,
};
use agent_flow_store::instance::Instance;
use agent_flow_store::pr_fact::read_pr_fact;
use agent_flow_store::settled::read_settled;
use agent_flow_store::sources;
use agent_flow_store::watch_state::{
    Asking, EffortWatch, KeptAlarm, KeptRing, LateRow, RungRow, WatchState, read_watch_state,
    write_watch_state,
};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use crate::deadlines::later;
use crate::push::NotSentMark;
use crate::ring::RING_SPACING;
use crate::{Base, Daemon, StartError};

/// Main down: main has been down this long (spec "Named defaults").
pub const MAIN_DOWN_ALARM: Duration = Duration::from_secs(3 * 60);

/// Drill late, the ticket rule: a row whose action gets someone moving (a
/// re-spawn, a wake, a probe, a reply) has asked this long.
pub const DRILL_LATE_ACTION: Duration = Duration::from_secs(45 * 60);

/// Drill late, the ticket rule: a row asking for queued work (a review, a
/// merge, a dispatch, stopping a lingering lane) has asked this long.
pub const DRILL_LATE_QUEUED: Duration = Duration::from_secs(90 * 60);

/// Drill late, the ring rule: main has taken no turn this long after a ring.
pub const RING_ANSWER_TIME: Duration = Duration::from_secs(5 * 60);

/// No alarm is raised, cleared or rung for this long after a daemon start.
pub const DAEMON_START_GRACE: Duration = Duration::from_secs(3 * 60);

/// An alarm that clears and comes back within this long is the same alarm.
pub const SAME_ALARM: Duration = Duration::from_secs(30 * 60);

/// A lane's worktree read through `git` is read again once this old: a pass
/// on every T3 push would otherwise run `git` on every lane each time.
pub const GIT_REUSE: Duration = Duration::from_secs(60);

/// At most this many `git` processes run at once across every lane the
/// watchdog reads (ticket 51): the daemon's cgroup (`MemoryMax=64M`) holds
/// its children too, and one `git status -uall` in a large worktree peaks
/// near 19 MB (investigation 50, "Memory"). A slot is one call's, never a
/// whole lane's: the slots go in the order the calls asked, and a call keeps
/// its slot at most its [`crate::programs::git::GIT_TIMEOUT`], when its
/// process group is killed.
pub const GIT_AT_ONCE: usize = 2;

/// The deadline that ends the start grace: every effort is passed.
pub const START_GRACE_DEADLINE: &str = "watchdog-start-grace";

/// How long after a failed read an effort is read again, while an alarm kept
/// from before the start waits for it to be judged (ticket 71).
pub const UNJUDGED_RETRY: Duration = Duration::from_secs(60);

/// The deadline of that read, `:<effort>`: armed only then.
pub const UNJUDGED_DEADLINE: &str = "watchdog-unjudged";

/// Main down's deadline, `:<effort>`: main has been down the alarm's time.
pub const MAIN_DOWN_DEADLINE: &str = "main-down";

/// Drill late's deadline, `:<effort>`: the next row's limit, or the ring
/// answer time.
pub const DRILL_LATE_DEADLINE: &str = "drill-late";

/// The ring's deadline, `:<effort>`: a ring held by the ring spacing.
pub const RING_DEADLINE: &str = "ring";

/// The drill threshold's deadline, `:<effort>`: the next moment a drill row
/// may cross a threshold.
pub const THRESHOLD_DEADLINE: &str = "drill-threshold";

/// What this run of the daemon knows of one effort, which no restart keeps.
#[derive(Debug, Default, Clone)]
struct ThisRun {
    /// A pass read it.
    read: bool,
    /// Since when its reads have failed, while they do.
    failing_since: Option<EpochMs>,
    /// Main's thread, as the last pass that read it found it, linked or not.
    main: Option<ThreadId>,
    /// The last pass, one that could not read the effort too, saw main linked.
    linked: bool,
    /// Main went down, as a pass saw, one that could not read the effort
    /// too, and no pass past the grace has found it linked since.
    gone: bool,
    /// Since when it has been linked again.
    back: Option<EpochMs>,
    /// A pass past the start grace decided on it.
    judged: bool,
}

impl ThisRun {
    /// A pass at `now` saw main `linked` or not, its thread `shown` by T3 or
    /// not. In the `grace` a main T3 does not show is down only when this run
    /// saw it linked: before, the reach is still syncing, and a restart is not
    /// main going down.
    fn see_main(&mut self, grace: bool, shown: bool, linked: bool, now: EpochMs) {
        if !linked && (!grace || self.linked || shown) {
            self.gone = true;
            self.back = None;
        } else if self.gone && linked {
            self.back.get_or_insert(now);
        }
        self.linked = linked;
    }
}

/// The watchdog's state: what it keeps, and what this run knows beside it.
#[derive(Debug)]
pub struct Watchdog {
    /// When this daemon started: the start grace runs from here.
    started_at: EpochMs,
    /// Nothing kept said the watchdog ever decided here (ADR 0023's ship day).
    first_start: bool,
    /// What it keeps, as decided.
    kept: Mutex<WatchState>,
    /// What it last wrote.
    saved: Mutex<WatchState>,
    /// One write at a time, from its snapshot to `saved`, so an older
    /// snapshot never lands after a newer one.
    writing: tokio::sync::Mutex<()>,
    /// The efforts watched now.
    watched: Mutex<BTreeSet<EffortId>>,
    /// What the readers read of the T3 facts at the last look at every
    /// effort, of every effort's threads (`crate::facts::FactsRead`).
    facts_seen: Mutex<Option<crate::facts::FactsRead>>,
    /// Each effort's lanes' worktrees as last read, by address.
    git: Mutex<BTreeMap<EffortId, LaneReads>>,
    /// The [`GIT_AT_ONCE`] slots, one per `git` call of any lane's read.
    git_slots: tokio::sync::Semaphore,
    /// When a pass first found each effort's main down, in this run: the
    /// lapse's start when the model names none, so it never moves with the
    /// pass. It goes when main links. Not kept: a restart counts from its
    /// start anyway ([`decide`] takes the later of the two; ticket 49).
    down_found: Mutex<BTreeMap<EffortId, EpochMs>>,
    /// The last failure logged per effort (and `None` for the file), so a
    /// failure is logged once.
    failed: Mutex<BTreeMap<Option<EffortId>, String>>,
    /// The last ring failure logged per effort and recipient, so a ring T3
    /// keeps refusing is logged once until it succeeds.
    ring_failed: Mutex<BTreeMap<(EffortId, Writer), String>>,
    /// The last git failure logged per effort and lane, so a worktree that
    /// cannot be read is logged once until it reads.
    git_failed: Mutex<BTreeMap<(EffortId, TicketId), String>>,
    /// What each effort's last pass read: its files and T3's facts.
    inputs: Mutex<BTreeMap<EffortId, Inputs>>,
    /// What this run knows of each effort.
    this_run: Mutex<BTreeMap<EffortId, ThisRun>>,
    /// The passes the start grace's end asked for are over.
    grace_passed: AtomicBool,
    /// One pass at a time.
    pass: tokio::sync::Mutex<()>,
}

/// Builds the state before anything listens: what the watchdog kept, read
/// tolerantly (an unreadable file is empty).
pub async fn start(base: &Base<'_>) -> Result<Watchdog, StartError> {
    let instance = base.instance.clone();
    let read = tokio::task::spawn_blocking(move || read_watch_state(&instance))
        .await
        .map_err(|_| StartError::new("watchdog", "its kept state was not read"))?;
    let mut kept = read.clone();
    restart_pushes(&mut kept);
    let watched = kept.efforts.keys().cloned().collect();
    Ok(Watchdog {
        started_at: base.deadlines.now(),
        first_start: !kept.started,
        saved: Mutex::new(read),
        kept: Mutex::new(kept),
        writing: tokio::sync::Mutex::new(()),
        watched: Mutex::new(watched),
        facts_seen: Mutex::new(None),
        git: Mutex::new(BTreeMap::new()),
        git_slots: tokio::sync::Semaphore::new(GIT_AT_ONCE),
        down_found: Mutex::new(BTreeMap::new()),
        failed: Mutex::new(BTreeMap::new()),
        ring_failed: Mutex::new(BTreeMap::new()),
        git_failed: Mutex::new(BTreeMap::new()),
        inputs: Mutex::new(BTreeMap::new()),
        this_run: Mutex::new(BTreeMap::new()),
        grace_passed: AtomicBool::new(false),
        pass: tokio::sync::Mutex::new(()),
    })
}

/// What an alarm says of an Emergency still awaiting Pushover's answer when
/// the daemon stopped.
const STOPPED_BEFORE_ANSWER: &str = "the daemon stopped before Pushover answered";

/// What a start keeps of the pushes read: an Emergency still awaiting its
/// answer is owed (at least once; a Normal push stays sent, at most once),
/// and its alarm says why it was not sent until one is.
fn restart_pushes(kept: &mut WatchState) {
    let owed = after_restart(&mut kept.pushed);
    if owed.is_empty() {
        return;
    }
    for (effort, watch) in &mut kept.efforts {
        if let Some(alarm) = watch.alarm.as_mut()
            && owed.contains(&alarm_item(effort, &alarm.view()))
        {
            alarm.push_not_sent = Line::try_from(STOPPED_BEFORE_ANSWER).ok();
        }
    }
}

/// Passes every effort at start and when the grace ends, then each effort a
/// change names, every watched effort as changed when threads the efforts
/// name moved, and every effort when a shell-wide T3 fact moved or the
/// changes lagged.
pub async fn serve(daemon: Arc<Daemon>) {
    let grace_end = later(daemon.watchdog.started_at, DAEMON_START_GRACE);
    daemon
        .deadlines
        .arm(START_GRACE_DEADLINE, grace_end, grace_ends);
    let mut changes = crate::events::changes(&daemon);
    let _ = pass_all(&daemon).await;
    loop {
        let first = changes.recv().await;
        let mut asked = Asked::default();
        match first {
            Ok(topic) => asked.note(&topic),
            Err(RecvError::Lagged(_)) => asked.all = true,
            Err(RecvError::Closed) => return,
        }
        loop {
            match changes.try_recv() {
                Ok(topic) => asked.note(&topic),
                Err(TryRecvError::Lagged(_)) => asked.all = true,
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        let moved = if asked.home {
            facts_moved(&daemon)
        } else {
            Moved::Not
        };
        if asked.all || moved == Moved::Shell {
            let _ = pass_all(&daemon).await;
            continue;
        }
        if moved == Moved::Threads {
            // Each watched effort is looked at, and one whose own threads or
            // files moved is passed, with each whose last read failed.
            asked.efforts.extend(moved_since_passed(&daemon).await);
            asked
                .efforts
                .extend(lock(&daemon.watchdog.failed).keys().flatten().cloned());
        }
        for effort in asked.efforts {
            pass_one(&daemon, &effort, Why::Changed).await;
        }
    }
}

/// Passes every effort as the start grace ends, then plans the pushes, so
/// every alarm due by now shares one. Efforts that could not be listed are
/// tried again while a kept alarm waits to be judged, and until then no alarm
/// is pushed; with none waiting, nothing is armed and nothing waits.
fn grace_ends(daemon: Arc<Daemon>) -> PassFuture {
    Box::pin(async move {
        let listed = pass_all(&daemon).await;
        if !listed && !unjudged_alarms(&daemon).is_empty() {
            let again = later(daemon.deadlines.now(), UNJUDGED_RETRY);
            daemon
                .deadlines
                .arm(START_GRACE_DEADLINE, again, grace_ends);
            return;
        }
        daemon.watchdog.grace_passed.store(true, Ordering::Relaxed);
        crate::push::plan(&daemon).await;
    })
}

/// Whether the look at every effort as the start grace ended is over: no
/// alarm is pushed before (ticket 71).
pub(crate) fn grace_passed(daemon: &Daemon) -> bool {
    daemon.watchdog.grace_passed.load(Ordering::Relaxed)
}

/// Whether an alarm rule needs the event stream to keep `effort`'s model
/// compiled: it asks before it drops the model when the last subscriber
/// leaves (RS-8). The watchdog reads and compiles each watched effort in its
/// own passes, so it never needs a model the stream holds: `false`, logged
/// at debug with whether it watches the effort.
pub fn needs_compile(daemon: &Daemon, effort: &EffortId) -> bool {
    let watched = lock(&daemon.watchdog.watched).contains(effort);
    tracing::debug!(hook = "watchdog::needs_compile", effort = %effort, watched, answer = false, "watchdog");
    false
}

// ---------------------------------------------------------------------------
// When it looks

/// What a run of changes asks to be passed.
#[derive(Debug, Default)]
struct Asked {
    efforts: BTreeSet<EffortId>,
    home: bool,
    all: bool,
}

impl Asked {
    fn note(&mut self, topic: &agent_flow_schema::routes::EventTopic) {
        use agent_flow_schema::routes::EventTopic;
        match topic {
            EventTopic::Effort { effort }
            | EventTopic::Room { effort, .. }
            | EventTopic::Staged { effort, .. } => {
                self.efforts.insert(effort.clone());
            }
            EventTopic::Home | EventTopic::Environment => self.home = true,
        }
    }
}

/// What of T3's facts moved since the last look at every effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    /// Nothing a reader reads.
    Not,
    /// Only threads the efforts name: each watched effort is looked at,
    /// and only one whose own threads moved reads again.
    Threads,
    /// A shell-wide fact every effort reads: every effort is passed.
    Shell,
}

/// What of T3's facts the readers read moved since the last look at every
/// effort (ticket 43: a thread no effort names moves nothing); notes them.
fn facts_moved(daemon: &Daemon) -> Moved {
    let facts = crate::facts::FactsRead::of(
        &crate::facts::t3_facts(daemon),
        &crate::facts::named(daemon, None),
    );
    let mut seen = lock(&daemon.watchdog.facts_seen);
    let moved = match seen.as_ref() {
        Some(before) if *before == facts => Moved::Not,
        Some(before) if before.shell == facts.shell => Moved::Threads,
        _ => Moved::Shell,
    };
    *seen = Some(facts);
    moved
}

/// The watched efforts whose inputs moved since their last pass: their own
/// threads, or a file no topic named (the watcher may lose one). One look at
/// all of them over one copy of T3's facts, with no Record read.
async fn moved_since_passed(daemon: &Arc<Daemon>) -> Vec<EffortId> {
    let watched: Vec<(EffortId, Option<Inputs>, crate::facts::Named)> = {
        let watched = lock(&daemon.watchdog.watched).clone();
        let inputs = lock(&daemon.watchdog.inputs).clone();
        let last = |effort: &EffortId| inputs.get(effort).copied();
        watched
            .into_iter()
            .map(|effort| {
                let named = crate::facts::named(daemon, Some(&effort));
                (effort.clone(), last(&effort), named)
            })
            .collect()
    };
    let all: Vec<EffortId> = watched.iter().map(|(effort, ..)| effort.clone()).collect();
    let facts = crate::facts::t3_facts(daemon);
    let instance = daemon.instance.clone();
    let looked = tokio::task::spawn_blocking(move || {
        let index = crate::facts::FactsIndex::of(&facts);
        watched
            .into_iter()
            .filter(|(effort, last, named)| {
                let now = Inputs::of(&fingerprint(&instance, effort), named, &index);
                *last != Some(now)
            })
            .map(|(effort, ..)| effort)
            .collect()
    });
    // A look that did not finish says nothing: each looks for itself.
    looked.await.unwrap_or(all)
}

/// Every effort listed now, and every one kept: each is passed. Whether they
/// were listed: none is passed otherwise.
async fn pass_all(daemon: &Arc<Daemon>) -> bool {
    let _ = facts_moved(daemon);
    let instance = daemon.instance.clone();
    let listed = tokio::task::spawn_blocking(move || effort_ids(&instance)).await;
    let mut efforts: BTreeSet<EffortId> = match listed {
        Ok(Ok(ids)) => ids.into_iter().collect(),
        Ok(Err(err)) => {
            log_failure(daemon, None, format!("the efforts were not listed: {err}"));
            return false;
        }
        Err(_) => return false,
    };
    efforts.extend(lock(&daemon.watchdog.kept).efforts.keys().cloned());
    for effort in efforts {
        pass_one(daemon, &effort, Why::Due).await;
    }
    true
}

/// Why a pass runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// A change named the effort: when none of its files and none of T3's
    /// facts moved since its last pass (the watchdog's own write of its kept
    /// state names every held effort), the pass stops after a stat.
    Changed,
    /// At start, when the grace ends, when a shell-wide T3 fact moved, or
    /// at one of its deadlines: always a whole pass.
    Due,
}

/// One pass of `effort`, as its own task (RS-6).
async fn pass_one(daemon: &Arc<Daemon>, effort: &EffortId, why: Why) {
    let task = crate::spawn_task(pass(Arc::clone(daemon), effort.clone(), why));
    if task.await.is_err() {
        tracing::warn!(effort = %effort, "watchdog: a pass failed");
    }
}

/// What a deadline of `effort` runs: a pass of it.
fn fire(effort: EffortId) -> impl FnOnce(Arc<Daemon>) -> PassFuture + Send + 'static {
    move |daemon| Box::pin(pass(daemon, effort, Why::Due))
}

/// A pass's future, boxed: a deadline it arms runs another.
type PassFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The ids of this Environment's efforts: the efforts directory's folders,
/// listed and never read. Legacy efforts live in matt-board's directory,
/// so none is listed.
fn effort_ids(instance: &Instance) -> std::io::Result<Vec<EffortId>> {
    let entries = match std::fs::read_dir(instance.efforts_dir()) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    Ok(entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|name| EffortId::try_from(name).ok())
        .collect())
}

// ---------------------------------------------------------------------------
// A pass

/// One effort's pass: read, drill, decide, ring, judge Drill late, arm, keep.
async fn pass(daemon: Arc<Daemon>, effort: EffortId, why: Why) {
    let watchdog = &daemon.watchdog;
    let _one = watchdog.pass.lock().await;
    let turn = crate::events::turn_soon(&daemon).await;
    let now = daemon.deadlines.now();
    let facts = crate::facts::t3_facts(&daemon);
    let named = crate::facts::named(&daemon, Some(&effort));
    let instance = daemon.instance.clone();
    let last = match why {
        Why::Changed => lock(&watchdog.inputs).get(&effort).copied(),
        Why::Due => None,
    };
    let read = {
        let (effort, facts) = (effort.clone(), facts.clone());
        tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let files = fingerprint(&instance, &effort);
            // The index of T3's threads is not kept while the effort compiles
            // (RS-9).
            let inputs_of = |named: &crate::facts::Named| {
                Inputs::of(&files, named, &crate::facts::FactsIndex::of(&facts))
            };
            let inputs = inputs_of(&named);
            if last == Some(inputs) {
                return Ok(Outcome::Same);
            }
            let read = read_effort(&instance, &effort, &facts, now).map(|read| match read {
                Some(read) if read.named == named => Outcome::Read(Box::new(read), inputs),
                Some(read) => {
                    let inputs = inputs_of(&read.named);
                    Outcome::Read(Box::new(read), inputs)
                }
                None => Outcome::Gone,
            });
            // The compile's peak goes back to the system (RS-9).
            agent_flow_store::memory::release_freed();
            read
        })
        .await
    };
    let (read, inputs) = match read {
        Ok(Ok(Outcome::Same)) => return,
        Ok(Ok(Outcome::Read(read, inputs))) => (*read, inputs),
        Ok(Ok(Outcome::Gone)) => {
            forget(&daemon, &effort);
            save(&daemon).await;
            return;
        }
        Ok(Err(line)) => {
            // Read again at its next look, whatever moved by then.
            lock(&watchdog.inputs).remove(&effort);
            log_failure(
                &daemon,
                Some(&effort),
                format!("{effort} was not read: {line}"),
            );
            not_read(&daemon, &effort, &facts, now);
            return;
        }
        Err(_) => {
            lock(&watchdog.inputs).remove(&effort);
            not_read(&daemon, &effort, &facts, now);
            return;
        }
    };
    lock(&watchdog.failed).remove(&Some(effort.clone()));
    lock(&watchdog.watched).insert(effort.clone());
    lock(&watchdog.inputs).insert(effort.clone(), inputs);
    if crate::facts::named_by_pass(&daemon, &effort, &read.named) {
        crate::events::t3_changed(&daemon);
    }

    let files = lane_files(&daemon, &effort, &read.lanes, now).await;
    let drilled = read.in_build.then(|| {
        drill(&DrillFacts {
            model: &read.model,
            t3: Some(&facts),
            now,
            files: files.clone(),
            records: &read.records,
        })
    });
    let found = lock(&watchdog.down_found).get(&effort).copied();
    let input = Input::of(&read, &facts, drilled.as_deref(), found.unwrap_or(now));
    {
        let mut down_found = lock(&watchdog.down_found);
        if input.down_since.is_some() {
            down_found.entry(effort.clone()).or_insert(now);
        } else {
            down_found.remove(&effort);
        }
    }
    let grace = now < later(watchdog.started_at, DAEMON_START_GRACE);
    let linked = input.down_since.is_none();
    let last_read = {
        let mut runs = lock(&watchdog.this_run);
        let run = runs.entry(effort.clone()).or_default();
        run.see_main(grace, input.main_shown, linked, now);
        let last_read = run.clone();
        // A pass past the grace that finds it linked acts on it.
        let acted_on = !grace && linked;
        *run = ThisRun {
            read: true,
            failing_since: None,
            main: input
                .recipients
                .get(&Writer::main())
                .map(|main| main.thread.clone()),
            linked,
            gone: run.gone && !acted_on,
            back: run.back.filter(|_| !acted_on),
            judged: run.judged || !grace,
        };
        last_read
    };
    let cx = Cx {
        now,
        started_at: watchdog.started_at,
        grace,
        first_start: watchdog.first_start,
        opens_from: last_read
            .read
            .then(|| last_read.failing_since.unwrap_or(now)),
        main_gone: last_read.gone,
        main_back: last_read.back,
    };
    let (was, rings) = {
        let mut kept = lock(&watchdog.kept);
        let before = kept.efforts.remove(&effort).unwrap_or_default();
        let was = before.alarm.clone();
        let decision = decide(&cx, &input, before);
        kept.efforts.insert(effort.clone(), decision.kept);
        if !grace {
            kept.started = true;
        }
        (was, decision.rings)
    };
    let mut rung_now = 0u32;
    for wanted in rings {
        let rung = crate::ring::ring(&daemon, &effort, &wanted.recipient, &wanted.thread).await;
        let key = (effort.clone(), wanted.recipient.clone());
        if let Err(err) = rung {
            // Tried again at the next pass any event wakes (T3's reconnect
            // is one); logged once until it succeeds.
            let line = err.to_string();
            let mut failed = lock(&watchdog.ring_failed);
            if failed.get(&key) != Some(&line) {
                tracing::warn!(effort = %effort, to = %wanted.recipient, error = %line, "ring not dispatched");
                failed.insert(key, line);
            }
        } else {
            lock(&watchdog.ring_failed).remove(&key);
            rung_now += 1;
            let mut kept = lock(&watchdog.kept);
            let entry = kept.efforts.entry(effort.clone()).or_default();
            let earlier = earlier_ring(&cx, &input, entry, &wanted);
            let first_at = earlier.map_or(now, |ring| ring.first_at.unwrap_or(ring.at));
            let late_from = earlier.and_then(|ring| ring.late_from);
            // What a ring main answered, or lost, was for is not asked again.
            let mut asks = earlier.map(|ring| ring.asks.clone()).unwrap_or_default();
            let mut rows = entry
                .rings
                .get(&wanted.recipient)
                .map(|r| r.rows.clone())
                .unwrap_or_default();
            asks.extend(wanted.rows.iter().map(|row| Asking {
                subject: row.subject.clone(),
                since: row.asking_since,
            }));
            asks.sort();
            asks.dedup();
            rows.extend(wanted.rows);
            rows.sort();
            rows.dedup();
            entry.rings.insert(
                wanted.recipient,
                KeptRing {
                    thread: wanted.thread,
                    at: now,
                    first_at: Some(first_at),
                    run_since: wanted.run_since,
                    answered: false,
                    late_from,
                    rows,
                    asks,
                },
            );
        }
    }
    let kept = {
        let mut kept = lock(&watchdog.kept);
        let entry = kept.efforts.entry(effort.clone()).or_default();
        drill_late(&cx, &input, entry);
        log_alarm(&effort, was.as_ref(), entry.alarm.as_ref());
        entry.clone()
    };
    daemon
        .deadlines
        .cancel(&format!("{UNJUDGED_DEADLINE}:{effort}"));
    let mut wakes = wakes(&cx, &input, &kept);
    if !grace && input.drills() {
        wakes.threshold = next_threshold(now, &read, &facts, drilled.as_deref(), &files);
    }
    arm(&daemon, &effort, &wakes);
    save(&daemon).await;
    // The push plan reads the model with the alarm as decided, an alarm
    // from before the first start left out (never pushed for that spell).
    // It runs inside the pass, so its line says the plan ran too.
    let model = (kept.alarm.is_some() || !read.model.attention.is_empty()).then(|| {
        let mut model = read.model.clone();
        model.alarm = kept
            .alarm
            .as_ref()
            .filter(|a| !a.from_before)
            .map(KeptAlarm::view);
        model
    });
    crate::push::hand_over(&daemon, &effort, model, !grace).await;
    tracing::debug!(
        effort = %effort,
        grace,
        main = %main_word(&input),
        asking = kept.rows.iter().filter(|r| r.asking_since.is_some()).count(),
        alarm = %kept.alarm.as_ref().map_or("none", |a| a.kind.into()),
        rung = rung_now,
        "watchdog: passed"
    );
}

/// `effort` was not read at `now`: what the next read cannot tell is noted.
/// While that holds an alarm kept from before the start out of the push plan,
/// its read is tried again.
fn not_read(daemon: &Daemon, effort: &EffortId, facts: &T3Facts, now: EpochMs) {
    let grace_end = later(daemon.watchdog.started_at, DAEMON_START_GRACE);
    {
        let mut runs = lock(&daemon.watchdog.this_run);
        let run = runs.entry(effort.clone()).or_default();
        run.failing_since.get_or_insert(now);
        // Main is linked as the compiler reads it (`liveness`), on the thread
        // it was last read on; with none, there is nothing to tell.
        if let Some(main) = run.main.clone() {
            let main = facts.threads.iter().find(|f| f.thread == main);
            let linked =
                facts.answers && main.is_some_and(|f| !f.archived && f.run != ThreadRun::Failed);
            run.see_main(now < grace_end, main.is_some(), linked, now);
        }
    }
    if now >= grace_end && unjudged_alarms(daemon).contains(effort) {
        daemon.deadlines.arm(
            format!("{UNJUDGED_DEADLINE}:{effort}"),
            later(now, UNJUDGED_RETRY),
            fire(effort.clone()),
        );
    }
}

/// The efforts whose kept alarm no pass of this run has judged past the
/// grace: it is held out of the push plan. One from before the first start is
/// never pushed, so none waits for it.
fn unjudged_alarms(daemon: &Daemon) -> BTreeSet<EffortId> {
    let runs = lock(&daemon.watchdog.this_run).clone();
    lock(&daemon.watchdog.kept)
        .efforts
        .iter()
        .filter(|(_, watch)| watch.alarm.as_ref().is_some_and(|a| !a.from_before))
        .map(|(effort, _)| effort)
        .filter(|effort| runs.get(*effort).is_none_or(|run| !run.judged))
        .cloned()
        .collect()
}

/// Main as a pass read it, for its debug line.
fn main_word(input: &Input) -> &'static str {
    match (input.down_since, input.recipients.get(&Writer::main())) {
        (Some(_), _) => "down",
        (None, Some(main)) if main.ringable => "idle",
        (None, Some(_)) => "busy",
        (None, None) => "none",
    }
}

/// One line per alarm raised or cleared.
fn log_alarm(effort: &EffortId, before: Option<&KeptAlarm>, after: Option<&KeptAlarm>) {
    let key = |a: Option<&KeptAlarm>| a.map(|a| (a.kind, a.rule, a.raised_at));
    if key(before) == key(after) {
        return;
    }
    if let Some(a) = before {
        tracing::info!(effort = %effort, alarm = %a.kind, "alarm cleared");
    }
    if let Some(a) = after {
        let rule = a.rule.map(|r| r.to_string());
        tracing::info!(effort = %effort, alarm = %a.kind, rule = ?rule, reason = %a.reason, "alarm raised");
    }
}

/// An effort no longer watched: everything kept of it and every deadline
/// it armed go.
fn forget(daemon: &Daemon, effort: &EffortId) {
    let watchdog = &daemon.watchdog;
    lock(&watchdog.watched).remove(effort);
    lock(&watchdog.git).remove(effort);
    lock(&watchdog.down_found).remove(effort);
    lock(&watchdog.inputs).remove(effort);
    lock(&watchdog.this_run).remove(effort);
    lock(&watchdog.git_failed).retain(|(e, _), _| e != effort);
    lock(&watchdog.ring_failed).retain(|(e, _), _| e != effort);
    if lock(&watchdog.kept).efforts.remove(effort).is_some() {
        tracing::debug!(effort = %effort, "watchdog: no longer watched");
    }
    crate::push::forget(daemon, effort);
    daemon
        .deadlines
        .cancel(&format!("{UNJUDGED_DEADLINE}:{effort}"));
    arm(daemon, effort, &Wakes::default());
}

// ---------------------------------------------------------------------------
// The push plan's part of the kept state

/// What the push plan reads of the kept state.
#[derive(Debug, Clone)]
pub(crate) struct PushState {
    /// What was pushed.
    pub pushed: Vec<Pushed>,
    /// When an Allowed device last opened each watched effort, with its
    /// standing alarm.
    pub opened: Vec<Opened>,
    /// When this daemon started.
    pub started_at: EpochMs,
}

/// What the push plan reads of the kept state, now.
pub(crate) fn push_state(daemon: &Daemon) -> PushState {
    let kept = lock(&daemon.watchdog.kept);
    PushState {
        pushed: kept.pushed.clone(),
        opened: kept
            .efforts
            .iter()
            .filter_map(|(effort, watch)| {
                watch.opened.map(|at| Opened {
                    effort: effort.clone(),
                    at,
                    alarm: standing_alarm(watch),
                })
            })
            .collect(),
        started_at: daemon.watchdog.started_at,
    }
}

/// `watch`'s standing alarm, as an open is read against it: an open
/// acknowledges the alarm only while it stood (tickets 99, 100).
fn standing_alarm(watch: &EffortWatch) -> Option<StandingAlarm> {
    watch.alarm.as_ref().map(KeptAlarm::standing)
}

/// Keeps what a plan decided to push, then writes.
pub(crate) async fn note_pushes(daemon: &Arc<Daemon>, pushed: Vec<Pushed>) {
    lock(&daemon.watchdog.kept).pushed = pushed;
    save(daemon).await;
}

/// Keeps what the senders said of the pushes decided at `at` (each with
/// whether it was sent): none awaiting any longer, each not sent owed, and
/// each alarm's `push not sent` (an effort not named keeps its own), then
/// writes.
pub(crate) async fn note_outcomes(
    daemon: &Arc<Daemon>,
    at: EpochMs,
    outcomes: &[(&PlannedPush, bool)],
    marks: BTreeMap<EffortId, NotSentMark>,
) {
    {
        let mut kept = lock(&daemon.watchdog.kept);
        for (push, sent) in outcomes {
            mark_outcome(&mut kept.pushed, push, at, *sent);
        }
        for (effort, mark) in marks {
            if let Some(alarm) = kept
                .efforts
                .get_mut(&effort)
                .and_then(|watch| watch.alarm.as_mut())
            {
                alarm.push_not_sent = match mark {
                    NotSentMark::Clear => None,
                    NotSentMark::Set(line) => Some(line),
                };
            }
        }
    }
    save(daemon).await;
}

/// Keeps that an Allowed device opened `effort` at `at` (it acknowledges
/// its pushes), when the effort is watched and `acknowledges` says the open
/// acknowledges something the open kept did not (its argument: the kept
/// open, and the standing alarm), then writes, as its own
/// task. Whether it kept the open.
pub(crate) fn note_opened(
    daemon: &Arc<Daemon>,
    effort: &EffortId,
    at: EpochMs,
    acknowledges: impl FnOnce(KeptOpen) -> bool,
) -> bool {
    {
        let mut kept = lock(&daemon.watchdog.kept);
        let Some(watch) = kept.efforts.get_mut(effort) else {
            return false;
        };
        let kept_open = KeptOpen {
            opened: watch.opened,
            alarm: standing_alarm(watch),
        };
        if !acknowledges(kept_open) {
            return false;
        }
        watch.opened = Some(at);
    }
    let daemon = Arc::clone(daemon);
    drop(crate::spawn_task(async move { save(&daemon).await }));
    true
}

/// Writes what the watchdog keeps when it changed since the last write,
/// once no other write runs. A failed write is logged once and tried again
/// at the next pass.
async fn save(daemon: &Arc<Daemon>) {
    let _writing = daemon.watchdog.writing.lock().await;
    let state = {
        let kept = lock(&daemon.watchdog.kept);
        if *kept == *lock(&daemon.watchdog.saved) {
            return;
        }
        kept.clone()
    };
    let instance = daemon.instance.clone();
    let written = {
        let state = state.clone();
        tokio::task::spawn_blocking(move || write_watch_state(&instance, &state)).await
    };
    match written {
        Ok(Ok(())) => {
            *lock(&daemon.watchdog.saved) = state;
            lock(&daemon.watchdog.failed).remove(&None);
            tracing::debug!("watchdog: kept state written");
        }
        Ok(Err(err)) => log_failure(
            daemon,
            None,
            format!("the kept state was not written: {err}"),
        ),
        Err(_) => {}
    }
}

/// Logs `line` at warn once, and again only when it changes (`effort`
/// `None`: the watchdog's own file).
fn log_failure(daemon: &Daemon, effort: Option<&EffortId>, line: String) {
    let mut failed = lock(&daemon.watchdog.failed);
    if failed.get(&effort.cloned()) == Some(&line) {
        return;
    }
    tracing::warn!(error = %line, "watchdog");
    failed.insert(effort.cloned(), line);
}

// ---------------------------------------------------------------------------
// Reading an effort

/// What a pass reads its effort from, cheaply, as digests: each file
/// under the effort's folder with its length and modification time, the
/// threads its Records name, and what the readers read of T3's facts for it
/// (`crate::facts::FactsRead`: the shell-wide facts and those threads, their
/// moment aside; ticket 43). The names are told apart from the files: were
/// they kept from before the files' last line, the pass reads again. A pass
/// whose inputs are its effort's last reads nothing. Digests, never the
/// inputs: kept whole, each effort held its own copy of every thread T3
/// shows (RS-9, ticket 35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Inputs {
    /// The files, and the names read from them.
    files: [u8; 32],
    facts: crate::facts::FactsRead,
}

impl Inputs {
    /// The digest of `files` and `named`, and what `facts` hold of `named`.
    fn of(
        files: &[(PathBuf, u64, Option<std::time::SystemTime>)],
        named: &crate::facts::Named,
        facts: &crate::facts::FactsIndex<'_>,
    ) -> Self {
        let mut digest = Sha256::new();
        // Each field is preceded by its length or is of a fixed width.
        digest.update(u64::try_from(files.len()).unwrap_or(u64::MAX).to_le_bytes());
        for (path, len, modified) in files {
            let name = path.as_os_str().as_encoded_bytes();
            digest.update(u64::try_from(name.len()).unwrap_or(u64::MAX).to_le_bytes());
            digest.update(name);
            digest.update(len.to_le_bytes());
            let since = modified.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
            match since {
                Some(since) => {
                    digest.update([1u8]);
                    digest.update(since.as_nanos().to_le_bytes());
                }
                None => digest.update([0u8]),
            }
        }
        for thread in named.keys() {
            digest.update(thread.to_le_bytes());
        }
        Self {
            files: digest.finalize().into(),
            facts: facts.read(named),
        }
    }
}

/// What a pass's read found.
enum Outcome {
    /// Nothing it reads moved since its last pass.
    Same,
    /// No longer watched.
    Gone,
    /// Read, with what it was read from.
    Read(Box<Read>, Inputs),
}

/// Each file under `effort`'s folder (the `Instance`'s, RS-10), with its
/// length and modification time, in path order; none when it cannot be
/// listed.
fn fingerprint(
    instance: &Instance,
    effort: &EffortId,
) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    let mut files = Vec::new();
    let mut dirs: Vec<PathBuf> = instance.effort_dir(effort.as_str()).into_iter().collect();
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                dirs.push(entry.path());
            } else {
                files.push((entry.path(), meta.len(), meta.modified().ok()));
            }
        }
    }
    files.sort();
    files
}

/// A lane's recorded address: what `git` reads.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LaneAddress {
    ticket: TicketId,
    worktree: PathBuf,
    branch: BranchName,
    base: BranchName,
}

/// One effort's lanes' worktrees as last read: when, and what.
type LaneReads = BTreeMap<LaneAddress, (EpochMs, LaneFiles)>;

/// What a pass reads of one watched effort.
#[derive(Debug)]
struct Read {
    model: EffortModel,
    set: RecordSet,
    records: DrillRecords,
    /// Each lane attached now with its whole address, by ticket.
    lanes: Vec<LaneAddress>,
    /// A lane or an Orch was ever attached: the build has begun.
    in_build: bool,
    /// The threads its Records name.
    named: crate::facts::Named,
}

/// `effort`'s sources compiled live at `now` with `facts`, and its Records
/// folded once for the drill; `None` when it is not watched (gone,
/// Finished, abandoned, settled or Legacy). A failure is one line.
fn read_effort(
    instance: &Instance,
    effort: &EffortId,
    facts: &T3Facts,
    now: EpochMs,
) -> Result<Option<Read>, String> {
    if put_away(instance, effort) {
        return Ok(None);
    }
    let sources: Sources = match sources::find(instance, effort) {
        None => return Ok(None),
        Some(Err(broken)) => return Err(broken.error.to_string()),
        Some(Ok(sources)) => sources,
    };
    let model =
        compile(&sources, Some(facts), Moment::Live { now }).map_err(|err| err.to_string())?;
    let flags = &model.flags;
    if flags.legacy
        || flags.finished.is_some()
        || flags.abandoned.is_some()
        || flags.settled.is_some()
    {
        return Ok(None);
    }
    let set = fold_records(&sources, None).set;
    let rooms: Vec<_> = sources
        .rooms
        .iter()
        .map(|room| (fold_room(room, effort, None).folded, room))
        .collect();
    let records = DrillRecords::of(&set, rooms.iter().map(|(folded, room)| (folded, *room)));
    let agents = agents_of(&set);
    let in_build = agents
        .attached
        .iter()
        .map(|a| &a.attach)
        .chain(agents.past.iter().map(|p| &p.attachment.attach))
        .any(|a| matches!(a.role, AgentRole::Lane | AgentRole::Orch));
    let addresses = rooms
        .iter()
        .filter_map(|(folded, _)| folded.record.as_ref()?.address.as_ref());
    let named = crate::facts::Named::in_records(
        &set,
        &agents,
        addresses.map(|address| address.thread_id.clone()),
    );
    let mut lanes: BTreeMap<TicketId, LaneAddress> = BTreeMap::new();
    for attach in agents.attached.iter().map(|a| &a.attach) {
        if attach.role != AgentRole::Lane {
            continue;
        }
        if let (Some(worktree), Some(branch), Some(base)) =
            (&attach.worktree, &attach.branch, &attach.base)
        {
            lanes.insert(
                attach.ticket.clone(),
                LaneAddress {
                    ticket: attach.ticket.clone(),
                    worktree: PathBuf::from(worktree.as_str()),
                    branch: branch.clone(),
                    base: base.clone(),
                },
            );
        } else {
            lanes.remove(&attach.ticket);
        }
    }
    Ok(Some(Read {
        model,
        set,
        records,
        lanes: lanes.into_values().collect(),
        in_build,
        named,
    }))
}

/// Whether `effort` is put away (settled, Finished, Legacy or
/// abandoned), decided cheaply before its sources are read, as the OpenAI
/// lane count decides it: its settled and PR facts first, then its Status
/// Records alone (no room, ask log or secret).
fn put_away(instance: &Instance, effort: &EffortId) -> bool {
    let settled = read_settled(instance, effort);
    let pr = read_pr_fact(instance, effort);
    if settled.settled.is_some() || pr.merged.is_some() {
        return true;
    }
    if settled.abandoned.is_none() {
        // Not put away, or Legacy, which the full read tells: its Status
        // Records are not read twice for it.
        return false;
    }
    let Ok((main, _)) = sources::read_status_records(instance, effort) else {
        // Unreadable here: the full read says why.
        return false;
    };
    if is_legacy_record(&main) {
        return true;
    }
    let (folded, _) = fold_status(&main, effort, None);
    compile::put_away(&settled, false, false, &folded.mains, None)
        .abandoned
        .is_some()
}

/// Each lane's worktree, read through `git` (reused while younger than
/// [`GIT_REUSE`]; the lanes to read again are read together, their calls
/// queueing for the [`GIT_AT_ONCE`] slots: a slow worktree's next call waits
/// behind the other lanes', so it keeps a slot one call at a time, each at
/// most the git timeout); a failure is the
/// lane's files unread, with its line. The effort's reads of lanes it no
/// longer has are dropped.
async fn lane_files(
    daemon: &Daemon,
    effort: &EffortId,
    lanes: &[LaneAddress],
    now: EpochMs,
) -> BTreeMap<TicketId, LaneFiles> {
    let mut before = lock(&daemon.watchdog.git)
        .remove(effort)
        .unwrap_or_default();
    let mut kept: LaneReads = BTreeMap::new();
    let mut stale = Vec::new();
    for lane in lanes {
        match before
            .remove(lane)
            .filter(|(at, _)| *at <= now && now < later(*at, GIT_REUSE))
        {
            Some(reused) => {
                kept.insert(lane.clone(), reused);
            }
            None => stale.push(lane),
        }
    }
    let slots = &daemon.watchdog.git_slots;
    let reads = futures_util::future::join_all(stale.iter().map(|lane| {
        crate::programs::git::lane_files(
            &lane.worktree,
            lane.branch.as_str(),
            lane.base.as_str(),
            slots,
        )
    }))
    .await;
    for (lane, read) in stale.into_iter().zip(reads) {
        let key = (effort.clone(), lane.ticket.clone());
        let err = match read {
            Ok(git) => {
                lock(&daemon.watchdog.git_failed).remove(&key);
                kept.insert(lane.clone(), (now, LaneFiles::Read(git)));
                continue;
            }
            Err(err) => err.to_string(),
        };
        let mut failed = lock(&daemon.watchdog.git_failed);
        if failed.get(&key) != Some(&err) {
            tracing::warn!(effort = %effort, ticket = %lane.ticket, error = %err, "watchdog: a lane's worktree was not read");
            failed.insert(key, err.clone());
        }
        // A failure with no one-line form: the drill reads the lane unread.
        if let Ok(why) = one_line(&err) {
            kept.insert(lane.clone(), (now, LaneFiles::Unread(why)));
        }
    }
    let files = kept
        .iter()
        .map(|(lane, (_, read))| (lane.ticket.clone(), read.clone()))
        .collect();
    lock(&daemon.watchdog.git).insert(effort.clone(), kept);
    files
}

// ---------------------------------------------------------------------------
// What the decision reads

/// What the decision reads beside its input: the moments, and what this run
/// saw of the effort before.
#[derive(Debug, Clone, Copy)]
struct Cx {
    now: EpochMs,
    started_at: EpochMs,
    /// Within the start grace.
    grace: bool,
    /// Nothing kept said the watchdog ever decided here.
    first_start: bool,
    /// Since when a silence this pass is the first to find can have opened:
    /// now, or since the reads before it began to fail. `None` when no pass of
    /// this run read the effort before: it may have opened long ago, with the
    /// daemon stopped.
    opens_from: Option<EpochMs>,
    /// This run saw main go down, and no pass has acted on its link since.
    main_gone: bool,
    /// Since when it has been linked again.
    main_back: Option<EpochMs>,
}

/// One recipient of rings: main, or an Orch.
#[derive(Debug, Clone)]
struct Recipient {
    /// Its thread now.
    thread: ThreadId,
    /// Its thread reads idle now: it can be rung.
    ringable: bool,
    /// Since when its thread has held its run state, when T3 shows it.
    run_since: Option<EpochMs>,
    /// The rows its latest drill record lists.
    seen: Vec<Seen>,
}

/// A row as a drill record lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    subject: DrillSubject,
    diagnosis: Diagnosis,
    rung: Option<Rung>,
}

/// The run of main's thread, as T3 shows it.
#[derive(Debug, Clone)]
struct MainRun {
    /// The thread.
    thread: ThreadId,
    /// It is in a turn now.
    in_turn: bool,
    /// Since when it has held its run state.
    since: EpochMs,
    /// Since when the reach has shown the thread without a break, in this
    /// daemon's run.
    first_seen: EpochMs,
}

/// One effort as the decision reads it.
#[derive(Debug, Clone)]
struct Input {
    /// The drill's rows now, when they are taken: in the build, while T3
    /// answers and main is linked. Empty before the build.
    rows: Option<Vec<DrillRowView>>,
    /// Since when main is down; `None` while it is linked.
    down_since: Option<EpochMs>,
    /// T3 shows main's thread, live or not.
    main_shown: bool,
    /// Main's thread's run, while linked.
    main_run: Option<MainRun>,
    /// An open `pr` or `fyi` ask.
    quiet_ask: bool,
    /// Hard stops are open and nothing is left for main to serve.
    stopped_idle: bool,
    /// Main's NEXT opens `RELIEVED`.
    relieved: bool,
    /// The build has begun.
    in_build: bool,
    /// Whose each row is, by subject: main's unless an Orch's.
    owners: BTreeMap<DrillSubject, Writer>,
    /// Main and each Orch attached, by writer.
    recipients: BTreeMap<Writer, Recipient>,
}

impl Input {
    /// `found`: when a pass first found main down in this spell, now when
    /// none has yet: the lapse's start when the model names none, and its
    /// earliest for a main the reach never saw.
    fn of(read: &Read, facts: &T3Facts, drilled: Option<&[DrillRowView]>, found: EpochMs) -> Input {
        let model = &read.model;
        let main = model.main();
        let down_since = main
            .and_then(|m| (m.live == Some(false)).then_some(m.down_since))
            .flatten();
        let down = main.is_some_and(|m| m.live != Some(true));
        let main_thread = main
            .and_then(|m| m.address.as_ref())
            .map(|a| a.thread_id.clone());
        let thread_of = |t: &ThreadId| facts.threads.iter().find(|f| &f.thread == t);
        let main_facts = main_thread.as_ref().and_then(thread_of);
        let never_seen = facts.answers
            && main_facts.is_none()
            && main_thread
                .as_ref()
                .is_some_and(|t| facts.missing.iter().all(|m| &m.thread != t));
        let relieved = read
            .set
            .main
            .next
            .as_ref()
            .is_some_and(|n| n.value.as_str().trim_start().starts_with("RELIEVED"));
        let open = |status: &AskStatus| !matches!(status, AskStatus::Closed { .. });
        let quiet_ask = model
            .asks
            .iter()
            .any(|a| open(&a.status) && matches!(a.kind, AskKind::Pr | AskKind::Fyi));
        let mut owners = BTreeMap::new();
        for row in drilled.unwrap_or_default() {
            let owner = match row.subject.parts() {
                SubjectRef::Ticket(id) | SubjectRef::Reviewer(id) => {
                    owner_at(&read.set.main, &id, None)
                }
                SubjectRef::Main | SubjectRef::Orch(_) => Writer::main(),
            };
            owners.insert(row.subject.clone(), owner);
        }
        let mut recipients = BTreeMap::new();
        if let Some(thread) = &main_thread {
            recipients.insert(
                Writer::main(),
                Recipient {
                    thread: thread.clone(),
                    ringable: !down && ringable(main_facts),
                    run_since: main_facts.map(|f| f.run_since),
                    seen: seen_of(&read.set, &Writer::main()),
                },
            );
        }
        for attach in agents_of(&read.set).attached.iter().map(|a| &a.attach) {
            if attach.role != AgentRole::Orch {
                continue;
            }
            let Some(thread) = &attach.thread else {
                continue;
            };
            let writer = Writer::orch(&attach.name);
            recipients.insert(
                writer.clone(),
                Recipient {
                    thread: thread.clone(),
                    ringable: facts.answers && ringable(thread_of(thread)),
                    run_since: thread_of(thread).map(|f| f.run_since),
                    seen: seen_of(&read.set, &writer),
                },
            );
        }
        let rows = drilled
            .filter(|_| facts.answers && !down)
            .map(<[DrillRowView]>::to_vec)
            .or_else(|| (!read.in_build).then(Vec::new));
        Input {
            rows,
            down_since: down.then(|| match down_since {
                // A main the reach never saw is missing since its view
                // began, which can be before this effort was opened: its
                // lapse starts no earlier than a pass first found it.
                Some(since) if never_seen => since.max(found),
                Some(since) => since,
                None => found,
            }),
            main_shown: main_facts.is_some(),
            main_run: main_facts.filter(|_| !down).map(|f| MainRun {
                thread: f.thread.clone(),
                in_turn: f.run.in_turn(),
                since: f.run_since,
                first_seen: f.first_seen,
            }),
            quiet_ask,
            stopped_idle: stopped_idle(model),
            relieved,
            in_build: read.in_build,
            owners,
            recipients,
        }
    }

    /// Whether the drill's rows decide anything now: in the build, before
    /// the hand-back, and not silenced.
    fn drills(&self) -> bool {
        self.in_build && !self.relieved && !self.silent()
    }

    /// Whether the watchdog is silent on this effort.
    fn silent(&self) -> bool {
        self.quiet_ask || self.stopped_idle
    }

    /// Whose `row` is.
    fn owner(&self, row: &DrillRowView) -> Writer {
        self.owners
            .get(&row.subject)
            .cloned()
            .unwrap_or_else(Writer::main)
    }
}

/// Whether a thread can be rung now: shown, not archived, not waiting on a
/// permission prompt, and idle (with or without work in the background).
fn ringable(thread: Option<&ThreadFacts>) -> bool {
    thread.is_some_and(|f| {
        !f.archived
            && !f.pending_runtime_request
            && matches!(
                f.run,
                ThreadRun::Idle | ThreadRun::Completed | ThreadRun::Waiting
            )
    })
}

/// The rows `writer`'s latest drill record lists.
fn seen_of(set: &RecordSet, writer: &Writer) -> Vec<Seen> {
    set.record(writer)
        .and_then(|r| r.drills.last())
        .map(|d| {
            d.rows
                .iter()
                .map(|r| Seen {
                    subject: r.subject.clone(),
                    diagnosis: r.diagnosis,
                    rung: r.rung,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Hard stops are open and nothing is left for main to serve (ADR 0023),
/// read from the Records alone (the model's tickets, their blockers and
/// owned files, the lanes attached and the asks), so it reads the same
/// while main is down: no ticket but those the open hard stops name has a
/// lane or an open room, and none is ready to start with owned files clear
/// of every lane's (a hard stop that names no ticket stops every dispatch).
/// Only a hard stop silences: a Consent ask or a Secret Card does not.
fn stopped_idle(model: &EffortModel) -> bool {
    let stops: Vec<_> = model
        .asks
        .iter()
        .filter(|a| !matches!(a.status, AskStatus::Closed { .. }))
        .filter(|a| a.kind == AskKind::HardStop)
        .collect();
    if stops.is_empty() {
        return false;
    }
    let named: BTreeSet<&TicketId> = stops.iter().filter_map(|a| a.ticket.as_ref()).collect();
    let stop_all = stops.iter().any(|a| a.ticket.is_none());
    let tickets: Vec<&TicketNode> = model
        .nodes
        .iter()
        .filter_map(|node| match node {
            ModelNode::Ticket(t) => Some(t.as_ref()),
            _ => None,
        })
        .collect();
    let state = |t: &TicketNode| t.recorded.as_ref().map(|r| r.state);
    let has_lane = |t: &TicketNode| {
        matches!(
            state(t),
            Some(
                TicketState::Working
                    | TicketState::Blocked
                    | TicketState::Ready
                    | TicketState::Accepted
            )
        )
    };
    let lanes: Vec<&TicketNode> = tickets.iter().copied().filter(|t| has_lane(t)).collect();
    let served = tickets
        .iter()
        .filter(|t| !named.contains(&t.id))
        .any(|t| match t.kind {
            TicketKind::Build if has_lane(t) => true,
            TicketKind::Build => {
                !stop_all
                    && state(t).is_none_or(|s| s == TicketState::Open)
                    && t.derived == Some(DerivedState::ReadyToStart)
                    && !t.owns.is_empty()
                    && lanes
                        .iter()
                        .all(|l| overlapping(&t.owns, &l.owns).is_empty())
            }
            TicketKind::Decision => state(t) == Some(TicketState::Claimed),
        });
    !served
}

// ---------------------------------------------------------------------------
// The decision

/// A ring the decision wants sent.
#[derive(Debug, Clone)]
struct RingWanted {
    recipient: Writer,
    thread: ThreadId,
    /// Since when the thread has held its run state.
    run_since: Option<EpochMs>,
    rows: Vec<RungRow>,
}

/// What the decision keeps and wants rung, Drill late still to be judged
/// ([`drill_late`]).
#[derive(Debug)]
struct Decision {
    kept: EffortWatch,
    rings: Vec<RingWanted>,
}

/// The decision on one effort at `cx.now`, from what it kept (see the
/// module doc), but for Drill late while its rules are read: that waits for
/// the rings wanted here ([`drill_late`]). Pure.
fn decide(cx: &Cx, input: &Input, before: EffortWatch) -> Decision {
    let mut kept = before;
    if let Some(rows) = &input.rows {
        kept.rows = observe(&kept.rows, rows, cx.now);
    }
    prune(&mut kept, input);
    note_answer(&mut kept, input);
    if input.silent() && !kept.silent {
        kept.silent = true;
        kept.silent_since = cx.opens_from;
    }
    if cx.main_gone {
        kept.linked_since = cx.main_back;
        nothing_late(&mut kept);
    }
    if cx.grace {
        return Decision {
            kept,
            rings: Vec::new(),
        };
    }
    let linked = input.down_since.is_none();
    if linked {
        kept.linked_since.get_or_insert(cx.now);
    }
    if kept.silent && !input.silent() {
        silence_ends(cx, &mut kept);
        kept.linked_since = linked.then_some(cx.now);
    }
    let mut rings = Vec::new();
    if input.silent() {
        clear(cx, &mut kept, None);
    } else if let Some(down_since) = input.down_since {
        clear(cx, &mut kept, Some(AlarmKind::DrillLate));
        let from = down_since.max(cx.started_at);
        let limit = later(from, MAIN_DOWN_ALARM);
        if kept.alarm.is_none() && cx.now >= limit {
            let reason = format!("main has been down for {}", minutes(cx.now.0 - from.0));
            // ADR 0023's ship day: down when the grace of the watchdog's
            // first start ended.
            let grace_end = later(cx.started_at, DAEMON_START_GRACE);
            let from_before = cx.first_start && down_since < grace_end;
            raise(
                cx,
                &mut kept,
                AlarmKind::MainDown,
                None,
                limit,
                &reason,
                from_before,
            );
        }
    } else {
        clear(cx, &mut kept, Some(AlarmKind::MainDown));
        if input.drills() {
            rings = wanted_rings(cx, input, &kept);
        } else {
            clear(cx, &mut kept, Some(AlarmKind::DrillLate));
            nothing_late(&mut kept);
        }
    }
    Decision { kept, rings }
}

/// The silence kept is over. One shorter than
/// [`SAME_ALARM`] leaves the count of what was late, and Drill late comes back
/// as the same alarm. After a longer one, or one whose opening no run saw
/// (`silent_since`), every limit starts anew, and what comes later is a new
/// alarm (ticket 71).
fn silence_ends(cx: &Cx, kept: &mut EffortWatch) {
    let short = kept
        .silent_since
        .is_some_and(|since| cx.now < later(since, SAME_ALARM));
    kept.silent = false;
    kept.silent_since = None;
    if !short {
        nothing_late(kept);
        kept.alarm.take_if(|a| a.kind == AlarmKind::DrillLate);
        kept.cleared.drill_late = None;
    }
}

/// Notes whether main took a turn after its ring: it is in one, or its run
/// state moved past the one it was rung in, or past the one the reach first
/// showed the thread in, the later: a daemon start, or T3 no longer showing
/// the thread, forgets the run state, and the thread shown again is no turn.
fn note_answer(kept: &mut EffortWatch, input: &Input) {
    let (Some(run), Some(ring)) = (&input.main_run, kept.rings.get_mut(&Writer::main())) else {
        return;
    };
    let rung_in = ring
        .run_since
        .filter(|_| ring.thread == run.thread)
        .unwrap_or(ring.at);
    ring.answered |= run.in_turn || run.since > rung_in.max(run.first_seen);
}

/// Whether main's `ring` is lost to it as far as any pass saw: sent before
/// this daemon started (none is in the grace), or to another thread, and not
/// answered. What main did meanwhile was never seen: the ring is not held
/// against it, and it is rung again unless it takes a turn first (ticket 71).
fn lost(cx: &Cx, run: &MainRun, ring: &KeptRing) -> bool {
    !ring.answered
        && (ring.at < later(cx.started_at, DAEMON_START_GRACE) || ring.thread != run.thread)
}

/// Nothing of main's was ever late: every limit counts from when main could
/// last act.
fn nothing_late(kept: &mut EffortWatch) {
    kept.late.clear();
    if let Some(ring) = kept.rings.get_mut(&Writer::main()) {
        ring.late_from = None;
    }
}

/// Each row as kept: since when its diagnosis has held carries on while it
/// holds (a new one starts at the drill's `since`), and since when it has
/// asked carries on while it asks. A row that starts asking starts at `now`,
/// never at the drill's moment, which dates its state and can be long before
/// (a ticket ready for hours, queued or before the build until now; ticket
/// 68). A subject with no row now is forgotten.
fn observe(before: &[DrillRowView], rows: &[DrillRowView], now: EpochMs) -> Vec<DrillRowView> {
    rows.iter()
        .map(|row| {
            let was = before.iter().find(|b| b.subject == row.subject);
            let since = was
                .filter(|b| b.diagnosis == row.diagnosis)
                .and_then(|b| b.since)
                .or(row.since);
            let asking_since = if row.diagnosis.asks_main() {
                was.and_then(|b| b.asking_since).or(Some(now))
            } else {
                None
            };
            DrillRowView {
                since,
                asking_since,
                ..row.clone()
            }
        })
        .collect()
}

/// Each recipient's rung rows that still ask, as they asked when rung; and,
/// whatever their diagnosis since, the asking they were rung in and main's
/// rows once late. A row that stopped asking and asks again is a new start.
fn prune(kept: &mut EffortWatch, input: &Input) {
    if input.rows.is_none() {
        return;
    }
    let rows = &kept.rows;
    kept.late.retain(|late| {
        rows.iter()
            .any(|r| r.subject == late.subject && r.asking_since == Some(late.asking_since))
    });
    for ring in kept.rings.values_mut() {
        ring.rows.retain(|rung| {
            rows.iter().any(|r| {
                r.subject == rung.subject
                    && r.diagnosis == rung.diagnosis
                    && r.rung == rung.rung
                    && r.asking_since == Some(rung.asking_since)
            })
        });
        ring.asks.retain(|ask| {
            rows.iter()
                .any(|r| r.subject == ask.subject && r.asking_since == Some(ask.since))
        });
    }
    kept.rings
        .retain(|recipient, _| input.recipients.contains_key(recipient));
}

/// The rows that ask `recipient` for an action, with since when.
fn asking<'a>(
    input: &Input,
    kept: &'a EffortWatch,
    recipient: &Writer,
) -> Vec<(&'a DrillRowView, EpochMs)> {
    kept.rows
        .iter()
        .filter(|r| &input.owner(r) == recipient)
        .filter_map(|r| r.asking_since.map(|at| (r, at)))
        .collect()
}

/// The rings due now: for each recipient that can be rung and whose spacing
/// has passed, the rows that started asking it, that its latest drill record
/// does not list, and that no ring was for yet.
fn wanted_rings(cx: &Cx, input: &Input, kept: &EffortWatch) -> Vec<RingWanted> {
    let mut wanted = Vec::new();
    for (writer, recipient) in &input.recipients {
        let rows = unrung(cx, input, kept, writer, recipient);
        if rows.is_empty() || !recipient.ringable {
            continue;
        }
        let spaced = kept
            .rings
            .get(writer)
            .is_none_or(|r| cx.now >= later(r.at, RING_SPACING));
        if spaced {
            wanted.push(RingWanted {
                recipient: writer.clone(),
                thread: recipient.thread.clone(),
                run_since: recipient.run_since,
                rows,
            });
        }
    }
    wanted
}

/// The rows asking `writer` that it has not seen and was not rung for, by
/// any ring but a lost one of main's ([`lost`]).
fn unrung(
    cx: &Cx,
    input: &Input,
    kept: &EffortWatch,
    writer: &Writer,
    recipient: &Recipient,
) -> Vec<RungRow> {
    let rung = kept
        .rings
        .get(writer)
        .filter(|ring| {
            let main = input.main_run.as_ref();
            !(*writer == Writer::main() && main.is_some_and(|run| lost(cx, run, ring)))
        })
        .map(|r| r.rows.as_slice())
        .unwrap_or_default();
    asking(input, kept, writer)
        .into_iter()
        .filter(|(r, _)| {
            !recipient
                .seen
                .iter()
                .any(|s| s.subject == r.subject && s.diagnosis == r.diagnosis && s.rung == r.rung)
        })
        .map(|(r, at)| RungRow {
            subject: r.subject.clone(),
            diagnosis: r.diagnosis,
            rung: r.rung,
            asking_since: at,
        })
        .filter(|row| !rung.contains(row))
        .collect()
}

/// How long a row asking for an action may ask before Drill late (ADR 0020:
/// 45 minutes for an action that gets someone moving, 90 for queued work);
/// `None` for a diagnosis that asks nothing.
pub const fn late_after(diagnosis: Diagnosis) -> Option<Duration> {
    match diagnosis {
        Diagnosis::Unknown
        | Diagnosis::Offline
        | Diagnosis::Blocked
        | Diagnosis::AwaitingMain
        | Diagnosis::UnattendedStep
        | Diagnosis::Stalled
        | Diagnosis::Quiet
        | Diagnosis::Overrun
        | Diagnosis::Strayed
        | Diagnosis::Parked
        | Diagnosis::TickMissing
        | Diagnosis::TickExpiring => Some(DRILL_LATE_ACTION),
        Diagnosis::Lingering
        | Diagnosis::ReadyUnreviewed
        | Diagnosis::AcceptedUnmerged
        | Diagnosis::OwnsMissing
        | Diagnosis::Dispatchable => Some(DRILL_LATE_QUEUED),
        Diagnosis::Starting | Diagnosis::RequiresAttention | Diagnosis::Queued | Diagnosis::Ok => {
            None
        }
    }
}

/// When a main row's asking passes its limit, counted from the later of its
/// asking and when main could last act (`linked_since`), or for a row once
/// late, from where it counted then.
fn ticket_limits<'a>(
    input: &Input,
    kept: &'a EffortWatch,
) -> Vec<(&'a DrillRowView, EpochMs, EpochMs)> {
    let main = Writer::main();
    asking(input, kept, &main)
        .into_iter()
        .filter_map(|(row, at)| {
            let limit = late_after(row.diagnosis)?;
            let from = kept
                .late
                .iter()
                .find(|late| late.subject == row.subject && late.asking_since == at)
                .map_or_else(
                    || kept.linked_since.map_or(at, |linked| at.max(linked)),
                    |late| late.from,
                );
            Some((row, from, later(from, limit)))
        })
        .collect()
}

/// The ticket rule now: why it holds, by the first row that passed its
/// limit.
fn ticket_rule(cx: &Cx, input: &Input, kept: &EffortWatch) -> Option<String> {
    ticket_limits(input, kept)
        .into_iter()
        .filter(|(_, _, passed)| *passed <= cx.now)
        .min_by_key(|(_, _, passed)| *passed)
        .map(|(row, from, _)| {
            format!(
                "ticket rule: {} {} has asked main for an action for {}",
                row.subject.label(),
                row.diagnosis,
                minutes(cx.now.0 - from.0)
            )
        })
}

/// Main's last ring, while main is linked, took no turn since and has not
/// lost it ([`lost`]).
fn main_ring<'a>(cx: &Cx, input: &Input, kept: &'a EffortWatch) -> Option<&'a KeptRing> {
    let run = input.main_run.as_ref()?;
    kept.rings
        .get(&Writer::main())
        .filter(|ring| !ring.answered && !lost(cx, run, ring))
}

/// Main's last ring, while a row it was for still asks too.
fn asking_ring<'a>(cx: &Cx, input: &Input, kept: &'a EffortWatch) -> Option<&'a KeptRing> {
    main_ring(cx, input, kept).filter(|ring| !ring.asks.is_empty())
}

/// The earlier ring the answer time of main's ring `wanted` counts from: one
/// main took no turn after, while it still counts; `None` when `wanted`
/// counts alone, as an Orch's does (its answer raises nothing). An earlier
/// ring counts while a row it was for still asks, while the ring rule's alarm
/// stands, or when a row of `wanted` began asking within its answer time: past
/// it with nothing asking, there was nothing to answer. That last holds only
/// for a ring sent since main last linked (a turn taken in the gap was not
/// seen) and since the last silence (main waited on Bernardo; ticket 68).
/// Since when one counts is [`answer_from`]'s (ticket 71).
fn earlier_ring<'a>(
    cx: &Cx,
    input: &Input,
    kept: &'a EffortWatch,
    wanted: &RingWanted,
) -> Option<&'a KeptRing> {
    if wanted.recipient != Writer::main() {
        return None;
    }
    let ring = main_ring(cx, input, kept)?;
    let limit = later(answer_from(kept, ring), RING_ANSWER_TIME);
    let stands = kept
        .alarm
        .as_ref()
        .is_some_and(|a| a.rule == Some(AlarmRule::Ring));
    let within = kept.linked_since.is_none_or(|linked| ring.at >= linked)
        && wanted.rows.iter().any(|row| row.asking_since < limit);
    (!ring.asks.is_empty() || stands || within).then_some(ring)
}

/// Since when the answer time of main's `ring` counts: since it was first
/// rung or main could last act (`linked_since`), the later, or once it was
/// late, since when it counted then.
fn answer_from(kept: &EffortWatch, ring: &KeptRing) -> EpochMs {
    let first = ring.first_at.unwrap_or(ring.at);
    ring.late_from
        .unwrap_or_else(|| kept.linked_since.map_or(first, |linked| first.max(linked)))
}

/// When main's `ring` is answered late: the answer time after it counts.
/// Never before `ring` itself, which T3 may have taken only past that: main
/// had no ring for its rows until then, and the pushes are timed from this
/// moment (ticket 68).
fn answer_limit(kept: &EffortWatch, ring: &KeptRing) -> EpochMs {
    later(answer_from(kept, ring), RING_ANSWER_TIME).max(ring.at)
}

/// The ring rule now: main was rung, the ring answer time has passed, and
/// main has taken no turn since; when it passed, and why.
fn ring_rule(cx: &Cx, input: &Input, kept: &EffortWatch) -> Option<(EpochMs, String)> {
    let ring = asking_ring(cx, input, kept)?;
    let passed = answer_limit(kept, ring);
    (cx.now >= passed).then(|| {
        let first = ring.first_at.unwrap_or(ring.at);
        let from = answer_from(kept, ring);
        let since_acting = if from > first {
            format!(" in the last {}", minutes(cx.now.0 - from.0))
        } else {
            String::new()
        };
        let why = format!(
            "ring rule: main was rung {} ago and has taken no turn{since_acting}",
            minutes(cx.now.0 - first.0)
        );
        (passed, why)
    })
}

/// Drill late: a standing one keeps its rule while it holds, takes the
/// other while only that holds, and clears when neither does. Judged once
/// the pass's rings are kept, never before: a ring sent in this pass for a
/// new row can make the ring rule hold at once, its answer time counted from
/// an earlier ring (ticket 68). Nothing to judge in the grace, or where
/// [`decide`] cleared it (main down, silent, outside the build). Pure.
fn drill_late(cx: &Cx, input: &Input, kept: &mut EffortWatch) {
    if cx.grace || input.down_since.is_some() || !input.drills() {
        return;
    }
    let ticket = ticket_rule(cx, input, kept);
    let ring = ring_rule(cx, input, kept);
    note_late(cx, input, kept, ring.is_some());
    let standing = kept
        .alarm
        .as_ref()
        .filter(|a| a.kind == AlarmKind::DrillLate)
        .map(|a| a.rule);
    match standing {
        Some(Some(AlarmRule::Ticket)) if ticket.is_some() => {}
        Some(Some(AlarmRule::Ring)) if ring.is_some() => {}
        Some(_) => {
            let switch = ticket
                .map(|why| (AlarmRule::Ticket, why))
                .or_else(|| ring.map(|(_, why)| (AlarmRule::Ring, why)));
            match (switch, kept.alarm.as_mut()) {
                (Some((rule, why)), Some(alarm)) => {
                    alarm.rule = Some(rule);
                    match one_line(&why) {
                        Ok(why) => alarm.reason = why,
                        Err(_) => tracing::warn!(
                            "watchdog: Drill late's new reason did not fit a line; the old one stands"
                        ),
                    }
                }
                _ => clear(cx, kept, Some(AlarmKind::DrillLate)),
            }
        }
        None => {
            if let Some(why) = ticket {
                // Dated from this pass, which its limit's deadline runs: a
                // limit can also have passed long ago, when a row turns to
                // an action due sooner, and the pushes are timed from the
                // alarm's `since` (ticket 68).
                raise(
                    cx,
                    kept,
                    AlarmKind::DrillLate,
                    Some(AlarmRule::Ticket),
                    cx.now,
                    &why,
                    false,
                );
            } else if let Some((since, why)) = ring {
                raise(
                    cx,
                    kept,
                    AlarmKind::DrillLate,
                    Some(AlarmRule::Ring),
                    since,
                    &why,
                    false,
                );
            }
        }
    }
}

/// Notes what of main's is late now, its ring too when `ring_late`, and since
/// when each counts: it counts from there while the row asks on, or the ring
/// stays unanswered, until every limit starts anew ([`nothing_late`]).
fn note_late(cx: &Cx, input: &Input, kept: &mut EffortWatch, ring_late: bool) {
    let late: Vec<LateRow> = ticket_limits(input, kept)
        .into_iter()
        .filter(|(_, _, passed)| *passed <= cx.now)
        .filter_map(|(row, from, _)| {
            Some(LateRow {
                subject: row.subject.clone(),
                asking_since: row.asking_since?,
                from,
            })
        })
        .filter(|row| !kept.late.contains(row))
        .collect();
    kept.late.extend(late);
    let ring_from = main_ring(cx, input, kept)
        .filter(|_| ring_late)
        .map(|ring| answer_from(kept, ring));
    if let (Some(from), Some(ring)) = (ring_from, kept.rings.get_mut(&Writer::main())) {
        ring.late_from = Some(from);
    }
}

/// Raises an alarm, or the same one again when one of its kind cleared
/// within [`SAME_ALARM`] (neither from before the first start): its first
/// `since` and whether an open acknowledged it stand, raised now.
fn raise(
    cx: &Cx,
    kept: &mut EffortWatch,
    kind: AlarmKind,
    rule: Option<AlarmRule>,
    since: EpochMs,
    reason: &str,
    from_before: bool,
) {
    // Every reason here is built from short words and fits a Line.
    let Ok(reason) = one_line(reason) else {
        tracing::warn!(alarm = %kind, "watchdog: an alarm's reason did not fit a line; not raised");
        return;
    };
    let again = kept
        .cleared
        .of(kind)
        .filter(|c| !c.alarm.from_before && !from_before && cx.now < later(c.at, SAME_ALARM))
        .map(|c| c.alarm.clone());
    kept.alarm = Some(match again {
        Some(alarm) => KeptAlarm {
            rule,
            reason,
            raised_at: cx.now,
            ..alarm
        },
        None => KeptAlarm {
            kind,
            rule,
            since,
            raised_at: cx.now,
            acknowledged: false,
            reason,
            from_before,
            push_not_sent: None,
        },
    });
}

/// Clears the standing alarm (of `kind` only, when given), noting it, and
/// whether the open kept came while it stood: that acknowledgement holds
/// if it is raised again as the same alarm (ticket 100).
fn clear(cx: &Cx, kept: &mut EffortWatch, kind: Option<AlarmKind>) {
    if kept
        .alarm
        .as_ref()
        .is_some_and(|a| kind.is_none_or(|k| a.kind == k))
        && let Some(mut alarm) = kept.alarm.take()
    {
        alarm.acknowledged = alarm_acknowledged(alarm.standing(), alarm.since, kept.opened);
        kept.cleared.set(alarm, cx.now);
    }
}

/// A whole number of minutes, as an age: `3 min`.
fn minutes(ms: u64) -> String {
    format!("{} min", ms / 60_000)
}

// ---------------------------------------------------------------------------
// The deadlines

/// The moments a pass of the effort is due next.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Wakes {
    main_down: Option<EpochMs>,
    drill_late: Option<EpochMs>,
    ring: Option<EpochMs>,
    threshold: Option<EpochMs>,
}

/// When the alarms and the ring may change next, with no other event. In
/// the grace nothing is armed: the grace's end passes every effort. A Drill
/// late limit or a spacing already passed is armed no more, for this pass
/// acted on it: `kept` is as it stands after the rings and [`drill_late`].
/// Only a ring T3 did not take is left, and that waits for the next event.
fn wakes(cx: &Cx, input: &Input, kept: &EffortWatch) -> Wakes {
    let mut wakes = Wakes::default();
    if cx.grace || input.silent() {
        return wakes;
    }
    if let Some(down_since) = input.down_since {
        if kept.alarm.is_none() {
            wakes.main_down = Some(later(down_since.max(cx.started_at), MAIN_DOWN_ALARM));
        }
        return wakes;
    }
    if !input.drills() {
        return wakes;
    }
    let limits = ticket_limits(input, kept)
        .into_iter()
        .map(|(_, _, passed)| passed);
    let answer = asking_ring(cx, input, kept).map(|r| answer_limit(kept, r));
    wakes.drill_late = limits.chain(answer).filter(|at| *at > cx.now).min();
    wakes.ring = input
        .recipients
        .iter()
        .filter(|(writer, recipient)| {
            recipient.ringable && !unrung(cx, input, kept, writer, recipient).is_empty()
        })
        .filter_map(|(writer, _)| kept.rings.get(writer).map(|r| later(r.at, RING_SPACING)))
        .filter(|at| *at > cx.now)
        .min();
    wakes
}

/// The next moment a drill row may cross a threshold: the earliest moment
/// after `now` that is one of the drill's graces after a moment the facts,
/// the Records or the rows hold, or a multiple of the step limit after a
/// running step began. A moment long past adds nothing, so a quiet effort
/// arms nothing.
fn next_threshold(
    now: EpochMs,
    read: &Read,
    facts: &T3Facts,
    rows: Option<&[DrillRowView]>,
    files: &BTreeMap<TicketId, LaneFiles>,
) -> Option<EpochMs> {
    let mut bases: Vec<EpochMs> = Vec::new();
    let mut steps: Vec<EpochMs> = Vec::new();
    let agents = agents_of(&read.set);
    let attaches = agents
        .attached
        .iter()
        .map(|a| &a.attach)
        .chain(agents.past.iter().map(|p| &p.attachment.attach));
    let mut threads: BTreeSet<&ThreadId> = BTreeSet::new();
    for attach in attaches {
        bases.push(attach.at);
        threads.extend(attach.thread.as_ref());
    }
    if let Some(main) = read.model.main() {
        threads.extend(main.threads.iter().map(|t| &t.address.thread_id));
    }
    for room in read.records.rooms.values() {
        bases.extend(
            [Some(room.since), room.created, room.last_at]
                .into_iter()
                .flatten(),
        );
        bases.extend(room.pending.iter().map(|p| p.at));
        threads.extend(room.thread.as_ref());
    }
    bases.extend(read.records.drills.iter().map(|d| d.at));
    bases.extend(read.records.past_lanes.iter().map(|p| p.at));
    for thread in facts.threads.iter().filter(|f| threads.contains(&f.thread)) {
        bases.extend([thread.run_since, thread.first_seen, thread.item_count_since]);
        bases.extend(
            [
                thread.pending_since,
                thread.last_assistant_at,
                thread.archived_since,
            ]
            .into_iter()
            .flatten(),
        );
        bases.extend(thread.steps.iter().map(|s| s.since));
        steps.extend(thread.steps.iter().map(|s| s.since));
    }
    bases.extend(rows.unwrap_or_default().iter().filter_map(|r| r.since));
    for lane in files.values() {
        if let LaneFiles::Read(git) = lane {
            bases.extend(git.last_commit);
        }
    }
    let graces = [SPAWN_GRACE, IDLE_GRACE, QUIET_TIME, STEER_GRACE, STEP_LIMIT];
    let mut next: Option<EpochMs> = None;
    let mut consider = |at: EpochMs| {
        if at > now && next.is_none_or(|n| at < n) {
            next = Some(at);
        }
    };
    for base in bases {
        for Millis(grace) in graces {
            consider(EpochMs(base.0.saturating_add(grace)));
        }
    }
    // A running step is asked about again after every further step limit.
    let Millis(step) = STEP_LIMIT;
    for since in steps {
        let limits = now.0.saturating_sub(since.0) / step.max(1) + 1;
        consider(EpochMs(since.0.saturating_add(limits.saturating_mul(step))));
    }
    next
}

/// Arms (or cancels) each of the effort's deadlines; one already armed at
/// the same moment is left alone.
fn arm(daemon: &Daemon, effort: &EffortId, wakes: &Wakes) {
    for (name, at) in [
        (MAIN_DOWN_DEADLINE, wakes.main_down),
        (DRILL_LATE_DEADLINE, wakes.drill_late),
        (RING_DEADLINE, wakes.ring),
        (THRESHOLD_DEADLINE, wakes.threshold),
    ] {
        let name = format!("{name}:{effort}");
        match at {
            Some(at) if daemon.deadlines.armed(&name) == Some(at) => {}
            Some(at) => daemon.deadlines.arm(name, at, fire(effort.clone())),
            None => {
                daemon.deadlines.cancel(&name);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
