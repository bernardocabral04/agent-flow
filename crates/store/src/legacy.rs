//! Legacy efforts (ADR 0032; spec "The Cutover", "Old Records"): matt-board's
//! efforts, read from matt-board's journals through the same upgraders
//! (OP-8), every line at or below `MATT_BOARD_VERSION` a Legacy line. A
//! Legacy effort is read-only for good (`crate::journal_write` refuses every
//! write to it), sits only on the Settled shelf and shows no liveness; the
//! compiler makes it so from its Legacy `open` line.
//!
//! A Legacy effort is read for itself only when it is opened (RS-8); home
//! and the ETA, which list every one, each read it once in a process's
//! life, and again only when its files change:
//!
//! - [`find_legacy`] reads one whole, its facts included, or says why it is
//!   broken: the effort's own view, `?at=` and rooms, through
//!   `crate::sources::find`.
//! - [`legacy_ids`] lists them for discovery by their folders alone, and
//!   forgets what is kept of any no longer listed (RS-9).
//! - [`home_row`] is home's Settled row of one, kept as the row alone
//!   (`agent_flow_compiler::home::LegacyRow`), never its model. A row
//!   cannot come from fewer lines than the whole journal: it carries the
//!   Effort preview, which only a compile gives. Its read is light: a line
//!   at a time, each ticket header without its `owns` list.
//!   [`settled_row`] is the same compile's model for a verb, never kept.
//! - [`finished_learned`] is what the ETA learns from one that finished
//!   (`crate::history`), kept as an `eta::Learned`, never its Records, and
//!   read only when an ETA first asks.
//!
//! Each is kept in a `crate::sources::KeptReads`, checked before each use
//! against the stamps of the files its read opened (no file opened), and
//! read with no lock held. After each such read, what it allocated on the
//! way and freed goes back to the system (`crate::memory`): the read of a
//! Legacy effort takes many times what is kept of it. A Record, a Send log
//! or a board file that is neither a file nor a folder (a pipe, a socket, a
//! device) is never read: its effort is broken. An Orch's Record that is
//! not a file is skipped, as a listing of files skips it.
//!
//! None of them writes a byte under matt-board's state directory.
//!
//! matt-board's effort folder keeps its own shape; this module is the one
//! place that knows it, under the `Instance`'s `matt_board_state_dir()`
//! (RS-10):
//!
//! ```text
//! efforts/<id>/status/main.jsonl         main's Status Record; its open line is the manifest
//! efforts/<id>/status/orch/<name>.jsonl  one Status Record per Orch
//! efforts/<id>/rooms/<NN>/record.jsonl   one room Record per room
//! efforts/<id>/rooms/<NN>/sends.jsonl    that room's Send log
//! efforts/<id>/board.json                the merged fact: {"merged":{"at","prUrl"}}
//! ```
//!
//! Its `copies/` (the Mod era's document copies) are not read. A Legacy
//! effort has no ask log, no Secret Cards, no settled fact and no Harness
//! results: those are agent-flow's. Its merged fact makes it Finished; with
//! none it is Abandoned for good.
//!
//! Ported from matt-board's `server/src/sources/discover.ts`,
//! `effort-sources.ts` and `effort-file.ts` (the board file, read
//! tolerantly: missing or unreadable is no fact).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use agent_flow_compiler::compile::{
    DeviceDisplay, Entry, MergedFact, Moment, PrFact, RoomSource, SettledFact, Sources,
    StatusSource, compile,
};
use agent_flow_compiler::eta::Learned;
use agent_flow_compiler::graph::one_line;
use agent_flow_compiler::home::{LegacyRow, legacy_row};
use agent_flow_schema::model::{BrokenEffort, EffortModel};
use agent_flow_schema::status_record::{StatusOp, StatusWrite};
use agent_flow_schema::version::{read_room_write, read_status_write};
use agent_flow_schema::vocab::{EffortId, EpochMs, HttpsUrl, RoomNumber, Writer};
use serde::Deserialize;

use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::{
    read_journal_by_line, read_room_journal, read_send_log_file, read_status_journal,
};
use crate::live;
use crate::sources::{FileTimes, Folder, KeptReads, Kind, file_times, list, room_order};

