//! The file-system watcher (spec "Crate: store"; RS-8): the daemon acts on a
//! file-system event, never on a poll. One `notify` watcher on the
//! `Instance`'s state directory reports each change as the kind of state
//! file it touched ([`StateFile`]), and each kind names the event topics it
//! changes ([`StateFile::topics`]; ownership decision O11). It watches the
//! directory's own files and, recursively, the two folders under it that
//! hold state files: the efforts' and the staged items'. The `notify`
//! watcher runs on its own thread, RS-7's one exception; the daemon's
//! handler only forwards to its runtime.
//!
//! Every state file, and the topics a change to it touches:
//!
//! | State file | Topics |
//! |---|---|
//! | an effort's folder | home, the effort |
//! | a Status Record, main's or an Orch's | home, the effort, each of its rooms |
//! | a room Record (or the room's folder) | home, the effort, the room |
//! | a room's Send log | home, the effort, the room |
//! | a room's staged items (beside the display state) | the room's staged items, the room |
//! | the ask log | home, the effort |
//! | the PR facts | home, the effort, each of its rooms |
//! | the settled fact (or its former file) | home, the effort |
//! | the display state | home, every effort |
//! | the watchdog's state | home, every effort |
//! | the Harness results | the Environment, every effort |
//! | the pairing sessions | the Environment |
//! | the push settings | the Environment |
//!
//! "Every effort" and "each of its rooms" are the ones the daemon holds,
//! which it hands [`StateFile::topics`]. The operate log, the secrets, the
//! copies and the daemon's socket name no topic.
//!
//! No other folder of the state directory is watched: none holds a state
//! file. matt-board's, where the Cutover leaves them there, are 1 669
//! folders on the live Instance, and a watch each was 1.4 MB of the
//! daemon's own memory (RS-9, ticket 41); a Legacy effort is read-only for
//! good, and what is kept of one is checked against its files' stamps when
//! it is used (`crate::legacy`).
//!
//! A folder made inside either after the watch began is walked when `notify`
//! tells of it, and every state file already in it reported. `notify`
//! watches it only after that, and a file written in between is told by no
//! event (ticket 60). So the handler is given each new folder too
//! ([`Change::Made`]), an effort's and a room's alike, and has it looked at
//! once more ([`StateWatcher::look_again`]), its state files reported again.
//! That is enough: the second look starts when the folder is watched, with
//! every folder then in it. What was written before is on disk, and read;
//! what is written after is an event; and a folder made in it after is told,
//! walked and looked at again in its turn.
//!
//! The two folders themselves are made when the watch begins: were one
//! removed and made again under a running daemon, it would go unwatched
//! until the next start (nothing of agent-flow's removes one). When the
//! kernel drops events, the handler is told ([`Change::Lost`]) and re-reads
//! what it holds.
//!
//! Every path is the `Instance`'s (RS-10): a path is classified by
//! comparing it with the paths the `Instance` names, never by joining one.
//!
//! Ported from matt-board's `server/src/events/watch.ts`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use agent_flow_schema::routes::EventTopic;
use agent_flow_schema::vocab::{AgentName, EffortId, RefusalKind, RoomNumber, Writer};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::instance::Instance;
use crate::journal_read::first_line;

/// The deepest a new folder is walked for files written before its watch.
const WALK_DEPTH: usize = 4;

/// One kind of state file, and whose.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum StateFile {
    /// An effort's folder appeared or went.
    EffortFolder {
        /// The effort.
        effort: EffortId,
    },
    /// A Status Record: main's or an Orch's.
    StatusRecord {
        /// The effort.
        effort: EffortId,
        /// Whose: `main` or `orch:<name>`.
        writer: Writer,
    },
    /// A room Record, or the room's folder.
    RoomRecord {
        /// The effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
    },
    /// A room's Send log.
    SendLog {
        /// The effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
    },
    /// A room's staged items.
    Staged {
        /// The effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
    },
    /// The effort's ask log.
    AskLog {
        /// The effort.
        effort: EffortId,
    },
    /// The effort's PR facts.
    PrFact {
        /// The effort.
        effort: EffortId,
    },
    /// The effort's settled fact, or its former file.
    Settled {
        /// The effort.
        effort: EffortId,
    },
    /// The display state, every device's.
    Display,
    /// What the watchdog keeps: rows, alarms, rings and pushes.
    WatchState,
    /// The Environment's Harness verification results.
    HarnessResult,
    /// Pairing codes and device sessions.
    Pairing,
    /// Each device's push settings.
    PushSettings,
}

