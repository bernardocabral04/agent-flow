//! The T3 reach's user (ADR 0030; RCH-6): the daemon's one `T3Client`, its
//! token, its reconnect backoff (armed through [`crate::deadlines`]) and the
//! latest T3 facts it pushed.
//!
//! - **Connect.** [`serve`] takes the token (`t3::auth`, at the Instance's
//!   `t3_token`, issued when there is none or it is due), opens the socket
//!   at the Instance's `t3_address`, and subscribes to the shell. Each shell
//!   update becomes the latest [`T3Facts`], stamped on the daemon's clock.
//!   The facts carry each thread's T3 project and the shell's projects
//!   whole, as the client keeps them (RCH-10, ADR 0043): a reconnect's whole
//!   snapshot replaces them, and T3's pushes change or drop the ones they
//!   name. While T3 does not answer the facts keep the last ones seen.
//!   Each view's projects go to the daemon's project cache
//!   ([`crate::facts::projects_seen`], ticket 24), which keeps them past a
//!   restart and past T3 removing one.
//! - **A Project's icon** (ticket 25; ADR 0043; RS-8, PSH-3, EXE-5). The
//!   reach asks T3 for the icon of every Project a view refreshed
//!   (`ShellView::refreshed`: each of a whole snapshot, each
//!   `project.updated`'s) that has no explicit icon; it never reads an
//!   effort's lines, so a Settled effort's Project is asked for because it
//!   is on the shell. One icon task ([`icons`]) asks one Project at a time
//!   (`T3Client::project_icon`), and GETs the bytes through the one
//!   `Outbound` client, with no token, only when the cache holds no bytes
//!   of that hash, writing them to the project cache as they come (at most
//!   ADR 0012's 25 MB). The image each Project has is the reach's map,
//!   read from the cache's index at start so a restart keeps it; a Project
//!   T3 removed keeps its image. A failure is logged once at warn per
//!   Project and line. When T3 gave no answer or refused, it leaves the
//!   Project's image as it was; once T3 answered with an icon the Board
//!   cannot read, or whose bytes cannot be held (an error status, a GET
//!   past the timeout, a failed check), it drops the image, so the
//!   Project's monogram is drawn, never an image T3 moved on from
//!   (ticket 33). It acts on T3's views alone, never on a timer.
//!
//!   The project cache's index has one writer, [`follow`], which hands
//!   every view's projects to `crate::facts::projects_seen` with the image
//!   of each: when the icon task changed an image, it wakes `follow`
//!   ([`Reach`]'s `images_changed`), which writes them in turn with the
//!   views. After each write `follow` asks the icon task to prune: the icon
//!   task alone adopts a hash and removes one, one step after the other, so
//!   bytes a Project names again (a switch back, two Projects sharing an
//!   icon) are never removed under it ([`prune`]). At start, what a crash
//!   left in the icons' folder is swept (`project_cache::sweep_icons`).
//!   Both remove bytes only on a strict read of the index
//!   (`project_cache::named_icons`): when it cannot be read, nothing goes,
//!   and the failure is logged once at warn.
//!   The reach keeps when it first saw a thread archived (`archived_since`)
//!   and when it first saw one it had shown go (`missing`): Main down's
//!   `since` is that moment, so its alarm never fires early. It keeps when
//!   its view began, its first fold in this daemon's run, across
//!   reconnects (`began`): a main the shell never showed is missing since
//!   then, never since the current pass (ticket 49).
//! - **The Machine kind** (ticket 27; ADR 0050; RCH-10, RS-8). On each
//!   connection the reach also opens the Machine kind's read
//!   (`T3Client::subscribe_server_config`), and `follow` takes each kind T3
//!   resolves: at the connect, then on each Settings change T3 pushes,
//!   never on a timer. A kind that differs from the one the index holds is
//!   written to the project cache's index
//!   (`project_cache::write_machine_kind`), by `follow` too, so the index
//!   keeps one writer; a failed write is logged once at warn per distinct
//!   line (EXE-5), the kind is still served, and it is written again the
//!   next time T3 resolves a kind (each connect does), the same one
//!   included.
//!   The kind held is the index's at start, so it holds while T3 is
//!   unreachable and across a restart; with none ever seen,
//!   [`Reach::machine_kind`] is `server`. `hello` serves it; `T3Facts` does
//!   not carry it (no verb needs it). Should T3 end that stream alone, the
//!   kind held stays until the next connection reads it again.
//! - **T3's scratch Project** (ticket 39; ADR 0043's 2026-12-17
//!   amendment). The same stream names T3's scratch root, and each project
//!   the facts carry is marked `scratch` when its workspace root resolves
//!   to it (`agent_flow_t3::is_scratch`, T3's own rule); with no scratch
//!   root (an older T3), none is. Until T3's config is first read in this
//!   daemon's run, the marks are the project cache's, so a restart never
//!   writes them away while the shell comes first. A changed root moves the
//!   facts, and the project cache takes the new marks.
//! - **Drop and reconnect.** When the socket drops, or the token cannot be
//!   issued, or T3 does not answer, the reach is not answering (Main down
//!   reads it) and the deadline [`RECONNECT_DEADLINE`] is armed at the T3
//!   reconnect backoff (1 s, doubling, capped at 30 s; `t3::backoff`). When
//!   it fires, the reach connects again and resyncs the whole shell from a
//!   new subscription. A connection that answers resets the backoff.
//! - **Token renewal.** When T3 set the token a life, the deadline
//!   [`RENEWAL_DEADLINE`] renews it at half that life. A failed renewal is
//!   logged once and armed again on the T3 backoff (the token still holds
//!   until it expires); a renewal that succeeds resets that backoff.
//! - **The Environment descriptor.** On each connection, once it holds
//!   its token and before the socket opens, the reach reads T3's
//!   Environment descriptor (`t3::environment`, unauthenticated). Each
//!   thread's "Open in T3" link is
//!   `http://<T3 host:port>/<environmentId>/<threadId>`. When T3 gives the
//!   GET no answer at all (refused, reset, timed out), T3 is not answering:
//!   that attempt fails and backs off like any other. When T3 answers but
//!   not with a readable descriptor (a 404, say), the failure is logged once
//!   (EXE-5), the attempt goes on, and the links keep the last Environment
//!   the reach read (an Environment's id does not change); until one is
//!   read, every link is `None`. The next connection reads it again. A
//!   `wss://` address gets no descriptor, so no links (`t3` has no TLS
//!   client for it).
//!   [`Reach::environment`] hands the descriptor out (ticket 65 reads
//!   `serverVersion` there).
//! - **Logs.** A failure is logged once at warn (EXE-5), and again only when
//!   its line changes; no line holds the token (RCH-5).

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use agent_flow_schema::model::IconHash;
use agent_flow_schema::socket::{
    MissingThread, ProjectFacts, ProjectImage, StepFacts, T3Facts, ThreadFacts,
};
use agent_flow_schema::vocab::{AbsPath, EpochMs, MachineKind, ProjectId, ThreadId};
use agent_flow_store::instance::Instance;
use agent_flow_store::project_cache::{self, IconWrite, read_project_cache};
use agent_flow_t3::environment::{self, Environment, Origin};
use agent_flow_t3::{
    Project, ProjectIconUrl, ServerConfig, ServerConfigSubscription, ShellSubscription, ShellView,
    T3Client, T3Error, ThreadState, auth, is_scratch,
};
use tokio::sync::Notify;

