//! The daemon's own logs, one JSON line per event, append-only, never a
//! Record (ADR 0009, 0030; RCH-9):
//!
//! - the **Send log**, one per room: `send` (number N, `at`, the room's
//!   address, the actions) and `delivered` (N and `at`, written when T3
//!   accepts the `dispatchCommand`);
//! - the **ask log**, one per effort: an `answer` (the ask, the option or
//!   text, the time, the device), and for a Secret Card only `stored` and
//!   later `deleted`, never the value;
//! - the **operate log**, one per daemon: each thread an operate request
//!   created (`create`, written before the thread is created) and its
//!   `archive`. A dispatch, read or archive is refused for a thread it does
//!   not hold.
//!
//! Every line carries `v`; an older line is upgraded on read (OP-8).

use serde::{Deserialize, Serialize};

use crate::error::WriteRefused;
use crate::journal::RecordAddress;
use crate::room_record::AnswerChoice;
use crate::vocab::{
    AskLogNumber, AskNumber, CardId, EpochMs, Line, MdText, OperateCaller, OptionLetter,
    SendNumber, ThreadId,
};

// ---------------------------------------------------------------------------
// The Send log

/// One action a Send carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum SendAction {
    /// An answer on a Card (accepting the Resolution card is an `accept` on it).
    Answer {
        /// The Card.
        card: CardId,
        /// The answer.
        answer: AnswerChoice,
    },
    /// A thread entry on a Card.
    Thread {
        /// The Card.
        card: CardId,
        /// Bernardo's words.
        text: MdText,
    },
    /// Defer a Card.
    Defer {
        /// The Card.
        card: CardId,
    },
    /// Reopen a Card.
    Reopen {
        /// The Card.
        card: CardId,
    },
    /// Ask for a pros/cons table on a Card.
    Explore {
        /// The Card.
        card: CardId,
    },
    /// Take the room's recommendation on every open Card it covers.
    WrapUp {
        /// The Cards it covers, 1 to 200.
        cards: Vec<CardId>,
    },
    /// Feedback on the Prototype.
    PrototypeFeedback {
        /// Bernardo's words.
        text: MdText,
    },
}

/// One Send log line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SendLogLine {
    /// A Send, logged before it is dispatched.
    Send {
        /// The schema version.
        v: u32,
        /// The Send's number in its room.
        n: SendNumber,
        /// When it was logged.
        at: EpochMs,
        /// The room's thread it is addressed to. Absent only on a Legacy line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<RecordAddress>,
        /// What it carries, 1 to 500 actions.
        actions: Vec<SendAction>,
    },
    /// T3 accepted the Send's `dispatchCommand`.
    Delivered {
        /// The schema version.
        v: u32,
        /// The Send's number.
        n: SendNumber,
        /// When T3 accepted it.
        at: EpochMs,
    },
}

