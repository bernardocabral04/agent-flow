//! The PR watch (ADR 0004, 0034; spec "The PR watch"; EXE-5): the daemon
//! sees an effort's PR merge without polling.
//!
//! **Watched.** An effort of the efforts directory is watched while main's
//! Status Record holds `pr open` and its PR fact
//! (`agent_flow_store::pr_fact`) no merged fact, unless it is Legacy or put
//! away (settled or abandoned, by the compiler's own rule,
//! [`agent_flow_compiler::compile::put_away`], so an abandon a later
//! `main-thread` write undid is not); and once merged, while its secrets
//! folder still stands, for the purge alone. Only the efforts directory is
//! listed, and of each effort only main's Status Record, the PR fact, the
//! settled fact and whether its secrets folder stands are read: no effort
//! is compiled, a settled effort's Record is not read, and a Legacy one
//! (by the compiler's [`agent_flow_compiler::compile::is_legacy_record`])
//! is not folded (RS-8).
//!
//! **When it checks.** Each check runs `gh` once through
//! [`crate::programs::gh::pr_state`], for one of three reasons ([`Why`],
//! its log line's `why`):
//!
//! - `start`: once at daemon start, for every effort watched then
//!   ([`serve`]);
//! - `interval`: the named deadline `pr-check:<effort>` (RS-8), armed
//!   through [`crate::deadlines`] [`PR_CHECK_INTERVAL`] from when it is
//!   armed. It is armed only while the effort is watched: at start
//!   ([`start`]), when a change to the effort ([`crate::events::changes`])
//!   makes it watched, as main's `pr open` does, and after each check that
//!   leaves it watched with no deadline armed (an interval check, whose
//!   deadline has fired). A check that ends its watch cancels it;
//! - `open`: once when a browser opens the effort ([`on_open`], which
//!   `crate::events` calls), at most once per [`PR_CHECK_INTERVAL`]: a page
//!   reads its effort again on each change, and those reads ask `gh` no
//!   more.
//!
//! An effort's checks (and the following of its changes) run one at a
//! time, in the order they were asked for, so a deadline that lands while
//! a check is under way is kept: its check starts when that one ends.
//!
//! **What a check records.** A merged answer records the merged fact once,
//! at GitHub's merge time, never later than the daemon's clock (so a replay
//! between the merge and the check is Finished), which makes the effort
//! Finished and purges its remaining secrets; nothing asks `gh` about it
//! again. A merged answer for a PR main replaced (another `pr open`) while
//! `gh` ran is dropped: nothing is recorded or purged, and the watch goes
//! on. Whether a secret is left is read off the disk, never kept in
//! memory: a merged effort whose secrets folder still stands is watched
//! for its purge alone, so a purge that fails keeps the deadline, and the
//! check at start and each later deadline try the purge again until it
//! holds, across restarts. A failed
//! check is logged once at warn with its one [`ExecError`] line and kept as
//! the PR's `checkFailed` until the next success clears it; the check runs
//! again at its next deadline, as it does when the store cannot be read.
//! Each check's outcome is written first and logged last, in one line:
//! `pr checked` (with GitHub's state), `pr check failed`, or at debug `pr
//! check skipped` when the effort is not watched.
//!
//! Ported from matt-board's `server/src/startup/pr-poller.ts`, without its
//! CLOSED backoff: the spec's check runs at its interval.
//!
//! [`ExecError`]: agent_flow_exec::ExecError

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_compiler::compile::{Entry, StatusSource, is_legacy_record, put_away};
use agent_flow_compiler::fold_status::fold_status;
use agent_flow_compiler::graph::one_line;
use agent_flow_schema::routes::EventTopic;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, EpochMs, HttpsUrl, Writer};
use agent_flow_store::instance::Instance;
use agent_flow_store::journal_read::read_status_journal;
use agent_flow_store::pr_fact::{
    PrFactRefused, clear_check_failed, read_pr_fact, record_check_failed, record_merged,
};
use agent_flow_store::secrets::purge;
use agent_flow_store::settled::read_settled;
use agent_flow_store::sources::SourcesError;
use tokio::sync::broadcast::error::RecvError;

