//! The ask log (ADR 0028, 0030; spec "The ask log", "The ask pipeline"):
//! the daemon's own numbered, append-only file per effort, at the
//! `Instance`'s `ask_log(effort)`. Each answer holds the ask, the option or
//! text, the time and the device; a Secret Card holds only `stored` and
//! later `deleted`, never its value. Lines are read through the upgraders
//! (OP-8).
//!
//! - [`read_ask_log`] reads it whole (`crate::sources` builds each Secret
//!   Card's path from its `stored` lines). Its signature is frozen.
//! - [`append_answer`] logs one answer to one of main's asks. Under the same
//!   lock and atomic append as `crate::journal_write`, it checks the answer
//!   against main's Status Record and the log as they are now: the effort
//!   is not Finished (its PR fact); the ask is main's and open; an option is one of its Card's; a Consent ask's
//!   allowing option comes only from the hold ([`AnswerRoute::Allow`]), and
//!   the hold carries nothing else; a Secret Card takes no answer here. An
//!   ask takes one answer: the same answer sent again is the line already
//!   logged (so a dispatch T3 did not take can be sent again), and another
//!   answer is refused. Nothing is staged across asks: each answer is its
//!   own line.
//! - [`logged_answer`] reads a logged answer back: what the daemon dispatches
//!   to main's thread is built from the log's line, never from the request
//!   (RCH-4).
//! - [`pending`] is what `agent-flow ask pending` prints: every line of an
//!   ask main has not closed. Main acts on it, never on a message's text, so
//!   a forged or doubled `ANSWER` message changes nothing.
//!
//! - A Secret Card's lines (ticket 57): `crate::secrets` stores, takes and
//!   purges each value, and logs `stored` ([`stored_line`]) or `deleted`
//!   ([`deleted_line`]) through [`append`], after the checks of
//!   [`secret_ask`] and [`secret_held`]; [`logged_secret`] reads a line
//!   back. No line holds the value.

use std::path::Path;

use agent_flow_compiler::compile::{Entry, StatusSource};
use agent_flow_compiler::fold_status::{AskRecord, FoldedStatus, fold_status};
use agent_flow_schema::journal::journal_line;
use agent_flow_schema::logs::{AskAnswer, AskLogLine};
use agent_flow_schema::version::{CURRENT_VERSION, read_ask_log_line};
use agent_flow_schema::vocab::{
    AskKind, AskLogNumber, AskNumber, EffortId, EpochMs, Line, MdText, OptionLetter, RefusalKind,
    ThreadId, Writer,
};

use crate::instance::{Instance, InstanceConfigError};
use crate::journal_read::{
    first_line, parse_journal, read_ask_log_file, read_bytes, read_status_journal,
};
use crate::journal_write::{AppendRefused, append_line, as_appended, finish_torn, with_lock};
use crate::legacy;
use crate::live::LiveRefused;
use crate::pr_fact::read_pr_fact;

/// The effort's ask log, every complete line in file order. A missing log
/// is empty.
pub fn read_ask_log(
    instance: &Instance,
    effort: &EffortId,
) -> Result<Vec<Entry<AskLogLine>>, InstanceConfigError> {
    Ok(read_ask_log_file(&instance.ask_log(effort.as_str())?))
}

/// The route an answer came by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerRoute {
    /// `ask-answer`: a tap.
    Tap,
    /// `ask-allow`: a Consent ask's allowing option, after the hold.
    Allow,
}

