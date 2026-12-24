//! The schema's errors (RS-5): each a `thiserror` enum whose variants display
//! as one line, and each names its `RefusalKind` through `fn kind(&self)`,
//! from which the API picks its status when the refusal reaches it.

use std::fmt;

use crate::vocab::RefusalKind;

/// A refusal's reason: always one line of at most 200 characters, cut at
/// the first line break, so every error that holds one displays as one line
/// by construction (RS-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason(String);

impl Reason {
    /// The reason as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A serde error as a reason, with every value the input held taken out
    /// (RS-11): what a caller parsing a request body forwards.
    pub fn from_serde(err: &serde_json::Error) -> Self {
        Self::from(redacted(&err.to_string()))
    }
}

impl From<String> for Reason {
    fn from(text: String) -> Self {
        Self(one_line(&text))
    }
}

impl From<&str> for Reason {
    fn from(text: &str) -> Self {
        Self(one_line(text))
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a text is not a value of a newtype or a vocabulary (OP-2). It is the
/// error of every newtype's `TryFrom<String>`, so serde reports it as the
/// line a refused write prints.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidValue {
    /// The value breaks the newtype's shape: `rule` says what it must be.
    #[error("{what} is {rule}, not \"{shown}\"")]
    Shape {
        what: &'static str,
        rule: &'static str,
        /// The offending text, cut to one line of at most 80 characters.
        shown: String,
    },
    /// The value breaks the newtype's shape, and the refusal names only what
    /// was expected: for a newtype whose value may hold a secret (a URL).
    #[error("{what} is {rule}")]
    Rule {
        what: &'static str,
        rule: &'static str,
    },
    /// The value is empty where the newtype needs text.
    #[error("{what} is empty")]
    Empty { what: &'static str },
    /// The value is longer than the newtype allows.
    #[error("{what} is at most {max} characters")]
    TooLong { what: &'static str, max: usize },
    /// The number is outside the newtype's range. The refusal names the
    /// range, never the number (RS-11).
    #[error("{what} is {rule}")]
    OutOfRange {
        what: &'static str,
        rule: &'static str,
        value: i64,
    },
}

impl InvalidValue {
    /// The refusal's kind: a bad value in a request is the caller's (API-5).
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Invalid
    }

    /// A `Shape` error showing at most 80 characters of the first line of `text`.
    pub fn shape(what: &'static str, rule: &'static str, text: &str) -> Self {
        Self::Shape {
            what,
            rule,
            shown: shown(text),
        }
    }
}

/// Why a write is refused before it is appended (OP-3, OP-4). The journal is
/// left unchanged, and the line reaches the verb's stderr or the API.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteRefused {
    /// A room tried to write a Status Record (OP-4).
    #[error("a room never writes a Status Record")]
    RoomWritesStatus,
    /// Only a room writes its own room Record.
    #[error("a room Record is written only by its room")]
    NotTheRoom,
    /// The writer is not one `STATUS_WRITERS` allows for the verb.
    #[error("{verb} is written only by {allowed}")]
    NotTheWriter {
        verb: &'static str,
        allowed: &'static str,
    },
    /// One field breaks a rule the op checks alone: `field: reason`.
    #[error("{field}: {reason}")]
    Invalid { field: &'static str, reason: Reason },
    /// The write contradicts the folded Record (a rule of `apply_status_write`
    /// or of the room fold), in one line.
    #[error("{reason}")]
    Conflict { reason: Reason },
    /// The write names something the Record does not hold (a ticket, a Card,
    /// an ask), in one line.
    #[error("{reason}")]
    NotFound { reason: Reason },
}

impl WriteRefused {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::RoomWritesStatus | Self::NotTheRoom | Self::NotTheWriter { .. } => {
                RefusalKind::Forbidden
            }
            Self::Invalid { .. } => RefusalKind::Invalid,
            Self::Conflict { .. } => RefusalKind::Conflict,
            Self::NotFound { .. } => RefusalKind::NotFound,
        }
    }

    /// An `Invalid` refusal on `field`.
    pub fn invalid(field: &'static str, reason: impl Into<Reason>) -> Self {
        Self::Invalid {
            field,
            reason: reason.into(),
        }
    }

    /// A `Conflict` refusal.
    pub fn conflict(reason: impl Into<Reason>) -> Self {
        Self::Conflict {
            reason: reason.into(),
        }
    }

    /// A `NotFound` refusal.
    pub fn not_found(reason: impl Into<Reason>) -> Self {
        Self::NotFound {
            reason: reason.into(),
        }
    }
}

