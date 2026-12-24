//! The T3 facts the verbs ask for (spec "Liveness"; VRB-6): the daemon
//! answers the local socket's `facts` from the facts it already holds, never
//! compiling on the answer path (spec Risks: the 1 s Board answer wait).
//!
//! - [`t3_facts`] is the daemon's in-process read of the latest T3 facts,
//!   the reach's ([`crate::reach::Reach::facts`]) at the daemon's clock, with
//!   the Environment-wide OpenAI lane count and, while the reach answers,
//!   the T3 server's version (its Environment descriptor's `serverVersion`),
//!   and the project cache behind T3's projects (below): what a compile,
//!   the drill and `check` ([`crate::operate::check`]) take. A newer T3
//!   than the last Harness verification passed on shows Harness unverified
//!   from it.
//! - **The OpenAI lane count** (spec "Named defaults": one OpenAI lane slot
//!   per Environment, across all its efforts) is every lane attached now,
//!   on provider OpenAI, in every live effort of this Environment, from the
//!   Records alone, as the Sub-session count is. What counts is the
//!   compiler's (`drill::may_hold_lanes`, `drill::effort_openai_lanes`).
//!   Each effort is decided before its Records are read: the efforts
//!   directory is listed (a Legacy effort lives in matt-board's and is
//!   never listed), and a settled or Finished effort (its settled and PR
//!   facts) counts 0 unread; a live one reads its Status Records only, never
//!   its rooms, ask log or secrets. [`serve`] keeps each effort's count: it
//!   counts every effort once at start, then again each effort a change
//!   names (`events::changes`) whose files changed since it was counted,
//!   and every effort when it lagged; each count
//!   runs on the blocking pool (RS-7), in its turn (`events::turn_soon`). The answer path only sums what is
//!   kept.
//! - **The project cache** (ADR 0043; ticket 24): [`start`] reads the
//!   store's project cache whole, once; [`projects_seen`] takes in the
//!   projects of each shell view the reach folds (a whole snapshot, a
//!   `ProjectUpdated`, a `ProjectRemoved`: a Project T3 removed keeps its
//!   entry) and writes the index only when it changed, on the blocking pool;
//!   a failed write is logged once at warn per distinct line (EXE-5) and
//!   the daemon keeps serving what it holds. It acts only on the reach's
//!   views, never on a timer (RS-8), and never reads an effort's lines.
//!   [`t3_facts`] gives every compile the projects T3 shows live, then each
//!   cached one T3 does not (`agent_flow_compiler::project::known_projects`),
//!   so an effort keeps its Project's name while T3 is away, across a
//!   restart, and once T3 removed it. Each Project's image there is the one
//!   the index on disk names (what the daemon last wrote or read), never
//!   one still on its way to the index: the icon route answers from the
//!   index, so the model never names a hash the route cannot serve.
//! - **What moves T3's facts** (ticket 43): only what a reader reads. T3
//!   pushes on every tool call of every thread on the machine, agent-flow's
//!   or not, so the event stream and the watchdog tell a move by
//!   [`FactsRead`], never by the whole facts, looked up once for many
//!   efforts ([`FactsIndex`]). It reads the shell-wide facts
//!   (whether T3 answers and since when not, its version, the Projects, the
//!   OpenAI lane count, and when the reach's view began, which a thread
//!   never seen counts its missing time from) and, whole, each thread an
//!   effort names and each child of one (a helper, a lane not yet
//!   attached), with each named thread gone missing. The names are
//!   [`Named`]: what the daemon keeps of every effort's Records (main's
//!   threads, each Sub-session and helper attached now or before, each
//!   room's address), one 8-byte key a thread: read whole at [`start`],
//!   then for each effort an event-stream batch's Status Record, room
//!   Record or folder change names, before that batch compiles and
//!   publishes ([`rename`]; every effort on lost events). A Settled,
//!   Finished or Legacy effort's Records are read only once a page holds
//!   it ([`name_held`]; RS-8): until then a move of its threads moves
//!   nothing, and home reads them at its next read. A thread named since
//!   the facts were last told is read from the next time they are. A
//!   watchdog pass that finds in the Records other names than those kept
//!   (its read came after a line the names were read without) keeps the
//!   ones it read, and the facts are told again ([`named_by_pass`]; ticket
//!   60).
//! - [`answer`] serves `facts` as the reach reads T3, the project cache left
//!   out: its projects are the ones T3's shell holds (`T3Facts::projects`),
//!   which `open` stamps from. A verb that compiles puts the cache behind
//!   them itself (`agent_flow_store::live::live_model`). It serves every
//!   thread the reach sees, for one effort or for all. Filtering by an
//!   effort's held model would drop a thread whose Record landed before the
//!   recompile, and the verb would read it missing. The superset goes over
//!   the 0600 local socket only.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use agent_flow_compiler::compile::{Sources, fold_records};
use agent_flow_compiler::drill::{effort_openai_lanes, may_hold_lanes};
use agent_flow_compiler::fold_room::fold_room;
use agent_flow_compiler::ownership::{Agents, RecordSet, agents_of};
use agent_flow_compiler::project::known_projects;
use agent_flow_schema::routes::EventTopic;
use agent_flow_schema::socket::{ProjectFacts, SocketAnswer, T3Facts, ThreadFacts};
use agent_flow_schema::vocab::{EffortId, Line, ThreadId};
use agent_flow_store::instance::Instance;
use agent_flow_store::pr_fact::read_pr_fact;
use agent_flow_store::project_cache::{ProjectCache, read_project_cache, write_project_cache};
use agent_flow_store::settled::read_settled;
use agent_flow_store::sources::{self, FileTimes};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::broadcast::error::RecvError;

