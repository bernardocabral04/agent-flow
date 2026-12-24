//! Effort discovery and one effort's sources (ADR 0002, 0006): the daemon
//! and the verbs find efforts only by listing the `Instance`'s efforts
//! directory, never a profile or a repo.
//!
//! An effort is a folder named by an effort id whose main Status Record
//! opens with a readable `open` line for that id: its manifest. A folder
//! that holds Records but no readable manifest (an `open` written by a newer
//! agent-flow, main's Record missing or empty beside other Records, a folder
//! that cannot be read) is a broken effort, which home shows with its reason
//! and never drops. A folder with no Record at all is not an effort yet.
//! Legacy efforts come from `crate::legacy`; a folder of this agent-flow wins
//! over a Legacy effort of the same id. Discovery lists a Legacy effort by
//! its id alone and opens none of its journals (RS-8): home takes its
//! Settled row from `crate::legacy::home_row`, which reads it once in a
//! process's life and again only when its files change. `whoami` never
//! reads one (a Legacy effort has no live thread).
//!
//! The folder, every path from the `Instance` (RS-10):
//!
//! ```text
//! efforts/<id>/status.jsonl              main's Status Record; its open line is the manifest
//! efforts/<id>/orchs/<name>.jsonl        one Status Record per Orch
//! efforts/<id>/rooms/<NN>/record.jsonl   one room Record per room
//! efforts/<id>/rooms/<NN>/sends.jsonl    that room's Send log
//! efforts/<id>/asks.jsonl                the ask log
//! efforts/<id>/pr.json                   the PR facts
//! ```
//!
//! Every journal is read through the upgraders (`crate::journal_read`). An
//! effort's sources carry every fact the compiler takes that is not the
//! live view's or a device's: the ask log and each Secret Card's path, the
//! PR facts, the settled fact and the Harness results. Each comes from its
//! store module's reader, called here up front, so a ticket that fills one
//! edits neither this file nor `crate::live` (ownership decision C15).
//!
//! Ported from matt-board's `server/src/sources/discover.ts` and
//! `effort-sources.ts`, without their cache: the daemon is lazy (RS-8).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::Metadata;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use agent_flow_compiler::compile::{
    DeviceDisplay, Entry, PrFact, RoomSource, SettledFact, Sources, StatusSource,
};
use agent_flow_compiler::graph::one_line;
use agent_flow_schema::logs::AskLogLine;
use agent_flow_schema::model::BrokenEffort;
use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{
    AbsPath, AgentName, AskNumber, EffortId, EpochMs, RefusalKind, RoomNumber, Writer,
};

use sha2::{Digest, Sha256};

use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::{first_line, read_room_journal, read_status_journal};
use crate::secrets::{SecretError, secret_path};
use crate::{ask_log, harness_result, legacy, pr_fact, send_log, settled};

/// One effort folder, read: its sources, or why it is a broken effort.
pub type Folder = Result<Sources, BrokenEffort>;

/// Every effort of this Environment, in one listing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Discovery {
    /// The efforts of this agent-flow with a manifest, by id.
    pub efforts: Vec<Sources>,
    /// The broken efforts of this agent-flow, each with why.
    pub broken: Vec<BrokenEffort>,
    /// matt-board's folders that hold a Record, by id, none of them read: a
    /// Legacy effort, or a broken one (`crate::legacy::home_row` says
    /// which). An id this agent-flow's efforts hold is left out.
    pub legacy: Vec<EffortId>,
}

/// Why an effort's folder could not be read at all (RS-5): each one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourcesError {
    /// The `Instance` refused a path.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// A directory could not be listed.
    #[error("{path} cannot be read: {reason}")]
    Unreadable {
        /// The directory.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// A Secret Card's path could not be named.
    #[error("{0}")]
    Secret(#[from] SecretError),
}

impl SourcesError {
    /// The refusal's kind: a folder that cannot be read is agent-flow's own
    /// fault, never the caller's.
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Internal
    }
}

// ---------------------------------------------------------------------------
// Discovery

