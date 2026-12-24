//! The operate log (RCH-9; spec "Operate requests"): every thread an
//! operate request created (`create`, appended before the thread is
//! created) and its `archive`, one file per daemon at the `Instance`'s
//! `operate_log()`. The daemon refuses to dispatch to, read or archive a
//! thread it does not hold. Lines are read through the upgraders (OP-8).
//!
//! - [`read_operate_log`] reads it whole (ticket 39). Its signature is
//!   frozen.
//! - [`caller_of`] is the one test a dispatch, read or archive passes: the
//!   caller whose request created a thread the log holds.
//! - [`append_create`] logs a thread before it exists: one minted for a
//!   `create`, or one derived from a held thread (a `delegate_task` child of
//!   a `harness verify` thread, logged as `harness verify`'s).
//! - [`append_archive`] logs an archive T3 took.
//!
//! Each append runs under the same lock and atomic append as
//! `crate::journal_write`, stamped with the `Instance`'s clock.

use agent_flow_compiler::compile::Entry;
use agent_flow_schema::journal::journal_line;
use agent_flow_schema::logs::{OperateLogLine, operate_log_holds};
use agent_flow_schema::version::{CURRENT_VERSION, read_operate_log_line};
use agent_flow_schema::vocab::{OperateCaller, ThreadId};

use crate::instance::Instance;
use crate::journal_read::{first_line, parse_journal, read_bytes, read_operate_log_file};
use crate::journal_write::{AppendRefused, append_line, with_lock};

/// The operate log, every complete line in file order. A missing log is
/// empty.
pub fn read_operate_log(instance: &Instance) -> Vec<Entry<OperateLogLine>> {
    read_operate_log_file(&instance.operate_log())
}

/// The caller whose request created `thread`, when the log holds it.
pub fn caller_of(instance: &Instance, thread: &ThreadId) -> Option<OperateCaller> {
    lines(&read_operate_log(instance))
        .into_iter()
        .find_map(|line| match line {
            OperateLogLine::Create { thread: t, by, .. } if t == thread => Some(*by),
            _ => None,
        })
}

/// Logs `thread` as created by `by`, before it exists. A thread the log
/// already holds is not logged again.
pub fn append_create(
    instance: &Instance,
    thread: &ThreadId,
    by: OperateCaller,
) -> Result<(), AppendRefused> {
    append(instance, |at| OperateLogLine::Create {
        v: CURRENT_VERSION,
        at,
        thread: thread.clone(),
        by,
    })
}

/// Logs `thread`'s archive.
pub fn append_archive(instance: &Instance, thread: &ThreadId) -> Result<(), AppendRefused> {
    append(instance, |at| OperateLogLine::Archive {
        v: CURRENT_VERSION,
        at,
        thread: thread.clone(),
    })
}

/// Appends the line `make` builds at the Instance's clock, under the lock.
/// A `create` of a thread the log already holds appends nothing.
fn append(
    instance: &Instance,
    make: impl FnOnce(agent_flow_schema::vocab::EpochMs) -> OperateLogLine,
) -> Result<(), AppendRefused> {
    let log = instance.operate_log();
    with_lock(instance, || {
        let io = |reason: String| AppendRefused::Io {
            path: log.display().to_string(),
            reason,
        };
        let existing = read_bytes(&log).map_err(|err| io(first_line(&err)))?;
        let line = make(crate::live::now(instance)?);
        if let OperateLogLine::Create { thread, .. } = &line {
            let held = existing
                .as_deref()
                .map(|bytes| parse_journal(bytes, read_operate_log_line))
                .unwrap_or_default();
            if operate_log_holds(lines(&held), thread) {
                return Ok(());
            }
        }
        let text = journal_line(&line)
            .map_err(|err| io(format!("the line cannot be serialised: {err}")))?;
        append_line(&log, existing.as_deref(), &text)
    })
}

/// The lines read, the broken ones left out.
fn lines(entries: &[Entry<OperateLogLine>]) -> Vec<&OperateLogLine> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Read { read, .. } => Some(&read.write),
            Entry::Broken { .. } => None,
        })
        .collect()
}
