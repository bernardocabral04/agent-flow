//! The tolerant journal reader (OP-8): every journal and log line is read
//! through the schema's upgraders and handed to the compiler as an
//! [`Entry`], and no file is ever written back.
//!
//! - A missing file is an empty journal.
//! - A torn last line (no trailing newline, as a writer killed mid-line
//!   leaves it) is skipped: it is never handed over.
//! - A blank line is skipped; line numbers still count it.
//! - A line an upgrader retires whole (`main-session`, `lane-cap`) is
//!   dropped.
//! - Any other line that is not UTF-8, not JSON, or fails its upgrade or
//!   validation is a broken entry: its one-line reason, its stamp when one
//!   reads, and what it parsed to, so the compiler can name the node or Card
//!   it meant.
//! - A file that cannot be read at all is one broken line saying why, so
//!   only its own Record breaks.
//!
//! `journal_write` folds the very bytes it read under its lock through
//! [`parse_journal`], so a write is checked against what this reader sees.
//!
//! Ported from matt-board's `server/src/sources/journal-read.ts`.

use std::io::{BufRead, BufReader, ErrorKind};
use std::path::Path;

use agent_flow_compiler::compile::Entry;
use agent_flow_schema::error::ReadRefused;
use agent_flow_schema::logs::{AskLogLine, OperateLogLine, SendLogLine};
use agent_flow_schema::room_record::RoomWrite;
use agent_flow_schema::status_record::StatusWrite;
use agent_flow_schema::version::{
    ReadLine, read_ask_log_line, read_operate_log_line, read_room_write, read_send_log_line,
    read_status_write,
};
use agent_flow_schema::vocab::EpochMs;
use serde_json::Value;

/// One kind's line reader from the schema: parse, upgrade, validate.
/// `Ok(None)` when an upgrader retired the line whole.
pub type LineReader<W> = fn(&str) -> Result<Option<ReadLine<W>>, ReadRefused>;

/// A journal file's bytes, or `None` when it does not exist.
pub fn read_bytes(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Every complete line of `bytes`, read with `read`, in file order.
pub fn parse_journal<W>(bytes: &[u8], read: LineReader<W>) -> Vec<Entry<W>> {
    let mut parts: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
    // What follows the last newline is empty, or a torn line.
    parts.pop();
    let mut entries = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        let line = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if let Some(entry) = parse_line(line, part, read) {
            entries.push(entry);
        }
    }
    entries
}

/// One line read, or `None` when it is blank or retired whole.
fn parse_line<W>(line: u32, bytes: &[u8], read: LineReader<W>) -> Option<Entry<W>> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Some(Entry::Broken {
            line,
            error: "a journal line that is not UTF-8".to_owned(),
            at: None,
            raw: None,
        });
    };
    if text.trim().is_empty() {
        return None;
    }
    match read(text) {
        Ok(Some(read)) => Some(Entry::Read { line, read }),
        Ok(None) => None,
        Err(refused) => {
            let raw = serde_json::from_str::<Value>(text).ok();
            Some(Entry::Broken {
                line,
                error: refused.to_string(),
                at: raw.as_ref().and_then(stamp_of),
                raw,
            })
        }
    }
}

/// A broken line's `at`, when it holds a whole, non-negative one.
fn stamp_of(raw: &Value) -> Option<EpochMs> {
    raw.get("at").and_then(Value::as_u64).map(EpochMs)
}

/// The journal at `path`, read tolerantly: a missing file is empty, and one
/// that cannot be read is one broken line saying why.
pub fn read_journal<W>(path: &Path, read: LineReader<W>) -> Vec<Entry<W>> {
    match read_bytes(path) {
        Ok(Some(bytes)) => parse_journal(&bytes, read),
        Ok(None) => Vec::new(),
        Err(err) => vec![unreadable(&err)],
    }
}