impl SendLogLine {
    /// The rules a new line keeps alone: a `send` names its room's thread.
    pub fn check(&self) -> Result<(), WriteRefused> {
        match self {
            Self::Send { address, .. } => match address {
                Some(address) => address.check(),
                None => Err(WriteRefused::invalid(
                    "address",
                    "a Send names its room's thread",
                )),
            },
            Self::Delivered { .. } => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// The ask log

/// What Bernardo answered on one of main's asks: an option, or his own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(export)]
pub enum AskAnswer {
    /// One lettered option (on a Consent ask, the one he held to allow).
    Option {
        /// The option's letter.
        option: OptionLetter,
    },
    /// His own words.
    Text {
        /// What he wrote.
        text: MdText,
    },
}

/// One ask log line, numbered from 1 in its effort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AskLogLine {
    /// An answer to an ask, logged before it is dispatched to main.
    Answer {
        /// The schema version.
        v: u32,
        /// The line's number in the ask log.
        n: AskLogNumber,
        /// When it was logged.
        at: EpochMs,
        /// The ask it answers.
        ask: AskNumber,
        /// The option or the text.
        answer: AskAnswer,
        /// The paired device it came from, by name.
        device: Line,
    },
    /// A Secret Card's value was stored in its file; never the value.
    Stored {
        /// The schema version.
        v: u32,
        /// The line's number in the ask log.
        n: AskLogNumber,
        /// When it was stored.
        at: EpochMs,
        /// The Secret Card's ask.
        ask: AskNumber,
    },
    /// A Secret Card's file was deleted (taken by main, or the effort ended).
    Deleted {
        /// The schema version.
        v: u32,
        /// The line's number in the ask log.
        n: AskLogNumber,
        /// When it was deleted.
        at: EpochMs,
        /// The Secret Card's ask.
        ask: AskNumber,
    },
}

// ---------------------------------------------------------------------------
// The operate log (RCH-9)

/// One operate log line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum OperateLogLine {
    /// The daemon minted this thread id for an operate request, before it
    /// created the thread.
    Create {
        /// The schema version.
        v: u32,
        /// When it was minted.
        at: EpochMs,
        /// The thread's id.
        thread: ThreadId,
        /// The verb whose request created it.
        by: OperateCaller,
    },
    /// The thread was archived.
    Archive {
        /// The schema version.
        v: u32,
        /// When it was archived.
        at: EpochMs,
        /// The thread's id.
        thread: ThreadId,
    },
}

/// Whether the operate log's lines hold `thread`: the one test a dispatch,
/// read or archive passes (RCH-9).
pub fn operate_log_holds<'a>(
    lines: impl IntoIterator<Item = &'a OperateLogLine>,
    thread: &ThreadId,
) -> bool {
    lines
        .into_iter()
        .any(|line| matches!(line, OperateLogLine::Create { thread: t, .. } if t == thread))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    use super::*;

    fn round_trips<T: DeserializeOwned + Serialize + std::fmt::Debug>(lines: &[Value]) {
        for value in lines {
            let parsed: T =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(&serde_json::to_value(&parsed).unwrap(), value);
            let mut extra = value.clone();
            extra["bogus"] = json!(1);
            let err = serde_json::from_value::<T>(extra).unwrap_err().to_string();
            assert!(
                err.contains("unknown field `bogus`") && err.lines().count() == 1,
                "{err}"
            );
        }
    }

    /// A new `send` names its room's thread, a Claude session id only on
    /// Claude; a `delivered` line has nothing to check.
    #[test]
    fn a_new_send_line_names_its_thread() {
        let send = |address: Value| {
            let mut line = json!({ "type": "send", "v": 2, "n": 1, "at": 1,
                "actions": [{ "kind": "answer", "card": "1", "answer": { "kind": "accept" } }] });
            if !address.is_null() {
                line["address"] = address;
            }
            line
        };
        let table = [
            (
                send(
                    json!({ "harness": "claude-t3", "threadId": "t-1", "claudeSessionId": "424b30e6-fd2a" }),
                ),
                None,
            ),
            (
                send(json!({ "harness": "codex-t3", "threadId": "t-1" })),
                None,
            ),
            (
                json!({ "type": "delivered", "v": 2, "n": 1, "at": 2 }),
                None,
            ),
            (
                send(Value::Null),
                Some("address: a Send names its room's thread"),
            ),
            (
                send(
                    json!({ "harness": "codex-t3", "threadId": "t-1", "claudeSessionId": "424b30e6-fd2a" }),
                ),
                Some("claudeSessionId: a codex-t3 thread carries no Claude session id"),
            ),
        ];
        for (value, expected) in table {
            let line: SendLogLine = serde_json::from_value(value.clone()).unwrap();
            let got = line.check().err().map(|e| e.to_string());
            assert_eq!(got.as_deref(), expected, "{value}");
        }
    }

    /// Every Send log line parses, writes back the same JSON, and refuses an unknown field.
    #[test]
    fn send_log_lines_round_trip() {
        round_trips::<SendLogLine>(&[
            json!({ "type": "send", "v": 2, "n": 3, "at": 1, "address": { "harness": "codex-t3", "threadId": "t-1" },
                "actions": [
                    { "kind": "answer", "card": "1", "answer": { "kind": "accept" } },
                    { "kind": "answer", "card": "2", "answer": { "kind": "text", "text": "mine" } },
                    { "kind": "thread", "card": "1", "text": "why?" },
                    { "kind": "defer", "card": "3" }, { "kind": "reopen", "card": "4" }, { "kind": "explore", "card": "5" },
                    { "kind": "wrap-up", "cards": ["1", "2"] }, { "kind": "prototype-feedback", "text": "tighter" }] }),
            json!({ "type": "delivered", "v": 2, "n": 3, "at": 2 }),
        ]);
    }

    /// Every ask log line parses, writes back the same JSON, and refuses an unknown field.
    #[test]
    fn ask_log_lines_round_trip() {
        round_trips::<AskLogLine>(&[
            json!({ "type": "answer", "v": 2, "n": 1, "at": 1, "ask": 2, "answer": { "kind": "option", "option": "A" }, "device": "MacBook" }),
            json!({ "type": "answer", "v": 2, "n": 2, "at": 1, "ask": 3, "answer": { "kind": "text", "text": "not yet" }, "device": "iPhone" }),
            json!({ "type": "stored", "v": 2, "n": 3, "at": 1, "ask": 4 }),
            json!({ "type": "deleted", "v": 2, "n": 4, "at": 1, "ask": 4 }),
        ]);
        // A stored line never carries the value.
        assert!(
            serde_json::from_value::<AskLogLine>(
                json!({ "type": "stored", "v": 2, "n": 3, "at": 1, "ask": 4, "value": "hunter2" })
            )
            .is_err()
        );
    }

    /// Every operate log line round-trips, and only a created thread is held (RCH-9).
    #[test]
    fn operate_log_holds_only_the_threads_it_created() {
        let lines = [
            json!({ "type": "create", "v": 2, "at": 1, "thread": "t-1", "by": "harness-verify" }),
            json!({ "type": "create", "v": 2, "at": 1, "thread": "t-2", "by": "start" }),
            json!({ "type": "archive", "v": 2, "at": 2, "thread": "t-1" }),
            json!({ "type": "archive", "v": 2, "at": 2, "thread": "t-9" }),
        ];
        round_trips::<OperateLogLine>(&lines);
        let parsed: Vec<OperateLogLine> = lines
            .iter()
            .map(|l| serde_json::from_value(l.clone()).unwrap())
            .collect();
        let held = |t: &str| operate_log_holds(&parsed, &ThreadId::try_from(t).unwrap());
        assert!(held("t-1") && held("t-2"));
        assert!(!held("t-9"), "an archive line alone does not hold a thread");
        assert!(!held("t-3"));
    }
}