/// The ids of matt-board's folders that may hold a Legacy effort: each
/// holds a `status` or a `rooms` entry, where its Records live, or cannot
/// be searched to say. Found by
/// listing and `stat` alone, with no journal opened (RS-8); [`home_row`]
/// says whether each is a Legacy effort, a broken one, or none.
pub fn legacy_ids(instance: &Instance) -> Vec<EffortId> {
    let efforts = efforts_dir(instance);
    // matt-board's efforts cannot be listed: none reads, agent-flow's own
    // efforts still list, and what is kept stays for when it lists again.
    let Ok(names) = list(&efforts, Kind::Dir) else {
        return Vec::new();
    };
    let ids: Vec<EffortId> = names
        .into_iter()
        .filter(|name| {
            let dir = efforts.join(name);
            // A folder that cannot be searched may hold one: `home_row`
            // says why it is broken, as every broken effort is listed.
            ["status", "rooms"].iter().any(|entry| {
                !matches!(
                    std::fs::symlink_metadata(dir.join(entry)),
                    Err(err) if err.kind() == ErrorKind::NotFound
                )
            })
        })
        .filter_map(|name| EffortId::try_from(name).ok())
        .collect();
    keep_only(instance, &ids);
    ids
}

/// The Legacy effort `effort` compiled at the end of its Records, as a
/// Settled row reads it (one moment, the last), or why it is broken; `None`
/// when matt-board kept no effort by that id. Compiled on this call from a
/// light read and never kept: a verb's read (the Cutover). The daemon's
/// home takes [`home_row`].
pub fn settled_row(
    instance: &Instance,
    effort: &EffortId,
) -> Option<Result<EffortModel, BrokenEffort>> {
    match compiled_row(instance, effort) {
        Ok(row) => row?,
        Err(err) => broken(effort, &err.to_string(), None).map(Err),
    }
}

/// Home's Settled row of the Legacy effort `effort`
/// (`agent_flow_compiler::home::LegacyRow`: the row, and what orders it on
/// the Settled shelf), or why it is broken; `None` when matt-board kept no
/// effort by that id. Kept from one read (the module doc), as the row
/// alone, never the model it was compiled from: a model's node is
/// kilobytes whatever it holds, and a row's a few words (RS-9, ticket 35).
/// Its files are told by `stamps`, the read's.
pub fn home_row(
    instance: &Instance,
    effort: &EffortId,
    stamps: &Stamps,
) -> Option<Result<LegacyRow, BrokenEffort>> {
    let dir = effort_dir(instance, effort);
    let was_read = Cell::new(false);
    let read = || -> Result<Option<Row>, InstanceConfigError> {
        was_read.set(true);
        Ok(
            compiled_row(instance, effort)?.map(|compiled| match compiled? {
                Ok(model) => PackedRow::of(&legacy_row(&model))
                    .map(Ok)
                    .or_else(|| unpackable(effort).map(Err)),
                Err(broken) => Some(Err(broken)),
            }),
        )
    };
    let row = match rows().get_or_read(&dir, stamps.of(&dir), read) {
        Ok(kept) => kept.and_then(|row| match row.as_ref() {
            Some(Ok(packed)) => packed.row().map(Ok).or_else(|| unpackable(effort).map(Err)),
            Some(Err(broken)) => Some(Err(broken.clone())),
            None => None,
        }),
        Err(err) => broken(effort, &err.to_string(), None).map(Err),
    };
    if was_read.get() {
        // The compile's peak goes back to the system, not to the next
        // compile: once in the daemon's life for each Legacy effort.
        crate::memory::release_freed();
    }
    row
}

/// A [`LegacyRow`] as it is kept: the row as its JSON in one allocation,
/// and what orders it. A row's own shape is a string or two a node, tens
/// of thousands of small allocations over the live Instance's Legacy
/// efforts, made in the middle of each compile's peak: kept that way they
/// pinned the pages the peak had used (RS-9, ticket 35). Home unpacks each
/// on a read.
#[derive(Debug)]
struct PackedRow {
    row: Box<[u8]>,
    put_away_at: Option<EpochMs>,
    last_write_at: EpochMs,
}

impl PackedRow {
    /// `row`, packed; `None` when it does not serialise.
    fn of(row: &LegacyRow) -> Option<PackedRow> {
        let LegacyRow {
            row,
            put_away_at,
            last_write_at,
        } = row;
        Some(PackedRow {
            row: serde_json::to_vec(row).ok()?.into_boxed_slice(),
            put_away_at: *put_away_at,
            last_write_at: *last_write_at,
        })
    }

