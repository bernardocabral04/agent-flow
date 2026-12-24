//! `T3Error`: why the T3 reach could not do what it was asked (RS-5). Each
//! variant displays as one line. None holds the token, a message's text or a
//! program's stdout (RCH-5, EXE-2).

use std::time::Duration;

use agent_flow_exec::ExecError;
use agent_flow_schema::vocab::RefusalKind;

/// One failure of the T3 reach.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum T3Error {
    /// The token could not be issued: `t3 auth session issue` failed, or
    /// printed no usable session. The T3 reach is not answering (EXE-5).
    #[error("the T3 token: {0}")]
    Issue(String),

    /// The token file could not be read or written.
    #[error("the T3 token file: {0}")]
    TokenFile(String),

    /// The WebSocket did not open: T3 is down, unreachable, or refused it.
    #[error("T3 does not answer at {address}: {reason}")]
    Unreachable {
        /// The T3 address, `ws://host:port/ws`.
        address: String,
        /// Why, one line.
        reason: String,
    },

    /// T3 refused the token at the handshake (an expired or revoked session).
    #[error("T3 refused the token at {address}")]
    TokenRefused {
        /// The T3 address.
        address: String,
    },

    /// The connection closed before T3 answered.
    #[error("the T3 connection closed")]
    Closed,

    /// T3 gave no answer to a request in time.
    #[error("T3 gave no answer to {method} within {} s", .timeout.as_secs())]
    Timeout {
        /// The RPC method.
        method: &'static str,
        /// How long the reach waited.
        timeout: Duration,
    },

    /// T3 answered a request with a failure.
    #[error("T3 refused {method}: {tag}: {message}")]
    Refused {
        /// The RPC method.
        method: &'static str,
        /// T3's error tag (`OrchestrationV2GetThreadProjectionError`).
        tag: String,
        /// T3's message, one line.
        message: String,
    },

    /// T3 sent something the generated wire types cannot read.
    #[error("T3 sent an unreadable {what}")]
    Unreadable {
        /// What it was (`launchThread answer`, `shell item`).
        what: &'static str,
    },

    /// A request agent-flow built does not fit T3's generated wire types:
    /// a bug on this side, never sent.
    #[error("agent-flow built a {what} T3's wire types refuse; not sent")]
    Unsendable {
        /// What it was (`dispatchCommand command`).
        what: &'static str,
    },

    /// A value T3 sent does not fit the schema's vocabulary.
    #[error("T3 sent {what} the schema refuses: {reason}")]
    Invalid {
        /// What it was (`a thread id`).
        what: &'static str,
        /// The schema's reason, one line.
        reason: String,
    },
}

impl T3Error {
    /// A failed run of `t3 auth session issue`, as its one ExecError line,
    /// which never quotes stdout (EXE-2).
    pub fn issue(err: &ExecError) -> T3Error {
        T3Error::Issue(err.to_string())
    }

    /// The refusal kind when this error reaches the API or the local socket:
    /// T3 refusing a request is a conflict with its state; everything else
    /// is the T3 reach not answering.
    pub fn kind(&self) -> RefusalKind {
        match self {
            T3Error::Refused { .. } => RefusalKind::Conflict,
            T3Error::Issue(_)
            | T3Error::TokenFile(_)
            | T3Error::Unreachable { .. }
            | T3Error::TokenRefused { .. }
            | T3Error::Closed
            | T3Error::Timeout { .. }
            | T3Error::Unreadable { .. }
            | T3Error::Unsendable { .. }
            | T3Error::Invalid { .. } => RefusalKind::Unavailable,
        }
    }
}

/// One line of `text`: its first line, at most 200 characters, for a reason
/// taken from T3 (its error message) that must stay one line (RS-5).
pub(crate) fn one_line(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .chars()
        .take(200)
        .collect()
}
