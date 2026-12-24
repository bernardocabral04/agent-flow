//! The local socket between the verbs and the daemon (spec "Crate: cli",
//! "Operate requests"; RS-7). A verb never reaches T3 itself: it asks the
//! daemon, which alone holds the T3 reach (RS-16).
//!
//! **Framing.** One JSON line per [`SocketRequest`], answered by one JSON
//! line, a [`SocketAnswer`]; then the daemon closes the connection. A verb
//! waits the Board answer wait for it (VRB-6).
//!
//! **What the T3 reach knows** crosses as [`T3Facts`]: the schema's own
//! words for thread states, never a T3 wire type or method name (RS-16).
//! The daemon answers `facts` from the facts it already holds, never
//! compiling on the answer path (spec Risks).
//!
//! **Operate requests** ([`OperateRequest`]) come only from `harness verify`
//! and `start`. The daemon refuses to dispatch to, read or archive a thread
//! the operate log does not hold (RCH-9).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::InvalidValue;
use crate::journal::AgentModel;
use crate::model::{IconHash, WebLink};
use crate::routes::{DeviceId, PairingCode};
use crate::vocab::{
    AbsPath, EffortId, EpochMs, Line, ModelId, OperateCaller, ProjectIconColor, ProjectId,
    RefusalKind, ThreadId,
};

// ---------------------------------------------------------------------------
// Requests

/// One request from a verb.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SocketRequest {
    /// Is the daemon there, and at which version?
    Ping,
    /// The T3 facts the daemon holds: every thread the reach sees, with an
    /// effort or without one.
    Facts {
        /// The effort the verb asks for; the answer is every thread either
        /// way (VRB-6: a thread no model names yet is not read missing).
        effort: Option<EffortId>,
    },
    /// `agent-flow check`: the daemon's version and whether its T3 reach
    /// answers on its token.
    Check,
    /// `agent-flow pair`: mint a Pairing code link.
    Pair,
    /// `agent-flow pair revoke <device>`: end a device's pairing.
    PairRevoke {
        /// The device, by its id or its name.
        device: Line,
    },
    /// An operate request (`harness verify`, `start`).
    Operate {
        /// The request.
        request: OperateRequest,
    },
}

/// An operate request (RCH-10, RCH-9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum OperateRequest {
    /// Create a thread: the daemon mints its id and appends it to the
    /// operate log first, then creates it with its first message in one call.
    Create(CreateThreadRequest),
    /// Dispatch a text to a thread an operate request created. Only `harness
    /// verify` sends one; `start` never does.
    Dispatch {
        /// The thread.
        thread: ThreadId,
        /// The text; the daemon heads it (`VERIFY · …`).
        text: String,
    },
    /// Read a thread an operate request created, once.
    Read {
        /// The thread.
        thread: ThreadId,
    },
    /// Archive a thread an operate request created.
    Archive {
        /// The thread.
        thread: ThreadId,
    },
}

/// What `create` takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateThreadRequest {
    /// The verb asking.
    pub caller: OperateCaller,
    /// The repo the thread runs in: its T3 project, made when T3 has none.
    pub repo: AbsPath,
    /// The provider instance (`claude-<pool>`, `codex-<pool>`).
    pub instance: InstanceId,
    /// The model.
    pub model: ModelId,
    /// Its first message: for `start`, `/agent-flow:init <arguments>` as
    /// Bernardo typed them, with no header.
    pub first_message: String,
}

/// A T3 provider instance's id: letters, digits, `.`, `_` and `-`, 1 to 128
/// characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(String);

impl InstanceId {
    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InstanceId {
    type Error = InvalidValue;
    fn try_from(text: String) -> Result<Self, InvalidValue> {
        const WHAT: &str = "a provider instance";
        if text.is_empty() {
            return Err(InvalidValue::Empty { what: WHAT });
        }
        if text.chars().count() > 128 {
            return Err(InvalidValue::TooLong {
                what: WHAT,
                max: 128,
            });
        }
        if !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(InvalidValue::shape(
                WHAT,
                "letters, digits, '.', '_' and '-'",
                &text,
            ));
        }
        Ok(Self(text))
    }
}

impl FromStr for InstanceId {
    type Err = InvalidValue;
    fn from_str(text: &str) -> Result<Self, InvalidValue> {
        Self::try_from(text.to_owned())
    }
}

impl fmt::Display for InstanceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for InstanceId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for InstanceId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::try_from(text).map_err(serde::de::Error::custom)
    }
}

