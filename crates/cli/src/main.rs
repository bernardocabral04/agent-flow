//! `agent-flow`: the command every agent runs, and the daemon (ADR 0034;
//! spec "Crate: cli", "The verbs"). Every verb is a variant of [`Verb`],
//! whose doc comment is its one-line summary, and one file
//! `verbs/<verb>.rs` (VRB-1); the hidden `test-probe` is not a verb.
//!
//! A failure is one stderr line, `agent-flow <verb>: <reason>`: a usage error
//! exits 2 (VRB-4), a refusal 1 (VRB-2), a panic 1, or 2 for a verb with a
//! result code (RS-6, VRB-14).

mod daemon_client;
mod docs;
mod io;
mod programs;
mod refusal;
mod verbs;

use std::ffi::OsString;
use std::panic::AssertUnwindSafe;
use std::process::ExitCode;

use agent_flow_schema::version::BUILD_VERSION;
use clap::{ColorChoice, CommandFactory, Parser, Subcommand};

use crate::io::{Exit, Io};

/// Agent Flow takes an idea to a pull request.
#[derive(Debug, Parser)]
#[command(
    name = "agent-flow",
    version = BUILD_VERSION,
    disable_help_subcommand = true,
    subcommand_required = true,
    color = ColorChoice::Never
)]
pub struct Cli {
    #[command(subcommand)]
    verb: Verb,
}

/// Every verb, in the order `agent-flow --help` and the docs list them.
#[derive(Debug, Subcommand)]
enum Verb {
    /// Runs the service: the API, the event stream, the T3 reach, the watchdog and pushes.
    Daemon(verbs::daemon::Args),
    /// Mints an effort and writes its first Status Record line; prints the effort id.
    Open(verbs::open::Args),
    /// Appends one write to the caller's Status Record.
    Status(verbs::status::Args),
    /// Writes and reads a room's own Record.
    Room(verbs::room::Args),
    /// Reads the Board's answers to main's asks.
    Ask(verbs::ask::Args),
    /// Takes a Secret Card's value to where it is needed, never printing it.
    Secret(verbs::secret::Args),
    /// Diagnoses every row of an effort and prints what main must do, with a result code.
    Drill(verbs::drill::Args),
    /// Prints an effort's snapshot, as the Board shows it.
    Show(verbs::show::Args),
    /// Prints an effort's ETA.
    Eta(verbs::eta::Args),
    /// Prints the agent docs, whole or scoped to one role.
    Docs(verbs::docs::Args),
    /// Prints who the calling thread is in its effort, and what it re-reads.
    Whoami(verbs::whoami::Args),
    /// Verifies a Harness's capabilities against the live T3, with a result code.
    Harness(verbs::harness::Args),
    /// Prints a Pairing code link for a new device, or revokes a device.
    Pair(verbs::pair::Args),
    /// Checks the daemon answers, at the plugin's version, with its T3 reach, with a result code.
    Check(verbs::check::Args),
    /// Starts an effort from the terminal: a new T3 thread that runs `agent-flow:init`.
    Start(verbs::start::Args),
    /// Lists the Cutover's steps, or runs one code step.
    Cutover(verbs::cutover::Args),
    /// Stores Pushover's keys for this Environment, read from stdin.
    Pushover(verbs::pushover::Args),
    /// Test only: drives the panic hook, `Io`, `exec`, the `Instance`, the
    /// daemon client and the clap tree from Seam 1.
    #[command(hide = true)]
    TestProbe(probe::Args),
}

/// What `main` must know of a verb before it runs: its words, and whether it
/// carries a result code (VRB-14).
#[derive(Debug, Clone, Copy)]
pub struct VerbTraits {
    /// The verb's words, as `refusal::verb_words` reads them (`harness verify`).
    pub words: &'static str,
    /// 0 nothing to act on, 1 something to act on, 2 could not answer in full:
    /// every failure, uncaught error and panic of the verb exits 2.
    pub result_code: bool,
}