    /// The row, unpacked; `None` when its bytes do not read back.
    fn row(&self) -> Option<LegacyRow> {
        Some(LegacyRow {
            row: serde_json::from_slice(&self.row).ok()?,
            put_away_at: self.put_away_at,
            last_write_at: self.last_write_at,
        })
    }
}

/// The broken effort a row that does not pack or unpack is listed as.
fn unpackable(effort: &EffortId) -> Option<BrokenEffort> {
    broken(effort, "its Settled row cannot be kept", None)
}

/// The Legacy effort `effort` read light and compiled as a Settled row:
/// `None` when there is none by that id, `Some(None)` when its refusal has
/// no line to show.
fn compiled_row(
    instance: &Instance,
    effort: &EffortId,
) -> Result<Option<Option<Result<EffortModel, BrokenEffort>>>, InstanceConfigError> {
    let Some(folder) = read_legacy(instance, effort, Weight::Light) else {
        return Ok(None);
    };
    Ok(Some(match folder {
        Err(broken) => Some(Err(broken)),
        Ok(sources) => {
            // A Legacy effort is never live: the moment changes nothing
            // in its row.
            let now = live::now(instance)?;
            match compile(&sources, None, Moment::SettledRow { now }) {
                Ok(model) => Some(Ok(model)),
                Err(err) => broken(effort, &err.to_string(), None).map(Err),
            }
        }
    }))
}

/// What the ETA learns from the Legacy effort `effort`, when it finished;
/// `None` when it did not, is broken, or is none. A Legacy effort with no
/// board file never finished: it is told by `stat` alone and never read for
/// it. Kept from one read made when an ETA first asks, apart from its
/// row's, as an `eta::Learned`, never its Records (RS-9).
pub fn finished_learned(
    instance: &Instance,
    effort: &EffortId,
    stamps: &Stamps,
) -> Option<Arc<Learned>> {
    let dir = effort_dir(instance, effort);
    if !dir.join("board.json").is_file() {
        return None;
    }
    let was_read = Cell::new(false);
    let read = || -> Result<Option<Option<Arc<Learned>>>, std::convert::Infallible> {
        was_read.set(true);
        Ok(match read_legacy(instance, effort, Weight::Light) {
            None => None,
            Some(Err(_)) => Some(None),
            Some(Ok(sources)) => Some(
                sources
                    .pr
                    .merged
                    .is_some()
                    .then(|| Arc::new(Learned::of(&sources))),
            ),
        })
    };
    let kept = match history().get_or_read(&dir, stamps.of(&dir), read) {
        Ok(kept) => kept,
        Err(never) => match never {},
    };
    if was_read.get() {
        // As in `home_row`: the read's peak goes back to the system.
        crate::memory::release_freed();
    }
    kept?.as_ref().clone()
}

/// Forgets what is kept of every Legacy effort but `ids` (RS-9).
fn keep_only(instance: &Instance, ids: &[EffortId]) {
    let dirs: Vec<PathBuf> = ids.iter().map(|id| effort_dir(instance, id)).collect();
    rows().keep_only(&dirs);
    history().keep_only(&dirs);
}

/// Home's Settled row of one Legacy effort, or why it is broken; `None`
/// when its compile's refusal has no line to show.
type Row = Option<Result<PackedRow, BrokenEffort>>;

/// Every Legacy effort's kept Settled row, by its folder.
fn rows() -> &'static KeptReads<Row> {
    static ROWS: LazyLock<KeptReads<Row>> = LazyLock::new(KeptReads::default);
    &ROWS
}

/// What the ETA learns from every finished Legacy effort an ETA asked
/// about, by its folder.
fn history() -> &'static KeptReads<Option<Arc<Learned>>> {
    static HISTORY: LazyLock<KeptReads<Option<Arc<Learned>>>> = LazyLock::new(KeptReads::default);
    &HISTORY
}

/// The stamps of the Legacy efforts' files as one read of many efforts
/// takes them: each effort's folder is walked once, though home reads its
/// row and the ETA what it teaches (ticket 53).
#[derive(Debug, Default)]
pub struct Stamps(RefCell<BTreeMap<PathBuf, FileTimes>>);

impl Stamps {
    /// The stamps of the files the read of the effort in `dir` opens.
    fn of(&self, dir: &Path) -> FileTimes {
        let mut taken = self.0.borrow_mut();
        taken
            .entry(dir.to_path_buf())
            .or_insert_with(|| file_times(&read_roots(dir)))
            .clone()
    }
}