use crate::{Base, Daemon, StartError};

/// The deadline that reconnects after a drop, at the T3 reconnect backoff.
pub const RECONNECT_DEADLINE: &str = "t3-reconnect";

/// The deadline that renews the token, at half its life.
pub const RENEWAL_DEADLINE: &str = "t3-token-renewal";

/// The T3 client and the latest facts.
#[derive(Debug)]
pub struct Reach {
    /// The T3 address, or why there is none.
    address: Result<String, String>,
    /// The token file (RCH-5).
    token_file: PathBuf,
    /// The open connection, while there is one.
    client: Mutex<Option<T3Client>>,
    /// What the reach knows now.
    state: Mutex<Known>,
    /// Reconnect attempts since the last connection that answered.
    attempt: AtomicU32,
    /// Woken by the reconnect deadline.
    reconnect: Notify,
    /// Renewal attempts since the token was last issued.
    renewal_attempt: AtomicU32,
    /// The last renewal failure logged, so a repeat is not logged again.
    renewal_logged: Mutex<Option<String>>,
    /// The last descriptor failure logged, so a repeat is not logged again.
    descriptor_logged: Mutex<Option<String>>,
    /// The Projects whose icon the icon task is to ask T3 for, by id, with
    /// their workspace roots.
    icons_wanted: Mutex<BTreeMap<ProjectId, AbsPath>>,
    /// Wakes the icon task.
    icons_wake: Notify,
    /// Wakes `follow`: the icon task changed an image.
    images_changed: Notify,
    /// `follow` wrote the index: the icon task is to prune retired bytes.
    prune_wanted: AtomicBool,
    /// The last prune failure logged, so a repeat is not logged again.
    prune_logged: Mutex<Option<String>>,
    /// The last icon failure logged per Project, so a repeat is not logged
    /// again.
    icon_logged: Mutex<BTreeMap<ProjectId, String>>,
    /// The last Machine kind write failure logged, so a repeat is not
    /// logged again.
    machine_logged: Mutex<Option<String>>,
    /// The Machine kind the index on disk holds, as far as the daemon read
    /// or wrote it: apart from the kind held, so a kind whose write failed
    /// is written again the next time T3 resolves it.
    machine_saved: Mutex<Option<MachineKind>>,
}