/// The verbs with a result code. `cutover`'s list is plain; every verb not
/// named here has none.
pub const VERB_TRAITS: [VerbTraits; 3] = [
    VerbTraits {
        words: "drill",
        result_code: true,
    },
    VerbTraits {
        words: "harness verify",
        result_code: true,
    },
    VerbTraits {
        words: "check",
        result_code: true,
    },
];

/// Whether the verb with these words carries a result code.
pub fn has_result_code(words: &str) -> bool {
    VERB_TRAITS
        .iter()
        .any(|traits| traits.words == words && traits.result_code)
}

fn main() -> ExitCode {
    refusal::install_panic_hook();
    let mut io = Io::from_process();
    let args: Vec<OsString> = std::env::args_os().collect();
    let words = refusal::verb_words(&Cli::command(), &args);
    refusal::set_verb(&words, has_result_code(&words));
    let exit = match Cli::try_parse_from(args) {
        Err(err) => refusal::clap_exit(&mut io, &err),
        Ok(cli) => std::panic::catch_unwind(AssertUnwindSafe(|| run(cli.verb, &mut io)))
            .unwrap_or_else(|_| refusal::panic_exit()),
    };
    io.flush();
    exit.into()
}

fn run(verb: Verb, io: &mut Io) -> Exit {
    match verb {
        Verb::Daemon(args) => verbs::daemon::run(args, io),
        Verb::Open(args) => verbs::open::run(args, io),
        Verb::Status(args) => verbs::status::run(args, io),
        Verb::Room(args) => verbs::room::run(args, io),
        Verb::Ask(args) => verbs::ask::run(args, io),
        Verb::Secret(args) => verbs::secret::run(args, io),
        Verb::Drill(args) => verbs::drill::run(args, io),
        Verb::Show(args) => verbs::show::run(args, io),
        Verb::Eta(args) => verbs::eta::run(args, io),
        Verb::Docs(args) => verbs::docs::run(args, io),
        Verb::Whoami(args) => verbs::whoami::run(args, io),
        Verb::Harness(args) => verbs::harness::run(args, io),
        Verb::Pair(args) => verbs::pair::run(args, io),
        Verb::Check(args) => verbs::check::run(args, io),
        Verb::Start(args) => verbs::start::run(args, io),
        Verb::Cutover(args) => verbs::cutover::run(args, io),
        Verb::Pushover(args) => verbs::pushover::run(args, io),
        Verb::TestProbe(args) => probe::run(args, io),
    }
}

/// `agent-flow test-probe <case>`: proves the skeleton through the built
/// binary where no verb reaches yet (ticket 26, main's answer at dispatch).
/// Hidden, and every case but `instance` runs only on a test instance.
/// Options come before the program: `test-probe exec --timeout-ms <n> <program> [args..]`.
mod probe {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Duration;

    use agent_flow_schema::vocab::EffortId;
    use clap::{CommandFactory, Parser, Subcommand};

    use crate::Cli;
    use crate::daemon_client;
    use crate::io::{Exit, Io};
    use crate::refusal::failer;

    #[derive(Debug, clap::Args)]
    pub struct Args {
        #[command(subcommand)]
        case: Case,
    }

    #[derive(Debug, Subcommand)]
    enum Case {
        /// Prints every path, socket, port and value of the instance, `<name> <value>`.
        Instance,
        /// Panics with this message, to prove the panic hook's one line.
        Panic { message: String },
        /// Prints `line 1` to `line <count>`, then exits with `--exit`.
        Lines {
            count: u64,
            #[arg(long, default_value_t = 0)]
            exit: u8,
        },
        /// Runs one program through `exec::run_blocking`; prints its stdout, or fails with its line.
        Exec {
            #[arg(long)]
            timeout_ms: u64,
            #[arg(long)]
            stdin: Option<String>,
            /// `KEY=VALUE`, added to the program's environment.
            #[arg(long = "env", value_parser = key_value)]
            env: Vec<(String, String)>,
            #[arg(long)]
            cwd: Option<PathBuf>,
            program: String,
            #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
            args: Vec<String>,
        },
        /// Prints every command of the clap tree, `shown|hidden <words>`, depth first (VRB-15).
        Commands,
        /// Parses `agent-flow <args>` without running it; fails with its usage line.
        Parse {
            #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
            args: Vec<OsString>,
        },
        /// Asks the daemon for its T3 facts through `daemon_client`, within the
        /// instance's answer wait; prints them as one JSON line.
        Facts {
            #[arg(long)]
            effort: Option<EffortId>,
        },
    }