// ---------------------------------------------------------------------------
// Answers

/// The answer to one request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SocketAnswer {
    /// To `ping`.
    Pong {
        /// The daemon's Release version.
        version: Line,
    },
    /// To `facts`.
    Facts {
        /// The facts.
        facts: T3Facts,
    },
    /// To `check`.
    Check {
        /// The answer.
        check: CheckAnswer,
    },
    /// To `pair`.
    PairCode {
        /// The code.
        code: PairingCode,
        /// The link, with the address and the code after its `#`.
        link: WebLink,
        /// When the code lapses.
        expires_at: EpochMs,
    },
    /// To `pair-revoke`.
    Revoked {
        /// The device.
        device: DeviceId,
        /// Its name.
        name: Line,
    },
    /// To `create`.
    Created {
        /// The new thread.
        thread: ThreadId,
        /// Its T3 link, which `start` prints.
        t3: Option<WebLink>,
    },
    /// To `dispatch`: T3 accepted it.
    Dispatched {
        /// The thread.
        thread: ThreadId,
    },
    /// To `read`.
    Thread {
        /// What the thread holds.
        thread: ThreadRead,
    },
    /// To `archive`.
    Archived {
        /// The thread.
        thread: ThreadId,
    },
    /// Any request the daemon refuses: one line, and its kind.
    Refused {
        /// Why, in one line.
        error: Line,
        /// The refusal's kind.
        refusal: RefusalKind,
    },
}

/// `agent-flow check`'s facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckAnswer {
    /// The daemon's Release version.
    pub version: Line,
    /// Its T3 reach answers on its token.
    pub t3_answers: bool,
    /// The T3 server's version, when it answers.
    pub t3_version: Option<Line>,
}

// ---------------------------------------------------------------------------
// The T3 facts (spec "Liveness")

/// What the T3 reach knows now, as `compile` and the drill take it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct T3Facts {
    /// When the daemon last heard from T3, or now.
    pub at: EpochMs,
    /// The T3 server answers the reach now.
    pub answers: bool,
    /// Since when it has not answered; `null` while it answers.
    pub silent_since: Option<EpochMs>,
    /// When the reach's view of T3 began in this daemon's run: the moment
    /// it first folded T3's shell, kept across reconnects. A thread the
    /// reach never saw is missing since then (Main down's `since` for a
    /// main T3 never showed). Absent until the reach first answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<EpochMs>,
    /// The T3 server's version, as the connection reports it.
    pub t3_version: Option<Line>,
    /// Every thread the reach sees (for `facts` with an effort too). A
    /// thread not listed is missing, or not seen yet.
    pub threads: Vec<ThreadFacts>,
    /// Each thread the reach saw that the shell no longer shows, since the
    /// reach first saw it gone. A thread never seen is in neither list.
    /// Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<MissingThread>,
    /// The Environment's running OpenAI lanes, across every live effort:
    /// the OpenAI lane slot's count.
    pub openai_lanes: u32,
    /// The projects T3's shell holds, by id, as the reach last saw them
    /// (ADR 0043; RCH-10): a whole snapshot replaced them, and T3's pushes
    /// changed or dropped the ones they named since. Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectFacts>,
}

/// One T3 project as the reach reads it: what names and marks a Project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectFacts {
    /// T3's id for it.
    pub id: ProjectId,
    /// Its title in T3: the Project's name.
    pub title: Line,
    /// The icon set on it in T3, when one is; with none T3 draws the image
    /// it finds in the project's root, or its derived monogram.
    pub icon: Option<ProjectIcon>,
    /// The image T3 finds in its root, when the daemon holds its bytes
    /// (ADR 0043; ticket 25): the project cache's, never T3's shell's.
    /// Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ProjectImage>,
    /// T3's scratch "No project" Project (ticket 39; ADR 0043's 2026-12-17
    /// amendment): its workspace root resolves to the scratch root T3's
    /// server config names, T3's own rule (the reach applies it). It names
    /// no effort: a stamp on it counts as no stamp. Absent when false, and
    /// false when T3 names no scratch root.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scratch: bool,
}

/// A Project's image icon as the daemon's project cache holds it: the
/// bytes' content hash, as T3 names them, and their type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectImage {
    /// The content hash: the bytes' name in the cache and on the icon route.
    pub hash: IconHash,
    /// The bytes' type, by the word `agent_flow_store::media::ImageType`
    /// names it (`png`, `ico`, …), its one type table.
    #[serde(rename = "type")]
    pub kind: Line,
}