/// Every effort in the efforts directory, read, then every Legacy effort's
/// id, with no journal of it opened. It holds every effort's Records at
/// once: a reader that takes them one by one lists
/// [`effort_folders`] and reads each itself.
pub fn discover(instance: &Instance) -> Result<Discovery, SourcesError> {
    let mut found = Discovery::default();
    let mut ids = Vec::new();
    for effort in effort_folders(instance)? {
        match read_folder(instance, &effort) {
            Some(Ok(sources)) => found.efforts.push(sources),
            Some(Err(broken)) => found.broken.push(broken),
            None => continue,
        }
        ids.push(effort);
    }
    found.legacy = legacy_besides(instance, &ids);
    found.efforts.sort_by(|a, b| a.effort.cmp(&b.effort));
    found.broken.sort_by(|a, b| a.effort.cmp(&b.effort));
    Ok(found)
}

/// The folders of the efforts directory an effort may be in, by their ids,
/// none of them read: [`read_folder`] says whether each is one.
pub fn effort_folders(instance: &Instance) -> Result<Vec<EffortId>, SourcesError> {
    Ok(list_dirs(&instance.efforts_dir())?
        .into_iter()
        .filter_map(|name| EffortId::try_from(name).ok())
        .collect())
}

/// The Legacy efforts' ids, those of `ours`, this agent-flow's efforts, left
/// out; no journal of any opened.
pub fn legacy_besides(instance: &Instance, ours: &[EffortId]) -> Vec<EffortId> {
    let mut legacy = legacy::legacy_ids(instance);
    legacy.retain(|effort| !ours.contains(effort));
    legacy
}

/// The effort `effort`: its sources or why it is broken; `None` when no
/// folder of this agent-flow and no Legacy effort has that id.
pub fn find(instance: &Instance, effort: &EffortId) -> Option<Folder> {
    read_folder(instance, effort).or_else(|| legacy::find_legacy(instance, effort))
}

/// One folder of the efforts directory, with its facts; `None` when it is
/// not an effort (no folder, or no Record in it). Whatever fails in it
/// makes this one effort broken, with why, and never another. Unlike
/// [`find`], never a Legacy effort.
pub fn read_folder(instance: &Instance, effort: &EffortId) -> Option<Folder> {
    match load_folder(instance, effort) {
        Ok(folder) => folder,
        Err(err) => broken(
            effort,
            &format!("the effort folder cannot be read: {err}"),
            None,
        )
        .map(Err),
    }
}

/// [`read_folder`], with what fails in it as an error.
fn load_folder(instance: &Instance, effort: &EffortId) -> Result<Option<Folder>, SourcesError> {
    if !instance.effort_dir(effort.as_str())?.is_dir() {
        return Ok(None);
    }
    let sources = read_records(instance, effort)?;
    let main_exists = instance.status_journal(effort.as_str())?.exists();
    match manifest(&sources, main_exists) {
        Manifest::None => Ok(None),
        Manifest::Broken { error, since } => Ok(broken(effort, &error, since).map(Err)),
        Manifest::Open => Ok(Some(Ok(with_facts(instance, sources)?))),
    }
}

/// What main's first line makes of a folder.
enum Manifest {
    /// No Record at all: not an effort yet.
    None,
    /// An effort: its first line opens it.
    Open,
    /// A broken effort, and the unreadable line's stamp when it has one.
    Broken {
        error: String,
        since: Option<EpochMs>,
    },
}

/// The manifest: main's first complete line, an `open` for this effort.
fn manifest(sources: &Sources, main_exists: bool) -> Manifest {
    let Some(first) = sources.main.journal.first() else {
        // A main Record with no complete line and nothing beside it is a
        // first `open` that never landed: not an effort yet.
        if sources.orchs.is_empty() && sources.rooms.is_empty() {
            return Manifest::None;
        }
        let error = if main_exists {
            "main's Status Record has no complete line"
        } else {
            "main's Status Record is missing"
        };
        return Manifest::Broken {
            error: error.to_owned(),
            since: None,
        };
    };
    match first {
        Entry::Broken {
            line, error, at, ..
        } => Manifest::Broken {
            error: format!("main's Status Record, line {line}: {error}"),
            since: *at,
        },
        Entry::Read { line, read } => {
            let write = &read.write;
            let error = match &write.op {
                StatusOp::Open(_) if write.effort == sources.effort => return Manifest::Open,
                StatusOp::Open(_) => format!(
                    "main's Status Record, line {line}: it opens effort {}, not {}",
                    write.effort, sources.effort
                ),
                op => format!(
                    "main's Status Record, line {line}: its first write is {}, not open",
                    op.verb()
                ),
            };
            Manifest::Broken {
                error,
                since: Some(write.at),
            }
        }
    }
}

