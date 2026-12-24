mod io;
mod refusal;
mod verbs;

use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Prints when the effort is likely done.
    Eta(verbs::eta::Args),
    /// Diagnoses every row of the effort.
    Drill(verbs::drill::Args),
}

fn main() -> ExitCode {
    refusal::install_panic_hook();
    let mut io = io::Io::new();
    let exit = match Cli::parse().verb {
        Verb::Eta(args) => verbs::eta::run(args, &mut io),
        Verb::Drill(args) => verbs::drill::run(args, &mut io),
    };
    exit.code()
}