/// Why an answer was not logged, or a log not read (RS-5): each one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AskLogRefused {
    /// No effort of this agent-flow has the id.
    #[error("no effort {effort}")]
    NoEffort {
        /// The effort asked.
        effort: EffortId,
    },
    /// A Legacy effort is read-only for good (ADR 0032).
    #[error("effort {effort} is a Legacy effort and takes no answer")]
    Legacy {
        /// The effort.
        effort: EffortId,
    },
    /// A Finished effort (its PR merged) is read-only.
    #[error("effort {effort} is Finished and takes no answer")]
    Finished {
        /// The effort.
        effort: EffortId,
    },
    /// Main opened no ask by that number.
    #[error("no ask {ask} in effort {effort}: main has opened {opened}")]
    NoAsk {
        /// The effort.
        effort: EffortId,
        /// The ask asked.
        ask: AskNumber,
        /// How many asks main has opened.
        opened: usize,
    },
    /// Main closed the ask.
    #[error("ask {ask} is closed")]
    Closed {
        /// The ask.
        ask: AskNumber,
    },
    /// The ask has an answer in the log that main has not acted on yet.
    #[error("ask {ask} is already answered, as ask log line {n}")]
    Answered {
        /// The ask.
        ask: AskNumber,
        /// Its answer's line.
        n: AskLogNumber,
    },
    /// A Consent ask's allowing option outside the hold, or the hold on
    /// anything else.
    #[error("{reason}")]
    Consent {
        /// Why, in one line.
        reason: String,
    },
    /// A Secret Card's value goes by its own Send, straight to its file.
    #[error("ask {ask} is a Secret Card: its value goes by its own Send secret")]
    Secret {
        /// The ask.
        ask: AskNumber,
    },
    /// The ask is no Secret Card, so it holds no secret.
    #[error("ask {ask} is a {kind} ask, not a Secret Card")]
    NotSecret {
        /// The ask.
        ask: AskNumber,
        /// Its kind.
        kind: AskKind,
    },
    /// The Secret Card was sent already: Replace stores a new value.
    #[error("ask {ask} already has a secret, as ask log line {n}: Replace stores a new one")]
    Sent {
        /// The ask.
        ask: AskNumber,
        /// Its latest `stored` or `deleted` line.
        n: AskLogNumber,
    },
    /// Replace on a Secret Card never sent.
    #[error("ask {ask} has no secret to replace: send it first")]
    NothingToReplace {
        /// The ask.
        ask: AskNumber,
    },
    /// The Secret Card holds no value to take.
    #[error("ask {ask} holds no secret: {why}")]
    NoSecret {
        /// The ask.
        ask: AskNumber,
        /// Why, in words.
        why: NoSecretWhy,
    },
    /// The answer names an option the Card does not have.
    #[error("ask {ask} has no option {option}")]
    NoOption {
        /// The ask.
        ask: AskNumber,
        /// The option named.
        option: OptionLetter,
    },
    /// The ask carries no Card (a Legacy line).
    #[error("ask {ask} has no Card to answer")]
    NoCard {
        /// The ask.
        ask: AskNumber,
    },
    /// Main's Record names no T3 thread to answer.
    #[error("effort {effort} names no main thread to answer")]
    NoMain {
        /// The effort.
        effort: EffortId,
    },
    /// The log holds no answer at that line.
    #[error("ask log line {n} of effort {effort} is no answer")]
    NotLogged {
        /// The effort.
        effort: EffortId,
        /// The line asked.
        n: AskLogNumber,
    },
    /// The lock, the read or the append failed; the log is unchanged.
    #[error("{0}")]
    Append(#[from] AppendRefused),
    /// The `Instance` refused a path or its clock.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// The effort is Finished or Abandoned: its secrets were purged, and a
    /// Secret Card stores no new one (ticket 90).
    #[error("effort {effort} is {ended}: its secrets are deleted, and no new one is stored")]
    Ended {
        /// The effort.
        effort: EffortId,
        /// Which end its compiled model reads.
        ended: Ended,
    },
    /// The effort's compiled model could not be read, so whether it ended
    /// is not known and no secret is stored. Boxed: a `LiveRefused` can
    /// carry a `SourcesError`, which can carry this.
    #[error("{0}")]
    Live(Box<LiveRefused>),
}

/// How an effort ended, as its compiled model's flags read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Ended {
    /// Its merged fact made it Finished.
    #[error("Finished")]
    Finished,
    /// It was abandoned, and main has not registered since.
    #[error("Abandoned")]
    Abandoned,
}