/// A broken effort with its one-line reason.
/// `None` only for an empty reason, which no caller passes: each reason
/// starts with fixed text.
fn broken(effort: &EffortId, error: &str, since: Option<EpochMs>) -> Option<BrokenEffort> {
    Some(BrokenEffort {
        effort: effort.clone(),
        error: one_line(error).ok()?,
        since,
    })
}

// ---------------------------------------------------------------------------
// One effort's journals

/// Every Record of the effort and each room's Send log, read through the
/// upgraders; every other source empty. What `crate::journal_write` checks
/// a write against, and what discovery reads first.
pub fn read_records(instance: &Instance, effort: &EffortId) -> Result<Sources, SourcesError> {
    let (main, orchs) = read_status_records(instance, effort)?;
    let mut rooms = Vec::new();
    for room in room_numbers(instance, effort)? {
        rooms.push(read_room(instance, effort, &room)?);
    }
    Ok(records_only(effort, main, orchs, rooms))
}

/// Sources holding only the Records, every fact empty.
pub fn records_only(
    effort: &EffortId,
    main: StatusSource,
    orchs: Vec<StatusSource>,
    rooms: Vec<RoomSource>,
) -> Sources {
    Sources {
        effort: effort.clone(),
        main,
        orchs,
        rooms,
        asks: Vec::new(),
        pr: PrFact::default(),
        settled: SettledFact::default(),
        display: DeviceDisplay::default(),
        watch: None,
        harness: Vec::new(),
        secret_paths: BTreeMap::new(),
    }
}

/// Main's Status Record and every Orch's, by name.
pub fn read_status_records(
    instance: &Instance,
    effort: &EffortId,
) -> Result<(StatusSource, Vec<StatusSource>), SourcesError> {
    let main = StatusSource {
        writer: Writer::main(),
        journal: read_status_journal(&instance.status_journal(effort.as_str())?),
    };
    let mut orchs = Vec::new();
    for name in orch_names(instance, effort)? {
        orchs.push(StatusSource {
            journal: read_status_journal(
                &instance.orch_status_journal(effort.as_str(), name.as_str())?,
            ),
            writer: Writer::orch(&name),
        });
    }
    Ok((main, orchs))
}

/// One room's Record and Send log.
pub fn read_room(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
) -> Result<RoomSource, SourcesError> {
    Ok(RoomSource {
        room: room.clone(),
        record: read_room_journal(&instance.room_journal(effort.as_str(), room.as_str())?),
        sends: send_log::read_send_log(instance, effort, room)?,
    })
}

