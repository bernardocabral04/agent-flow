//! The Record write envelope and the Record address.
//!
//! Every Record is an append-only journal, one JSON line per write: `v` (the
//! schema version) and `at` (UTC epoch milliseconds), both stamped by
//! `store::journal_write` and never passed by an agent (OP-7); `effort`;
//! `writer` (`main`, `orch:<name>`, `room:<NN>`); and `op`, the verb and its
//! fields. No op carries a time or a version. The Record at a moment is the
//! fold of its writes with `at` at or before it.

use serde::{Deserialize, Serialize};

use crate::error::WriteRefused;
use crate::vocab::{
    ClaudeSessionId, EffortId, EpochMs, Harness, ModelId, Provider, ThreadId, Writer,
};

/// One journal line: `{ v, at, effort, writer, op }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Write<Op> {
    /// The schema version, stamped by store; an older line is upgraded on read.
    pub v: u32,
    /// UTC epoch milliseconds, stamped by store.
    pub at: EpochMs,
    /// The effort this write belongs to.
    pub effort: EffortId,
    /// Who wrote it: `main`, `orch:<name>` or `room:<NN>`.
    pub writer: Writer,
    /// The verb and its fields.
    pub op: Op,
}

/// The JSON line of a write, newline-terminated, as store appends it.
pub fn journal_line<T: Serialize>(write: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string(write).map(|json| format!("{json}\n"))
}

/// Which journal or log a line comes from; an upgrader reads each its own way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalKind {
    /// A Status Record (main's, or an Orch's).
    Status,
    /// A room Record.
    Room,
    /// A room's Send log.
    Send,
    /// An effort's ask log.
    Ask,
    /// The daemon's operate log.
    Operate,
}

/// A Record's address (ADR 0030): the thread the writer runs in. The command
/// stamps `threadId` from `T3CODE_THREAD_ID` and refuses without it; on
/// Claude it adds `claudeSessionId` from `CLAUDE_CODE_SESSION_ID`.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS,
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct RecordAddress {
    /// The Harness the thread runs in.
    pub harness: Harness,
    /// The T3 thread id.
    pub thread_id: ThreadId,
    /// On Claude, the session id that names the thread's transcript.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_session_id: Option<ClaudeSessionId>,
}

impl RecordAddress {
    /// A new write's address: only a Claude thread carries a Claude session
    /// id (spec: "On Claude it adds `CLAUDE_CODE_SESSION_ID`").
    pub fn check(&self) -> Result<(), WriteRefused> {
        if self.claude_session_id.is_some() && self.harness != Harness::ClaudeT3 {
            return Err(WriteRefused::invalid(
                "claudeSessionId",
                format!("a {} thread carries no Claude session id", self.harness),
            ));
        }
        Ok(())
    }
}

/// The model behind an agent (ADR 0028): whose model, and which. The Board
/// draws the provider's logo and the model on every agent.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS,
)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AgentModel {
    /// Whose model runs it.
    pub provider: Provider,
    /// The model, as its provider names it.
    pub model: ModelId,
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde_json::json;

    use super::*;

    /// Only a Claude thread's address carries a Claude session id; a Codex
    /// thread's or a Claude one's without it passes.
    #[test]
    fn only_a_claude_address_carries_a_session_id() {
        let table = [
            (
                json!({ "harness": "claude-t3", "threadId": "t-1", "claudeSessionId": "424b30e6-fd2a" }),
                None,
            ),
            (json!({ "harness": "claude-t3", "threadId": "t-1" }), None),
            (json!({ "harness": "codex-t3", "threadId": "t-1" }), None),
            (
                json!({ "harness": "codex-t3", "threadId": "t-1", "claudeSessionId": "424b30e6-fd2a" }),
                Some("claudeSessionId: a codex-t3 thread carries no Claude session id"),
            ),
        ];
        for (value, expected) in table {
            let address: RecordAddress = serde_json::from_value(value.clone()).unwrap();
            let got = address.check().err().map(|e| e.to_string());
            assert_eq!(got.as_deref(), expected, "{value}");
        }
    }
}
