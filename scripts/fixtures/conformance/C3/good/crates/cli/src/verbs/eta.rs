use crate::io::{Exit, Io};

pub const EXAMPLE: &str = "agent-flow eta new-flow-plugin";

#[derive(clap::Args)]
pub struct Args {
    /// The effort's id.
    effort: String,
}

pub fn run(args: Args, io: &mut Io) -> Exit {
    io.out(&format!("{}: likely done Wed 14:00", args.effort));
    Exit::Ok
}