use crate::deadlines::Deadlines;
use crate::programs::gh::{self, PrState};
use crate::{Base, Daemon, StartError};

/// How long after its deadline is armed the PR is checked again while it
/// is open (spec "Constants": the PR check interval).
pub const PR_CHECK_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// The deadline's name, `pr-check:<effort>`.
pub const PR_CHECK_DEADLINE: &str = "pr-check";

/// The PR checks armed and in flight.
#[derive(Debug, Default)]
pub struct PrWatch {
    /// One gate per effort with a check or a follow under way: its work
    /// runs one at a time.
    gates: Mutex<BTreeMap<EffortId, Arc<tokio::sync::Mutex<()>>>>,
    /// The efforts watched at start, for [`serve`]'s check.
    at_start: Mutex<Vec<EffortId>>,
    /// When each effort's last check on an open was asked for.
    opened: Mutex<BTreeMap<EffortId, EpochMs>>,
}

impl PrWatch {
    /// The gate of `effort`'s work.
    fn gate(&self, effort: &EffortId) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(lock(&self.gates).entry(effort.clone()).or_default())
    }

    /// Lets go of `effort`'s gate, dropped when no other task holds it.
    fn release(&self, effort: &EffortId, gate: Arc<tokio::sync::Mutex<()>>) {
        let mut gates = lock(&self.gates);
        // The map's and this one: no other task waits on it.
        if Arc::strong_count(&gate) == 2 {
            gates.remove(effort);
        }
    }
}

/// Why a check runs: its log line's `why`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Once at daemon start.
    Start,
    /// Its deadline fired.
    Interval,
    /// A browser opened the effort.
    Open,
}

impl Why {
    /// The word its log line carries.
    pub fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Interval => "interval",
            Self::Open => "open",
        }
    }
}

/// What the store says of an effort's PR now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Watch {
    /// `pr open` and no merged fact: this PR is checked.
    Check(HttpsUrl),
    /// Merged, with its secrets folder still on disk: purged again, and
    /// `gh` never asked.
    Purge,
    /// Nothing to check, and why.
    Idle(Idle),
}

/// Why an effort's PR is not checked: its skipped line's `idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Idle {
    /// No `pr open`.
    NoPr,
    /// Merged, with nothing left to purge.
    Merged,
    /// Settled or abandoned.
    PutAway,
    /// A Legacy effort, its Record never folded here.
    Legacy,
}

impl Idle {
    /// The word its log line carries.
    fn word(self) -> &'static str {
        match self {
            Self::NoPr => "no-pr",
            Self::Merged => "merged",
            Self::PutAway => "put-away",
            Self::Legacy => "legacy",
        }
    }
}

/// Builds the state before anything listens; an `Err` refuses the start.
/// Arms the interval check of every effort watched now, so a deadline is
/// armed before any request can move the clock.
pub async fn start(base: &Base<'_>) -> Result<PrWatch, StartError> {
    let instance = base.instance.clone();
    let watched = tokio::task::spawn_blocking(move || watched_efforts(&instance))
        .await
        .map_err(|_| StartError::new("pr_watch", "the scan of the efforts did not finish"))?;
    for effort in &watched {
        arm(base.deadlines, effort);
    }
    Ok(PrWatch {
        at_start: Mutex::new(watched),
        ..PrWatch::default()
    })
}

