//! Record versions and their upgraders (OP-8, DRL-4; ADR 0002, 0032).
//!
//! Every write carries the schema version store stamped. A new op or a new
//! optional field stays within [`CURRENT_VERSION`]; a breaking change ships
//! a pure upgrader here. Files are never rewritten: an older line is
//! upgraded each time it is read, and a retired field is dropped on read.
//! A line matt-board wrote (at [`MATT_BOARD_VERSION`]) is a Legacy line
//! ([`ReadLine::is_legacy`]); a line an older agent-flow wrote is upgraded
//! and stays current, so a later version bump turns no agent-flow effort
//! Legacy (ADR 0032).
//!
//! **1 → 2: matt-board's journals as Legacy efforts.** Every line matt-board
//! wrote carries `v: 1`, so its journals read as Legacy efforts through this
//! one upgrader (ADR 0032). It drops:
//!
//! - what the Mod era stamped: `profileDir`, `mainSessionId`, `pid` and
//!   `procStart` on `open`, and a room's or a Send's whole `address`
//!   (`profileDir`, `mainSessionId`, `team`, `pid`, `procStart`);
//! - the `main-session` lines (the Session chain; `main-thread` replaces it)
//!   and the `lane-cap` lines (the lane cap retired), whole;
//!
//! and reads an answer "via transcript" as "via conversation". `TICK-MISSING`
//! and `TICK-EXPIRING` rows read unchanged (DRL-4).
//!
//! **The fields a v1 line cannot carry.** Each is an `Option` whose `///`
//! says "absent only on a Legacy line"; the op's `check()` requires it, and
//! `check()` gates every new write, never a replay:
//!
//! | Op | Fields |
//! |---|---|
//! | `open` | `environment`, `main` |
//! | `attach` | `thread` (a Sub-session's), `agent`, `harness`, `brief` (a Sub-session's) |
//! | `ask-open` | `card` |
//! | `ask-closed` | `ask`, `via` (and `ticket`, which only a Legacy line carries) |
//! | room `create` | `address`, `agent` |
//! | room `patch` | `address` |
//! | Send log `send` | `address` |
//!
//! A line at a version newer than this agent-flow (after a rollback) is
//! refused, saying so.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::ReadRefused;
use crate::journal::JournalKind;
use crate::logs::{AskLogLine, OperateLogLine, SendLogLine};
use crate::room_record::RoomWrite;
use crate::status_record::StatusWrite;

/// The schema version this agent-flow writes and reads.
pub const CURRENT_VERSION: u32 = 2;

/// matt-board's version: a line at or below it is a Legacy line.
pub const MATT_BOARD_VERSION: u32 = 1;

/// The version of this build, as `--version`, the daemon and `check` report
/// it. The Release sets `AGENT_FLOW_VERSION` to the workspace version plus the
/// short commit (REL-4); any other build reports the workspace version.
pub const BUILD_VERSION: &str = match option_env!("AGENT_FLOW_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// What one upgrader does to one line: the line at its next version, or
/// `None` when the version retires the line whole. A reason when it cannot.
pub type UpgradeStep =
    fn(Map<String, Value>, JournalKind) -> Result<Option<Map<String, Value>>, String>;

/// One registered upgrader: pure, from one version to the next.
#[derive(Debug, Clone, Copy)]
pub struct Upgrader {
    /// The version it reads.
    pub from: u32,
    /// The version it writes.
    pub to: u32,
    /// The step.
    pub upgrade: UpgradeStep,
}

/// Every registered upgrader, oldest first.
pub const UPGRADERS: [Upgrader; 1] = [Upgrader {
    from: MATT_BOARD_VERSION,
    to: 2,
    upgrade: from_matt_board,
}];

/// The fields of the Mod era that a matt-board address or `open` carried
/// (ADR 0008, 0030, 0032), dropped on read.
pub const MOD_ERA_FIELDS: [&str; 5] = ["profileDir", "mainSessionId", "team", "pid", "procStart"];

/// The Status Record verbs agent-flow retired whole, dropped on read:
/// `main-session` (the Session chain; `main-thread` replaces it) and
/// `lane-cap` (the lane cap retired, ADR 0027, 0033).
pub const RETIRED_STATUS_VERBS: [&str; 2] = ["main-session", "lane-cap"];

/// One line, read and upgraded to the current version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLine<T> {
    /// The line at the current version.
    pub write: T,
    /// The version it was written at: at most [`MATT_BOARD_VERSION`] for a Legacy line.
    pub from: u32,
}

