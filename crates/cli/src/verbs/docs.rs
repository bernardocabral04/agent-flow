//! `agent-flow docs [main|orch|room]`
//!
//! Prints the agent docs (VRB-9; ADR 0037, 0038): with no role every
//! section, with one only what that role uses, with no `writes:` lines. They
//! are built from the clap tree and the schemas by `crate::docs`, which
//! parses and validates every example before it prints; one that does not
//! hold fails the verb with one line. It reads nothing and writes nothing,
//! and needs no instance.

use crate::docs::{self, View};
use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "docs main";

/// The role whose view to print.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// main, orch or room; none prints every section.
    #[arg(value_enum, value_name = "ROLE")]
    pub role: Option<View>,
}

/// Prints the docs.
pub fn run(args: Args, io: &mut Io) -> Exit {
    match docs::lines(args.role) {
        Ok(lines) => {
            for line in lines {
                if io.out_closed() {
                    break;
                }
                io.out(&line);
            }
            Exit::OK
        }
        Err(reason) => failer(io, "docs").fail(reason),
    }
}