/// Its own long-running work, spawned once every subsystem has started:
/// the check at daemon start, then following each effort's changes to arm
/// or cancel its deadline. Each check and each follow is its own task
/// (RS-6).
pub async fn serve(daemon: Arc<Daemon>) {
    let mut changes = crate::events::changes(&daemon);
    let at_start = std::mem::take(&mut *lock(&daemon.pr_watch.at_start));
    tracing::info!(watched = at_start.len(), "pr watch started");
    for effort in at_start {
        crate::spawn_task(check_and_rearm(Arc::clone(&daemon), effort, Why::Start));
    }
    loop {
        match changes.recv().await {
            Ok(EventTopic::Effort { effort }) => {
                crate::spawn_task(follow(Arc::clone(&daemon), effort));
            }
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => {
                let watched = on_store(&daemon, watched_efforts).await;
                for effort in watched.unwrap_or_default() {
                    crate::spawn_task(follow(Arc::clone(&daemon), effort));
                }
            }
            Err(RecvError::Closed) => return,
        }
    }
}

/// A browser opened `effort` (the event stream's hook): check its PR once,
/// unless an open asked for a check less than [`PR_CHECK_INTERVAL`] ago.
pub fn on_open(daemon: &Arc<Daemon>, effort: &EffortId) {
    tracing::debug!(hook = "pr_watch::on_open", effort = %effort, "pr check on open");
    let now = daemon.deadlines.now();
    let interval = u64::try_from(PR_CHECK_INTERVAL.as_millis()).unwrap_or(u64::MAX);
    {
        let mut opened = lock(&daemon.pr_watch.opened);
        if opened
            .get(effort)
            .is_some_and(|last| now.0.saturating_sub(last.0) < interval)
        {
            tracing::debug!(effort = %effort, "pr check on open skipped: an open asked within the interval");
            return;
        }
        opened.insert(effort.clone(), now);
    }
    crate::spawn_task(check_and_rearm(
        Arc::clone(daemon),
        effort.clone(),
        Why::Open,
    ));
}

/// `effort` changed: its deadline is armed while it is watched, and
/// cancelled once it is not. An effort that cannot be read keeps it.
async fn follow(daemon: Arc<Daemon>, effort: EffortId) {
    let gate = daemon.pr_watch.gate(&effort);
    let held = gate.lock().await;
    let name = deadline_name(&effort);
    match read_watch(&daemon, &effort).await {
        Some(Watch::Check(_) | Watch::Purge) if daemon.deadlines.armed(&name).is_none() => {
            arm(&daemon.deadlines, &effort);
            tracing::info!(effort = %effort, "pr check armed");
        }
        Some(Watch::Idle(_)) if daemon.deadlines.cancel(&name) => {
            tracing::debug!(effort = %effort, "pr check disarmed");
        }
        _ => {}
    }
    drop(held);
    daemon.pr_watch.release(&effort, gate);
}

/// Checks `effort`'s PR once, then arms its next check while it is still
/// watched and none is armed, or cancels it.
async fn check_and_rearm(daemon: Arc<Daemon>, effort: EffortId, why: Why) {
    let gate = daemon.pr_watch.gate(&effort);
    let held = gate.lock().await;
    let watched = check(&daemon, &effort, why).await;
    let name = deadline_name(&effort);
    if !watched {
        daemon.deadlines.cancel(&name);
    } else if daemon.deadlines.armed(&name).is_none() {
        arm(&daemon.deadlines, &effort);
    }
    drop(held);
    daemon.pr_watch.release(&effort, gate);
}

/// Arms `effort`'s interval check, [`PR_CHECK_INTERVAL`] from now.
fn arm(deadlines: &Deadlines, effort: &EffortId) {
    let fired = effort.clone();
    deadlines.arm_after(deadline_name(effort), PR_CHECK_INTERVAL, move |daemon| {
        check_and_rearm(daemon, fired, Why::Interval)
    });
}

/// `pr-check:<effort>`.
fn deadline_name(effort: &EffortId) -> String {
    format!("{PR_CHECK_DEADLINE}:{effort}")
}