impl AskLogRefused {
    /// The refusal's kind, from which the API picks its status (RS-5,
    /// API-5). The daemon names a finer code on some (`ask-closed`,
    /// `consent`, `legacy`), each of this kind.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NoEffort { .. } | Self::NoAsk { .. } => RefusalKind::NotFound,
            Self::NoOption { .. } => RefusalKind::Invalid,
            Self::Legacy { .. }
            | Self::Finished { .. }
            | Self::Closed { .. }
            | Self::Answered { .. }
            | Self::Consent { .. }
            | Self::Secret { .. }
            | Self::NotSecret { .. }
            | Self::Sent { .. }
            | Self::NothingToReplace { .. }
            | Self::NoSecret { .. }
            | Self::NoCard { .. }
            | Self::NoMain { .. }
            | Self::Ended { .. } => RefusalKind::Conflict,
            Self::NotLogged { .. } | Self::Instance(_) => RefusalKind::Internal,
            Self::Append(err) => err.kind(),
            Self::Live(err) => err.kind(),
        }
    }
}

/// Why a Secret Card holds no value to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoSecretWhy {
    /// Bernardo has not sent it.
    #[error("it was never sent")]
    NeverSent,
    /// It was taken (or purged), as this line.
    #[error("it was taken, as ask log line {0}")]
    Taken(AskLogNumber),
    /// The log says stored, but its file is gone: another take has it, or
    /// a take whose `deleted` line the log did not record.
    #[error("its file is gone: another take has it, or took it without the ask log recording it")]
    Gone,
}

/// What a Secret Card holds now, by its ask log's latest line for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretHeld {
    /// Nothing was sent.
    Empty,
    /// A value is stored, as this line.
    Stored(AskLogNumber),
    /// Its value was deleted, as this line.
    Deleted(AskLogNumber),
}

/// A Secret Card's `stored` or `deleted` line as the log holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedSecret {
    /// Its line in the ask log.
    pub n: AskLogNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// Its ask.
    pub ask: AskNumber,
    /// Main's thread, as main's Record names it now.
    pub main: ThreadId,
}

/// An answer as the log holds it, ready to dispatch to main's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedAnswer {
    /// Its line in the ask log.
    pub n: AskLogNumber,
    /// The ask it answers.
    pub ask: AskNumber,
    /// Main's thread, as main's Record names it now.
    pub main: ThreadId,
    /// Bernardo's words: `option <L>: <its text>`, or his own text.
    pub words: String,
}

/// What one pending line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// An answer: one option, with its Card's text.
    Option {
        /// The option's letter.
        option: OptionLetter,
        /// Its text on the Card; `None` when the Card has none by that letter.
        text: Option<MdText>,
    },
    /// An answer in Bernardo's own words.
    Text {
        /// What he wrote.
        text: MdText,
    },
    /// A Secret Card's value was stored; never the value.
    Stored,
    /// A Secret Card's file was deleted.
    Deleted,
}

/// One ask log line of an ask main has not closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLine {
    /// Its line in the ask log.
    pub n: AskLogNumber,
    /// When it was logged.
    pub at: EpochMs,
    /// The ask.
    pub ask: AskNumber,
    /// The ask's kind.
    pub kind: AskKind,
    /// What the line says.
    pub what: Pending,
    /// The device an answer came from; `None` on `stored` and `deleted`.
    pub device: Option<Line>,
}

/// Logs Bernardo's `answer` to main's ask `ask` in `effort`, which came by
/// `route` from the paired device named `device`, and returns its line's
/// number: the line already logged when the ask has this very answer.
/// Refused with one line, the log unchanged, unless the effort is not
/// Finished (its PR fact, read under the lock), the ask is main's, open and
/// not answered otherwise, and the answer fits it (see the module doc).
pub fn append_answer(
    instance: &Instance,
    effort: &EffortId,
    ask: AskNumber,
    answer: AskAnswer,
    route: AnswerRoute,
    device: Line,
) -> Result<AskLogNumber, AskLogRefused> {
    append(instance, effort, |record, lines| {
        if read_pr_fact(instance, effort).merged.is_some() {
            return Err(AskLogRefused::Finished {
                effort: effort.clone(),
            });
        }
        let asked = open_ask(record, effort, ask)?;
        fits(asked, &answer, route)?;
        main_thread(record, effort)?;
        if let Some((n, logged)) = answered(lines, ask) {
            return if *logged == answer {
                Ok(ToLog::Logged(n))
            } else {
                Err(AskLogRefused::Answered { ask, n })
            };
        }
        Ok(ToLog::Line(Box::new(move |n, at| AskLogLine::Answer {
            v: CURRENT_VERSION,
            n,
            at,
            ask,
            answer,
            device,
        })))
    })
}