/// The journal at `path` as [`read_journal`] reads it, a line at a time
/// ([`parse_lines`]): the file's bytes are never held whole. For a read
/// whose caller keeps only part of each line (a Legacy effort's Settled
/// row, RS-9).
pub fn read_journal_by_line<W>(
    path: &Path,
    read: LineReader<W>,
    keep: fn(&mut Entry<W>),
) -> Vec<Entry<W>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(err) => return vec![unreadable(&err)],
    };
    parse_lines(BufReader::new(file), read, keep).unwrap_or_else(|err| vec![unreadable(&err)])
}

/// Every complete line `lines` gives, read with `read`, in order: what
/// [`parse_journal`] reads of the same bytes. Each entry passes through
/// `keep` before it is kept, so what `keep` drops of a line is never held
/// beside the lines after it. `Err` when `lines` fails: no entry is handed
/// over, as a file that cannot be read whole hands none.
pub fn parse_lines<W>(
    mut lines: impl BufRead,
    read: LineReader<W>,
    keep: fn(&mut Entry<W>),
) -> std::io::Result<Vec<Entry<W>>> {
    let mut entries = Vec::new();
    let mut bytes = Vec::new();
    let mut line = 0u32;
    loop {
        bytes.clear();
        // What follows the last newline is empty, or a torn line: never
        // handed over.
        if lines.read_until(b'\n', &mut bytes)? == 0 || bytes.pop() != Some(b'\n') {
            return Ok(entries);
        }
        line = line.saturating_add(1);
        if let Some(mut entry) = parse_line(line, &bytes, read) {
            keep(&mut entry);
            entries.push(entry);
        }
    }
}

/// The one broken line of a journal that cannot be read.
pub fn unreadable<W>(err: &std::io::Error) -> Entry<W> {
    Entry::Broken {
        line: 1,
        error: format!("the journal cannot be read: {}", first_line(err)),
        at: None,
        raw: None,
    }
}

/// An error's first line: what a one-line refusal quotes of it (RS-5).
pub(crate) fn first_line(err: &impl std::fmt::Display) -> String {
    let text = err.to_string();
    text.lines().next().unwrap_or("unknown error").to_owned()
}

/// A Status Record journal, main's or an Orch's.
pub fn read_status_journal(path: &Path) -> Vec<Entry<StatusWrite>> {
    read_journal(path, read_status_write)
}

/// A room Record journal.
pub fn read_room_journal(path: &Path) -> Vec<Entry<RoomWrite>> {
    read_journal(path, read_room_write)
}

/// A room's Send log.
pub fn read_send_log_file(path: &Path) -> Vec<Entry<SendLogLine>> {
    read_journal(path, read_send_log_line)
}

/// An effort's ask log.
pub fn read_ask_log_file(path: &Path) -> Vec<Entry<AskLogLine>> {
    read_journal(path, read_ask_log_line)
}