/// The Orchs with a Status Record in the effort, by name.
fn orch_names(instance: &Instance, effort: &EffortId) -> Result<Vec<AgentName>, SourcesError> {
    let dir = instance.orchs_dir(effort.as_str())?;
    let mut names = Vec::new();
    for file in list(&dir, Kind::File)? {
        let Some(stem) = file.strip_suffix(".jsonl") else {
            continue;
        };
        let Ok(name) = AgentName::try_from(stem) else {
            continue;
        };
        // Only the file the `Instance` names for that Orch is its Record.
        let journal = instance.orch_status_journal(effort.as_str(), name.as_str())?;
        let named = journal.parent() == Some(dir.as_path())
            && journal.file_name().and_then(|f| f.to_str()) == Some(file.as_str());
        if named {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// The rooms with a folder in the effort, by number.
fn room_numbers(instance: &Instance, effort: &EffortId) -> Result<Vec<RoomNumber>, SourcesError> {
    let mut rooms: Vec<RoomNumber> = list_dirs(&instance.rooms_dir(effort.as_str())?)?
        .into_iter()
        .filter_map(|name| RoomNumber::try_from(name).ok())
        .collect();
    rooms.sort_by(room_order);
    Ok(rooms)
}

/// The rooms' order: by number, then by name for the same number.
pub(crate) fn room_order(a: &RoomNumber, b: &RoomNumber) -> std::cmp::Ordering {
    let n = |r: &RoomNumber| r.as_str().parse::<u64>().unwrap_or(u64::MAX);
    n(a).cmp(&n(b)).then_with(|| a.cmp(b))
}

/// The facts store keeps beside the journals: the ask log and each Secret
/// Card's path, the PR facts, the settled fact and the Harness results.
fn with_facts(instance: &Instance, mut sources: Sources) -> Result<Sources, SourcesError> {
    let effort = sources.effort.clone();
    sources.asks = ask_log::read_ask_log(instance, &effort)?;
    sources.secret_paths = secret_paths(instance, &effort, &sources.asks)?;
    sources.pr = pr_fact::read_pr_fact(instance, &effort);
    sources.settled = settled::read_settled(instance, &effort);
    sources.harness = harness_result::read_harness_results(instance);
    Ok(sources)
}

/// One path for every ask with a `stored` line, deleted since or not: a
/// compile at a moment while it was stored names it.
fn secret_paths(
    instance: &Instance,
    effort: &EffortId,
    asks: &[Entry<AskLogLine>],
) -> Result<BTreeMap<AskNumber, AbsPath>, SourcesError> {
    let mut paths = BTreeMap::new();
    for entry in asks {
        if let Entry::Read { read, .. } = entry
            && let AskLogLine::Stored { ask, .. } = read.write
        {
            paths.insert(ask, secret_path(instance, effort, ask)?);
        }
    }
    Ok(paths)
}

// ---------------------------------------------------------------------------
// Listing

/// What a listing keeps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Dir,
}

/// The names of the folders in `dir`; none when it does not exist.
fn list_dirs(dir: &Path) -> Result<Vec<String>, SourcesError> {
    list(dir, Kind::Dir)
}

/// The UTF-8 names of the entries of one kind in `dir`, sorted; none when
/// it does not exist.
pub(crate) fn list(dir: &Path, kind: Kind) -> Result<Vec<String>, SourcesError> {
    let unreadable = |err: std::io::Error| SourcesError::Unreadable {
        path: dir.display().to_string(),
        reason: first_line(&err),
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(unreadable(err)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unreadable)?;
        let file_type = entry.file_type().map_err(unreadable)?;
        let keep = match kind {
            Kind::File => file_type.is_file(),
            Kind::Dir => file_type.is_dir(),
        };
        if let (true, Ok(name)) = (keep, entry.file_name().into_string()) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// What one path under a kept read's roots was, read by `stat` alone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FileTime {
    /// Nothing there.
    Missing,
    /// A folder, by its [`Stamp`]; its entries follow it.
    Folder(Stamp),
    /// A file (or anything else that is not a folder), by its [`Stamp`].
    File(Stamp),
    /// It cannot be read, and why.
    Unreadable(String),
}

/// Which file a path names and when it last changed: its device and inode,
/// its length, and its modification and status-change times to the
/// nanosecond. A write, a same-length rewrite, a replace that keeps the
/// modification time (`cp -p`, `rsync -t`, `mv`) and a `chmod` each change
/// one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl FileTime {
    /// Adds what it is and its stamp to `walk`.
    fn write(&self, walk: &mut Vec<u8>) {
        match self {
            Self::Missing => walk.push(0),
            Self::Folder(stamp) => {
                walk.push(1);
                stamp.write(walk);
            }
            Self::File(stamp) => {
                walk.push(2);
                stamp.write(walk);
            }
            Self::Unreadable(why) => {
                walk.push(3);
                write_name(walk, why.as_bytes());
            }
        }
    }
}

/// Adds `name` to a walk, preceded by its length.
fn write_name(walk: &mut Vec<u8>, name: &[u8]) {
    walk.extend(u64::try_from(name.len()).unwrap_or(u64::MAX).to_le_bytes());
    walk.extend(name);
}

impl Stamp {
    /// Adds every field to `walk`, each at its fixed width.
    fn write(&self, walk: &mut Vec<u8>) {
        let Self {
            dev,
            ino,
            len,
            mtime,
            ctime,
        } = self;
        for word in [dev, ino, len] {
            walk.extend(word.to_le_bytes());
        }
        for word in [mtime.0, mtime.1, ctime.0, ctime.1] {
            walk.extend(word.to_le_bytes());
        }
    }

    fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            mtime: (meta.mtime(), meta.mtime_nsec()),
            ctime: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

/// The [`Stamp`] of every file and folder under a read's roots, by path,
/// as one digest (SHA-256 over each path with its [`FileTime`], in walk
/// order) and their count: what a read kept for later is checked against
/// before it is used, with no file opened (RS-8). Any file added, removed,
/// written, replaced or renamed under the roots changes it. A digest, never
/// the paths: the live Instance's Legacy efforts hold 2 190 files, and the
/// list of their paths and stamps, kept once per read, weighed more than
/// the rows it guards (RS-9, ticket 35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTimes {
    /// How many files and folders the walk met.
    entries: u64,
    /// The digest of each one's path and [`FileTime`], in walk order.
    digest: [u8; 32],
}

/// The [`FileTimes`] of what a read of `effort`, one of this agent-flow's,
/// opens: its folder's files and the Harness results.
pub fn effort_times(
    instance: &Instance,
    effort: &EffortId,
) -> Result<FileTimes, InstanceConfigError> {
    Ok(file_times(&[
        instance.effort_dir(effort.as_str())?,
        instance.harness_result(),
    ]))
}

/// The [`FileTimes`] under `roots`, each a file or a folder walked whole.
pub(crate) fn file_times(roots: &[PathBuf]) -> FileTimes {
    // Each field is preceded by its length or is of a fixed width, and a
    // folder's entries by their count, so no two walks spell the same bytes.
    let mut walk = Vec::new();
    let mut entries = 0;
    for root in roots {
        write_name(&mut walk, root.as_os_str().as_encoded_bytes());
        entries += walk_path(root, std::fs::metadata(root), &mut walk);
    }
    FileTimes {
        entries,
        digest: Sha256::digest(&walk).into(),
    }
}

/// Adds `path`, whose metadata is `meta`, to `walk`: its [`FileTime`], and a
/// folder's entries by name, each `stat`ed from the folder it was listed in
/// (a kept read is checked by thousands of them). How many paths it met.
fn walk_path(path: &Path, meta: std::io::Result<Metadata>, walk: &mut Vec<u8>) -> u64 {
    let unreadable = |err: &std::io::Error| FileTime::Unreadable(first_line(err));
    let meta = match meta {
        Err(err) if err.kind() == ErrorKind::NotFound => {
            FileTime::Missing.write(walk);
            return 1;
        }
        Err(err) => {
            unreadable(&err).write(walk);
            return 1;
        }
        Ok(meta) => meta,
    };
    if !meta.is_dir() {
        FileTime::File(Stamp::of(&meta)).write(walk);
        return 1;
    }
    let listed = std::fs::read_dir(path).and_then(|entries| {
        entries
            .map(|entry| entry.map(|entry| (entry.file_name(), entry)))
            .collect::<std::io::Result<Vec<_>>>()
    });
    let mut listed = match listed {
        Ok(listed) => listed,
        Err(err) => {
            unreadable(&err).write(walk);
            return 1;
        }
    };
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    FileTime::Folder(Stamp::of(&meta)).write(walk);
    walk.extend(
        u64::try_from(listed.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    let mut met = 1;
    for (name, entry) in listed {
        write_name(walk, name.as_encoded_bytes());
        let meta = match entry.metadata() {
            // A link is what it names, as a read of it follows it.
            Ok(meta) if meta.is_symlink() => std::fs::metadata(entry.path()),
            meta => meta,
        };
        met += if meta.as_ref().is_ok_and(Metadata::is_dir) {
            walk_path(&entry.path(), meta, walk)
        } else {
            // Its path is not needed: a file's stamp is all there is of it.
            walk_path(path, meta, walk)
        };
    }
    met
}

/// Reads kept for a process's life, each by its folder with the
/// [`FileTimes`] of the files it opened: a read is used again while they are
/// unchanged, and made again when one changes (RS-8). No lock of theirs is held
/// while a file is read, so a read that never returns holds up no other here.
pub(crate) struct KeptReads<T>(Mutex<HashMap<PathBuf, (FileTimes, Arc<T>)>>);

impl<T> Default for KeptReads<T> {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

impl<T> KeptReads<T> {
    /// The read kept for `key`, or `read`'s, kept now, when nothing is kept
    /// or `times`, its files' stamps now, are not those it was kept with; `Ok(None)` (nothing kept) when
    /// `read` finds nothing. An `Err` from `read` is passed on, and nothing
    /// is kept for it.
    pub(crate) fn get_or_read<E>(
        &self,
        key: &Path,
        times: FileTimes,
        read: impl FnOnce() -> Result<Option<T>, E>,
    ) -> Result<Option<Arc<T>>, E> {
        // Taken before the read: a write during it makes the next use read
        // again.
        if let Some((kept_times, kept)) = self.lock().get(key)
            && *kept_times == times
        {
            return Ok(Some(Arc::clone(kept)));
        }
        let Some(value) = read()? else {
            self.lock().remove(key);
            return Ok(None);
        };
        let value = Arc::new(value);
        self.lock()
            .insert(key.to_path_buf(), (times, Arc::clone(&value)));
        Ok(Some(value))
    }

    /// Forgets every read but those of `keys`: a folder no longer listed
    /// keeps nothing (RS-9).
    pub(crate) fn keep_only(&self, keys: &[PathBuf]) {
        let keys: HashSet<&Path> = keys.iter().map(PathBuf::as_path).collect();
        self.lock().retain(|key, _| keys.contains(key.as_path()));
    }

    /// The map; a poisoned lock still holds whole entries, as each is
    /// inserted whole.
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, (FileTimes, Arc<T>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use agent_flow_schema::vocab::Line;
    use serde_json::json;

    use super::*;
    use crate::journal_write::{append_room_write, append_status_write};
    use crate::testing::{TestHome, effort, opened, room, room_create, writer};

    const ORCH_GROUP: &str =
        r#"{"v":2,"at":1,"effort":"x","writer":"orch:alpha","op":{"verb":"group","title":"A"}}"#;

    /// Discovery lists each effort with a manifest and each broken effort
    /// with its reason, and skips a folder that is not an effort yet: no
    /// Record, an empty main alone, or a first `open` torn by a kill.
    #[test]
    fn discovery_finds_efforts_and_broken_ones() {
        let home = TestHome::new();
        let i = &home.instance;
        opened(&home, "good-2026-12-12");
        let put = |id: &str, text: &str| home.put(&i.status_journal(id).unwrap(), text);
        put("garbled-2026-12-12", "not json\n");
        put(
            "next-first-2026-12-12",
            "{\"v\":2,\"at\":3,\"effort\":\"next-first-2026-12-12\",\"writer\":\"main\",\"op\":{\"verb\":\"next\",\"line\":\"x\"}}\n",
        );
        put("empty-2026-12-12", "");
        put("torn-2026-12-12", "{\"v\":2,\"at\":1");
        home.put(
            &i.orch_status_journal("orphan-2026-12-12", "alpha").unwrap(),
            &format!("{ORCH_GROUP}\n"),
        );
        std::fs::create_dir_all(i.effort_dir("bare-2026-12-12").unwrap()).unwrap();
        std::fs::create_dir_all(i.efforts_dir().join("Not An Id")).unwrap();

        let found = discover(i).unwrap();
        let efforts: Vec<&str> = found.efforts.iter().map(|s| s.effort.as_str()).collect();
        assert_eq!(efforts, ["good-2026-12-12"]);
        let broken: Vec<(&str, &str, Option<u64>)> = found
            .broken
            .iter()
            .map(|b| (b.effort.as_str(), b.error.as_str(), b.since.map(|s| s.0)))
            .collect();
        assert_eq!(
            broken,
            [
                (
                    "garbled-2026-12-12",
                    "main's Status Record, line 1: not JSON: expected ident at line 1 column 2",
                    None
                ),
                (
                    "next-first-2026-12-12",
                    "main's Status Record, line 1: its first write is next, not open",
                    Some(3)
                ),
                ("orphan-2026-12-12", "main's Status Record is missing", None),
            ]
        );
    }

    /// One effort's sources hold every Record: main's, each Orch's, each
    /// room's with its Send log, and the ask log with a path for every
    /// stored Secret Card.
    #[test]
    fn an_efforts_sources_hold_every_record_and_fact() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        append_status_write(
            i,
            &e,
            &writer("orch:alpha"),
            serde_json::from_value(json!({ "verb": "group", "title": "Alpha" })).unwrap(),
        )
        .unwrap();
        append_room_write(i, &e, &room("04"), room_create("t-r4")).unwrap();
        home.put(
            &i.ask_log(e.as_str()).unwrap(),
            "{\"type\":\"stored\",\"v\":2,\"n\":1,\"at\":9,\"ask\":3}\n",
        );

        let Some(Ok(sources)) = find(i, &e) else {
            panic!("no sources");
        };
        assert_eq!(sources.main.journal.len(), 1);
        let orchs: Vec<&str> = sources.orchs.iter().map(|o| o.writer.as_str()).collect();
        assert_eq!(orchs, ["orch:alpha"]);
        let rooms: Vec<&str> = sources.rooms.iter().map(|r| r.room.as_str()).collect();
        assert_eq!(rooms, ["04"]);
        assert_eq!(sources.rooms[0].record.len(), 1);
        assert_eq!(sources.asks.len(), 1);
        let paths: Vec<(u32, String)> = sources
            .secret_paths
            .iter()
            .map(|(ask, path)| (ask.get(), path.as_str().to_owned()))
            .collect();
        let want = i
            .secret_file(e.as_str(), "3")
            .unwrap()
            .display()
            .to_string();
        assert_eq!(paths, [(3, want)]);
    }

    /// An id with no folder and no Legacy effort is no effort; a broken
    /// one says why.
    #[test]
    fn find_answers_none_or_the_broken_effort() {
        let home = TestHome::new();
        let i = &home.instance;
        assert!(find(i, &effort("none-2026-12-12")).is_none());
        home.put(&i.status_journal("bad-2026-12-12").unwrap(), "[]\n");
        let Some(Err(broken)) = find(i, &effort("bad-2026-12-12")) else {
            panic!("not broken");
        };
        assert_eq!(
            broken.error,
            Line::try_from("main's Status Record, line 1: a write is not a JSON object").unwrap()
        );
    }

    /// What fails inside one effort's folder makes that effort broken, with
    /// why, and every other effort still lists: an Orchs folder that cannot
    /// be listed breaks its effort; an ask log that cannot be read is one
    /// broken line of that effort's ask log.
    #[test]
    fn one_unreadable_effort_never_fails_discovery() {
        let home = TestHome::new();
        let i = &home.instance;
        opened(&home, "good-2026-12-12");
        let asks = opened(&home, "asks-2026-12-12");
        std::fs::create_dir_all(i.ask_log(asks.as_str()).unwrap()).unwrap();
        let orchs = opened(&home, "orchs-2026-12-12");
        home.put(&i.orchs_dir(orchs.as_str()).unwrap(), "not a folder");

        let found = discover(i).unwrap();
        let efforts: Vec<&str> = found.efforts.iter().map(|s| s.effort.as_str()).collect();
        assert_eq!(efforts, ["asks-2026-12-12", "good-2026-12-12"]);
        let asks_read = &found.efforts[0].asks;
        assert!(
            matches!(asks_read.as_slice(), [Entry::Broken { line: 1, .. }]),
            "{asks_read:?}"
        );
        let broken: Vec<(&str, &str)> = found
            .broken
            .iter()
            .map(|b| (b.effort.as_str(), b.error.as_str()))
            .collect();
        let orchs_dir = i.orchs_dir(orchs.as_str()).unwrap().display().to_string();
        assert_eq!(
            broken,
            [(
                "orchs-2026-12-12",
                format!(
                    "the effort folder cannot be read: {orchs_dir} cannot be read: Not a directory (os error 20)"
                )
                .as_str()
            )]
        );
        assert!(matches!(find(i, &orchs), Some(Err(_))));
        assert!(matches!(find(i, &asks), Some(Ok(_))));
    }
}