/// A line to log, given its number and its time.
pub type NewLine = Box<dyn FnOnce(AskLogNumber, EpochMs) -> AskLogLine>;

/// What [`append`]'s check gives: a new line, or the line already logged.
pub enum ToLog {
    /// Log this line.
    Line(NewLine),
    /// The log already holds it, as this line; nothing is appended.
    Logged(AskLogNumber),
}

/// Appends one line to `effort`'s ask log, under the efforts' lock (the
/// same lock and atomic append as `crate::journal_write`): `check` sees
/// main's folded Status Record and the log's lines as they are now and
/// gives the line to log (or the line already logged), or refuses. A new
/// line is numbered after the log's last and stamped with the `Instance`'s
/// clock, never before the log's last line. Returns the line's number.
pub fn append(
    instance: &Instance,
    effort: &EffortId,
    check: impl FnOnce(&FoldedStatus, &[Entry<AskLogLine>]) -> Result<ToLog, AskLogRefused>,
) -> Result<AskLogNumber, AskLogRefused> {
    let mut logged = None;
    let numbers = append_lines(instance, effort, |record, lines| {
        Ok(match check(record, lines)? {
            ToLog::Line(line) => vec![line],
            ToLog::Logged(n) => {
                logged = Some(n);
                Vec::new()
            }
        })
    })?;
    match (logged, numbers.first()) {
        (Some(n), _) | (None, Some(&n)) => Ok(n),
        (None, None) => Err(AskLogRefused::Append(AppendRefused::Io {
            path: instance.ask_log(effort.as_str())?.display().to_string(),
            reason: "no line was given to log".to_owned(),
        })),
    }
}

/// Appends any number of lines to `effort`'s ask log in one write, under
/// the efforts' lock, as [`append`] does one: `check` gives them (none is
/// allowed: the lock is then held for `check` alone), numbered in order
/// after the log's last. Returns their numbers.
pub fn append_lines(
    instance: &Instance,
    effort: &EffortId,
    check: impl FnOnce(&FoldedStatus, &[Entry<AskLogLine>]) -> Result<Vec<NewLine>, AskLogRefused>,
) -> Result<Vec<AskLogNumber>, AskLogRefused> {
    let log = instance.ask_log(effort.as_str())?;
    with_lock(instance, || {
        Ok(append_locked(instance, effort, &log, check))
    })?
}

/// [`append_lines`]'s work, inside the lock.
fn append_locked(
    instance: &Instance,
    effort: &EffortId,
    log: &Path,
    check: impl FnOnce(&FoldedStatus, &[Entry<AskLogLine>]) -> Result<Vec<NewLine>, AskLogRefused>,
) -> Result<Vec<AskLogNumber>, AskLogRefused> {
    let io = |reason: String| AppendRefused::Io {
        path: log.display().to_string(),
        reason,
    };
    let record = main_record(instance, effort)?;
    let existing = read_bytes(log).map_err(|err| io(first_line(&err)))?;
    // A torn tail becomes a whole line and keeps its number, on disk too,
    // so every read (`logged_answer`'s included) sees the line `check` sees.
    let existing = finish_torn(log, existing)?;
    let lines = parse_journal(&as_appended(existing.as_deref()), read_ask_log_line);
    let new = check(&record, &lines)?;
    if new.is_empty() {
        return Ok(Vec::new());
    }
    let now = crate::live::now(instance)?;
    let at = last_at(&lines).map_or(now, |last| last.max(now));
    let mut next = next_number(&lines).ok_or_else(|| io("the ask log is full".to_owned()))?;
    let mut numbers = Vec::with_capacity(new.len());
    let mut text = String::new();
    for line in new {
        let n = next;
        text.push_str(
            &journal_line(&line(n, at))
                .map_err(|err| io(format!("the line cannot be serialised: {err}")))?,
        );
        numbers.push(n);
        next = n
            .get()
            .checked_add(1)
            .and_then(|n| AskLogNumber::try_from(n).ok())
            .ok_or_else(|| io("the ask log is full".to_owned()))?;
    }
    append_line(log, existing.as_deref(), &text)?;
    Ok(numbers)
}