impl<T> ReadLine<T> {
    /// Whether matt-board wrote the line: a Legacy line, whose effort is a
    /// Legacy effort (ADR 0032).
    pub fn is_legacy(&self) -> bool {
        self.from <= MATT_BOARD_VERSION
    }
}

/// A line brought to the current version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgraded {
    /// The line at the current version.
    pub line: Map<String, Value>,
    /// The version it was written at.
    pub from: u32,
}

/// One parsed line brought to the current version, or `None` when an
/// upgrader retired it whole. Pure.
pub fn upgrade(raw: Value, kind: JournalKind) -> Result<Option<Upgraded>, ReadRefused> {
    let Value::Object(mut line) = raw else {
        return Err(ReadRefused::NotAnObject);
    };
    let from = line
        .get("v")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(ReadRefused::NoVersion)?;
    if from > CURRENT_VERSION {
        return Err(ReadRefused::Newer {
            found: from,
            current: CURRENT_VERSION,
        });
    }
    let mut v = from;
    while v < CURRENT_VERSION {
        let step = UPGRADERS
            .iter()
            .find(|u| u.from == v && u.to > v)
            .ok_or(ReadRefused::NoUpgrade { from: v })?;
        match (step.upgrade)(line, kind) {
            Ok(Some(next)) => line = next,
            Ok(None) => return Ok(None),
            Err(reason) => {
                return Err(ReadRefused::Upgrade {
                    from: v,
                    reason: reason.into(),
                });
            }
        }
        line.insert("v".to_owned(), Value::from(step.to));
        v = step.to;
    }
    Ok(Some(Upgraded { line, from }))
}

/// Read one journal or log line of `kind`: parse, upgrade, then validate as
/// the current shape. `Ok(None)` when the line was retired whole on read.
fn read_line<T: DeserializeOwned>(
    text: &str,
    kind: JournalKind,
) -> Result<Option<ReadLine<T>>, ReadRefused> {
    let raw: Value = serde_json::from_str(text).map_err(|err| ReadRefused::not_json(&err))?;
    let Some(Upgraded { line, from }) = upgrade(raw, kind)? else {
        return Ok(None);
    };
    let write =
        serde_json::from_value(Value::Object(line)).map_err(|err| ReadRefused::invalid(&err))?;
    Ok(Some(ReadLine { write, from }))
}

/// Read one Status Record journal line (OP-8).
pub fn read_status_write(text: &str) -> Result<Option<ReadLine<StatusWrite>>, ReadRefused> {
    read_line(text, JournalKind::Status)
}

/// Read one room Record journal line (OP-8).
pub fn read_room_write(text: &str) -> Result<Option<ReadLine<RoomWrite>>, ReadRefused> {
    read_line(text, JournalKind::Room)
}

/// Read one Send log line (OP-8).
pub fn read_send_log_line(text: &str) -> Result<Option<ReadLine<SendLogLine>>, ReadRefused> {
    read_line(text, JournalKind::Send)
}

/// Read one ask log line.
pub fn read_ask_log_line(text: &str) -> Result<Option<ReadLine<AskLogLine>>, ReadRefused> {
    read_line(text, JournalKind::Ask)
}

/// Read one operate log line.
pub fn read_operate_log_line(text: &str) -> Result<Option<ReadLine<OperateLogLine>>, ReadRefused> {
    read_line(text, JournalKind::Operate)
}

// ---------------------------------------------------------------------------
// 1 → 2: matt-board's journals as Legacy efforts