/// What the reach knows now.
#[derive(Debug, Default)]
struct Known {
    /// When T3 last answered.
    heard: Option<EpochMs>,
    /// Since when it has not answered; `None` while it answers.
    silent_since: Option<EpochMs>,
    /// When the view began: the first fold of T3's shell in this daemon's
    /// run, kept across reconnects; `None` until one.
    began: Option<EpochMs>,
    /// Whether a connection answers now.
    answers: bool,
    /// Every thread the shell shows, by id.
    threads: BTreeMap<ThreadId, ThreadFacts>,
    /// Each thread the shell showed and no longer does, since the reach
    /// first saw it gone; a thread shown again leaves it.
    missing: BTreeMap<ThreadId, EpochMs>,
    /// Every project the shell holds, whole, as the last view showed them.
    projects: Vec<Project>,
    /// T3's Environment, as its descriptor last read.
    environment: Option<Environment>,
    /// The last failure line logged, so a repeat is not logged again.
    logged: Option<String>,
    /// The image the daemon holds for each Project, by id: the project
    /// cache's at start, then the icon task's.
    images: BTreeMap<ProjectId, ProjectImage>,
    /// Hashes the icon task replaced, whose bytes go once the index no
    /// longer names them.
    retired: Vec<IconHash>,
    /// The Machine kind of T3's machine, as T3 last resolved it: the
    /// project cache's at start, then each one `follow` took.
    machine: Option<MachineKind>,
    /// T3's scratch root, as far as this run read it.
    scratch_root: ScratchRoot,
    /// The Projects the project cache marks scratch: the marks until T3's
    /// config is first read.
    scratch_cached: BTreeSet<ProjectId>,
}

/// T3's scratch root as the reach knows it in this daemon's run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum ScratchRoot {
    /// T3's config not read yet: the project cache's marks hold.
    #[default]
    Unread,
    /// As T3's config last named it; none for a T3 that names none.
    Read(Option<AbsPath>),
}

impl Known {
    /// `project` as the facts carry it: its id, title and explicit icon, as
    /// T3 shows it, and whether it is T3's scratch one; the image is the
    /// project cache's (`facts::t3_facts`).
    fn project_facts(&self, project: &Project) -> ProjectFacts {
        let scratch = match &self.scratch_root {
            ScratchRoot::Read(root) => is_scratch(root.as_ref(), project),
            ScratchRoot::Unread => self.scratch_cached.contains(&project.id),
        };
        ProjectFacts {
            id: project.id.clone(),
            title: project.title.clone(),
            icon: project.icon.clone(),
            image: None,
            scratch,
        }
    }
}

impl Reach {
    /// The open client, while the reach answers: what the Send, ask, ring and
    /// operate pipelines dispatch through.
    pub fn client(&self) -> Option<T3Client> {
        lock(&self.client)
            .as_ref()
            .filter(|client| !client.is_closed())
            .cloned()
    }

    /// T3's Environment, as its descriptor last read; `None` until one is.
    pub fn environment(&self) -> Option<Environment> {
        lock(&self.state).environment.clone()
    }

    /// Whether T3 answers the reach now.
    pub fn answers(&self) -> bool {
        lock(&self.state).answers
    }

    /// The Machine kind of T3's machine, as T3 last resolved it; `server`
    /// when the daemon never saw one (ADR 0050).
    pub fn machine_kind(&self) -> MachineKind {
        lock(&self.state).machine.unwrap_or(MachineKind::Server)
    }

    /// The latest T3 facts at `now`, every thread the shell shows. The
    /// OpenAI lane count is the caller's to fill (ticket 52); the T3 version
    /// is not known yet.
    pub fn facts(&self, now: EpochMs) -> T3Facts {
        let known = lock(&self.state);
        T3Facts {
            at: if known.answers {
                now
            } else {
                known.heard.unwrap_or(now)
            },
            answers: known.answers,
            silent_since: if known.answers {
                None
            } else {
                Some(known.silent_since.unwrap_or(now))
            },
            began: known.began,
            t3_version: None,
            threads: known.threads.values().cloned().collect(),
            missing: known
                .missing
                .iter()
                .map(|(thread, since)| MissingThread {
                    thread: thread.clone(),
                    since: *since,
                })
                .collect(),
            openai_lanes: 0,
            projects: known
                .projects
                .iter()
                .map(|project| known.project_facts(project))
                .collect(),
        }
    }
}