/// One check of `effort`'s PR, its outcome written, then logged: whether
/// the effort is still watched after it.
async fn check(daemon: &Arc<Daemon>, effort: &EffortId, why: Why) -> bool {
    let url = match read_watch(daemon, effort).await {
        Some(Watch::Check(url)) => url,
        Some(Watch::Purge) => return purge_again(daemon, effort, why).await,
        Some(Watch::Idle(idle)) => {
            tracing::debug!(effort = %effort, why = why.word(), idle = idle.word(), "pr check skipped: no open PR to check");
            return false;
        }
        // Unreadable: checked again at its next deadline.
        None => return true,
    };
    let answer = gh::pr_state(&url).await;
    let watched = match &answer {
        Ok(state) if state.merged() => merged(daemon, effort, url, state, why).await,
        Ok(_) => {
            let cleared = on_store(daemon, {
                let effort = effort.clone();
                move |instance| clear_check_failed(instance, &effort)
            })
            .await;
            if let Some(Err(err)) = cleared {
                tracing::warn!(effort = %effort, error = %err, "pr check's success not written");
            }
            true
        }
        Err(failed) => {
            if let Ok(line) = one_line(&failed.to_string()) {
                let kept = on_store(daemon, {
                    let effort = effort.clone();
                    move |instance| record_check_failed(instance, &effort, &line)
                })
                .await;
                if let Some(Err(err)) = kept {
                    tracing::warn!(effort = %effort, error = %err, "pr check's failure not written");
                }
            }
            true
        }
    };
    match &answer {
        Ok(state) => tracing::info!(
            effort = %effort,
            why = why.word(),
            state = state.state.word(),
            "pr checked"
        ),
        Err(failed) => {
            tracing::warn!(effort = %effort, why = why.word(), error = %failed, "pr check failed");
        }
    }
    watched
}

/// GitHub answered merged: the merged fact is recorded, and the effort's
/// secrets purged. Whether it is still watched: while the fact is not
/// written, or a secret is left.
async fn merged(
    daemon: &Arc<Daemon>,
    effort: &EffortId,
    url: HttpsUrl,
    state: &PrState,
    why: Why,
) -> bool {
    let at = merged_at(state.merged_at.as_deref(), daemon.deadlines.now());
    let written = on_store(daemon, {
        let effort = effort.clone();
        move |instance| record_merged(instance, &effort, &url, at)
    })
    .await;
    match written {
        Some(Ok(_)) => {
            tracing::info!(effort = %effort, why = why.word(), at = at.0, "pr merged");
            false
        }
        Some(Err(err @ PrFactRefused::Purge { .. })) => {
            tracing::warn!(effort = %effort, error = %err, "pr merged");
            true
        }
        // Main opened another PR while `gh` ran: that one is watched.
        Some(Err(err @ PrFactRefused::Superseded { .. })) => {
            tracing::info!(effort = %effort, why = why.word(), error = %err, "pr merged answer dropped");
            true
        }
        Some(Err(err)) => {
            tracing::warn!(effort = %effort, error = %err, "pr merged fact not written");
            true
        }
        None => true,
    }
}

/// Tries the purge of a merged effort again: whether a secret is still left.
async fn purge_again(daemon: &Arc<Daemon>, effort: &EffortId, why: Why) -> bool {
    let purged = on_store(daemon, {
        let effort = effort.clone();
        move |instance| purge(instance, &effort)
    })
    .await;
    match purged {
        Some(Ok(())) => {
            tracing::info!(effort = %effort, why = why.word(), "pr merged: secrets purged");
            false
        }
        Some(Err(err)) => {
            tracing::warn!(effort = %effort, why = why.word(), error = %err, "pr merged: secrets not purged");
            true
        }
        None => true,
    }
}

/// The merged fact's moment: GitHub's merge time, never past `now`; `now`
/// when GitHub gave none that reads.
fn merged_at(github: Option<&str>, now: EpochMs) -> EpochMs {
    github
        .and_then(|text| text.parse::<jiff::Timestamp>().ok())
        .and_then(|time| u64::try_from(time.as_millisecond()).ok())
        .map_or(now, |at| EpochMs(at.min(now.0)))
}