/// What the watcher reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A state file changed.
    File(StateFile),
    /// The kernel dropped events: re-read everything held.
    Lost,
    /// This folder was made, or moved in, and may not be watched yet: hand
    /// it to [`StateWatcher::look_again`], off the watcher's thread.
    Made(PathBuf),
}

/// The efforts the daemon holds, each with its rooms: what a change to an
/// Environment-wide file, or to a Status Record, fans out to.
pub type Held = BTreeMap<EffortId, Vec<RoomNumber>>;

impl StateFile {
    /// The event topics a change to this file touches, given the efforts
    /// and rooms the caller holds; sorted, each once.
    pub fn topics(&self, held: &Held) -> Vec<EventTopic> {
        let effort = |e: &EffortId| EventTopic::Effort { effort: e.clone() };
        let room = |e: &EffortId, r: &RoomNumber| EventTopic::Room {
            effort: e.clone(),
            room: r.clone(),
        };
        let rooms_of = |e: &EffortId| -> Vec<EventTopic> {
            held.get(e)
                .into_iter()
                .flatten()
                .map(|r| room(e, r))
                .collect()
        };
        let every_effort = || held.keys().map(effort).collect::<Vec<_>>();
        let mut topics: BTreeSet<EventTopic> = BTreeSet::new();
        match self {
            Self::EffortFolder { effort: e }
            | Self::AskLog { effort: e }
            | Self::Settled { effort: e } => {
                topics.extend([EventTopic::Home, effort(e)]);
            }
            Self::StatusRecord { effort: e, .. } | Self::PrFact { effort: e } => {
                topics.extend([EventTopic::Home, effort(e)]);
                topics.extend(rooms_of(e));
            }
            Self::RoomRecord { effort: e, room: r } | Self::SendLog { effort: e, room: r } => {
                topics.extend([EventTopic::Home, effort(e), room(e, r)]);
            }
            Self::Staged { effort: e, room: r } => {
                topics.extend([
                    EventTopic::Staged {
                        effort: e.clone(),
                        room: r.clone(),
                    },
                    room(e, r),
                ]);
            }
            Self::Display | Self::WatchState => {
                topics.insert(EventTopic::Home);
                topics.extend(every_effort());
            }
            Self::HarnessResult => {
                topics.insert(EventTopic::Environment);
                topics.extend(every_effort());
            }
            Self::Pairing | Self::PushSettings => {
                topics.insert(EventTopic::Environment);
            }
        }
        topics.into_iter().collect()
    }
}