fn from_matt_board(
    mut line: Map<String, Value>,
    kind: JournalKind,
) -> Result<Option<Map<String, Value>>, String> {
    match kind {
        JournalKind::Status => {
            let Some(Value::Object(op)) = line.get_mut("op") else {
                return Err("a write has no op".to_owned());
            };
            let verb = op.get("verb").and_then(Value::as_str).unwrap_or_default();
            if RETIRED_STATUS_VERBS.contains(&verb) {
                return Ok(None);
            }
            if verb == "open" {
                drop_mod_era(op);
            }
        }
        JournalKind::Room => {
            let Some(Value::Object(op)) = line.get_mut("op") else {
                return Err("a write has no op".to_owned());
            };
            op.remove("address");
            if let Some(Value::Object(patch)) = op.get_mut("patch") {
                via_conversation(patch);
            }
        }
        JournalKind::Send => {
            line.remove("address");
        }
        JournalKind::Ask | JournalKind::Operate => {
            return Err("matt-board kept no such log".to_owned());
        }
    }
    Ok(Some(line))
}

/// Drops the Mod era's fields from an object.
fn drop_mod_era(object: &mut Map<String, Value>) {
    for field in MOD_ERA_FIELDS {
        object.remove(field);
    }
}

/// Reads every Card answer "via transcript" in a room patch as "via conversation".
fn via_conversation(patch: &mut Map<String, Value>) {
    let Some(Value::Array(cards)) = patch.get_mut("cards") else {
        return;
    };
    for card in cards {
        let via = card
            .get_mut("answer")
            .and_then(|answer| answer.get_mut("via"))
            .and_then(Value::as_object_mut);
        if let Some(via) = via
            && via.get("kind").and_then(Value::as_str) == Some("transcript")
        {
            via.insert("kind".to_owned(), Value::from("conversation"));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde_json::{Value, json};

    use super::*;
    use crate::logs::SendLogLine;
    use crate::room_record::{AnswerVia, RoomOp};
    use crate::status_record::StatusOp;
    use crate::vocab::Diagnosis;

    const EFFORT: &str = "old-shape-fx-2026-10-07";
    const SESSION: &str = "424b30e6-fd2a-43e9-9bb1-d018575d0df0";

    fn v1(writer: &str, op: Value) -> String {
        json!({ "v": 1, "at": 1_793_702_560_551_u64, "effort": EFFORT, "writer": writer, "op": op })
            .to_string()
    }

    fn v2(writer: &str, op: Value) -> Value {
        json!({ "v": 2, "at": 1_793_702_560_551_u64, "effort": EFFORT, "writer": writer, "op": op })
    }

    /// A matt-board Status Record line of each old shape reads as a Legacy
    /// line of the current shape, the Mod era dropped. Each case names its
    /// matt-board origin; its free text is placeholder text of the same shape.
    #[test]
    fn a_matt_board_status_line_of_each_shape_upgrades() {
        let old_mod_era = json!({ "verb": "open", "repoRoot": "/home/u/repo", "scratchDir": "/home/u/repo/.scratch/fx",
            "profileDir": "/home/u/.claude-claude:work2", "mainSessionId": SESSION, "title": "Placeholder title",
            "pid": 560_519, "procStart": "294892046" });
        let open = json!({ "verb": "open", "repoRoot": "/home/u/repo", "scratchDir": "/home/u/repo/.scratch/fx", "title": "Placeholder title" });
        let lane = json!({ "verb": "attach", "name": "Lane-01-Contract", "role": "lane", "ticket": "build:01",
            "agentId": "aLane-01-Contract-db76c08ef5f01eb0", "worktree": "/home/u/repo/.worktrees/B01",
            "branch": "feat/x-B01", "base": "integration/x" });
        let cases: Vec<(&str, Value, Option<Value>)> = vec![
            // from matt-board schema/src/status-record.ts OpenOp, before ADR 0008 (test/seam1/31-old-shape.test.ts OLD_PROCESS)
            ("open, pid and procStart", old_mod_era, Some(open.clone())),
            // from matt-board schema/src/status-record.ts OpenOp, after ADR 0008
            (
                "open, profile dir and session id",
                json!({ "verb": "open", "repoRoot": "/home/u/repo",
                "scratchDir": "/home/u/repo/.scratch/fx", "profileDir": "/home/u/.claude", "mainSessionId": SESSION,
                "title": "Placeholder title" }),
                Some(open),
            ),
            // from matt-board schema/src/status-record.ts MainSessionOp, before ADR 0008: the Session chain, dropped whole
            (
                "main-session, pid and procStart",
                json!({ "verb": "main-session", "sessionId": SESSION, "pid": 560_519,
                "procStart": "294892046" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts MainSessionOp
            (
                "main-session",
                json!({ "verb": "main-session", "sessionId": SESSION }),
                None,
            ),
            // from matt-board schema/src/status-record.ts LaneCapOp (drill ticket 06): the lane cap retired (ADR 0027, 0033)
            ("lane-cap", json!({ "verb": "lane-cap", "cap": 6 }), None),
            // from matt-board schema/src/status-record.ts AttachOp, a lane with its address (ADR 0016)
            ("attach, a lane's address", lane.clone(), Some(lane)),
            // from matt-board schema/src/status-record.ts AttachOp, before agent ids (test/seam1/31-old-shape.test.ts)
            (
                "attach, bare",
                json!({ "verb": "attach", "name": "Domain-01-Placeholder", "role": "room", "ticket": "decision:01" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts AttachOp, a room with the id its Agent call returned
            (
                "attach, a room's agent id",
                json!({ "verb": "attach", "name": "Domain-01-Placeholder", "role": "room", "ticket": "decision:01",
                    "agentId": "aDomain-01-Placeholder-4328cb00e5cf3d06" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts StateOp, a bare state
            (
                "state, bare",
                json!({ "verb": "state", "ticket": "decision:01", "state": "claimed" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts StateOp, a state with a note only
            (
                "state, note",
                json!({ "verb": "state", "ticket": "build:01", "state": "working", "note": "placeholder note" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts TicketOp with **Owns:** and a Stage
            (
                "ticket, owns and stage",
                json!({ "verb": "ticket", "path": "/home/u/repo/.scratch/fx/build-issues/01-x.md",
                "size": "L", "stage": "0", "id": "build:01", "title": "Placeholder title", "type": null, "blockers": [],
                "owns": ["docs/agents/patterns.md", "packages/infra/"] }),
                None,
            ),
            // from matt-board schema/src/status-record.ts TicketOp in a master build (its Group)
            (
                "ticket, group",
                json!({ "verb": "ticket", "path": "/home/u/repo/.scratch/fx/build-issues/12-x.md",
                "size": "L", "group": "Orch-G7-Placeholder", "id": "build:12", "title": "Placeholder title", "type": null,
                "blockers": [] }),
                None,
            ),
            // from matt-board schema/src/status-record.ts TicketOp before sizes
            (
                "ticket, no size",
                json!({ "verb": "ticket", "path": "/home/u/repo/.scratch/fx/issues/05-x.md",
                "id": "decision:05", "title": "Placeholder title", "type": "grilling", "blockers": ["decision:01"] }),
                None,
            ),
            // from matt-board schema/src/status-record.ts StateOp, blocked with --waits-on (ADR 0023)
            (
                "state, waits-on",
                json!({ "verb": "state", "ticket": "build:19", "state": "blocked", "note": "placeholder note",
                "waitsOn": "decision:07" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts StateOp, resolved as research
            (
                "state, research",
                json!({ "verb": "state", "ticket": "decision:04", "state": "resolved",
                "resolution": { "kind": "research", "path": "/home/u/repo/DESIGN.md" } }),
                None,
            ),
            // from matt-board schema/src/status-record.ts StateOp, accepted with a SHA
            (
                "state, sha",
                json!({ "verb": "state", "ticket": "build:34", "state": "accepted", "sha": "d633498d9c",
                "note": "placeholder note" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts AskOpenOp, a hard stop on one ticket (ADR 0023)
            (
                "ask-open, a ticket's hard stop",
                json!({ "verb": "ask-open", "kind": "hard-stop", "ticket": "build:58" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts AskOpenOp, the ask that names no ticket
            (
                "ask-open, fyi",
                json!({ "verb": "ask-open", "kind": "fyi" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts AskClosedOp, by ticket
            (
                "ask-closed, by ticket",
                json!({ "verb": "ask-closed", "ticket": "build:59" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts AskClosedOp, the ask that names no ticket
            ("ask-closed, bare", json!({ "verb": "ask-closed" }), None),
            // from matt-board schema/src/status-record.ts DelegateOp
            (
                "delegate",
                json!({ "verb": "delegate", "ticket": "build:12", "orch": "Orch-G7-Placeholder" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts DetachOp
            (
                "detach",
                json!({ "verb": "detach", "name": "Exp-09-Placeholder" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts NextOp
            (
                "next",
                json!({ "verb": "next", "line": "placeholder next line" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts DocumentsOp
            (
                "documents",
                json!({ "verb": "documents", "paths": ["/home/u/repo/.scratch/fx/map.md"] }),
                None,
            ),
            // from matt-board schema/src/status-record.ts PrOpenOp
            (
                "pr-open",
                json!({ "verb": "pr-open", "url": "https://github.com/o/repo/pull/1284" }),
                None,
            ),
            // from matt-board schema/src/status-record.ts DrillOp with a retired TICK-MISSING row (DRL-4)
            (
                "drill, a retired row",
                json!({ "verb": "drill", "code": 1, "rows": [
                { "subject": "decision:10", "diagnosis": "OFFLINE", "rung": 2, "reason": "placeholder reason" },
                { "subject": "main", "diagnosis": "TICK-MISSING", "reason": "placeholder reason" }] }),
                None,
            ),
        ];
        for (name, old, expected) in cases {
            let read = read_status_write(&v1("main", old.clone()))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let dropped = old["verb"] == "main-session" || old["verb"] == "lane-cap";
            let Some(read) = read else {
                assert!(dropped, "{name}: dropped");
                continue;
            };
            assert!(!dropped, "{name}: kept");
            assert!(read.is_legacy(), "{name}");
            assert_eq!(read.from, MATT_BOARD_VERSION);
            let want = v2("main", expected.unwrap_or(old));
            assert_eq!(serde_json::to_value(&read.write).unwrap(), want, "{name}");
        }
    }

    /// An Orch's own Status Record line reads as written (matt-board's master build).
    #[test]
    fn a_matt_board_orch_line_upgrades() {
        let cases = [
            // from matt-board schema/src/status-record.ts GroupOp, an Orch's first write
            json!({ "verb": "group", "title": "Placeholder Group title" }),
            // from matt-board schema/src/status-record.ts NextOp, written by an Orch
            json!({ "verb": "next", "line": "placeholder next line" }),
        ];
        for op in cases {
            let read = read_status_write(&v1("orch:Orch-G7-Placeholder", op.clone()))
                .unwrap()
                .unwrap();
            assert!(read.is_legacy());
            assert_eq!(
                serde_json::to_value(&read.write).unwrap(),
                v2("orch:Orch-G7-Placeholder", op)
            );
        }
    }

    /// The retired TICK rows read in a Legacy drill record (DRL-4).
    #[test]
    fn a_retired_diagnosis_reads_in_a_legacy_record() {
        let line = v1(
            "main",
            json!({ "verb": "drill", "code": 1, "rows": [
            { "subject": "main", "diagnosis": "TICK-EXPIRING", "reason": "placeholder reason" }] }),
        );
        let read = read_status_write(&line).unwrap().unwrap();
        let StatusOp::Drill(drill) = read.write.op else {
            panic!("a drill")
        };
        assert_eq!(drill.rows[0].diagnosis, Diagnosis::TickExpiring);
        assert!(drill.rows[0].diagnosis.is_retired());
    }

    /// A matt-board room Record line of each old shape reads, its Mod-era address dropped.
    #[test]
    fn a_matt_board_room_line_of_each_shape_upgrades() {
        let old_address = json!({ "profileDir": "/home/u/.claude", "mainSessionId": SESSION, "team": "matt-flow-x",
            "pid": 4242, "procStart": "123456789" });
        let address = json!({ "profileDir": "/home/u/.claude", "mainSessionId": SESSION });
        let create = |address: Value, typed: bool| {
            let mut op = json!({ "verb": "create", "address": address, "ticket": "decision:02", "name": "Domain-02-Placeholder",
                "kind": "grilling", "resolvedPath": "/home/u/repo/.scratch/fx/RESOLVED-02.md" });
            if typed {
                op["type"] = json!("domain");
            }
            op
        };
        let mut create_out = create(Value::Null, true);
        create_out.as_object_mut().unwrap().remove("address");
        let mut untyped_out = create(Value::Null, false);
        untyped_out.as_object_mut().unwrap().remove("address");
        let patch = |address: Value, via: &str| {
            let via = if via == "wrap-up" {
                json!({ "kind": via, "n": 2 })
            } else {
                json!({ "kind": via })
            };
            json!({ "verb": "patch", "address": address, "patch": {
            "status": "waiting", "handled": 1, "cards": [{ "id": "2.1", "round": 1, "title": "Placeholder title",
                "answer": { "choice": { "kind": "option", "option": "A" }, "via": via } }] } })
        };
        let mut wrap_up_out = patch(Value::Null, "wrap-up");
        wrap_up_out.as_object_mut().unwrap().remove("address");
        let mut patch_out = patch(Value::Null, "conversation");
        patch_out.as_object_mut().unwrap().remove("address");
        let cases = [
            // from matt-board schema/src/room-record.ts RoomCreateOp, before ADR 0008 (team, pid, procStart; before room types)
            (
                "create, team, pid and procStart",
                create(old_address.clone(), false),
                untyped_out,
            ),
            // from matt-board schema/src/room-record.ts RoomCreateOp with a type (ADR 0013)
            ("create, typed", create(address.clone(), true), create_out),
            // from matt-board schema/src/room-record.ts RoomPatchOp, an answer taken under a Wrap up
            (
                "patch, via wrap-up",
                patch(address.clone(), "wrap-up"),
                wrap_up_out,
            ),
            // from matt-board schema/src/room-record.ts RoomPatchOp, an answer "via transcript", before ADR 0008
            (
                "patch, via transcript",
                patch(old_address, "transcript"),
                patch_out.clone(),
            ),
            // from matt-board schema/src/room-record.ts RoomPatchOp, an answer "via transcript"
            (
                "patch, via transcript after ADR 0008",
                patch(address, "transcript"),
                patch_out,
            ),
        ];
        for (name, old, want) in cases {
            let read = read_room_write(&v1("room:02", old))
                .unwrap_or_else(|e| panic!("{name}: {e}"))
                .unwrap();
            assert!(read.is_legacy(), "{name}");
            assert_eq!(
                serde_json::to_value(&read.write).unwrap(),
                v2("room:02", want),
                "{name}"
            );
            if let RoomOp::Patch(op) = &read.write.op
                && name.contains("transcript")
            {
                let card = &op.patch.cards.as_ref().unwrap()[0];
                assert_eq!(
                    card.answer.as_ref().unwrap().as_ref().unwrap().via,
                    AnswerVia::Conversation
                );
            }
        }
    }

    /// A matt-board Send log line reads, its Mod-era address dropped.
    #[test]
    fn a_matt_board_send_line_upgrades() {
        // from matt-board schema/src/send-log.ts SendLine, before ADR 0008 (test/seam1/31-old-shape.test.ts)
        let send = json!({ "v": 1, "type": "send", "n": 1, "at": 5,
            "address": { "profileDir": "/home/u/.claude", "mainSessionId": SESSION, "team": "t", "pid": 1, "procStart": "2" },
            "actions": [{ "kind": "answer", "card": "1.1", "answer": { "kind": "accept" } }] });
        let read = read_send_log_line(&send.to_string()).unwrap().unwrap();
        assert!(read.is_legacy());
        assert_eq!(
            serde_json::to_value(&read.write).unwrap(),
            json!({ "type": "send", "v": 2, "n": 1, "at": 5,
            "actions": [{ "kind": "answer", "card": "1.1", "answer": { "kind": "accept" } }] })
        );
        // from matt-board schema/src/send-log.ts DeliveredLine
        let delivered = read_send_log_line(r#"{"v":1,"type":"delivered","n":1,"at":9}"#)
            .unwrap()
            .unwrap();
        assert!(matches!(delivered.write, SendLogLine::Delivered { .. }));
    }

    /// A current line reads untouched and is not Legacy.
    #[test]
    fn a_current_line_reads_untouched() {
        let line = json!({ "v": 2, "at": 1, "effort": EFFORT, "writer": "main", "op": { "verb": "next", "line": "x" } });
        let read = read_status_write(&line.to_string()).unwrap().unwrap();
        assert!(!read.is_legacy());
        assert_eq!(read.from, CURRENT_VERSION);
        assert_eq!(serde_json::to_value(&read.write).unwrap(), line);
    }

    /// A line that cannot be read is refused with one line saying why.
    #[test]
    fn an_unreadable_line_is_refused_with_one_line() {
        let table = [
            ("not json", "not JSON: expected ident at line 1 column 2"),
            ("[1]", "a write is not a JSON object"),
            (r#"{"op":{}}"#, "a write has no schema version"),
            (r#"{"v":-1}"#, "a write has no schema version"),
            (
                r#"{"v":3,"op":{}}"#,
                "written by a newer agent-flow: schema version 3, and this one reads up to version 2",
            ),
            (
                r#"{"v":0,"op":{}}"#,
                "no upgrade from schema version 0 in this agent-flow",
            ),
            (
                r#"{"v":1}"#,
                "cannot upgrade from schema version 1: a write has no op",
            ),
        ];
        for (line, expected) in table {
            assert_eq!(
                read_status_write(line).unwrap_err().to_string(),
                expected,
                "{line}"
            );
        }
        assert_eq!(
            read_ask_log_line(r#"{"v":1,"type":"stored"}"#)
                .unwrap_err()
                .to_string(),
            "cannot upgrade from schema version 1: matt-board kept no such log"
        );
        let err = read_status_write(&v1(
            "main",
            json!({ "verb": "next", "line": "x", "bogus": 1 }),
        ))
        .unwrap_err();
        assert!(
            err.to_string().starts_with("unknown field `bogus`"),
            "{err}"
        );
        assert_eq!(err.to_string().lines().count(), 1);
    }

    /// A line that holds a value in the wrong shape is refused without the
    /// value (RS-11): a Card answer, a Send's text, an unknown vocabulary
    /// word, a number or a boolean never reaches a refusal the daemon logs.
    #[test]
    fn a_refused_line_never_quotes_its_values() {
        let secret = "Placeholder answer text that must never be logged ".repeat(4);
        let table = [
            // from matt-board schema/src/room-record.ts RoomPatchOp, an answer given as bare text
            (
                "answer as a string",
                read_room_write(&v1(
                    "room:02",
                    json!({ "verb": "patch", "patch": { "cards": [{ "id": "2.1", "round": 1,
                        "title": "Placeholder title", "answer": secret }] } }),
                ))
                .err(),
            ),
            // from matt-board schema/src/room-record.ts RoomCreateOp, a room type no matt-board wrote
            (
                "unknown vocabulary word",
                read_room_write(&v1(
                    "room:02",
                    json!({ "verb": "create", "ticket": "decision:02", "name": "Room-02",
                        "kind": "grilling", "type": secret, "resolvedPath": "/home/u/r.md" }),
                ))
                .err(),
            ),
            (
                "a newtype refusing a value",
                read_status_write(&v1(
                    "main",
                    json!({ "verb": "next", "line": format!("{secret}\nsecond") }),
                ))
                .err(),
            ),
            (
                "not JSON",
                read_status_write(&format!("{{\"v\":1,{secret}")).err(),
            ),
        ];
        let numbers = [
            // from matt-board schema/src/room-record.ts AnswerChoice text, given as a number
            (
                "a number for a text",
                read_room_write(&v1(
                    "room:02",
                    json!({ "verb": "patch", "patch": { "cards": [{ "id": "2.1", "answer": {
                        "choice": { "kind": "text", "text": 987_654_321 }, "via": { "kind": "conversation" } } }] } }),
                ))
                .err(),
                "987654321",
            ),
            (
                "a fraction for a text",
                read_room_write(&v1(
                    "room:02",
                    json!({ "verb": "patch", "patch": { "cards": [{ "id": "2.1", "title": 98_765.432_1 }] } }),
                ))
                .err(),
                "98765",
            ),
            (
                "a boolean for a text",
                read_status_write(&v1("main", json!({ "verb": "next", "line": true }))).err(),
                "true",
            ),
        ];
        let texts = table.map(|(name, err)| (name, err, "Placeholder answer"));
        for (name, err, value) in texts.into_iter().chain(numbers) {
            let Some(err) = err else {
                panic!("{name}: read");
            };
            let text = err.to_string();
            assert!(!text.contains(value), "{name}: {text}");
            assert_eq!(text.lines().count(), 1, "{name}: {text}");
        }
    }

    /// A matt-board room line reads with matt-board's own limits, though a
    /// new write is held to the strict ones.
    #[test]
    fn a_legacy_room_line_keeps_matt_board_limits() {
        let option = format!("Option {} with\na second line", "x".repeat(150));
        let table = [
            // from matt-board schema/src/room-record.ts RoomCreateOp: name is z.string().min(1).max(256)
            json!({ "verb": "create", "ticket": "decision:02", "name": "Room 02 (any text)",
                "kind": "grilling", "type": "technical", "resolvedPath": "/home/u/r.md" }),
            // from matt-board schema/src/room-record.ts ExploreRow: option is z.string().min(1).max(200)
            json!({ "verb": "patch", "patch": { "cards": [{ "id": "2.1", "round": 1, "title": "Placeholder title",
                "explore": { "rows": [{ "option": option, "pros": "", "cons": "" }] } }] } }),
        ];
        for op in table {
            let read = read_room_write(&v1("room:02", op.clone()))
                .unwrap_or_else(|e| panic!("{op}: {e}"))
                .unwrap();
            assert!(read.is_legacy());
            let refused = match &read.write.op {
                RoomOp::Create(create) => create.check(),
                RoomOp::Patch(patch) => patch.patch.check(),
            };
            let refused = refused.unwrap_err().to_string();
            assert!(
                refused.starts_with("name:") || refused.starts_with("explore:"),
                "{refused}"
            );
        }
    }

    /// Only a matt-board line is Legacy: a line agent-flow wrote stays current
    /// after any later version bump (ADR 0032).
    #[test]
    fn only_a_matt_board_line_is_legacy() {
        let line = |from| ReadLine { write: (), from };
        assert!(line(MATT_BOARD_VERSION).is_legacy());
        for from in MATT_BOARD_VERSION + 1..=10 {
            assert!(!line(from).is_legacy(), "v{from}");
        }
    }

    /// The upgraders run in order from each version, and each starts where the last ended.
    #[test]
    fn the_upgraders_chain_to_the_current_version() {
        let mut v = MATT_BOARD_VERSION;
        for u in UPGRADERS {
            assert_eq!(u.from, v);
            assert_eq!(u.to, v + 1);
            v = u.to;
        }
        assert_eq!(v, CURRENT_VERSION);
    }
}