use crate::api::Refusal;
use crate::{Base, Daemon, StartError};

/// Part of the [`T3Facts`] told from another without being kept: the
/// SHA-256 of its JSON. What tells whether T3's facts moved (the event
/// stream, the watchdog) keeps these ([`FactsRead`]) in place of the facts
/// it last saw: a copy is a few
/// strings a thread, made whenever T3 pushed, in the middle of whatever
/// compile ran, where each held the page it landed on (RS-9, ticket 41).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactsDigest([u8; 32]);

impl FactsDigest {
    /// The digest of `value`'s JSON. T3's facts always write as JSON
    /// (lists, options and plain values, into a writer that never fails);
    /// were one not to, its digest would be of what was written until then.
    fn of<T: Serialize + ?Sized>(value: &T) -> Self {
        let mut digest = DigestWriter(Sha256::new());
        let _ = serde_json::to_writer(&mut digest, value);
        Self(digest.0.finalize().into())
    }
}

/// What the readers read of T3's facts (see the module doc), as two
/// digests, never the facts: what tells whether T3's facts moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactsRead {
    /// The shell-wide facts, their moment aside; the OpenAI lane count as
    /// the caller gives it.
    pub shell: FactsDigest,
    /// Each thread `named` reads, whole, and each named thread missing.
    pub threads: FactsDigest,
}

impl FactsRead {
    /// What the readers read of `facts`, of the threads `named` names.
    pub fn of(facts: &T3Facts, named: &Named) -> Self {
        FactsIndex::of(facts).read(named)
    }

    /// [`Self::of`] without the OpenAI lane count, which no compile output
    /// reads.
    pub fn uncounted(facts: &T3Facts, named: &Named) -> Self {
        FactsIndex::uncounted(facts).read(named)
    }
}

/// T3's facts, looked up by the threads an effort names: a read of many
/// efforts (home, the watchdog's look at each) digests the shell-wide facts
/// and hashes the shell's threads, which are thousands, once for all.
#[derive(Debug)]
pub struct FactsIndex<'a> {
    facts: &'a T3Facts,
    shell: FactsDigest,
    /// Where in `facts.threads` each named thread and each child of one
    /// is, by its key and its parent's.
    threads: HashMap<u64, Vec<usize>>,
}

impl<'a> FactsIndex<'a> {
    /// `facts`, as [`FactsRead::of`] reads them.
    pub fn of(facts: &'a T3Facts) -> Self {
        Self::counting(facts, facts.openai_lanes)
    }

    /// `facts`, as [`FactsRead::uncounted`] reads them.
    pub fn uncounted(facts: &'a T3Facts) -> Self {
        Self::counting(facts, 0)
    }

