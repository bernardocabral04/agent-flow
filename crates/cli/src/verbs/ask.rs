//! `agent-flow ask pending [--effort <effort>]`
//!
//! Prints the Board's answers to main's asks that main has not acted on yet:
//! every ask log line of an ask main has not closed with `ask-closed`, one
//! per line, in log order (ADR 0028, 0030):
//!
//! ```text
//! ANSWER <ask> · log <n> · <kind> · option <L>: <its text> · <time> · <device>
//! ANSWER <ask> · log <n> · <kind> · own words: "<his text>" · <time> · <device>
//! ANSWER <ask> · log <n> · secret · stored · <time>
//! ```
//!
//! or `nothing pending`. Main acts on what it prints, never on an `ANSWER`
//! message's text, so a forged or doubled message changes nothing. Own words
//! print quoted and escaped, on one line. For a Secret Card it prints only
//! that the value is stored (or deleted), never the value. It reads the ask
//! log and the Status Record through `store::ask_log::pending` and writes
//! nothing. Without `--effort` the effort is the one whose main is the
//! calling thread (`T3CODE_THREAD_ID`), as `whoami` finds it.

use agent_flow_schema::vocab::{EffortId, EpochMs, ThreadId};
use agent_flow_store::ask_log::{AskLogRefused, Pending, PendingLine, pending};
use agent_flow_store::lookup::{CallerRole, find_caller};

use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::open::THREAD_VAR;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "ask pending";

/// What `ask pending` prints when no answer waits.
pub const NOTHING_PENDING: &str = "nothing pending";

/// What `ask` does.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: AskVerb,
}

/// The `ask` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum AskVerb {
    /// Prints the Board's answers main has not acted on yet; reads only.
    Pending {
        /// The effort; without it, the one whose main is the calling thread.
        #[arg(long)]
        effort: Option<EffortId>,
    },
}

/// Prints the pending answers.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let fail = failer(io, "ask pending");
    let AskVerb::Pending { effort } = args.action;
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        // VRB-5: an instance refused is exit 2.
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let effort = match effort {
        Some(effort) => effort,
        None => match mains_effort(&instance, io) {
            Ok(effort) => effort,
            Err(reason) => return fail.fail(reason),
        },
    };
    let lines = match pending(&instance, &effort) {
        Ok(lines) => lines,
        // VRB-5: the instance's clock or a path refused is exit 2.
        Err(err @ AskLogRefused::Instance(_)) => return fail.code(Exit::USAGE).fail(err),
        Err(err) => return fail.fail(err),
    };
    if lines.is_empty() {
        io.out(NOTHING_PENDING);
    }
    for line in &lines {
        io.out(&pending_line(line));
    }
    Exit::OK
}

/// The effort whose main is the calling thread, or why there is none.
fn mains_effort(
    instance: &agent_flow_store::instance::Instance,
    io: &Io,
) -> Result<EffortId, String> {
    let thread = io
        .env
        .get(THREAD_VAR)
        .filter(|thread| !thread.is_empty())
        .ok_or_else(|| {
            format!("give --effort, or run it from main's T3 thread ({THREAD_VAR} is not set)")
        })?;
    let thread =
        ThreadId::try_from(thread.as_str()).map_err(|err| format!("{THREAD_VAR}: {err}"))?;
    match find_caller(instance, &thread) {
        Some(caller) if caller.role == CallerRole::Main => Ok(caller.effort),
        _ => Err(format!(
            "thread {thread} is no effort's main; give --effort"
        )),
    }
}

/// One pending line, as the module doc shows it.
fn pending_line(line: &PendingLine) -> String {
    let what = match &line.what {
        Pending::Option {
            option,
            text: Some(text),
        } => format!("option {option}: {}", one_line(text.as_str())),
        Pending::Option { option, text: None } => format!("option {option}"),
        Pending::Text { text } => format!("own words: {:?}", text.as_str()),
        Pending::Stored => "stored".to_owned(),
        Pending::Deleted => "deleted".to_owned(),
    };
    let mut parts = vec![
        format!("ANSWER {}", line.ask),
        format!("log {}", line.n),
        line.kind.to_string(),
        what,
        time(line.at),
    ];
    if let Some(device) = &line.device {
        parts.push(device.to_string());
    }
    parts.join(" · ")
}

/// An option's text on one line: each run of whitespace one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A moment as UTC to the second, `2026-12-12T09:30:00Z`.
fn time(at: EpochMs) -> String {
    i64::try_from(at.0)
        .ok()
        .and_then(|millis| jiff::Timestamp::from_millisecond(millis).ok())
        .map_or_else(
            || format!("{} ms", at.0),
            |stamp| stamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
        )
}