/// Builds the state before anything listens; an `Err` refuses the start.
/// A missing T3 address does not: the reach then never answers.
pub async fn start(base: &Base<'_>) -> Result<Reach, StartError> {
    let instance = base.instance;
    let (images, machine, scratch_cached) = {
        let instance = instance.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(err) = project_cache::sweep_icons(&instance) {
                tracing::warn!(error = %err, "the project icons were not swept");
            }
            let cache = read_project_cache(&instance);
            (
                cache.images(),
                project_cache::read_machine_kind(&instance),
                cache.scratch().into_iter().collect(),
            )
        })
        .await
        .map_err(|_| StartError::new("reach", "the project cache was not read"))?
    };
    Ok(Reach {
        address: instance
            .t3_address()
            .map(str::to_owned)
            .map_err(|err| err.to_string()),
        token_file: instance.t3_token(),
        client: Mutex::new(None),
        state: Mutex::new(Known {
            silent_since: Some(base.deadlines.now()),
            images,
            machine,
            scratch_cached,
            ..Known::default()
        }),
        attempt: AtomicU32::new(0),
        reconnect: Notify::new(),
        renewal_attempt: AtomicU32::new(0),
        renewal_logged: Mutex::new(None),
        descriptor_logged: Mutex::new(None),
        icons_wanted: Mutex::new(BTreeMap::new()),
        icons_wake: Notify::new(),
        images_changed: Notify::new(),
        prune_wanted: AtomicBool::new(false),
        prune_logged: Mutex::new(None),
        icon_logged: Mutex::new(BTreeMap::new()),
        machine_logged: Mutex::new(None),
        machine_saved: Mutex::new(machine),
    })
}

/// Connects, follows the shell until the socket drops, and reconnects on the
/// backoff, for as long as the daemon runs.
pub async fn serve(daemon: Arc<Daemon>) {
    tokio::spawn(icons(Arc::clone(&daemon)));
    let reach = &daemon.reach;
    let address = match &reach.address {
        Ok(address) => address.clone(),
        Err(line) => {
            silent(&daemon, &format!("no T3 address: {line}"));
            return;
        }
    };
    loop {
        match connect(&daemon, &address).await {
            Ok((client, shell, machine)) => {
                *lock(&reach.client) = Some(client);
                follow(&daemon, shell, Some(machine)).await;
                *lock(&reach.client) = None;
                silent(&daemon, &T3Error::Closed.to_string());
            }
            Err(err) => {
                if matches!(err, T3Error::TokenRefused { .. }) {
                    auth::forget(&reach.token_file).await;
                }
                silent(&daemon, &err.to_string());
            }
        }
        let attempt = reach.attempt.fetch_add(1, Ordering::SeqCst);
        let wait = agent_flow_t3::backoff(attempt);
        daemon
            .deadlines
            .arm_after(RECONNECT_DEADLINE, wait, |daemon: Arc<Daemon>| async move {
                daemon.reach.reconnect.notify_one();
            });
        tracing::debug!(after_ms = wait.as_millis(), attempt, "t3 reconnect armed");
        reach.reconnect.notified().await;
    }
}

/// The token, the Environment descriptor, the socket, the shell
/// subscription and the server config's.
async fn connect(
    daemon: &Arc<Daemon>,
    address: &str,
) -> Result<(T3Client, ShellSubscription, ServerConfigSubscription), T3Error> {
    let reach = &daemon.reach;
    let token = auth::current(&reach.token_file, daemon.deadlines.now()).await?;
    if let Some(at) = token.renew_at() {
        arm_renewal(daemon, at);
    }
    describe(daemon, address).await?;
    let client = T3Client::connect(address, &token).await?;
    let shell = client.subscribe_shell().await?;
    let machine = client.subscribe_server_config().await?;
    Ok((client, shell, machine))
}

/// Reads T3's Environment descriptor. No answer at all is T3 not answering:
/// the attempt fails there. Any other failure keeps the last Environment
/// read, is logged once per distinct line (EXE-5), and the attempt goes on.
async fn describe(daemon: &Arc<Daemon>, address: &str) -> Result<(), T3Error> {
    let reach = &daemon.reach;
    let Some(origin) = Origin::of(address) else {
        not_described(
            reach,
            "no descriptor for a T3 address that is not ws://".to_owned(),
        );
        return Ok(());
    };
    match environment::fetch(&origin).await {
        Ok(read) => {
            *lock(&reach.descriptor_logged) = None;
            tracing::debug!(environment = %read.id, "t3 environment");
            lock(&reach.state).environment = Some(read);
        }
        Err(err @ T3Error::Unreachable { .. }) => return Err(err),
        Err(err) => not_described(reach, err.to_string()),
    }
    Ok(())
}