    /// `facts`, the OpenAI lane count read as `count`.
    fn counting(facts: &'a T3Facts, count: u32) -> Self {
        // Every field, by name: a new one is read until it is placed here.
        let T3Facts {
            at: _,
            answers,
            silent_since,
            began: view_start,
            t3_version,
            threads,
            missing: _,
            openai_lanes: _,
            projects,
        } = facts;
        // A never-seen thread's `since` (liveness's view start) reads both.
        let start = (view_start, threads.iter().map(|t| t.first_seen).min());
        let mut by_key: HashMap<u64, Vec<usize>> = HashMap::with_capacity(threads.len());
        for (at, thread) in threads.iter().enumerate() {
            by_key
                .entry(Named::key(&thread.thread))
                .or_default()
                .push(at);
            // A reader reads a named thread's children too (a helper, or a
            // lane before its `attach`).
            if let Some(parent) = &thread.parent {
                by_key.entry(Named::key(parent)).or_default().push(at);
            }
        }
        Self {
            facts,
            shell: FactsDigest::of(&(answers, silent_since, t3_version, count, projects, start)),
            threads: by_key,
        }
    }

    /// What the readers read of them, of the threads `named` names.
    pub fn read(&self, named: &Named) -> FactsRead {
        let threads: Vec<&ThreadFacts> = self.named_threads(named).collect();
        self.digest(named, &threads)
    }

    /// What an effort's compile reads of them, of the threads `named`, the
    /// effort's, names: each thread's state, never its work. A tool call
    /// moves only its item count, its steps and its last message, which the
    /// drill reads and no model shows.
    pub fn read_by_compile(&self, named: &Named) -> FactsRead {
        let states: Vec<_> = self.named_threads(named).map(state_of).collect();
        self.digest(named, &states)
    }

    /// The threads `named` names, and their children, in the shell's order.
    fn named_threads(&self, named: &Named) -> impl Iterator<Item = &'a ThreadFacts> {
        let at: BTreeSet<usize> = named
            .0
            .iter()
            .filter_map(|key| self.threads.get(key))
            .flatten()
            .copied()
            .collect();
        let threads = &self.facts.threads;
        at.into_iter().filter_map(|at| threads.get(at))
    }

    /// `threads`, as read of the shell, with the shell-wide facts and each
    /// named thread missing.
    fn digest<T: Serialize>(&self, named: &Named, threads: &T) -> FactsRead {
        let missing = self.facts.missing.iter();
        let gone: Vec<_> = missing.filter(|m| named.names(&m.thread)).collect();
        FactsRead {
            shell: self.shell,
            threads: FactsDigest::of(&(threads, gone)),
        }
    }
}

/// What a compile reads of a thread (`agent_flow_compiler::liveness`, and
/// its Project).
fn state_of(thread: &ThreadFacts) -> impl Serialize + '_ {
    // Every field, by name: a new one is read until it is placed here.
    let ThreadFacts {
        thread,
        parent,
        project,
        agent,
        run,
        run_since,
        first_seen: _, // the shell's earliest is a shell-wide fact
        archived,
        archived_since,
        failure,
        pending_runtime_request,
        pending_since,
        steps: _,
        item_count: _,
        item_count_since,
        last_reply: _,
        last_assistant_at: _,
        t3,
    } = thread;
    // A prompt T3 gave no time for has waited since the thread's last item.
    let undated = *pending_runtime_request && pending_since.is_none();
    let prompt = (
        pending_runtime_request,
        pending_since,
        undated.then_some(item_count_since),
    );
    let archived = (archived, archived_since);
    let ran = (run, run_since, failure);
    (thread, parent, project, agent, ran, archived, prompt, t3)
}

/// The threads the efforts' Records name, each by its key
/// ([`Named::key`]): what [`FactsRead`] reads.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Named(BTreeSet<u64>);

impl Named {
    /// The threads `sources`' Records name.
    pub fn of(sources: &Sources) -> Self {
        let set = fold_records(sources, None).set;
        let rooms = sources.rooms.iter().filter_map(|room| {
            let record = fold_room(room, &sources.effort, None).folded.record?;
            Some(record.address?.thread_id)
        });
        Self::in_records(&set, &agents_of(&set), rooms)
    }