/// The state file `path` is, or `None` when it names no topic.
pub fn classify(instance: &Instance, path: &Path) -> Option<StateFile> {
    let environment_wide = [
        (instance.display_state(), StateFile::Display),
        (instance.watchdog_state(), StateFile::WatchState),
        (instance.harness_result(), StateFile::HarnessResult),
        (instance.pairing_sessions(), StateFile::Pairing),
        (instance.push_settings(), StateFile::PushSettings),
    ];
    if let Some((_, file)) = environment_wide.into_iter().find(|(p, _)| p == path) {
        return Some(file);
    }
    if let Some(file) = classify_staged(instance, path) {
        return Some(file);
    }
    let parts = normal_parts(path.strip_prefix(instance.efforts_dir()).ok()?)?;
    let effort = EffortId::try_from(*parts.first()?).ok()?;
    let e = effort.as_str();
    let is =
        |named: Result<std::path::PathBuf, _>| named.is_ok_and(|p: std::path::PathBuf| p == path);
    if parts.len() == 1 {
        return Some(StateFile::EffortFolder { effort });
    }
    if is(instance.status_journal(e)) {
        return Some(StateFile::StatusRecord {
            effort,
            writer: Writer::main(),
        });
    }
    if is(instance.ask_log(e)) {
        return Some(StateFile::AskLog { effort });
    }
    if is(instance.pr_fact(e)) {
        return Some(StateFile::PrFact { effort });
    }
    if is(instance.settled_fact(e)) || is(instance.former_settled_fact(e)) {
        return Some(StateFile::Settled { effort });
    }
    if let Some(name) = parts.last().and_then(|f| f.strip_suffix(".jsonl"))
        && let Ok(orch) = AgentName::try_from(name)
        && is(instance.orch_status_journal(e, orch.as_str()))
    {
        return Some(StateFile::StatusRecord {
            effort,
            writer: Writer::orch(&orch),
        });
    }
    let room = parts.get(2).and_then(|r| RoomNumber::try_from(*r).ok())?;
    let r = room.as_str();
    if is(instance.room_journal(e, r)) || is(instance.room_dir(e, r)) {
        return Some(StateFile::RoomRecord { effort, room });
    }
    if is(instance.send_log(e, r)) {
        return Some(StateFile::SendLog { effort, room });
    }
    None
}

/// Each component of a relative path as UTF-8 text; `None` for any other
/// component.
fn normal_parts(rest: &Path) -> Option<Vec<&str>> {
    rest.components()
        .map(|c| match c {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect()
}

/// A room's staged items, beside the display state: `None` for any other
/// path.
fn classify_staged(instance: &Instance, path: &Path) -> Option<StateFile> {
    let parts = normal_parts(path.strip_prefix(instance.staged_dir()).ok()?)?;
    let effort = EffortId::try_from(*parts.first()?).ok()?;
    let room = RoomNumber::try_from(parts.get(1)?.strip_suffix(".json")?).ok()?;
    let named = instance.staged_items(effort.as_str(), room.as_str()).ok()?;
    (named == path).then_some(StateFile::Staged { effort, room })
}

/// Why the watcher could not start (RS-5): one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WatchError {
    /// The state directory, or a folder of state files in it, could not be
    /// made.
    #[error("{path}: {reason}")]
    Io {
        /// The directory.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// `notify` could not watch it.
    #[error("cannot watch {path}: {reason}")]
    Notify {
        /// The directory.
        path: String,
        /// Why, in one line.
        reason: String,
    },
}

impl WatchError {
    /// The refusal's kind: a watcher that cannot start is agent-flow's own
    /// fault.
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Internal
    }
}

/// The running watch: dropping it stops the watcher and its thread.
#[derive(Debug)]
pub struct StateWatcher {
    watcher: RecommendedWatcher,
    instance: Instance,
}

impl StateWatcher {
    /// The second look at `made`, a folder [`Change::Made`] named: every
    /// state file in it once it is watched (see the module doc); none when it
    /// is gone or cannot be read. It waits for the watcher's thread, so it is
    /// never called on it, nor on the async runtime.
    pub fn look_again(&self, made: &Path) -> Vec<StateFile> {
        // `notify` answers between two rounds of events, and a round ends by
        // watching the folders it told of. No answer: the watch has stopped.
        let _ = self.watcher.watched_paths();
        let mut files = Vec::new();
        walk(&self.instance, made, WALK_DEPTH, &mut |change| {
            if let Change::File(file) = change {
                files.push(file);
            }
        });
        files
    }
}

/// Watches the `Instance`'s state directory (made when absent, as its
/// efforts' and staged items' folders are) and calls
/// `on_change` on `notify`'s thread for every state file a change touches.
pub fn watch(
    instance: &Instance,
    mut on_change: impl FnMut(Change) + Send + 'static,
) -> Result<StateWatcher, WatchError> {
    let dir = instance.state_dir().to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|err| WatchError::Io {
        path: dir.display().to_string(),
        reason: first_line(&err),
    })?;
    let notify_error = |path: &Path, err: notify::Error| WatchError::Notify {
        path: path.display().to_string(),
        reason: first_line(&err),
    };
    // The folders that hold state files (`classify`), made when absent as
    // the state directory is: one made later would go unwatched.
    let folders = [instance.efforts_dir(), instance.staged_dir()];
    for folder in &folders {
        std::fs::create_dir_all(folder).map_err(|err| WatchError::Io {
            path: folder.display().to_string(),
            reason: first_line(&err),
        })?;
    }
    let watched = instance.clone();
    let instance = instance.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let Ok(event) = event else {
            on_change(Change::Lost);
            return;
        };
        if event.need_rescan() {
            on_change(Change::Lost);
        }
        if event.kind.is_access() {
            return;
        }
        // A folder made, or moved in, may hold files written before its watch.
        let made = matches!(
            event.kind,
            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
        );
        for path in &event.paths {
            if let Some(file) = classify(&instance, path) {
                on_change(Change::File(file));
            }
            if made && path.is_dir() {
                walk(&instance, path, WALK_DEPTH, &mut on_change);
                on_change(Change::Made(path.clone()));
            }
        }
    })
    .map_err(|err| notify_error(&dir, err))?;
    watcher
        .watch(&dir, RecursiveMode::NonRecursive)
        .map_err(|err| notify_error(&dir, err))?;
    for folder in &folders {
        watcher
            .watch(folder, RecursiveMode::Recursive)
            .map_err(|err| notify_error(folder, err))?;
    }
    Ok(StateWatcher {
        watcher,
        instance: watched,
    })
}