/// The answer the log holds at line `n`, as the daemon dispatches it: its
/// ask, main's thread now, and Bernardo's words. Refused when line `n` is no
/// answer to one of main's asks.
pub fn logged_answer(
    instance: &Instance,
    effort: &EffortId,
    n: AskLogNumber,
) -> Result<LoggedAnswer, AskLogRefused> {
    let record = main_record(instance, effort)?;
    let lines = read_ask_log(instance, effort)?;
    let not_logged = || AskLogRefused::NotLogged {
        effort: effort.clone(),
        n,
    };
    let (ask, answer) = lines
        .iter()
        .find_map(|entry| match entry {
            Entry::Read { read, .. } => match &read.write {
                AskLogLine::Answer {
                    n: line,
                    ask,
                    answer,
                    ..
                } if *line == n => Some((*ask, answer.clone())),
                _ => None,
            },
            Entry::Broken { .. } => None,
        })
        .ok_or_else(not_logged)?;
    let asked = record
        .asks
        .iter()
        .find(|a| a.number == ask)
        .ok_or_else(not_logged)?;
    let words = match &answer {
        AskAnswer::Option { option } => match option_text(asked, option) {
            Some(text) => format!("option {option}: {text}"),
            None => format!("option {option}"),
        },
        AskAnswer::Text { text } => text.as_str().to_owned(),
    };
    Ok(LoggedAnswer {
        n,
        ask,
        main: main_thread(&record, effort)?,
        words,
    })
}

/// Every ask log line of an ask main has not closed, in log order: what
/// main has not acted on yet. A line naming no ask of main's is no one's
/// answer and is left out, as is a broken line.
pub fn pending(instance: &Instance, effort: &EffortId) -> Result<Vec<PendingLine>, AskLogRefused> {
    let record = main_record(instance, effort)?;
    let lines = read_ask_log(instance, effort)?;
    let mut pending = Vec::new();
    for entry in &lines {
        let Entry::Read { read, .. } = entry else {
            continue;
        };
        let (n, at, ask, what, device) = match &read.write {
            AskLogLine::Answer {
                n,
                at,
                ask,
                answer,
                device,
                ..
            } => (*n, *at, *ask, Some(answer), Some(device.clone())),
            AskLogLine::Stored { n, at, ask, .. } => (*n, *at, *ask, None, None),
            AskLogLine::Deleted { n, at, ask, .. } => (*n, *at, *ask, None, None),
        };
        let Some(asked) = record.asks.iter().find(|a| a.number == ask) else {
            continue;
        };
        if !asked.is_open() {
            continue;
        }
        let what = match (&read.write, what) {
            (_, Some(AskAnswer::Option { option })) => Pending::Option {
                option: option.clone(),
                text: option_text(asked, option).cloned(),
            },
            (_, Some(AskAnswer::Text { text })) => Pending::Text { text: text.clone() },
            (AskLogLine::Deleted { .. }, None) => Pending::Deleted,
            (_, None) => Pending::Stored,
        };
        pending.push(PendingLine {
            n,
            at,
            ask,
            kind: asked.kind,
            what,
            device,
        });
    }
    Ok(pending)
}

/// Main's Status Record and the effort's ask log, as they are now: what
/// `crate::secrets` checks a take against before it claims the file.
pub fn record_and_log(
    instance: &Instance,
    effort: &EffortId,
) -> Result<(FoldedStatus, Vec<Entry<AskLogLine>>), AskLogRefused> {
    let record = main_record(instance, effort)?;
    Ok((record, read_ask_log(instance, effort)?))
}

/// Main's ask `ask` when it is a Secret Card, and open when `open` is
/// asked; main's thread must be named too, since main is told the path.
pub fn secret_ask<'a>(
    record: &'a FoldedStatus,
    effort: &EffortId,
    ask: AskNumber,
    open: bool,
) -> Result<&'a AskRecord, AskLogRefused> {
    let asked = if open {
        open_ask(record, effort, ask)?
    } else {
        record
            .asks
            .iter()
            .find(|a| a.number == ask)
            .ok_or_else(|| AskLogRefused::NoAsk {
                effort: effort.clone(),
                ask,
                opened: record.asks.len(),
            })?
    };
    if asked.kind != AskKind::Secret {
        return Err(AskLogRefused::NotSecret {
            ask,
            kind: asked.kind,
        });
    }
    main_thread(record, effort)?;
    Ok(asked)
}

