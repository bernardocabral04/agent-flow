//! `agent-flow pair` / `agent-flow pair revoke <device>`
//!
//! `pair` asks the daemon over its local socket for a Pairing code and
//! prints its link, the page's `/environments/add` with the Instance
//! config's `serve_url` and the code after the `#` (ADR 0034), so neither
//! reaches the page's host. The code lives 10 minutes and is used once.
//! `pair revoke <device>` ends a device's pairing, by its id or its name,
//! and prints the device it revoked. The daemon answers once the change is on
//! the disk: with no answer in time the revoke may have taken effect, and the
//! verb's line says so. Run again, it waits for a write in progress and tells
//! what stands after it (ticket 66). With no daemon to ask, the line says that
//! nothing was revoked. Neither prints a key or logs the code.

use std::time::Duration;

use agent_flow_schema::socket::{SocketAnswer, SocketRequest};
use agent_flow_schema::vocab::Line;
use agent_flow_store::instance::{BOARD_ANSWER_WAIT, Instance};

use crate::daemon_client::{self, AskError};
use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "pair revoke phone";

/// How long `pair` waits for the daemon's answer.
pub const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// How long `pair revoke` waits for it: past a disk that stalls, since the
/// daemon answers once the change is written.
pub const REVOKE_ANSWER_WAIT: Duration = Duration::from_secs(30);

/// With no subcommand, a Pairing code link.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: Option<PairVerb>,
}

/// The `pair` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum PairVerb {
    /// Ends a device's pairing.
    Revoke {
        /// The device, by its id or its name.
        device: Line,
    },
}

/// [`REVOKE_ANSWER_WAIT`], or the answer wait a test instance sets
/// (`AGENT_FLOW_TEST_ANSWER_WAIT`): its default, the Board answer wait, reads
/// as none set.
fn revoke_wait(instance: &Instance) -> Duration {
    match instance.answer_wait() {
        BOARD_ANSWER_WAIT => REVOKE_ANSWER_WAIT,
        set => set,
    }
}

/// Prints a Pairing code link, or revokes a device.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let (verb, request) = match args.action {
        None => ("pair", SocketRequest::Pair),
        Some(PairVerb::Revoke { device }) => ("pair revoke", SocketRequest::PairRevoke { device }),
    };
    let fail = failer(io, verb);
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        // VRB-5: an instance refused is exit 2.
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let revokes = matches!(request, SocketRequest::PairRevoke { .. });
    let wait = if revokes {
        revoke_wait(&instance)
    } else {
        ANSWER_WAIT
    };
    let answer = match daemon_client::ask(&instance, &request, wait) {
        Ok(SocketAnswer::Refused { error, .. }) => {
            return fail.fail(AskError::Refused {
                error: error.as_str().into(),
            });
        }
        Ok(answer) => answer,
        Err(AskError::NoAnswer { reached, .. }) if revokes => {
            return fail.fail(if reached {
                "the daemon gave no answer; the revoke may have taken effect: run it again to check"
            } else {
                "no daemon took the request, so this run revoked nothing"
            });
        }
        Err(err) => return fail.fail(err),
    };
    match answer {
        SocketAnswer::PairCode { link, .. } => io.out(link.as_str()),
        SocketAnswer::Revoked { device, name } => {
            io.out(&format!("revoked {name} ({})", device.as_str()));
        }
        _ => return fail.fail("the daemon's answer is not one to this request"),
    }
    Exit::OK
}