/// The daemon's operate log.
pub fn read_operate_log_file(path: &Path) -> Vec<Entry<OperateLogLine>> {
    read_journal(path, read_operate_log_line)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use super::*;
    use crate::testing::TestHome;

    const OPEN: &str = r#"{"v":2,"at":5,"effort":"e-1","writer":"main","op":{"verb":"open","repoRoot":"/r","scratchDir":"/r/s","environment":"box","main":{"harness":"claude-t3","threadId":"t-1"}}}"#;
    const NEXT: &str =
        r#"{"v":2,"at":6,"effort":"e-1","writer":"main","op":{"verb":"next","line":"x"}}"#;

    /// What one entry is, in short: `read <line>` or `broken <line> <at>`.
    fn shape(entry: &Entry<StatusWrite>) -> String {
        match entry {
            Entry::Read { line, .. } => format!("read {line}"),
            Entry::Broken { line, at, raw, .. } => {
                format!("broken {line} {:?} {}", at.map(|a| a.0), raw.is_some())
            }
        }
    }

    /// Complete lines are read through the upgraders; a blank line and a
    /// torn tail are skipped; a line that is not UTF-8, not JSON or fails
    /// validation is broken with its stamp and what it parsed to; a line
    /// an upgrader retires whole is dropped. Line numbers count every line.
    #[test]
    fn every_kind_of_line_reads_as_the_compiler_expects() {
        let retired =
            r#"{"v":1,"at":7,"effort":"e-1","writer":"main","op":{"verb":"lane-cap","cap":3}}"#;
        let invalid = r#"{"v":2,"at":8,"effort":"e-1","writer":"main","op":{"verb":"bogus"}}"#;
        let table: [(Vec<u8>, Vec<&str>); 6] = [
            (
                format!("{OPEN}\n{NEXT}\n").into_bytes(),
                vec!["read 1", "read 2"],
            ),
            (
                format!("{OPEN}\n\n{NEXT}\n").into_bytes(),
                vec!["read 1", "read 3"],
            ),
            (format!("{OPEN}\n{NEXT}").into_bytes(), vec!["read 1"]),
            (
                format!("not json\n{OPEN}\n").into_bytes(),
                vec!["broken 1 None false", "read 2"],
            ),
            (
                format!("{invalid}\n{retired}\n").into_bytes(),
                vec!["broken 1 Some(8) true"],
            ),
            (
                [b"\xff\xfe\n".as_slice(), format!("{OPEN}\n").as_bytes()].concat(),
                vec!["broken 1 None false", "read 2"],
            ),
        ];
        for (bytes, want) in table {
            let whole = parse_journal(&bytes, read_status_write);
            let got: Vec<String> = whole.iter().map(shape).collect();
            assert_eq!(got, want, "{}", String::from_utf8_lossy(&bytes));
            // Read a line at a time, the same bytes are the same entries.
            assert_eq!(
                parse_lines(bytes.as_slice(), read_status_write, |_| {}).unwrap(),
                whole,
                "{}",
                String::from_utf8_lossy(&bytes)
            );
        }
    }

    /// Read a line at a time, each entry passes through `keep` before it is
    /// kept.
    #[test]
    fn a_line_at_a_time_keeps_what_keep_leaves_of_each_entry() {
        fn as_line_nine(entry: &mut Entry<StatusWrite>) {
            if let Entry::Read { line, .. } = entry {
                *line = 9;
            }
        }
        let bytes = format!("{OPEN}\nnot json\n{NEXT}\n");
        let kept: Vec<String> = parse_lines(bytes.as_bytes(), read_status_write, as_line_nine)
            .unwrap()
            .iter()
            .map(shape)
            .collect();
        assert_eq!(kept, ["read 9", "broken 2 None false", "read 9"]);
    }

    /// A broken line's reason is one line.
    #[test]
    fn a_broken_line_says_why_in_one_line() {
        let entries = parse_journal(b"not json\n", read_status_write);
        let Some(Entry::Broken { error, .. }) = entries.first() else {
            panic!("{entries:?}");
        };
        assert!(error.starts_with("not JSON: "), "{error}");
        assert_eq!(error.lines().count(), 1);
    }

    /// A missing journal is empty; one that cannot be read is one broken
    /// line saying why.
    #[test]
    fn a_missing_journal_is_empty_and_an_unreadable_one_is_one_broken_line() {
        let home = TestHome::new();
        let missing = home.instance.status_journal("e-1").unwrap();
        assert!(read_status_journal(&missing).is_empty());
        let a_folder = home.instance.state_dir().to_path_buf();
        std::fs::create_dir_all(&a_folder).unwrap();
        let entries = read_status_journal(&a_folder);
        assert_eq!(entries.len(), 1);
        let Some(Entry::Broken { line, error, .. }) = entries.first() else {
            panic!("{entries:?}");
        };
        assert_eq!(*line, 1);
        assert!(error.starts_with("the journal cannot be read: "), "{error}");
    }
}
