//! One-line failures: the panic hook (RS-6), clap's errors as one usage line
//! (VRB-4), and `failer`, the only way a verb fails (VRB-2, VRB-12). Each
//! prints exactly one stderr line, `agent-flow <verb>: <reason>`.

use std::ffi::OsString;
use std::fmt::Display;
use std::panic::PanicHookInfo;
use std::sync::OnceLock;

use clap::error::{ContextKind, ContextValue, ErrorKind};

use crate::io::{ErrSink, Exit, Io};

/// The verb this process runs: its words (`room create`), and whether it
/// declares a result code (VRB-14).
static VERB: OnceLock<(String, bool)> = OnceLock::new();

/// Installs the one panic hook. A panic prints `agent-flow <verb>: internal
/// error: <message>` on one line and nothing else; `main` catches the unwind
/// and exits with [`panic_exit`].
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info: &PanicHookInfo<'_>| {
        let message = info.payload_as_str().unwrap_or("a panic with no message");
        let fail = Failer {
            verb: words(),
            code: panic_exit(),
            err: ErrSink,
        };
        fail.fail(format!("internal error: {message}"));
    }));
}

/// Names the verb this process runs, from [`verb_words`], before its
/// arguments parse: for the usage line, the panic hook and the exit codes.
pub fn set_verb(words: &str, result_code: bool) {
    let _ = VERB.set((words.to_owned(), result_code));
}

/// The exit after a panic: 1, or 2 for a verb with a result code (RS-6, VRB-14).
pub fn panic_exit() -> Exit {
    match VERB.get() {
        Some((_, true)) => Exit(2),
        _ => Exit::FAILED,
    }
}

/// The verb's words `main` named, empty at the top level.
fn words() -> String {
    VERB.get()
        .map(|(words, _)| words.clone())
        .unwrap_or_default()
}

/// `agent-flow <verb>: <reason>` on one line, or `agent-flow: <reason>` with
/// no verb: the one shape of every failure line (VRB-2).
fn line(words: &str, reason: &str) -> String {
    let reason = one_line(reason);
    if words.is_empty() {
        format!("agent-flow: {reason}")
    } else {
        format!("agent-flow {words}: {reason}")
    }
}

/// Ends the process on a clap error: help and the version print to stdout
/// and exit 0; anything else is one usage line, exit 2 (VRB-4).
pub fn clap_exit(io: &mut Io, err: &clap::Error) -> Exit {
    match err.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            io.out(err.render().to_string().trim_end());
            Exit::OK
        }
        _ => {
            io.err(&usage_line(err));
            Exit::USAGE
        }
    }
}

/// The verbs none of whose arguments a usage line quotes: each may be a
/// secret (`pushover set` takes its keys on stdin only, PSH-4).
const QUIET_VERBS: &[&str] = &["pushover set"];

/// The arguments whose refused value a usage line never quotes: a URL may
/// hold a token (`HttpsUrl`).
const QUIET_ARGS: &[&str] = &["<URL>"];

/// A clap error as one line, `agent-flow <verb>: <reason>`, built from its
/// kind and its context. The verb's words are those `main` named with
/// [`set_verb`] before parsing. A value that may be a secret
/// ([`QUIET_VERBS`], [`QUIET_ARGS`]) is never quoted.
pub fn usage_line(err: &clap::Error) -> String {
    let words = words();
    let nested = !words.is_empty();
    let text = |kind: ContextKind| match err.get(kind) {
        Some(ContextValue::String(value)) => value.clone(),
        Some(ContextValue::Strings(values)) => values.join(", "),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    let quiet = QUIET_VERBS.contains(&words.as_str())
        || QUIET_ARGS.contains(&text(ContextKind::InvalidArg).as_str());
    let reason = match err.kind() {
        ErrorKind::InvalidSubcommand => {
            let suggestion = match err.get(ContextKind::SuggestedSubcommand) {
                Some(ContextValue::Strings(names)) if !names.is_empty() => {
                    format!("; did you mean {}?", names.join(" or "))
                }
                _ => String::new(),
            };
            let what = if nested { "subcommand" } else { "verb" };
            format!(
                "unknown {what} {}{suggestion}",
                text(ContextKind::InvalidSubcommand)
            )
        }
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let what = if nested { "a subcommand" } else { "a verb" };
            let command = if nested {
                format!("agent-flow {words}")
            } else {
                "agent-flow".to_owned()
            };
            format!("missing {what}; see {command} --help")
        }
        ErrorKind::UnknownArgument if quiet => "unknown argument".to_owned(),
        ErrorKind::UnknownArgument => format!("unknown argument {}", text(ContextKind::InvalidArg)),
        ErrorKind::MissingRequiredArgument => format!("missing {}", text(ContextKind::InvalidArg)),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            let why = std::error::Error::source(err)
                .map(|source| format!(": {source}"))
                .unwrap_or_default();
            if quiet {
                format!("invalid value for {}{why}", text(ContextKind::InvalidArg))
            } else {
                format!(
                    "invalid value {:?} for {}{why}",
                    text(ContextKind::InvalidValue),
                    text(ContextKind::InvalidArg)
                )
            }
        }
        ErrorKind::ArgumentConflict => format!(
            "{} cannot be used with {}",
            text(ContextKind::InvalidArg),
            text(ContextKind::PriorArg)
        ),
        _ => {
            let rendered = err.render().to_string();
            let first = rendered
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("");
            first.strip_prefix("error: ").unwrap_or(first).to_owned()
        }
    };
    line(&words, &reason)
}

/// The verb's words in a command line, `room create` for `agent-flow room
/// create 07 --x`: the leading arguments that name subcommands, read before
/// clap parses so a usage line and the panic hook can name the verb.
pub fn verb_words(command: &clap::Command, args: &[OsString]) -> String {
    let mut words = Vec::new();
    let mut current = command;
    for arg in args.iter().skip(1) {
        let Some(sub) = arg.to_str().and_then(|arg| current.find_subcommand(arg)) else {
            break;
        };
        words.push(sub.get_name().to_owned());
        current = sub;
    }
    words.join(" ")
}

/// How a verb fails: one stderr line and its exit code (VRB-12). The panic
/// hook prints through one too.
#[derive(Debug, Clone)]
pub struct Failer {
    verb: String,
    code: Exit,
    err: ErrSink,
}

/// The verb's way to fail: `let fail = failer(io, "<verb>");`, then
/// `return fail.fail(reason)`, which prints `agent-flow <verb>: <reason>` and
/// returns 1, or the code given by [`Failer::code`].
pub fn failer(io: &Io, verb: &str) -> Failer {
    Failer {
        verb: verb.to_owned(),
        code: Exit::FAILED,
        err: io.err_sink(),
    }
}

impl Failer {
    /// The same failer, failing with this code (2 for a verb with a result code).
    pub fn code(mut self, code: Exit) -> Failer {
        self.code = code;
        self
    }

    /// Prints `agent-flow <verb>: <reason>` and returns the failer's code.
    pub fn fail(&self, reason: impl Display) -> Exit {
        self.err.line(&line(&self.verb, &reason.to_string()));
        self.code
    }
}

/// A text as one line: every line break and control character becomes a space.
fn one_line(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
