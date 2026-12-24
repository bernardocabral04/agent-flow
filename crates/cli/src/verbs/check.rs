//! `agent-flow check`
//!
//! init's required daemon checks, read-only, with a result code (spec "The
//! verbs"; ADR 0027, 0038, 0040; VRB-14): the daemon answers on its local
//! socket, its version equals the plugin's (`BUILD_VERSION`), and it reports
//! that its T3 reach answers on its token. A daemon that does not answer is
//! one stderr line, exit 2: the other two checks cannot be answered then.
//! Otherwise each check that fails prints its one line on stdout, exit 1,
//! and when all three hold it prints one line saying so, exit 0. The
//! instance refused, or the daemon's answer unreadable or refused, is 2
//! too: every failure exits 2. It writes nothing.

use std::time::Duration;

use agent_flow_schema::socket::{CheckAnswer, SocketAnswer, SocketRequest};
use agent_flow_schema::version::BUILD_VERSION;

use crate::daemon_client::{self, AskError};
use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "check";

/// How long the verb waits for the daemon's answer.
pub const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// It takes no argument.
#[derive(Debug, clap::Args)]
pub struct Args {}

/// Checks the daemon.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args {} = args;
    let fail = failer(io, "check").code(Exit(2));
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.fail(err),
    };
    let check = match daemon_client::ask(&instance, &SocketRequest::Check, ANSWER_WAIT) {
        Ok(SocketAnswer::Check { check }) => check,
        Ok(SocketAnswer::Refused { error, .. }) => {
            return fail.fail(AskError::Refused {
                error: error.as_str().into(),
            });
        }
        Ok(_) => return fail.fail("the daemon's answer is not one to this request"),
        // No daemon: neither other check can be answered (VRB-14's 2).
        Err(err) => return fail.fail(err),
    };
    let failed = failing(&check);
    if failed.is_empty() {
        let t3 = check
            .t3_version
            .as_ref()
            .map_or_else(String::new, |version| format!(" (T3 {version})"));
        io.out(&format!(
            "ok: the daemon answers at {BUILD_VERSION}, and its T3 reach answers{t3}"
        ));
        return Exit::OK;
    }
    for line in failed {
        io.out(&line);
    }
    Exit::FAILED
}

/// The line of each check the daemon's answer fails, in order.
fn failing(check: &CheckAnswer) -> Vec<String> {
    let mut lines = Vec::new();
    if check.version.as_str() != BUILD_VERSION {
        lines.push(format!(
            "version: the daemon runs {}, and the plugin is {BUILD_VERSION}",
            check.version
        ));
    }
    if !check.t3_answers {
        lines.push("t3: the daemon's T3 reach does not answer on its token".to_owned());
    }
    lines
}