/// Why one journal or log line cannot be read (OP-8): it is broken, and the
/// reader shows it as broken rather than guessing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadRefused {
    /// The line is not JSON.
    #[error("not JSON: {reason}")]
    NotJson { reason: Reason },
    /// The line is JSON but not an object.
    #[error("a write is not a JSON object")]
    NotAnObject,
    /// The line has no whole, non-negative `v`.
    #[error("a write has no schema version")]
    NoVersion,
    /// The line was written by a newer agent-flow (after a rollback).
    #[error(
        "written by a newer agent-flow: schema version {found}, and this one reads up to version {current}"
    )]
    Newer { found: u32, current: u32 },
    /// No registered upgrader starts at this version.
    #[error("no upgrade from schema version {from} in this agent-flow")]
    NoUpgrade { from: u32 },
    /// The upgrader from `from` cannot upgrade this line.
    #[error("cannot upgrade from schema version {from}: {reason}")]
    Upgrade { from: u32, reason: Reason },
    /// The upgraded line does not validate as the current shape.
    #[error("{reason}")]
    Invalid { reason: Reason },
}

impl ReadRefused {
    /// The refusal's kind: a line on disk that cannot be read is agent-flow's
    /// own fault, never the caller's.
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Internal
    }

    /// A line that does not validate: serde's message with every value the
    /// line held taken out (RS-11), so a Card answer or a Send's text never
    /// reaches a refusal the daemon logs. What stays is what serde expected.
    pub(crate) fn invalid(err: &serde_json::Error) -> Self {
        Self::Invalid {
            reason: Reason::from_serde(err),
        }
    }

    /// A line that is not JSON: serde's syntax message, which names a place
    /// in the line and never its text.
    pub(crate) fn not_json(err: &serde_json::Error) -> Self {
        Self::NotJson {
            reason: Reason::from_serde(err),
        }
    }
}

/// `message` with every value from the line taken out: whatever stands
/// between its first and last `"` (serde's `string "…"` and a newtype's
/// `not "…"`), and the backticked token serde prints after `unknown
/// variant`, `integer`, `floating point`, `boolean` and `character`. The
/// field names serde cites (`missing field`, `unknown field`) and what it
/// expected stay.
pub(crate) fn redacted(message: &str) -> String {
    let mut text = match (message.find('"'), message.rfind('"')) {
        (Some(first), Some(last)) if first < last => {
            format!("{}\"…\"{}", &message[..first], &message[last + 1..])
        }
        (Some(first), _) => format!("{}\"…", &message[..first]),
        _ => message.to_owned(),
    };
    let named = "unknown variant `";
    if let Some(start) = text.find(named) {
        let from = start + named.len();
        let end = text[from..]
            .rfind("`, expected")
            .map_or(text.len(), |at| from + at);
        let tail = if end < text.len() { &text[end..] } else { "`" };
        text = format!("{}…{}", &text[..from], tail);
    }
    for named in ["integer `", "floating point `", "boolean `", "character `"] {
        let mut searched = 0;
        while let Some(at) = text[searched..].find(named) {
            let from = searched + at + named.len();
            // A character token may itself be a backtick: skip one character first.
            let skip = text[from..].chars().next().map_or(0, char::len_utf8);
            let end = text[from + skip..]
                .find('`')
                .map_or(text.len(), |at| from + skip + at);
            let tail = if end < text.len() { &text[end..] } else { "`" };
            text = format!("{}…{}", &text[..from], tail);
            searched = from + '…'.len_utf8();
        }
    }
    text
}

/// The first line of `text` (up to a line break, U+2028, U+2029 or any
/// control character), cut to 200 characters.
pub(crate) fn one_line(text: &str) -> String {
    cut(first_line(text), 200)
}

/// The first line of `text`, cut to 80 characters: how a refusal quotes a value.
pub(crate) fn shown(text: &str) -> String {
    cut(first_line(text), 80)
}

fn first_line(text: &str) -> &str {
    text.split(is_line_break).next().unwrap_or_default()
}

/// Whether `c` ends a line as a terminal or a browser shows it: any control
/// character, and the Unicode line and paragraph separators.
pub(crate) fn is_line_break(c: char) -> bool {
    c.is_control() || c == '\u{2028}' || c == '\u{2029}'
}