/// Logs a descriptor not read, once per distinct line (EXE-5).
fn not_described(reach: &Reach, line: String) {
    if first_time(&mut lock(&reach.descriptor_logged), &line) {
        tracing::warn!(error = %line, "t3 environment not read");
    }
}

/// Whether `line` differs from the last one `logged` holds (EXE-5: a
/// failure is logged once, and again only when its line changes); it then
/// holds `line`.
fn first_time(logged: &mut Option<String>, line: &str) -> bool {
    if logged.as_deref() == Some(line) {
        return false;
    }
    *logged = Some(line.to_owned());
    true
}

/// Applies every shell update until the subscription ends, and writes the
/// project cache: each view's projects, each image the icon task changed,
/// and each Machine kind T3 resolved, one after the other (the index's one
/// writer).
async fn follow(
    daemon: &Arc<Daemon>,
    mut shell: ShellSubscription,
    mut machine: Option<ServerConfigSubscription>,
) {
    let reach = &daemon.reach;
    let mut announced = false;
    loop {
        let view = tokio::select! {
            view = shell.next() => match view {
                Some(view) => view,
                None => return,
            },
            () = reach.images_changed.notified() => {
                images_seen(daemon).await;
                continue;
            }
            config = next_config(&mut machine) => {
                match config {
                    Some(config) => {
                        machine_seen(daemon, config.machine_kind).await;
                        scratch_seen(daemon, &config).await;
                    }
                    // T3 ended the stream alone: the kind held stays.
                    None => machine = None,
                }
                continue;
            }
        };
        let now = daemon.deadlines.now();
        let (threads, projects) = {
            let mut known = lock(&reach.state);
            fold(&mut known, &view, now);
            known.began.get_or_insert(now);
            known.heard = Some(now);
            known.silent_since = None;
            known.answers = true;
            known.logged = None;
            want_icons(reach, &mut known, &view);
            (known.threads.len(), cached_projects(&known))
        };
        tracing::debug!(threads, synchronized = view.synchronized, "t3 facts");
        crate::events::t3_changed(daemon);
        // A write that changed the images the index names (one that failed
        // before) moved the facts again: the models follow it too.
        if crate::facts::projects_seen(daemon, &projects).await {
            crate::events::t3_changed(daemon);
        }
        want_prune(reach);
        if view.synchronized && !announced {
            announced = true;
            reach.attempt.store(0, Ordering::SeqCst);
            // The frame that brought the whole shell is megabytes, and the
            // reach is done with it: it goes back to the system (RS-9), on
            // each connection, whether or not a compile follows.
            agent_flow_store::memory::release_freed();
            tracing::info!(threads, "t3 reach answers");
        }
    }
}

/// The next config T3 resolved, or `None` once its stream ended; with no
/// stream, it never comes.
async fn next_config(machine: &mut Option<ServerConfigSubscription>) -> Option<ServerConfig> {
    match machine {
        Some(machine) => machine.next().await,
        None => std::future::pending().await,
    }
}

/// T3 resolved `kind`: held, and written to the index when the index does
/// not hold it. A failed write is logged once per distinct line (EXE-5);
/// the kind is still served, and written the next time T3 resolves one (at
/// the next connect at the latest), the same kind included.
async fn machine_seen(daemon: &Arc<Daemon>, kind: MachineKind) {
    let before = lock(&daemon.reach.state).machine.replace(kind);
    if before != Some(kind) {
        tracing::debug!(machine_kind = %kind, "t3 machine kind");
    }
    if *lock(&daemon.reach.machine_saved) == Some(kind) {
        return;
    }
    let written = blocking(daemon, move |instance| {
        project_cache::write_machine_kind(instance, kind).map_err(|err| err.to_string())
    })
    .await
    .and_then(|written| written);
    let mut logged = lock(&daemon.reach.machine_logged);
    match written {
        Ok(()) => {
            *lock(&daemon.reach.machine_saved) = Some(kind);
            *logged = None;
        }
        Err(line) => {
            if first_time(&mut logged, &line) {
                tracing::warn!(error = %line, "the machine kind was not kept");
            }
        }
    }
}