/// Where the files a Legacy effort's read opens are (`read_folder`).
fn read_roots(dir: &Path) -> [PathBuf; 3] {
    [
        dir.join("status"),
        dir.join("rooms"),
        dir.join("board.json"),
    ]
}

/// The Legacy effort `effort`, or `None` when there is none by that id.
pub fn find_legacy(instance: &Instance, effort: &EffortId) -> Option<Folder> {
    read_legacy(instance, effort, Weight::Whole)
}

/// How much of a Legacy effort's Records a read keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weight {
    /// Every line whole: the effort's own view.
    Whole,
    /// Each line without what neither a Settled row nor the ETA reads (a
    /// ticket's `owns` list), read a line at a time: matt-board's main
    /// recorded a ticket's whole `owns` list again on every header write,
    /// three quarters of the bytes of its largest journal (ticket 35).
    Light,
}

/// The Legacy effort `effort` read at `weight`, or `None` when there is
/// none by that id.
fn read_legacy(instance: &Instance, effort: &EffortId, weight: Weight) -> Option<Folder> {
    let dir = effort_dir(instance, effort);
    if !dir.is_dir() {
        return None;
    }
    match read_folder(&dir, effort, weight) {
        Ok(folder) => folder,
        Err(reason) => broken(
            effort,
            &format!("a matt-board effort whose folder cannot be read: {reason}"),
            None,
        )
        .map(Err),
    }
}

/// Whether matt-board kept an effort by this id: its folder holds a Record
/// (main's, or a folder of Orch Records or of rooms). A few `stat` calls and
/// no journal opened, so a write or `open` can ask it cheaply (RS-8). An id
/// it names is never minted or written by agent-flow, which would hide it.
pub fn is_legacy_id(instance: &Instance, effort: &EffortId) -> bool {
    let dir = efforts_dir(instance).join(effort.as_str());
    dir.join("status").join("main.jsonl").is_file()
        || dir.join("status").join("orch").is_dir()
        || dir.join("rooms").is_dir()
}

/// matt-board's efforts directory.
fn efforts_dir(instance: &Instance) -> PathBuf {
    instance.matt_board_state_dir().join("efforts")
}

/// matt-board's folder of the effort `effort`.
fn effort_dir(instance: &Instance, effort: &EffortId) -> PathBuf {
    efforts_dir(instance).join(effort.as_str())
}

/// `Err` when `path` is there and is neither a file nor a folder (a pipe, a
/// socket or a device): reading one could wait for good, so its effort is
/// broken instead. Anything else is left to the read, as before.
fn regular(path: &Path) -> Result<(), String> {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() && !meta.is_dir() => {
            Err(format!("{} is not a regular file", path.display()))
        }
        _ => Ok(()),
    }
}

/// One matt-board effort folder: `None` when it holds no Record (not an
/// effort), the effort, or why it is broken. `Err` when a folder in it
/// cannot be listed.
fn read_folder(dir: &Path, effort: &EffortId, weight: Weight) -> Result<Option<Folder>, String> {
    let status = |path: &Path| match weight {
        Weight::Whole => read_status_journal(path),
        Weight::Light => read_journal_by_line(path, read_status_write, without_owns),
    };
    let room_record = |path: &Path| match weight {
        Weight::Whole => read_room_journal(path),
        Weight::Light => read_journal_by_line(path, read_room_write, |_| {}),
    };
    let main_path = dir.join("status").join("main.jsonl");
    let board_path = dir.join("board.json");
    regular(&main_path)?;
    regular(&board_path)?;
    let main = StatusSource {
        writer: Writer::main(),
        journal: status(&main_path),
    };
    let orchs_dir = dir.join("status").join("orch");
    let mut orchs = Vec::new();
    for file in list(&orchs_dir, Kind::File).map_err(|err| err.to_string())? {
        let Some(name) = file.strip_suffix(".jsonl") else {
            continue;
        };
        // matt-board's Orch names: an Orch's writer as a Legacy line holds it.
        let Ok(writer) = Writer::try_from(format!("orch:{name}")) else {
            continue;
        };
        orchs.push(StatusSource {
            writer,
            journal: status(&orchs_dir.join(&file)),
        });
    }
    let rooms_dir = dir.join("rooms");
    let mut rooms = Vec::new();
    for name in list(&rooms_dir, Kind::Dir).map_err(|err| err.to_string())? {
        let Ok(room) = RoomNumber::try_from(name.as_str()) else {
            continue;
        };
        let room_dir = rooms_dir.join(&name);
        let (record, sends) = (room_dir.join("record.jsonl"), room_dir.join("sends.jsonl"));
        regular(&record)?;
        regular(&sends)?;
        rooms.push(RoomSource {
            room,
            record: room_record(&record),
            sends: read_send_log_file(&sends),
        });
    }
    rooms.sort_by(|a, b| room_order(&a.room, &b.room));
    if main.journal.is_empty() && orchs.is_empty() && rooms.is_empty() {
        return Ok(None);
    }
    if let Some((error, since)) = manifest_error(&main.journal, effort, main_path.exists()) {
        let error = format!("a matt-board effort with no Legacy open: {error}");
        return Ok(broken(effort, &error, since).map(Err));
    }
    Ok(Some(Ok(Sources {
        effort: effort.clone(),
        main,
        orchs,
        rooms,
        asks: Vec::new(),
        pr: PrFact {
            merged: read_merged(&board_path),
            check_failed: None,
        },
        settled: SettledFact::default(),
        display: DeviceDisplay::default(),
        watch: None,
        harness: Vec::new(),
        secret_paths: BTreeMap::new(),
    })))
}