fn cut(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_owned();
    }
    let head: String = line.chars().take(max - 3).collect();
    format!("{head}...")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every error displays as one line, however long or many-lined its parts.
    #[test]
    fn every_error_displays_one_line() {
        let long = "x".repeat(300);
        let errors: Vec<String> = vec![
            InvalidValue::shape("a line", "one line", "two\nlines").to_string(),
            InvalidValue::Empty { what: "a line" }.to_string(),
            InvalidValue::TooLong {
                what: "a line",
                max: 500,
            }
            .to_string(),
            InvalidValue::OutOfRange {
                what: "a rung",
                rule: "1, 2 or 3",
                value: 4,
            }
            .to_string(),
            WriteRefused::RoomWritesStatus.to_string(),
            WriteRefused::NotTheRoom.to_string(),
            WriteRefused::NotTheWriter {
                verb: "open",
                allowed: "main",
            }
            .to_string(),
            WriteRefused::invalid("state", "bad").to_string(),
            WriteRefused::conflict("ticket B4 is merged").to_string(),
            WriteRefused::not_found("no ticket B4").to_string(),
            ReadRefused::NotAnObject.to_string(),
            ReadRefused::Newer {
                found: 3,
                current: 2,
            }
            .to_string(),
            ReadRefused::Upgrade {
                from: 1,
                reason: Reason::from("r\nsecond"),
            }
            .to_string(),
        ];
        for line in errors {
            assert_eq!(line.lines().count(), 1, "{line}");
        }
        assert_eq!(
            InvalidValue::shape("a line", "one line", "two\nlines").to_string(),
            "a line is one line, not \"two\""
        );
        let cut = InvalidValue::shape("a line", "short", &long).to_string();
        assert!(cut.ends_with("...\""), "{cut}");
        assert_eq!(one_line(&format!("{long}\nsecond")).chars().count(), 200);
    }

    /// A serde message keeps what serde expected and loses every value the
    /// input held (RS-11); a reason is one line whatever it is built from.
    #[test]
    fn a_serde_message_loses_its_values() {
        let table = [
            (
                "invalid type: string \"my secret answer\", expected a map at line 1 column 9",
                "invalid type: string \"…\", expected a map at line 1 column 9",
            ),
            (
                "a line is one line, not \"two \"quoted\" lines\" at line 1 column 3",
                "a line is one line, not \"…\" at line 1 column 3",
            ),
            (
                "unknown variant `my secret`, expected one of `a`, `b`",
                "unknown variant `…`, expected one of `a`, `b`",
            ),
            (
                "unknown variant `my secret`, there are no variants",
                "unknown variant `…`",
            ),
            (
                "unknown field `bogus`, expected `v`",
                "unknown field `bogus`, expected `v`",
            ),
            ("missing field `op`", "missing field `op`"),
            ("unterminated \"my secret", "unterminated \"…"),
            (
                "invalid type: integer `987654321`, expected a string",
                "invalid type: integer `…`, expected a string",
            ),
            (
                "invalid type: floating point `98765.4321`, expected a string",
                "invalid type: floating point `…`, expected a string",
            ),
            (
                "invalid type: boolean `true`, expected a string",
                "invalid type: boolean `…`, expected a string",
            ),
            (
                "invalid type: character `x`, expected a string",
                "invalid type: character `…`, expected a string",
            ),
            (
                "invalid type: character ```, expected a string",
                "invalid type: character `…`, expected a string",
            ),
            (
                "invalid value: integer `-5`, expected u32 and integer `7`",
                "invalid value: integer `…`, expected u32 and integer `…`",
            ),
        ];
        for (message, expected) in table {
            assert_eq!(redacted(message), expected, "{message}");
        }
        assert_eq!(Reason::from("one\u{1b}[2J two\nthree").as_str(), "one");
        assert_eq!(Reason::from("one\u{2028}two").as_str(), "one");
        assert_eq!(Reason::from("one\u{2029}two").as_str(), "one");
    }

    /// Each refusal names the kind the API picks its status from.
    #[test]
    fn each_refusal_names_its_kind() {
        let table = [
            (WriteRefused::RoomWritesStatus, RefusalKind::Forbidden),
            (WriteRefused::NotTheRoom, RefusalKind::Forbidden),
            (
                WriteRefused::NotTheWriter {
                    verb: "open",
                    allowed: "main",
                },
                RefusalKind::Forbidden,
            ),
            (WriteRefused::invalid("f", "r"), RefusalKind::Invalid),
            (WriteRefused::conflict("r"), RefusalKind::Conflict),
            (WriteRefused::not_found("r"), RefusalKind::NotFound),
        ];
        for (err, kind) in table {
            assert_eq!(err.kind(), kind, "{err}");
        }
        assert_eq!(
            InvalidValue::Empty { what: "x" }.kind(),
            RefusalKind::Invalid
        );
        assert_eq!(ReadRefused::NotAnObject.kind(), RefusalKind::Internal);
    }
}