    /// The threads an effort's folded Records name: each of main's threads,
    /// each Sub-session and helper attached now or before, and each room's,
    /// given as `rooms`.
    pub fn in_records(
        set: &RecordSet,
        agents: &Agents,
        rooms: impl IntoIterator<Item = ThreadId>,
    ) -> Self {
        let mains = set.main.mains.iter().filter_map(|m| m.address.as_ref());
        let attaches = agents
            .attached
            .iter()
            .map(|a| &a.attach)
            .chain(agents.past.iter().map(|p| &p.attachment.attach));
        let threads = mains
            .map(|address| &address.thread_id)
            .chain(attaches.filter_map(|a| a.thread.as_ref()))
            .map(Self::key);
        let rooms = rooms.into_iter().map(|thread| Self::key(&thread));
        Self(threads.chain(rooms).collect())
    }

    /// The threads' keys, in order, each once.
    pub fn keys(&self) -> impl Iterator<Item = u64> + '_ {
        self.0.iter().copied()
    }

    /// A thread's key: a hash of its id. Two ids sharing one only read a
    /// foreign thread's facts as named.
    fn key(thread: &ThreadId) -> u64 {
        let mut hasher = DefaultHasher::new();
        thread.as_str().hash(&mut hasher);
        hasher.finish()
    }

    /// Whether an effort names `thread`.
    fn names(&self, thread: &ThreadId) -> bool {
        self.0.contains(&Self::key(thread))
    }
}

/// The keys of the threads `effort`'s Records name; `None` when it has no
/// Records to read, or is not `opened` and put away (RS-8: a Settled or
/// Legacy effort is read only when it is opened). An effort of the efforts
/// directory reads its settled and PR facts first, as the OpenAI count
/// does, then its Records alone; an opened one that is not there is looked
/// for as a Legacy effort.
fn named_of(instance: &Instance, effort: &EffortId, opened: bool) -> Names {
    let sources = if listed_effort(instance, effort) {
        let live = may_hold_lanes(
            &read_settled(instance, effort),
            &read_pr_fact(instance, effort),
        );
        if !(live || opened) {
            return Names::Unread;
        }
        sources::read_records(instance, effort).ok()
    } else if opened {
        sources::find(instance, effort).and_then(Result::ok)
    } else {
        return Names::Unread;
    };
    sources.map_or(Names::Gone, |sources| {
        Names::Read(Named::of(&sources).keys().collect())
    })
}

/// One effort's names, as [`named_of`] read them.
enum Names {
    /// The keys of the threads its Records name.
    Read(Vec<u64>),
    /// It has no Records to read: its names are forgotten.
    Gone,
    /// Put away and not opened, so not read (RS-8): what is kept of it
    /// stays (a page opening it named it).
    Unread,
}

/// Feeds what is written to it to a SHA-256.
struct DigestWriter(Sha256);

impl std::io::Write for DigestWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the facts answer reads from beyond the reach.
#[derive(Debug, Default)]
pub struct Facts {
    /// Each live effort's running OpenAI lanes, by effort, with the stamps
    /// of its files when they were counted.
    openai: Mutex<BTreeMap<EffortId, Counted>>,
    /// The keys of the threads each effort's Records name, by effort.
    named: Mutex<BTreeMap<EffortId, Vec<u64>>>,
    /// The project cache, as held and as last written.
    projects: Mutex<Projects>,
}

/// The project cache in memory (see the module doc).
#[derive(Debug, Default)]
struct Projects {
    /// What the daemon holds now: the index read at start, and every view since.
    held: ProjectCache,
    /// What the index on disk holds, as far as the daemon wrote or read it.
    saved: ProjectCache,
    /// The last write failure logged, so a repeat is not logged again.
    logged: Option<String>,
}

impl Facts {
    fn projects(&self) -> MutexGuard<'_, Projects> {
        self.projects
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn openai(&self) -> MutexGuard<'_, BTreeMap<EffortId, Counted>> {
        self.openai
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn named(&self) -> MutexGuard<'_, BTreeMap<EffortId, Vec<u64>>> {
        self.named
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The Environment's running OpenAI lanes, across every live effort.
    fn openai_lanes(&self) -> u32 {
        self.openai()
            .values()
            .fold(0u32, |sum, counted| sum.saturating_add(counted.lanes))
    }
}