/// What the Secret Card `ask` holds now, by the log's latest `stored` or
/// `deleted` line for it.
pub fn secret_held(lines: &[Entry<AskLogLine>], ask: AskNumber) -> SecretHeld {
    lines
        .iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Read { read, .. } => match &read.write {
                AskLogLine::Stored { n, ask: a, .. } if *a == ask => Some(SecretHeld::Stored(*n)),
                AskLogLine::Deleted { n, ask: a, .. } if *a == ask => Some(SecretHeld::Deleted(*n)),
                _ => None,
            },
            Entry::Broken { .. } => None,
        })
        .unwrap_or(SecretHeld::Empty)
}

/// The `stored` line of the Secret Card `ask`: when, never what.
pub fn stored_line(ask: AskNumber) -> ToLog {
    ToLog::Line(Box::new(move |n, at| AskLogLine::Stored {
        v: CURRENT_VERSION,
        n,
        at,
        ask,
    }))
}

/// The `deleted` line of the Secret Card `ask`.
pub fn deleted_line(ask: AskNumber) -> ToLog {
    ToLog::Line(deleted(ask))
}

/// The `deleted` line of the Secret Card `ask`, for [`append_lines`].
pub fn deleted(ask: AskNumber) -> NewLine {
    Box::new(move |n, at| AskLogLine::Deleted {
        v: CURRENT_VERSION,
        n,
        at,
        ask,
    })
}

/// The Secret Card line the log holds at `n` (`stored` or `deleted`), with
/// main's thread now. Refused when line `n` is neither.
pub fn logged_secret(
    instance: &Instance,
    effort: &EffortId,
    n: AskLogNumber,
) -> Result<LoggedSecret, AskLogRefused> {
    let (record, lines) = record_and_log(instance, effort)?;
    let (at, ask) = lines
        .iter()
        .find_map(|entry| match entry {
            Entry::Read { read, .. } => match &read.write {
                AskLogLine::Stored {
                    n: line, at, ask, ..
                }
                | AskLogLine::Deleted {
                    n: line, at, ask, ..
                } if *line == n => Some((*at, *ask)),
                _ => None,
            },
            Entry::Broken { .. } => None,
        })
        .ok_or_else(|| AskLogRefused::NotLogged {
            effort: effort.clone(),
            n,
        })?;
    Ok(LoggedSecret {
        n,
        at,
        ask,
        main: main_thread(&record, effort)?,
    })
}

/// Main's Status Record, folded whole: refused when the effort is no
/// effort of this agent-flow (a Legacy one, or none).
fn main_record(instance: &Instance, effort: &EffortId) -> Result<FoldedStatus, AskLogRefused> {
    let source = StatusSource {
        writer: Writer::main(),
        journal: read_status_journal(&instance.status_journal(effort.as_str())?),
    };
    let (record, _) = fold_status(&source, effort, None);
    if record.open.is_some() {
        return Ok(record);
    }
    Err(if legacy::find_legacy(instance, effort).is_some() {
        AskLogRefused::Legacy {
            effort: effort.clone(),
        }
    } else {
        AskLogRefused::NoEffort {
            effort: effort.clone(),
        }
    })
}

/// Main's ask `ask`, while it is open.
fn open_ask<'a>(
    record: &'a FoldedStatus,
    effort: &EffortId,
    ask: AskNumber,
) -> Result<&'a AskRecord, AskLogRefused> {
    let asked = record
        .asks
        .iter()
        .find(|a| a.number == ask)
        .ok_or_else(|| AskLogRefused::NoAsk {
            effort: effort.clone(),
            ask,
            opened: record.asks.len(),
        })?;
    if asked.is_open() {
        Ok(asked)
    } else {
        Err(AskLogRefused::Closed { ask })
    }
}