/// T3 named its scratch root in `config`: held, and when it changed, the
/// facts move and the project cache takes the new marks.
async fn scratch_seen(daemon: &Arc<Daemon>, config: &ServerConfig) {
    let projects = {
        let mut known = lock(&daemon.reach.state);
        let read = ScratchRoot::Read(config.scratch_root.clone());
        if known.scratch_root == read {
            return;
        }
        known.scratch_root = read;
        cached_projects(&known)
    };
    tracing::debug!(scratch_root = ?config.scratch_root, "t3 scratch root");
    crate::events::t3_changed(daemon);
    if crate::facts::projects_seen(daemon, &projects).await {
        crate::events::t3_changed(daemon);
    }
}

/// The projects T3's shell shows, each with the image the daemon holds for
/// it: what the project cache takes in.
fn cached_projects(known: &Known) -> Vec<ProjectFacts> {
    known
        .projects
        .iter()
        .map(|project| ProjectFacts {
            image: known.images.get(&project.id).cloned(),
            ..known.project_facts(project)
        })
        .collect()
}

/// Asks the icon task for the icon of each Project `view` refreshed that
/// has no explicit icon. One that has an explicit icon now drops its image:
/// T3 draws the explicit one.
fn want_icons(reach: &Reach, known: &mut Known, view: &ShellView) {
    let mut wanted = lock(&reach.icons_wanted);
    for id in &view.refreshed {
        let Some(project) = known.projects.iter().find(|p| &p.id == id) else {
            continue;
        };
        if project.icon.is_some() {
            if let Some(image) = known.images.remove(id) {
                known.retired.push(image.hash);
            }
            continue;
        }
        wanted.insert(id.clone(), project.workspace_root.clone());
    }
    if !wanted.is_empty() {
        reach.icons_wake.notify_one();
    }
}

/// The icon task changed an image: the project cache takes the projects
/// with their images, the models follow, and the retired bytes go.
async fn images_seen(daemon: &Arc<Daemon>) {
    let projects = cached_projects(&lock(&daemon.reach.state));
    crate::facts::projects_seen(daemon, &projects).await;
    crate::events::t3_changed(daemon);
    want_prune(&daemon.reach);
}

/// The index was written: the icon task prunes, when it has some retired.
fn want_prune(reach: &Reach) {
    if !lock(&reach.state).retired.is_empty() {
        reach.prune_wanted.store(true, Ordering::SeqCst);
        reach.icons_wake.notify_one();
    }
}

/// Removes the bytes of each retired hash that no Project names any more,
/// in the reach's map or in the index on disk. A hash the index still
/// names (its write failed) stays retired, for the next write. Run by the
/// icon task alone, between two Projects, so no hash is adopted meanwhile.
async fn prune(daemon: &Arc<Daemon>) {
    let retired: Vec<IconHash> = {
        let mut known = lock(&daemon.reach.state);
        let retired = std::mem::take(&mut known.retired);
        retired
            .into_iter()
            .filter(|hash| !known.images.values().any(|image| &image.hash == hash))
            .collect()
    };
    if retired.is_empty() {
        return;
    }
    let pruned = blocking(daemon, move |instance| {
        // A failed read of the index removes nothing: every hash stays.
        let unnamed = match project_cache::unnamed_icons(instance, &retired) {
            Ok(unnamed) => unnamed,
            Err(err) => return (retired, Some(err)),
        };
        let failed = unnamed
            .iter()
            .map(|hash| project_cache::remove_icon(instance, hash))
            .find_map(Result::err);
        let kept: Vec<IconHash> = retired
            .into_iter()
            .filter(|hash| !unnamed.contains(hash))
            .collect();
        (kept, failed)
    })
    .await;
    let failure = match pruned {
        Ok((kept, failed)) => {
            lock(&daemon.reach.state).retired.extend(kept);
            failed.map(|err| err.to_string())
        }
        Err(line) => Some(line),
    };
    let mut logged = lock(&daemon.reach.prune_logged);
    match failure {
        Some(line) => {
            if first_time(&mut logged, &line) {
                tracing::warn!(error = %line, "an old project icon was not removed");
            }
        }
        None => *logged = None,
    }
}

/// The icon task: asks T3 for each wanted Project's icon, one at a time,
/// for as long as the daemon runs.
async fn icons(daemon: Arc<Daemon>) {
    let reach = &daemon.reach;
    loop {
        reach.icons_wake.notified().await;
        loop {
            if reach.prune_wanted.swap(false, Ordering::SeqCst) {
                prune(&daemon).await;
            }
            let next = lock(&reach.icons_wanted).pop_first();
            let Some((project, root)) = next else {
                break;
            };
            let Some(client) = reach.client() else {
                // T3's next whole snapshot asks again.
                lock(&reach.icons_wanted).clear();
                break;
            };
            let (changed, outcome) = icon(&daemon, &client, &project, &root).await;
            match outcome {
                Ok(()) => {
                    lock(&reach.icon_logged).remove(&project);
                }
                Err(line) => {
                    let mut logged = lock(&reach.icon_logged);
                    if logged.get(&project) != Some(&line) {
                        tracing::warn!(project = %project, error = %line, "project icon not fetched");
                        logged.insert(project, line);
                    }
                }
            }
            if changed {
                reach.images_changed.notify_one();
            }
        }
    }
}