/// Reports every state file already inside a folder made after the watch
/// began, down to `depth` levels.
fn walk(instance: &Instance, dir: &Path, depth: usize, on_change: &mut impl FnMut(Change)) {
    let Some(depth) = depth.checked_sub(1) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(file) = classify(instance, &path) {
            on_change(Change::File(file));
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            walk(instance, &path, depth, on_change);
        }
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

    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::journal_write::{append_room_write, append_status_write};
    use crate::testing::{TestHome, effort, next, opened, room, room_create, writer};

    /// Every state-file kind is classified from the `Instance`'s own path;
    /// a file that names no topic is `None`.
    #[test]
    fn every_state_file_kind_is_classified() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = effort("acme-2026-12-12");
        let r = room("04");
        let es = e.as_str();
        let table = [
            (
                i.effort_dir(es).unwrap(),
                Some(StateFile::EffortFolder { effort: e.clone() }),
            ),
            (
                i.status_journal(es).unwrap(),
                Some(StateFile::StatusRecord {
                    effort: e.clone(),
                    writer: Writer::main(),
                }),
            ),
            (
                i.orch_status_journal(es, "alpha").unwrap(),
                Some(StateFile::StatusRecord {
                    effort: e.clone(),
                    writer: writer("orch:alpha"),
                }),
            ),
            (
                i.room_journal(es, "04").unwrap(),
                Some(StateFile::RoomRecord {
                    effort: e.clone(),
                    room: r.clone(),
                }),
            ),
            (
                i.room_dir(es, "04").unwrap(),
                Some(StateFile::RoomRecord {
                    effort: e.clone(),
                    room: r.clone(),
                }),
            ),
            (
                i.send_log(es, "04").unwrap(),
                Some(StateFile::SendLog {
                    effort: e.clone(),
                    room: r.clone(),
                }),
            ),
            (
                i.staged_items(es, "04").unwrap(),
                Some(StateFile::Staged {
                    effort: e.clone(),
                    room: r.clone(),
                }),
            ),
            (
                i.ask_log(es).unwrap(),
                Some(StateFile::AskLog { effort: e.clone() }),
            ),
            (
                i.pr_fact(es).unwrap(),
                Some(StateFile::PrFact { effort: e.clone() }),
            ),
            (
                i.settled_fact(es).unwrap(),
                Some(StateFile::Settled { effort: e.clone() }),
            ),
            (
                i.former_settled_fact(es).unwrap(),
                Some(StateFile::Settled { effort: e.clone() }),
            ),
            (i.display_state(), Some(StateFile::Display)),
            (i.watchdog_state(), Some(StateFile::WatchState)),
            (i.harness_result(), Some(StateFile::HarnessResult)),
            (i.pairing_sessions(), Some(StateFile::Pairing)),
            (i.push_settings(), Some(StateFile::PushSettings)),
            (i.operate_log(), None),
            (i.local_socket(), None),
            (i.secret_file(es, "1").unwrap(), None),
            (i.copies_dir(es).unwrap(), None),
            (i.orchs_dir(es).unwrap(), None),
            (i.config_file(), None),
        ];
        for (path, want) in table {
            assert_eq!(classify(i, &path), want, "{}", path.display());
        }
    }

    /// Each kind names its topics, fanning out to the efforts and rooms
    /// the caller holds.
    #[test]
    fn each_kind_names_its_topics() {
        let e = effort("acme-2026-12-12");
        let f = effort("beta-2026-12-12");
        let r = room("04");
        let held: Held = [(e.clone(), vec![r.clone()]), (f.clone(), Vec::new())].into();
        let home = EventTopic::Home;
        let env = EventTopic::Environment;
        let eff = |x: &EffortId| EventTopic::Effort { effort: x.clone() };
        let rm = EventTopic::Room {
            effort: e.clone(),
            room: r.clone(),
        };
        let staged = EventTopic::Staged {
            effort: e.clone(),
            room: r.clone(),
        };
        let table = [
            (
                StateFile::EffortFolder { effort: e.clone() },
                vec![home.clone(), eff(&e)],
            ),
            (
                StateFile::StatusRecord {
                    effort: e.clone(),
                    writer: Writer::main(),
                },
                vec![home.clone(), eff(&e), rm.clone()],
            ),
            (
                StateFile::RoomRecord {
                    effort: e.clone(),
                    room: r.clone(),
                },
                vec![home.clone(), eff(&e), rm.clone()],
            ),
            (
                StateFile::SendLog {
                    effort: e.clone(),
                    room: r.clone(),
                },
                vec![home.clone(), eff(&e), rm.clone()],
            ),
            (
                StateFile::Staged {
                    effort: e.clone(),
                    room: r.clone(),
                },
                vec![rm.clone(), staged],
            ),
            (
                StateFile::AskLog { effort: e.clone() },
                vec![home.clone(), eff(&e)],
            ),
            (
                StateFile::PrFact { effort: e.clone() },
                vec![home.clone(), eff(&e), rm.clone()],
            ),
            (
                StateFile::Settled { effort: f.clone() },
                vec![home.clone(), eff(&f)],
            ),
            (StateFile::Display, vec![home.clone(), eff(&e), eff(&f)]),
            (StateFile::WatchState, vec![home.clone(), eff(&e), eff(&f)]),
            (
                StateFile::HarnessResult,
                vec![eff(&e), eff(&f), env.clone()],
            ),
            (StateFile::Pairing, vec![env.clone()]),
            (StateFile::PushSettings, vec![env]),
        ];
        for (file, want) in table {
            assert_eq!(file.topics(&held), want, "{file:?}");
        }
    }

    /// The running watcher reports the Records the store appends: main's,
    /// an Orch's and a room's, even in folders made after the watch began.
    #[test]
    fn the_watcher_reports_each_append() {
        let home = TestHome::new();
        let i = &home.instance;
        let (tx, rx) = mpsc::channel();
        let _watcher = watch(i, move |change| {
            let _ = tx.send(change);
        })
        .unwrap();
        let e = opened(&home, "acme-2026-12-12");
        append_status_write(i, &e, &Writer::main(), next("x")).unwrap();
        append_status_write(
            i,
            &e,
            &writer("orch:alpha"),
            serde_json::from_value(serde_json::json!({ "verb": "group", "title": "A" })).unwrap(),
        )
        .unwrap();
        append_room_write(i, &e, &room("04"), room_create("t-r4")).unwrap();
        let want = [
            StateFile::StatusRecord {
                effort: e.clone(),
                writer: Writer::main(),
            },
            StateFile::StatusRecord {
                effort: e.clone(),
                writer: writer("orch:alpha"),
            },
            StateFile::RoomRecord {
                effort: e.clone(),
                room: room("04"),
            },
        ];
        let mut seen = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !want.iter().all(|w| seen.contains(w)) {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(Change::File(file)) => seen.push(file),
                Ok(Change::Lost | Change::Made(_)) => {}
                Err(_) => panic!("saw only {seen:?}"),
            }
        }
    }

    /// The files written into a new folder once it was walked and before it
    /// is watched, by `on_change` itself as it is told of the folder: the
    /// second look, asked for before they are there, waits for the watch and
    /// finds them, in a folder made meanwhile too, though no event tells of
    /// one written straight into the new folder. One written after the look
    /// is an event.
    #[test]
    fn a_file_written_between_a_new_folders_walk_and_its_watch_is_found_by_the_second_look() {
        let home = TestHome::new();
        let i = &home.instance;
        let e: EffortId = "acme-2026-12-12".parse().unwrap();
        let effort = i.effort_dir(e.as_str()).unwrap();
        let main = i.status_journal(e.as_str()).unwrap();
        let record = |r: &str| i.room_journal(e.as_str(), r).unwrap();
        let room_05 = i.room_dir(e.as_str(), "05").unwrap();
        let state_file = |path: &Path| classify(i, path).unwrap();
        let writes = [
            (effort.clone(), vec![main.clone(), record("04")]),
            (room_05.clone(), vec![record("05")]),
        ];

        let (tx, rx) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let mut late: BTreeMap<_, _> = writes.clone().into();
        let watcher = watch(i, move |change| {
            let _ = tx.send(change.clone());
            if let Change::Made(folder) = &change
                && let Some(files) = late.remove(folder)
            {
                // Held here, before the folder is watched, while the second
                // look is asked for.
                let _ = gate.recv();
                for file in files {
                    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                    std::fs::write(file, "x\n").unwrap();
                }
            }
        })
        .unwrap();
        for (folder, files) in writes {
            std::fs::create_dir(&folder).unwrap();
            let made = Change::Made(folder.clone());
            while rx.recv_timeout(Duration::from_secs(10)).unwrap() != made {}
            let (waited, found) = std::thread::scope(|scope| {
                let (done, looked) = mpsc::channel::<()>();
                let (watcher, folder) = (&watcher, &folder);
                let look = scope.spawn(move || {
                    let _done = done;
                    watcher.look_again(folder)
                });
                // Nothing is asserted in here: a panic would leave the gate
                // shut and the look waiting.
                let early = looked.recv_timeout(Duration::from_millis(200));
                go.send(()).unwrap();
                let waited = early == Err(mpsc::RecvTimeoutError::Timeout);
                (waited, look.join().unwrap())
            });
            assert!(waited, "the look ended before the folder was watched");
            for file in &files {
                assert!(found.contains(&state_file(file)), "{file:?}: {found:?}");
            }
            let told: Vec<Change> = rx.try_iter().collect();
            let straight = Change::File(state_file(&files[0]));
            assert!(!told.contains(&straight), "told by an event: {told:?}");
            // Written after the look: an event.
            std::fs::write(&files[0], "y\n").unwrap();
            while rx.recv_timeout(Duration::from_secs(10)).unwrap() != straight {}
        }

        std::fs::remove_dir_all(&effort).unwrap();
        assert_eq!(watcher.look_again(&effort), [], "gone is no error");
    }
}
