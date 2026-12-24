//! `agent-flow pushover set`
//!
//! Stores Pushover's keys for this Environment (spec "Pushes"; ADR 0039,
//! PSH-4): reads the app token and the user key from stdin, one per line,
//! and writes them at 0600 to the Instance's `pushover.conf` in the config
//! directory. It never takes a key as an argument, and prints and logs
//! neither: it prints `pushover.conf written`. Bernardo runs it once per
//! Environment; the daemon reads the file at each Emergency push, so no
//! restart is needed.

use std::io::Read;

use agent_flow_store::push_keys::{PushoverKeys, write_pushover_conf};

use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "pushover set";

/// The most bytes read from stdin: two keys and their line breaks.
const MAX_STDIN: u64 = 4096;

/// What `pushover` does.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: PushoverVerb,
}

/// The `pushover` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum PushoverVerb {
    /// Reads the app token and the user key from stdin, one per line, and stores them at 0600.
    Set,
}

/// Stores the keys.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let PushoverVerb::Set = args.action;
    let fail = failer(io, "pushover set");
    let mut text = String::new();
    if let Err(err) = io.stdin().take(MAX_STDIN).read_to_string(&mut text) {
        return fail.fail(format!("cannot read stdin: {}", err.kind()));
    }
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let (Some(token), Some(user), None) = (lines.next(), lines.next(), lines.next()) else {
        return fail.fail("give the app token and the user key on stdin, one per line");
    };
    let keys = PushoverKeys {
        token: token.to_owned(),
        user: user.to_owned(),
    };
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.clone().code(Exit::USAGE).fail(err),
    };
    if let Err(err) = write_pushover_conf(&instance, &keys) {
        return fail.fail(err);
    }
    io.out("pushover.conf written");
    Exit::OK
}