/// Asks T3 for `project`'s icon and holds its bytes: whether the
/// Project's image changed, and `Err` with one line naming no URL when T3,
/// the GET or the cache failed. When T3 gave no answer or refused, the
/// image stays as it was; once T3 answered with an icon the Board cannot
/// read, or whose bytes cannot be held, the image is dropped, so the
/// monogram is drawn, never an image T3 moved on from (ticket 33).
async fn icon(
    daemon: &Arc<Daemon>,
    client: &T3Client,
    project: &ProjectId,
    root: &AbsPath,
) -> (bool, Result<(), String>) {
    let named = match client.project_icon(root).await {
        Ok(named) => named,
        Err(err @ (T3Error::Invalid { .. } | T3Error::Unreadable { .. })) => {
            return (adopt(daemon, project, None), Err(err.to_string()));
        }
        Err(err) => return (false, Err(err.to_string())),
    };
    let (image, outcome) = match named {
        ProjectIconUrl::None => (None, Ok(())),
        ProjectIconUrl::Image {
            url,
            hash,
            file_name,
        } => {
            let already_held = lock(&daemon.reach.state)
                .images
                .get(project)
                .is_some_and(|image| image.hash == hash);
            match hold(daemon, already_held, &url, hash, file_name).await {
                Ok(Some(image)) => (Some(image), Ok(())),
                Ok(None) => return (false, Ok(())),
                Err(line) => (None, Err(line)),
            }
        }
    };
    (adopt(daemon, project, image), outcome)
}

/// Holds the bytes of `hash`, the icon T3 names: `Ok(None)` when they are
/// the image the Project has (`already_held`) and the cache still holds
/// them, else the image from the cache, or from T3's signed `url` when the
/// cache holds no bytes of that hash.
async fn hold(
    daemon: &Arc<Daemon>,
    already_held: bool,
    url: &str,
    hash: IconHash,
    file_name: String,
) -> Result<Option<ProjectImage>, String> {
    let stored = {
        let hash = hash.clone();
        blocking(daemon, move |instance| {
            project_cache::has_icon(instance, &hash)
        })
        .await?
    };
    if already_held && stored {
        return Ok(None);
    }
    let image = if stored {
        blocking(daemon, move |instance| {
            project_cache::image_of(instance, &hash, &file_name)
        })
        .await?
        .map_err(|e| e.to_string())?
    } else {
        fetch(daemon, url, hash, file_name).await?
    };
    Ok(Some(image))
}

/// Makes `image` the Project's: whether it changed. An image it replaced
/// or dropped is retired, its bytes going at the next prune.
fn adopt(daemon: &Daemon, project: &ProjectId, image: Option<ProjectImage>) -> bool {
    let mut known = lock(&daemon.reach.state);
    let before = match &image {
        Some(image) => known.images.insert(project.clone(), image.clone()),
        None => known.images.remove(project),
    };
    if before == image {
        return false;
    }
    if let Some(old) = before.filter(|old| image.as_ref().is_none_or(|new| new.hash != old.hash)) {
        known.retired.push(old.hash);
    }
    true
}

/// GETs an icon's bytes from T3's signed `url` through the one `Outbound`
/// client, with no token, writing them to the project cache as they come.
async fn fetch(
    daemon: &Arc<Daemon>,
    url: &str,
    hash: IconHash,
    file_name: String,
) -> Result<ProjectImage, String> {
    let mut download = daemon.outbound.get(url).await.map_err(|e| e.to_string())?;
    if !download.status.is_success() {
        return Err(format!("T3 answered the icon's GET {}", download.status));
    }
    let mut write = blocking(daemon, move |instance| {
        IconWrite::begin(instance, &hash, &file_name)
    })
    .await?
    .map_err(|e| e.to_string())?;
    while let Some(chunk) = download.next().await.map_err(|e| e.to_string())? {
        write = blocking(daemon, move |_| write.write(&chunk).map(|()| write))
            .await?
            .map_err(|e| e.to_string())?;
    }
    blocking(daemon, move |_| write.finish())
        .await?
        .map_err(|e| e.to_string())
}

