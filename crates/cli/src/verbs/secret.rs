//! `agent-flow secret take <ask> --to <destination> [--effort <effort>]`
//!
//! Main reads a Secret Card's value once (ADR 0030): this writes the value
//! to the destination, deletes the stored file and logs `deleted` in the
//! ask log (`store::secrets::take`). The destination is an absolute path: a
//! file, written whole at 0600, or a pipe that exists, such as a process
//! substitution (`--to >(gh secret set TOKEN)`) whose reader waits,
//! written as it is. It is
//! never this command's own stdout or stderr, which an agent's tool keeps
//! in its conversation. It prints one line naming the ask, the destination
//! and the ask log's line (its `deleted` line, or the `stored` line of a
//! newer value Replace stored while it ran), and never the value; no log line or Record
//! holds it (RS-11). A second take fails with one line, as does any
//! refusal, which keeps the secret. Without `--effort` the effort is the one
//! whose main is the calling thread (`T3CODE_THREAD_ID`), as `whoami` finds
//! it.

use agent_flow_schema::vocab::{AbsPath, AskNumber, EffortId, ThreadId};
use agent_flow_store::ask_log::AskLogRefused;
use agent_flow_store::instance::Instance;
use agent_flow_store::lookup::{CallerRole, find_caller};
use agent_flow_store::secrets::{SecretError, take};

use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::ask_number;
use crate::verbs::open::THREAD_VAR;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "secret take 3 --to /home/you/.config/acme/token";

/// What `secret` does.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: SecretVerb,
}

/// The `secret` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum SecretVerb {
    /// Writes a Secret Card's value to its destination, then deletes it; never prints it.
    Take {
        /// The ask's number, as ask-open printed it.
        #[arg(value_parser = ask_number)]
        ask: AskNumber,
        /// The effort; without it, the one whose main is the calling thread.
        #[arg(long)]
        effort: Option<EffortId>,
        /// An absolute path: a file, written at 0600, or a pipe such as >(command); never this command's stdout.
        #[arg(long, value_name = "DESTINATION")]
        to: AbsPath,
    },
}

/// Takes the secret to its destination.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let fail = failer(io, "secret take");
    let SecretVerb::Take { ask, effort, to } = args.action;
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
    match take(&instance, &effort, ask, &to) {
        Ok(taken) => {
            let after = if taken.newer {
                "a newer value Replace stored meanwhile is kept"
            } else {
                "its file is deleted"
            };
            io.out(&format!(
                "took ask {ask}'s secret to {to}; {after}, as ask log line {}",
                taken.n
            ));
            Exit::OK
        }
        // VRB-5: the instance's clock or a path refused is exit 2.
        Err(err) if refused_instance(&err) => fail.code(Exit::USAGE).fail(err),
        Err(err) => fail.fail(err),
    }
}

/// Whether the `Instance` refused a path or its clock, directly or under
/// the ask log.
fn refused_instance(err: &SecretError) -> bool {
    match err {
        SecretError::Instance(_) => true,
        SecretError::Log(log) => matches!(**log, AskLogRefused::Instance(_)),
        _ => false,
    }
}

/// The effort whose main is the calling thread, or why there is none.
fn mains_effort(instance: &Instance, io: &Io) -> Result<EffortId, String> {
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