/// A project's explicit icon in T3, as T3 reads it (its
/// `ProjectIconOverride`): a Lucide icon in one of T3's colours, an emoji,
/// or a monogram's text in one of T3's colours. A Lucide icon that still
/// carries T3's legacy monogram text reads as that monogram, as T3 reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProjectIcon {
    /// A Lucide icon, by its kebab-case name.
    Lucide {
        /// The icon's name (`rocket`).
        name: Line,
        /// Its colour.
        color: ProjectIconColor,
    },
    /// An emoji.
    Emoji {
        /// The emoji.
        emoji: Line,
    },
    /// A monogram: its text, in its colour.
    Monogram {
        /// The text (`MW`).
        text: Line,
        /// Its colour.
        color: ProjectIconColor,
    },
}

/// A thread's run state, in the schema's words for T3's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::VariantArray)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadRun {
    /// In a turn.
    Running,
    /// In a turn.
    Starting,
    /// In a turn.
    Queued,
    /// In a turn.
    Preparing,
    /// Idle.
    Idle,
    /// Idle.
    Completed,
    /// Idle with work in the background, unless a runtime request is pending.
    Waiting,
    /// Failed: see its [`FailureCause`].
    Failed,
    /// Ended by an interrupt: offline with no later run.
    Interrupted,
    /// Cancelled: offline with no later run.
    Cancelled,
}

impl ThreadRun {
    /// Whether the thread is in a turn.
    pub const fn in_turn(self) -> bool {
        matches!(
            self,
            Self::Running | Self::Starting | Self::Queued | Self::Preparing
        )
    }
}

/// Why a thread failed, as far as the reach can read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailureCause {
    /// A rate limit, an overload, a provider error: `STALLED`.
    ApiError,
    /// Any other cause the reach reads: offline.
    Other,
    /// A cause the reach cannot read: `UNKNOWN`.
    Unreadable,
}

/// A step a thread has running in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepKind {
    /// A command.
    Command,
    /// A monitor.
    Monitor,
    /// A background task.
    BackgroundTask,
}

/// A running step, from when the reach first saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepFacts {
    /// What kind.
    pub kind: StepKind,
    /// When the reach first saw it.
    pub since: EpochMs,
}

/// How a thread's last assistant message opens: the reply it owes its
/// launcher (ADR 0033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplyWord {
    /// `READY`.
    Ready,
    /// `BLOCKED`.
    Blocked,
    /// `QUESTION`.
    Question,
}

/// A thread the reach saw that the shell no longer shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MissingThread {
    /// The thread.
    pub thread: ThreadId,
    /// When the reach first saw it gone.
    pub since: EpochMs,
}

/// One thread as the reach reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadFacts {
    /// The thread.
    pub thread: ThreadId,
    /// Its launcher's thread, if it has one.
    pub parent: Option<ThreadId>,
    /// The T3 project it belongs to (ADR 0043), when T3 names one the
    /// schema takes. Absent when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectId>,
    /// Its provider and model, when T3 says.
    pub agent: Option<AgentModel>,
    /// Its run state.
    pub run: ThreadRun,
    /// Since when it has held that run state, as the reach saw it.
    pub run_since: EpochMs,
    /// When the reach first saw the thread.
    pub first_seen: EpochMs,
    /// Archived.
    pub archived: bool,
    /// When the reach first saw it archived; `null` while it is not.
    pub archived_since: Option<EpochMs>,
    /// Why it failed, when `run` is `failed`.
    pub failure: Option<FailureCause>,
    /// A runtime request (a permission prompt) waits on a person in T3.
    pub pending_runtime_request: bool,
    /// When T3 raised that request (its `createdAt`); `null` with none, or
    /// when T3 gave no readable time.
    pub pending_since: Option<EpochMs>,
    /// Its running steps.
    pub steps: Vec<StepFacts>,
    /// Its item count.
    pub item_count: u32,
    /// When the item count last changed.
    pub item_count_since: EpochMs,
    /// How its last assistant message opens, if it opens with a reply word.
    pub last_reply: Option<ReplyWord>,
    /// When its last assistant message was written.
    pub last_assistant_at: Option<EpochMs>,
    /// Its T3 link.
    pub t3: Option<WebLink>,
}

// ---------------------------------------------------------------------------
// A thread read by an operate request

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MessageAuthor {
    /// A user message (a dispatched one included).
    User,
    /// The model.
    Assistant,
    /// T3 itself.
    System,
}