/// Builds the state before anything listens, the project cache read whole
/// (a missing or unreadable index is empty) and every effort's named
/// threads, so T3's first facts are read for them; an `Err` refuses the
/// start.
pub async fn start(base: &Base<'_>) -> Result<Facts, StartError> {
    let instance = base.instance.clone();
    let (cache, named) = tokio::task::spawn_blocking(move || {
        let named = read_only(name_all(&instance, &BTreeSet::new()).unwrap_or_default());
        // The Records' peak goes back to the system (RS-9).
        agent_flow_store::memory::release_freed();
        (read_project_cache(&instance), named)
    })
    .await
    .map_err(|_| StartError::new("facts", "the project cache was not read"))?;
    Ok(Facts {
        openai: Mutex::default(),
        named: Mutex::new(named),
        projects: Mutex::new(Projects {
            held: cache.clone(),
            saved: cache,
            logged: None,
        }),
    })
}

/// The reach's hook: T3's shell shows `live` projects now. The project
/// cache takes them in, and its index is written when what the daemon holds
/// differs from what it last wrote (see the module doc). `true` when that
/// write changed the images the index names: the facts a compile takes
/// ([`t3_facts`]) moved with it, so the caller tells the models
/// (`events::t3_changed`) after it.
pub async fn projects_seen(daemon: &Daemon, live: &[ProjectFacts]) -> bool {
    let unsaved = {
        let mut projects = daemon.facts.projects();
        projects.held.saw(live);
        (projects.held != projects.saved).then(|| projects.held.clone())
    };
    let Some(cache) = unsaved else {
        return false;
    };
    let instance = daemon.instance.clone();
    let written = {
        let cache = cache.clone();
        tokio::task::spawn_blocking(move || write_project_cache(&instance, &cache)).await
    };
    let failure = match written {
        Ok(Ok(())) => None,
        Ok(Err(err)) => Some(err.to_string()),
        Err(_) => Some("the write did not finish".to_owned()),
    };
    let mut projects = daemon.facts.projects();
    match failure {
        None => {
            let images_moved = projects.saved.images() != cache.images();
            projects.saved = cache;
            projects.logged = None;
            tracing::debug!(
                projects = projects.saved.projects.len(),
                "project cache written"
            );
            images_moved
        }
        Some(line) => {
            if projects.logged.as_deref() != Some(line.as_str()) {
                tracing::warn!(error = %line, "project cache not written");
                projects.logged = Some(line);
            }
            false
        }
    }
}

/// Keeps each live effort's OpenAI lane count (see the module doc).
pub async fn serve(daemon: Arc<Daemon>) {
    let mut changes = crate::events::changes(&daemon);
    count_all(&daemon).await;
    loop {
        match changes.recv().await {
            Ok(EventTopic::Effort { effort }) => count_one(&daemon, effort).await,
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => count_all(&daemon).await,
            Err(RecvError::Closed) => return,
        }
    }
}

/// Counts every effort again.
async fn count_all(daemon: &Arc<Daemon>) {
    let instance = daemon.instance.clone();
    let turn = crate::events::turn_soon(daemon).await;
    let counted = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        effort_ids(&instance).map(|ids| {
            ids.into_iter()
                .filter_map(|effort| count_effort(&instance, &effort).map(|n| (effort, n)))
                .collect::<BTreeMap<_, _>>()
        })
    })
    .await;
    match counted {
        Ok(Ok(counts)) => *daemon.facts.openai() = counts,
        Ok(Err(err)) => tracing::warn!(error = %err, "facts: the OpenAI lanes were not counted"),
        Err(_) => tracing::warn!("facts: the OpenAI lane count did not finish"),
    }
}

/// One effort's running OpenAI lanes, and the stamps of its files taken
/// before they were counted.
#[derive(Debug)]
struct Counted {
    times: Option<FileTimes>,
    lanes: u32,
}

/// Counts `effort` again, unless its files stand since it was counted (a
/// move of T3's facts names it too).
async fn count_one(daemon: &Arc<Daemon>, effort: EffortId) {
    let instance = daemon.instance.clone();
    let key = effort.clone();
    let times = daemon
        .facts
        .openai()
        .get(&effort)
        .and_then(|counted| counted.times.clone());
    let turn = crate::events::turn_soon(daemon).await;
    let counted = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        if times.is_some() && times == sources::effort_times(&instance, &effort).ok() {
            return None;
        }
        Some(count_effort(&instance, &effort))
    })
    .await;
    match counted {
        Ok(None) => {}
        Ok(Some(count)) => {
            let mut kept = daemon.facts.openai();
            match count {
                Some(n) => kept.insert(key, n),
                None => kept.remove(&key),
            };
        }
        Err(_) => tracing::warn!("facts: the OpenAI lane count did not finish"),
    }
}

