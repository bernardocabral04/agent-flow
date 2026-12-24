//! `agent-flow show <effort>`
//!
//! Prints the effort's snapshot as the Board shows it, one fact per line
//! (`agent_flow_compiler::snapshot::snapshot_text`, whose doc lists the
//! lines): its Banners (one `banner_text` arm per kind, BAN-7), main's asks,
//! its Requires-attention items, the ETA, NEXT, main's live line and
//! liveness, main's thread, the PR, the Sub-session count and every ticket.
//! It reads the live model through `live_model` with the T3 facts from
//! `daemon_client::ask_facts`; with no answer within the Board answer wait
//! (or a refusal) it compiles with no facts, and liveness reads `unknown`,
//! so a daemon that is down never reads as a main that is down (VRB-6,
//! VRB-13; ADR 0030, 0038). Writes nothing. A missing or unreadable effort
//! is one line, exit 1; an `Instance` refused is exit 2 (VRB-5).

use agent_flow_compiler::snapshot::snapshot_text;
use agent_flow_schema::model::EffortModel;
use agent_flow_schema::vocab::EffortId;
use agent_flow_store::instance::BOARD_ANSWER_WAIT;
use agent_flow_store::live::{LiveRefused, live_model};

use crate::daemon_client::ask_facts;
use crate::io::{Exit, Io};
use crate::refusal::{Failer, failer};

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "show acme-2026-12-12";

/// The effort to show.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort.
    pub effort: EffortId,
}

/// Prints the snapshot.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args { effort } = args;
    let fail = failer(io, "show");
    let model = match live(io, &effort, &fail) {
        Ok(model) => model,
        Err(exit) => return exit,
    };
    for line in snapshot_text(&model, model.at).lines() {
        io.out(line);
    }
    Exit::OK
}

/// The effort's live model, as `show` and `eta` read it (VRB-6, VRB-13):
/// the T3 facts when the daemon answers within the Board answer wait, else
/// none. A refusal is the failure's exit: 2 for the `Instance` (VRB-5), else 1.
pub(crate) fn live(io: &mut Io, effort: &EffortId, fail: &Failer) -> Result<EffortModel, Exit> {
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return Err(fail.clone().code(Exit::USAGE).fail(err)),
    };
    // No answer, or a refusal: no facts, never a down main.
    let facts = ask_facts(&instance, Some(effort), BOARD_ANSWER_WAIT).ok();
    live_model(&instance, effort, facts.as_ref()).map_err(|err| match err {
        LiveRefused::Instance(_) => fail.clone().code(Exit::USAGE).fail(err),
        LiveRefused::NoEffort { .. } | LiveRefused::Broken { .. } | LiveRefused::Compile(_) => {
            fail.fail(err)
        }
    })
}
