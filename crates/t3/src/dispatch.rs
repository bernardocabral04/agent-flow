//! `dispatch_text` (RCH-4; ADR 0030, 0038): the one builder of every text the
//! daemon dispatches into a thread. Each heads its text with what it is and
//! names its maker, `created by agent-flow`. The daemon checks a Send, an
//! answer and a ring against the Send log or the ask log before it calls
//! this; a verification prompt is checked by the operate log (RCH-9). This
//! only builds the header over the checked text; the client only sends it.
//!
//! Init's first message (`/agent-flow:init <arguments>`) is the one text with
//! no header (T3 reads a slash command only at the start of a message), so it
//! never passes through here.

use agent_flow_schema::vocab::{AskNumber, SendNumber};
use agent_flow_schema::words::{DISPATCH_MAKER, FROM_BOARD, HEAD_SEPARATOR, SEND_WORD};

/// The maker every header names (`words.rs`, so `room pending` prints the
/// same head).
pub(crate) const MAKER: &str = DISPATCH_MAKER;

/// The separator between a header's parts.
pub(crate) const SEPARATOR: &str = HEAD_SEPARATOR;

/// What the daemon dispatches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatch<'a> {
    /// A Send to a room, checked against its Send log: its number and body.
    Send {
        /// The Send's number in its room.
        number: SendNumber,
        /// What the Send says.
        body: &'a str,
    },
    /// Bernardo's answer to one of main's asks, checked against the ask log.
    Answer {
        /// The ask.
        ask: AskNumber,
        /// His words (for a Consent ask, the option he held).
        words: &'a str,
    },
    /// The Board's ring: main (or an Orch) is asked to run the drill.
    Ring,
    /// `harness verify`'s prompt, to a thread the same daemon created.
    Verify {
        /// The prompt.
        prompt: &'a str,
    },
}

/// A text built by [`dispatch_text`]: the only text [`crate::T3Client::dispatch`]
/// sends, so no other module can build a dispatched header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchText(String);

impl DispatchText {
    /// The text as it is sent.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DispatchText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The text the daemon dispatches for `what`:
///
/// - `SEND N · from Bernardo on the Board · created by agent-flow · <body>`
/// - `ANSWER <ask> · from Bernardo on the Board · created by agent-flow · <words>`
/// - `RING · from the Board · created by agent-flow · run the drill`
/// - `VERIFY · from agent-flow harness verify · created by agent-flow · <prompt>`
pub fn dispatch_text(what: Dispatch<'_>) -> DispatchText {
    let (head, from, text) = match what {
        Dispatch::Send { number, body } => {
            (format!("{SEND_WORD} {}", number.get()), FROM_BOARD, body)
        }
        Dispatch::Answer { ask, words } => (format!("ANSWER {}", ask.get()), FROM_BOARD, words),
        Dispatch::Ring => ("RING".to_owned(), "from the Board", "run the drill"),
        Dispatch::Verify { prompt } => (
            "VERIFY".to_owned(),
            "from agent-flow harness verify",
            prompt,
        ),
    };
    DispatchText([head.as_str(), from, MAKER, text].join(SEPARATOR))
}
