//! `agent-flow eta <effort>`
//!
//! Prints the effort's ETA, the same text the Board's Status band shows:
//! "likely done Wed 14:00 (between today 18:00 and Thu 10:00) · ~11h of
//! active work", "not enough history yet", or "no agent work left" on a
//! Finished effort (`agent_flow_compiler::eta`). The ETA learns only from this
//! Environment's finished efforts (`store::history`). It reads the live model
//! through `live_model` with the T3 facts from `daemon_client::ask_facts`,
//! compiling with no facts when the daemon does not answer within the Board
//! answer wait (VRB-6, VRB-13; ADR 0004, 0030, 0038). Writes nothing. A
//! missing or unreadable effort is one line, exit 1; an `Instance` refused is
//! exit 2 (VRB-5).

use agent_flow_schema::vocab::EffortId;

use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::show::live;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "eta acme-2026-12-12";

/// The effort whose ETA to print.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort.
    pub effort: EffortId,
}

/// Prints the ETA.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args { effort } = args;
    let fail = failer(io, "eta");
    let model = match live(io, &effort, &fail) {
        Ok(model) => model,
        Err(exit) => return exit,
    };
    match model.eta {
        Some(eta) => {
            io.out(&eta.text);
            Exit::OK
        }
        // `live_model` gives every Live effort its ETA (`eta` is `None` only
        // off Live), so this arm is a guard, not a path a test can reach.
        None => fail.fail(format!("effort {effort} has no ETA")),
    }
}
