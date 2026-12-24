//! The store: the `Instance` and every file under the state and config
//! directories (spec "Crate: store"; RS-10). It is the only crate that
//! touches them, and every path it opens comes from the `Instance`.
//!
//! - [`instance`]: which agent-flow this process is, and every path, socket
//!   and port it uses.
//! - [`journal_write`]: `append_status_write` and `append_room_write`, the
//!   only way a Record is written (VRB-7, OP-7).
//! - [`journal_read`]: every journal and log read through the upgraders
//!   (OP-8), never rewritten.
//! - [`sources`]: effort discovery, and one effort's sources as the compiler
//!   takes them.
//! - [`live`]: `live_model`, the effort model a verb or a route reads (VRB-13).
//! - [`watcher`]: the file-system watcher, each state file to its topic.
//! - [`project_cache`]: the daemon's project cache, what it last saw of each
//!   T3 Project (ADR 0043; ticket 24).
//! - [`memory`]: giving freed memory back to the system after a read that
//!   allocates far more than it keeps (RS-9; ticket 35).
//!
//! The rest are stubs with frozen signatures, each filled by its feature
//! ticket. `live` and `sources` already call every reader among them, so
//! filling one edits neither (ownership decision C15).

pub mod instance;

pub mod journal_read;
pub mod journal_write;
pub mod live;
pub mod sources;
pub mod watcher;

pub mod allowed;
pub mod ask_log;
pub mod display;
pub mod documents;
pub mod harness_result;
pub mod history;
pub mod legacy;
pub mod lookup;
pub mod media;
pub mod memory;
pub mod operate_log;
pub mod pairing;
pub mod pr_fact;
pub mod project_cache;
pub mod push_keys;
pub mod push_settings;
pub mod secrets;
pub mod send_log;
pub mod settled;
pub mod staged;
pub mod watch_state;

/// What the store's own tests share: a test instance in a fresh temp home
/// with a test clock, removed when dropped, and ops built from JSON.
#[cfg(test)]
pub(crate) mod testing {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use agent_flow_schema::room_record::RoomOp;
    use agent_flow_schema::status_record::StatusOp;
    use agent_flow_schema::vocab::{EffortId, RoomNumber, Writer};
    use serde_json::{Value, json};

    use crate::instance::Instance;

    /// The test clock's first reading.
    pub const T0: u64 = 1_765_500_000_000;

    /// A test instance under its own temp home.
    pub struct TestHome {
        /// The instance.
        pub instance: Instance,
        root: PathBuf,
        clock: PathBuf,
    }

    impl TestHome {
        /// A fresh home, its clock at [`T0`].
        pub fn new() -> Self {
            // Short: the daemon's socket under it must fit a unix socket path.
            let id = uuid::Uuid::new_v4().simple().to_string();
            let root = std::env::temp_dir().join(format!("af-{}", &id[..12]));
            std::fs::create_dir_all(&root).unwrap();
            let clock = root.join("clock");
            std::fs::write(&clock, T0.to_string()).unwrap();
            let env: BTreeMap<String, String> = [
                ("AGENT_FLOW_MODE", "test"),
                ("HOME", root.to_str().unwrap()),
                ("AGENT_FLOW_TEST_API_PORT", "45180"),
                ("AGENT_FLOW_TEST_PROTOTYPE_PORT", "45181"),
                ("AGENT_FLOW_TEST_CLOCK", clock.to_str().unwrap()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
            let instance = Instance::from_env(&env).unwrap();
            // This Environment's id, which every write checks (ADR 0031).
            let environment = instance.t3_environment_id_file();
            std::fs::create_dir_all(environment.parent().unwrap()).unwrap();
            std::fs::write(&environment, "box\n").unwrap();
            Self {
                instance,
                root,
                clock,
            }
        }

        /// Sets the test clock.
        pub fn set_clock(&self, millis: u64) {
            std::fs::write(&self.clock, millis.to_string()).unwrap();
        }

        /// Writes `text` at `path`, making its folder.
        pub fn put(&self, path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for TestHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// The file's bytes, or `None` when it does not exist.
    pub fn bytes(path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }

    /// An effort id.
    pub fn effort(id: &str) -> EffortId {
        EffortId::try_from(id).unwrap()
    }

    /// A writer.
    pub fn writer(w: &str) -> Writer {
        Writer::try_from(w).unwrap()
    }

    /// A room number.
    pub fn room(r: &str) -> RoomNumber {
        RoomNumber::try_from(r).unwrap()
    }

    /// A Status Record op from its JSON.
    pub fn op(value: Value) -> StatusOp {
        serde_json::from_value(value).unwrap()
    }

    /// Main's `open`, main on thread `thread`.
    pub fn open(thread: &str) -> StatusOp {
        op(
            json!({ "verb": "open", "repoRoot": "/r", "scratchDir": "/r/.scratch",
            "environment": "box", "main": { "harness": "claude-t3", "threadId": thread } }),
        )
    }

    /// A `next` op.
    pub fn next(line: &str) -> StatusOp {
        op(json!({ "verb": "next", "line": line }))
    }

    /// Room 04's `create` on thread `thread`.
    pub fn room_create(thread: &str) -> RoomOp {
        serde_json::from_value(json!({ "verb": "create",
            "address": { "harness": "claude-t3", "threadId": thread },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": "decision:04", "name": "room-4", "kind": "grilling", "type": "technical",
            "resolvedPath": "/r/.scratch/RESOLVED-04.md" }))
        .unwrap()
    }

    /// Opens `effort` through the store.
    pub fn opened(home: &TestHome, id: &str) -> EffortId {
        let e = effort(id);
        crate::journal_write::append_status_write(
            &home.instance,
            &e,
            &Writer::main(),
            open("t-main"),
        )
        .unwrap();
        e
    }
}