/// The event stream's batch changed what names `efforts`' threads (a
/// Status Record, a room's Record, an effort's folder): their names are
/// read again before the batch compiles and publishes, so the facts read
/// from then on read a thread named now. Every listed effort's, when
/// `efforts` is `None` (lost events); a Legacy effort's names stay then.
/// A Settled, Finished or Legacy effort is read only while a page holds it
/// (RS-8).
pub async fn rename(daemon: &Arc<Daemon>, efforts: Option<BTreeSet<EffortId>>) {
    let opened = crate::events::held_efforts(daemon);
    read_names(daemon, efforts, opened).await;
}

/// A page is about to hold `effort`'s model: its threads are named from
/// now on, read once when no names of it are kept (a Settled, Finished or
/// Legacy effort, which only an open reads; RS-8).
pub async fn name_held(daemon: &Arc<Daemon>, effort: &EffortId) {
    if daemon.facts.named().contains_key(effort) {
        return;
    }
    let one = BTreeSet::from([effort.clone()]);
    read_names(daemon, Some(one.clone()), one).await;
}

/// A watchdog pass read `effort`'s Records, which name `named`: kept when
/// they are not the names kept. `true` then: T3 may have shown a thread of
/// them while no effort was known to name it, which told nobody, so the
/// caller tells the facts again (`events::t3_changed`). Names a batch read
/// from a later line meanwhile come back with the pass that batch asks for,
/// which waits for this one.
pub fn named_by_pass(daemon: &Daemon, effort: &EffortId, named: &Named) -> bool {
    let keys: Vec<u64> = named.keys().collect();
    let mut kept = daemon.facts.named();
    if kept.get(effort) == Some(&keys) {
        return false;
    }
    kept.insert(effort.clone(), keys);
    true
}

/// Reads the names of `efforts` (every listed effort's when `None`), those
/// of `opened` even when put away, and keeps them.
async fn read_names(
    daemon: &Arc<Daemon>,
    efforts: Option<BTreeSet<EffortId>>,
    opened: BTreeSet<EffortId>,
) {
    let instance = daemon.instance.clone();
    let read = tokio::task::spawn_blocking(move || {
        let read = match efforts {
            None => name_all(&instance, &opened).map(Renamed::All),
            Some(efforts) => Ok(Renamed::Some(
                efforts
                    .into_iter()
                    .map(|effort| {
                        let named = named_of(&instance, &effort, opened.contains(&effort));
                        (effort, named)
                    })
                    .collect(),
            )),
        };
        // The Records' peak goes back to the system (RS-9).
        agent_flow_store::memory::release_freed();
        read
    })
    .await;
    let mut kept = daemon.facts.named();
    match read {
        Ok(Ok(Renamed::All(listed))) => {
            // An effort not listed (a Legacy one a page opened) keeps its
            // names, and so does one not read.
            let instance = &daemon.instance;
            let unread: BTreeSet<&EffortId> = listed
                .iter()
                .filter(|(_, names)| matches!(names, Names::Unread))
                .map(|(effort, _)| effort)
                .collect();
            kept.retain(|effort, _| !listed_effort(instance, effort) || unread.contains(effort));
            drop(unread);
            kept.extend(read_only(listed));
        }
        Ok(Ok(Renamed::Some(read))) => {
            for (effort, names) in read {
                match names {
                    Names::Read(keys) => {
                        kept.insert(effort, keys);
                    }
                    Names::Gone => {
                        kept.remove(&effort);
                    }
                    Names::Unread => {}
                }
            }
        }
        Ok(Err(err)) => tracing::warn!(error = %err, "facts: the efforts' threads were not named"),
        Err(_) => tracing::warn!("facts: naming the efforts' threads did not finish"),
    }
}

/// What [`read_names`] read.
enum Renamed {
    /// Every listed effort's names.
    All(Vec<(EffortId, Names)>),
    /// These efforts' names.
    Some(Vec<(EffortId, Names)>),
}

/// Whether `effort` has a folder in the efforts directory.
fn listed_effort(instance: &Instance, effort: &EffortId) -> bool {
    instance
        .effort_dir(effort.as_str())
        .is_ok_and(|dir| dir.is_dir())
}