    fn key_value(raw: &str) -> Result<(String, String), String> {
        raw.split_once('=')
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .ok_or_else(|| "must be KEY=VALUE".to_owned())
    }

    /// Every command under `command`, depth first, with its words.
    fn walk(command: &clap::Command, prefix: &str, hidden: bool, out: &mut Vec<String>) {
        for sub in command.get_subcommands() {
            let path = if prefix.is_empty() {
                sub.get_name().to_owned()
            } else {
                format!("{prefix} {}", sub.get_name())
            };
            let hidden = hidden || sub.is_hide_set();
            out.push(format!(
                "{} {path}",
                if hidden { "hidden" } else { "shown" }
            ));
            walk(sub, &path, hidden, out);
        }
    }

    pub fn run(args: Args, io: &mut Io) -> Exit {
        let fail = failer(io, "test-probe");
        let instance = match io.instance() {
            Ok(instance) => instance.clone(),
            // VRB-5: an instance refused is exit 2.
            Err(err) => return fail.clone().code(Exit::USAGE).fail(err),
        };
        // `instance` only reads, and prints paths, ports and checked values,
        // never a credential (the Instance refuses a URL with a user or a
        // query), so it also runs on a live one: Seam 1 checks the XDG
        // defaults and the live ports with it.
        if !instance.is_test() && !matches!(args.case, Case::Instance) {
            return fail.fail("only a test instance runs it");
        }
        match args.case {
            Case::Instance => {
                for (name, value) in instance.describe() {
                    io.out(&format!("{name} {value}"));
                }
                Exit::OK
            }
            Case::Panic { message } => crate::io::panic_on_purpose(&message),
            Case::Lines { count, exit } => {
                for n in 1..=count {
                    if io.out_closed() {
                        break;
                    }
                    io.out(&format!("line {n}"));
                }
                Exit(exit)
            }
            Case::Exec {
                timeout_ms,
                stdin,
                env,
                cwd,
                program,
                args,
            } => {
                let mut call =
                    agent_flow_exec::Call::new(program, args, Duration::from_millis(timeout_ms));
                if let Some(bytes) = stdin {
                    call = call.stdin(bytes);
                }
                for (key, value) in env {
                    call = call.env(key, value);
                }
                if let Some(dir) = cwd {
                    call = call.cwd(dir);
                }
                match agent_flow_exec::run_blocking(&call) {
                    Ok(stdout) => {
                        for line in stdout.lines() {
                            io.out(line);
                        }
                        Exit::OK
                    }
                    Err(err) => fail.fail(err),
                }
            }
            Case::Commands => {
                let mut lines = Vec::new();
                walk(&Cli::command(), "", false, &mut lines);
                for line in lines {
                    io.out(&line);
                }
                Exit::OK
            }
            Case::Parse { args } => {
                let argv = std::iter::once(OsString::from("agent-flow")).chain(args);
                match Cli::try_parse_from(argv) {
                    Ok(_) => {
                        io.out("parses");
                        Exit::OK
                    }
                    Err(err) => {
                        let rendered = err.render().to_string();
                        let first = rendered.lines().next().unwrap_or("");
                        fail.fail(first.strip_prefix("error: ").unwrap_or(first))
                    }
                }
            }
            Case::Facts { effort } => {
                match daemon_client::ask_facts(&instance, effort.as_ref(), instance.answer_wait()) {
                    Ok(facts) => match serde_json::to_string(&facts) {
                        Ok(line) => {
                            io.out(&line);
                            Exit::OK
                        }
                        Err(err) => fail.fail(err),
                    },
                    Err(err) => fail.fail(err),
                }
            }
        }
    }
}