/// `effort`'s watch, read off the runtime; `None`, logged, when it cannot
/// be read.
async fn read_watch(daemon: &Daemon, effort: &EffortId) -> Option<Watch> {
    let read = on_store(daemon, {
        let effort = effort.clone();
        move |instance| watch_of(instance, &effort)
    })
    .await?;
    match read {
        Ok(watch) => Some(watch),
        Err(err) => {
            tracing::warn!(effort = %effort, error = %err, "pr watch: the effort cannot be read");
            None
        }
    }
}

/// Every effort of the efforts directory watched now.
fn watched_efforts(instance: &Instance) -> Vec<EffortId> {
    let listing = match std::fs::read_dir(instance.efforts_dir()) {
        Ok(listing) => listing,
        Err(err) if err.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            tracing::warn!(error = %err, "pr watch: the efforts cannot be listed");
            return Vec::new();
        }
    };
    let mut watched: Vec<EffortId> = listing
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| EffortId::try_from(name).ok())
        .filter(|effort| match watch_of(instance, effort) {
            Ok(watch) => matches!(watch, Watch::Check(_) | Watch::Purge),
            Err(err) => {
                tracing::warn!(effort = %effort, error = %err, "pr watch: the effort cannot be read");
                false
            }
        })
        .collect();
    watched.sort();
    watched
}

/// `effort`'s watch: its PR, while main's `pr open` stands with no merged
/// fact on an effort that is not put away or Legacy; its purge, while a
/// merged effort's secrets folder stands.
fn watch_of(instance: &Instance, effort: &EffortId) -> Result<Watch, SourcesError> {
    if read_pr_fact(instance, effort).merged.is_some() {
        return Ok(if secrets_left(instance, effort)? {
            Watch::Purge
        } else {
            Watch::Idle(Idle::Merged)
        });
    }
    // A settle stands live whatever main writes (`put_away`), so a
    // settled effort's Records are not read (RS-8).
    let settled = read_settled(instance, effort);
    if put_away(&settled, false, false, &[], None)
        .settled
        .is_some()
    {
        return Ok(Watch::Idle(Idle::PutAway));
    }
    // Main's Record alone, and a Legacy one is never folded here (RS-8).
    let main = StatusSource {
        writer: Writer::main(),
        journal: read_status_journal(&instance.status_journal(effort.as_str())?),
    };
    if is_legacy_record(&main) {
        return Ok(Watch::Idle(Idle::Legacy));
    }
    let mut watch = Watch::Idle(Idle::NoPr);
    for entry in &main.journal {
        if let Entry::Read { read, .. } = entry
            && let StatusOp::PrOpen(op) = &read.write.op
        {
            watch = Watch::Check(op.url.clone());
        }
    }
    // Abandoned as the compiler reads it: an abandon a later `main-thread`
    // write undid is not.
    let (folded, _) = fold_status(&main, effort, None);
    if put_away(&settled, false, false, &folded.mains, None)
        .abandoned
        .is_some()
    {
        return Ok(Watch::Idle(Idle::PutAway));
    }
    Ok(watch)
}

/// Whether `effort`'s secrets folder still stands: what a purge removes. A
/// folder that cannot be looked at is unreadable, so its deadline is kept.
fn secrets_left(instance: &Instance, effort: &EffortId) -> Result<bool, SourcesError> {
    let file = instance.secret_file(effort.as_str(), "1")?;
    let Some(folder) = file.parent() else {
        return Ok(false);
    };
    folder.try_exists().map_err(|err| SourcesError::Unreadable {
        path: folder.display().to_string(),
        reason: err.to_string(),
    })
}

/// Runs a store call off the runtime (RS-7); `None` when it panicked.
async fn on_store<T, F>(daemon: &Daemon, call: F) -> Option<T>
where
    F: FnOnce(&Instance) -> T + Send + 'static,
    T: Send + 'static,
{
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || call(&instance))
        .await
        .ok()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