/// Runs a store call on the blocking pool (RS-7).
async fn blocking<T, F>(daemon: &Daemon, call: F) -> Result<T, String>
where
    F: FnOnce(&Instance) -> T + Send + 'static,
    T: Send + 'static,
{
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || call(&instance))
        .await
        .map_err(|_| "the project cache's work did not finish".to_owned())
}

/// Arms the token's renewal at `at`.
fn arm_renewal(daemon: &Daemon, at: EpochMs) {
    daemon.deadlines.arm(RENEWAL_DEADLINE, at, renew);
}

/// Renews the token at its deadline, and arms the next renewal. A failure
/// is logged once per distinct line and retried on the T3 backoff (EXE-5).
fn renew(daemon: Arc<Daemon>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let reach = &daemon.reach;
        match auth::renew(&reach.token_file, daemon.deadlines.now()).await {
            Ok(token) => {
                reach.renewal_attempt.store(0, Ordering::SeqCst);
                *lock(&reach.renewal_logged) = None;
                tracing::info!("t3 token renewed");
                if let Some(at) = token.renew_at() {
                    arm_renewal(&daemon, at);
                }
            }
            Err(err) => {
                let line = err.to_string();
                let attempt = reach.renewal_attempt.fetch_add(1, Ordering::SeqCst);
                let wait = agent_flow_t3::backoff(attempt);
                daemon.deadlines.arm_after(RENEWAL_DEADLINE, wait, renew);
                if first_time(&mut lock(&reach.renewal_logged), &line) {
                    tracing::warn!(error = %line, retry_ms = wait.as_millis(), "t3 token not renewed");
                }
            }
        }
    })
}

/// The reach does not answer: from now, unless it was already silent. The
/// line is logged once, and again only when it changes.
fn silent(daemon: &Arc<Daemon>, line: &str) {
    let now = daemon.deadlines.now();
    let mut known = lock(&daemon.reach.state);
    known.answers = false;
    known.silent_since.get_or_insert(now);
    if first_time(&mut known.logged, line) {
        tracing::warn!(error = %line, "t3 reach not answering");
    }
    drop(known);
    crate::events::t3_changed(daemon);
}

/// The shell as facts: a thread keeps when the reach first saw it, its run
/// state, its item count and each of its steps; it carries its project, when
/// T3 raised its pending runtime request and its "Open in T3" link; a thread
/// the shell no longer shows is dropped (missing). The projects are the
/// view's, whole.
fn fold(known: &mut Known, view: &ShellView, now: EpochMs) {
    let mut threads = BTreeMap::new();
    for state in &view.threads {
        let before = known.threads.get(&state.thread);
        let facts = facts_of(state, before, known.environment.as_ref(), now);
        threads.insert(state.thread.clone(), facts);
    }
    for gone in known.threads.keys().filter(|t| !threads.contains_key(*t)) {
        known.missing.entry(gone.clone()).or_insert(now);
    }
    known
        .missing
        .retain(|thread, _| !threads.contains_key(thread));
    known.threads = threads;
    known.projects.clone_from(&view.projects);
}

fn facts_of(
    state: &ThreadState,
    before: Option<&ThreadFacts>,
    environment: Option<&Environment>,
    now: EpochMs,
) -> ThreadFacts {
    let run_since = before
        .filter(|before| before.run == state.run)
        .map_or(now, |before| before.run_since);
    let item_count_since = before
        .filter(|before| before.item_count == state.item_count)
        .map_or(now, |before| before.item_count_since);
    let mut earlier: Vec<StepFacts> = before
        .map(|before| before.steps.clone())
        .unwrap_or_default();
    let steps = state
        .steps
        .iter()
        .map(|kind| {
            let since = earlier
                .iter()
                .position(|step| step.kind == *kind)
                .map_or(now, |at| earlier.remove(at).since);
            StepFacts { kind: *kind, since }
        })
        .collect();
    ThreadFacts {
        thread: state.thread.clone(),
        parent: state.parent.clone(),
        project: state.project.clone(),
        agent: state.agent.clone(),
        run: state.run,
        run_since,
        first_seen: before.map_or(now, |before| before.first_seen),
        archived: state.archived,
        archived_since: state.archived.then(|| {
            before
                .and_then(|before| before.archived_since)
                .unwrap_or(now)
        }),
        failure: state.failure,
        pending_runtime_request: state.pending_runtime_request,
        pending_since: state.pending_since,
        steps,
        item_count: state.item_count,
        item_count_since,
        last_reply: state.last_reply,
        last_assistant_at: state.last_assistant_at,
        t3: environment.and_then(|e| e.thread_link(&state.thread)),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