/// One message of a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadMessage {
    /// Who wrote it.
    pub author: MessageAuthor,
    /// Its text.
    pub text: String,
    /// The thread that sent it, for a message from another thread.
    pub sender_thread: Option<ThreadId>,
    /// Who T3 says created it (`user`, …).
    pub created_by: Option<Line>,
    /// When.
    pub at: EpochMs,
}

/// One item of a thread's turns: a tool call, a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadItem {
    /// Its kind (`command_execution`, `dynamic_tool`, …).
    pub kind: Line,
    /// The tool's or command's name.
    pub name: Option<Line>,
    /// Its status (`completed`, `failed`, …).
    pub status: Option<Line>,
    /// Its output.
    pub output: Option<String>,
}

/// What an operate `read` returns: the thread and its messages, from one
/// read of the thread (RCH-10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadRead {
    /// The thread.
    pub thread: ThreadId,
    /// Its run state.
    pub run: ThreadRun,
    /// Its launcher's thread.
    pub parent: Option<ThreadId>,
    /// Its provider instance.
    pub instance: Option<InstanceId>,
    /// Its model.
    pub model: Option<ModelId>,
    /// Its runtime mode (`full-access`, …).
    pub runtime_mode: Option<Line>,
    /// Its messages, in order.
    pub messages: Vec<ThreadMessage>,
    /// Its items, in order.
    pub items: Vec<ThreadItem>,
    /// The threads it launched.
    pub children: Vec<ThreadId>,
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

    /// One JSON line each way: requests and answers round-trip in the
    /// wire shape the verbs and the daemon share.
    #[test]
    fn requests_and_answers_cross_as_one_json_line() {
        let requests = [
            json!({ "op": "ping" }),
            json!({ "op": "facts", "effort": null }),
            json!({ "op": "facts", "effort": "agent-flow" }),
            json!({ "op": "check" }),
            json!({ "op": "pair" }),
            json!({ "op": "pair-revoke", "device": "phone" }),
            json!({ "op": "operate", "request": {
                "kind": "create", "caller": "start", "repo": "/home/b/repo",
                "instance": "claude-main", "model": "claude-opus-5-5", "firstMessage": "/agent-flow:init x",
            } }),
            json!({ "op": "operate", "request": { "kind": "read", "thread": "t-1" } }),
        ];
        for wire in requests {
            let request: SocketRequest = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        }
        let answers = [
            json!({ "kind": "pong", "version": "0.1.0" }),
            json!({ "kind": "pair-code", "code": "abcdefgh", "link": "https://host.ts.net/#abcdefgh", "expiresAt": 5 }),
            json!({ "kind": "refused", "error": "no such thread", "refusal": "not-found" }),
            json!({ "kind": "facts", "facts": {
                "at": 1, "answers": false, "silentSince": 1, "t3Version": null, "threads": [], "openaiLanes": 0,
            } }),
        ];
        for wire in answers {
            let answer: SocketAnswer = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&answer).unwrap(), wire);
        }
    }

    /// A request with a field it does not know, or an unknown op, is
    /// refused. (serde reads a unit op like `ping` without looking at the
    /// rest of the line.)
    #[test]
    fn unknown_requests_are_refused() {
        let bad: [Value; 4] = [
            json!({ "op": "compile" }),
            json!({ "op": "facts", "effort": null, "extra": 1 }),
            json!({ "op": "operate", "request": { "kind": "read", "thread": "t-1", "extra": 1 } }),
            json!({ "op": "pair-revoke", "device": "a\nb" }),
        ];
        for wire in bad {
            assert!(
                serde_json::from_value::<SocketRequest>(wire.clone()).is_err(),
                "{wire}"
            );
        }
    }

    #[test]
    fn instance_ids_and_turns() {
        for good in ["claude-main", "codex-pool.2", "a_b"] {
            assert!(good.parse::<InstanceId>().is_ok(), "{good}");
        }
        for bad in ["", "a b", "a/b"] {
            assert!(bad.parse::<InstanceId>().is_err(), "{bad}");
        }
        let in_turn: Vec<ThreadRun> = <ThreadRun as strum::VariantArray>::VARIANTS
            .iter()
            .copied()
            .filter(|r| r.in_turn())
            .collect();
        assert_eq!(
            in_turn,
            [
                ThreadRun::Running,
                ThreadRun::Starting,
                ThreadRun::Queued,
                ThreadRun::Preparing
            ]
        );
    }
}