/// The log's answer to `ask` and its line, if it has one.
fn answered(lines: &[Entry<AskLogLine>], ask: AskNumber) -> Option<(AskLogNumber, &AskAnswer)> {
    lines.iter().find_map(|entry| match entry {
        Entry::Read { read, .. } => match &read.write {
            AskLogLine::Answer {
                n, ask: a, answer, ..
            } if *a == ask => Some((*n, answer)),
            _ => None,
        },
        Entry::Broken { .. } => None,
    })
}

/// Whether `answer`, by `route`, fits the ask: a Card to answer, no Secret
/// Card, an option the Card has, and a Consent ask's allowing option only
/// by the hold, which carries nothing else.
fn fits(asked: &AskRecord, answer: &AskAnswer, route: AnswerRoute) -> Result<(), AskLogRefused> {
    let ask = asked.number;
    if asked.kind == AskKind::Secret {
        return Err(AskLogRefused::Secret { ask });
    }
    let Some(card) = &asked.card else {
        return Err(AskLogRefused::NoCard { ask });
    };
    if let AskAnswer::Option { option } = answer
        && option_text(asked, option).is_none()
    {
        return Err(AskLogRefused::NoOption {
            ask,
            option: option.clone(),
        });
    }
    let consent = |reason: String| Err(AskLogRefused::Consent { reason });
    let allowing = card
        .consent
        .as_ref()
        .filter(|_| asked.kind == AskKind::Consent);
    match (route, allowing, answer) {
        (AnswerRoute::Tap, Some(allows), AskAnswer::Option { option }) if option == allows => {
            consent(format!(
                "option {option} allows ask {ask}: it is sent by holding, through ask-allow"
            ))
        }
        (AnswerRoute::Tap, _, _) => Ok(()),
        (AnswerRoute::Allow, None, _) => consent(format!(
            "ask {ask} is a {} ask: only a Consent ask's allowing option is held",
            asked.kind
        )),
        (AnswerRoute::Allow, Some(allows), AskAnswer::Option { option }) if option == allows => {
            Ok(())
        }
        (AnswerRoute::Allow, Some(allows), _) => consent(format!(
            "only option {allows} allows ask {ask}; any other answer is sent on a tap, through ask-answer"
        )),
    }
}

/// The text of the ask Card's option `option`.
fn option_text<'a>(asked: &'a AskRecord, option: &OptionLetter) -> Option<&'a MdText> {
    asked
        .card
        .as_ref()?
        .options
        .iter()
        .find(|o| o.letter == *option)
        .map(|o| &o.text)
}

/// Main's thread now: the latest `open` or `main-thread`.
fn main_thread(record: &FoldedStatus, effort: &EffortId) -> Result<ThreadId, AskLogRefused> {
    record
        .mains
        .last()
        .and_then(|main| main.address.as_ref())
        .map(|address| address.thread_id.clone())
        .ok_or_else(|| AskLogRefused::NoMain {
            effort: effort.clone(),
        })
}

/// The next line's number: after the last numbered line, and after every
/// line, broken ones included, so no number is given twice. `None` once the
/// numbers run out.
fn next_number(lines: &[Entry<AskLogLine>]) -> Option<AskLogNumber> {
    let numbered = lines
        .iter()
        .filter_map(|entry| match entry {
            Entry::Read { read, .. } => Some(number_of(&read.write).get()),
            Entry::Broken { .. } => None,
        })
        .max()
        .unwrap_or(0);
    let counted = u32::try_from(lines.len()).ok()?;
    AskLogNumber::try_from(numbered.max(counted).checked_add(1)?).ok()
}

/// A line's number.
fn number_of(line: &AskLogLine) -> AskLogNumber {
    match line {
        AskLogLine::Answer { n, .. }
        | AskLogLine::Stored { n, .. }
        | AskLogLine::Deleted { n, .. } => *n,
    }
}

/// The last read line's time.
fn last_at(lines: &[Entry<AskLogLine>]) -> Option<EpochMs> {
    lines.iter().rev().find_map(|entry| match entry {
        Entry::Read { read, .. } => Some(match &read.write {
            AskLogLine::Answer { at, .. }
            | AskLogLine::Stored { at, .. }
            | AskLogLine::Deleted { at, .. } => *at,
        }),
        Entry::Broken { .. } => None,
    })
}