/// The threads the efforts name: `effort`'s, or every effort's.
pub fn named(daemon: &Daemon, effort: Option<&EffortId>) -> Named {
    let kept = daemon.facts.named();
    let keys = match effort {
        Some(effort) => kept.get(effort).into_iter().flatten().copied().collect(),
        None => kept.values().flatten().copied().collect(),
    };
    Named(keys)
}

/// Every listed effort's names; a put-away one's only when it is in
/// `opened`.
fn name_all(
    instance: &Instance,
    opened: &BTreeSet<EffortId>,
) -> std::io::Result<Vec<(EffortId, Names)>> {
    Ok(effort_ids(instance)?
        .into_iter()
        .map(|effort| {
            let names = named_of(instance, &effort, opened.contains(&effort));
            (effort, names)
        })
        .collect())
}

/// What is read of `names`, by effort: none of what was not read.
fn read_only(names: Vec<(EffortId, Names)>) -> BTreeMap<EffortId, Vec<u64>> {
    names
        .into_iter()
        .filter_map(|(effort, names)| match names {
            Names::Read(keys) => Some((effort, keys)),
            Names::Gone | Names::Unread => None,
        })
        .collect()
}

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

/// One effort's running OpenAI lanes; `None` when its Records cannot be
/// read. Its settled and PR facts are read first: a settled or Finished
/// effort's Records are never read. A live one's Status Records only (no
/// room, ask log or secret), main's and each Orch's, since an Orch attaches
/// its own lanes.
fn count_effort(instance: &Instance, effort: &EffortId) -> Option<Counted> {
    let times = sources::effort_times(instance, effort).ok();
    let settled = read_settled(instance, effort);
    if !may_hold_lanes(&settled, &read_pr_fact(instance, effort)) {
        return Some(Counted { times, lanes: 0 });
    }
    let (main, orchs) = sources::read_status_records(instance, effort).ok()?;
    let lanes = effort_openai_lanes(effort, &main, &orchs, &settled);
    Some(Counted { times, lanes })
}

/// The latest T3 facts, at the daemon's clock: every thread the reach sees,
/// with the Environment's running OpenAI lanes, and the projects T3 shows
/// with each cached one it does not behind them. The one in-process read of
/// them, for a compile, the drill and `check`.
pub fn t3_facts(daemon: &Daemon) -> T3Facts {
    let facts = reach_facts(daemon);
    let (cached, saved) = {
        let projects = daemon.facts.projects();
        (projects.held.facts(), projects.saved.images())
    };
    // A Project's image is the one the index on disk names, which is what
    // the icon route answers from: a hash whose index write is in flight
    // or failed is never named, so the route never refuses one the model
    // carries. Titles and explicit icons are the held ones.
    let servable = |projects: Vec<ProjectFacts>| -> Vec<ProjectFacts> {
        projects
            .into_iter()
            .map(|project| ProjectFacts {
                image: saved.get(&project.id).cloned(),
                ..project
            })
            .collect()
    };
    T3Facts {
        projects: known_projects(&servable(facts.projects), &servable(cached)),
        ..facts
    }
}

/// The latest T3 facts as the reach reads T3, at the daemon's clock, with
/// the OpenAI lane count and the T3 version: [`t3_facts`] without the
/// project cache, what [`answer`] serves.
fn reach_facts(daemon: &Daemon) -> T3Facts {
    let facts = daemon.reach.facts(daemon.deadlines.now());
    T3Facts {
        openai_lanes: daemon.facts.openai_lanes(),
        t3_version: facts.answers.then(|| t3_version(daemon)).flatten(),
        ..facts
    }
}

/// The T3 server's version, as the reach last read it from T3's
/// Environment descriptor (`serverVersion`); none until one is read, or
/// when it is not a line.
fn t3_version(daemon: &Daemon) -> Option<Line> {
    daemon
        .reach
        .environment()
        .and_then(|environment| environment.server_version)
        .and_then(|version| Line::try_from(version.trim()).ok())
}

/// The local socket's `facts`: every thread the reach sees, whatever the
/// effort asked, and the projects T3's shell holds, the project cache left
/// out (`SocketAnswer::Facts`; see the module doc).
pub async fn answer(
    daemon: &Arc<Daemon>,
    effort: Option<&EffortId>,
) -> Result<SocketAnswer, Refusal> {
    let _ = effort;
    Ok(SocketAnswer::Facts {
        facts: reach_facts(daemon),
    })
}