/// Drops a ticket header's `owns` list: what a [`Weight::Light`] read
/// keeps of a line. The fold reads a header with none as owning nothing,
/// and neither a Settled row nor the ETA reads what a ticket owns.
fn without_owns(entry: &mut Entry<StatusWrite>) {
    if let Entry::Read { read, .. } = entry
        && let StatusOp::Ticket(ticket) = &mut read.write.op
    {
        ticket.owns = None;
    }
}

/// Why main's Record makes no Legacy manifest, and the line's stamp when it
/// has one; `None` when its first line is a Legacy `open` of this effort.
fn manifest_error(
    journal: &[Entry<StatusWrite>],
    effort: &EffortId,
    main_exists: bool,
) -> Option<(String, Option<EpochMs>)> {
    let Some(first) = journal.first() else {
        let error = if main_exists {
            "main's Status Record has no complete line"
        } else {
            "main's Status Record is missing"
        };
        return Some((error.to_owned(), None));
    };
    match first {
        Entry::Broken {
            line, error, at, ..
        } => Some((format!("main's Status Record, line {line}: {error}"), *at)),
        Entry::Read { line, read } => {
            let write = &read.write;
            let error = match &write.op {
                StatusOp::Open(_) if &write.effort != effort => format!(
                    "main's Status Record, line {line}: it opens effort {}, not {effort}",
                    write.effort
                ),
                // Only matt-board wrote here: a newer line opening it is no
                // Legacy effort, and never a live one.
                StatusOp::Open(_) if !read.is_legacy() => format!(
                    "main's Status Record, line {line}: its open was not written by matt-board"
                ),
                StatusOp::Open(_) => return None,
                op => format!(
                    "main's Status Record, line {line}: its first write is {}, not open",
                    op.verb()
                ),
            };
            Some((error, Some(write.at)))
        }
    }
}

/// A broken effort with its one-line reason. `None` only for an empty
/// reason, which no caller passes: each starts with fixed text.
fn broken(effort: &EffortId, error: &str, since: Option<EpochMs>) -> Option<BrokenEffort> {
    Some(BrokenEffort {
        effort: effort.clone(),
        error: one_line(error).ok()?,
        since,
    })
}

/// matt-board's board file: the merged fact alone.
#[derive(Deserialize)]
struct BoardFile {
    merged: Option<BoardMerged>,
}

/// The merged fact as matt-board wrote it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoardMerged {
    at: u64,
    pr_url: String,
}

/// The merged fact in the board file at `path`, read tolerantly: a missing
/// or unreadable file, or a URL that is not https, is no fact.
fn read_merged(path: &Path) -> Option<MergedFact> {
    let bytes = std::fs::read(path).ok()?;
    let merged = serde_json::from_slice::<BoardFile>(&bytes).ok()?.merged?;
    Some(MergedFact {
        at: EpochMs(merged.at),
        url: HttpsUrl::try_from(merged.pr_url).ok()?,
    })
}
