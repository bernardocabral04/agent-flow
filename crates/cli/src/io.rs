//! `Io`: a verb's only reach into the world (VRB-3), and the one writer of
//! stdout and stderr (RS-4). A verb takes the environment, the working
//! directory, the `Instance` and stdin from it, and prints through it.
//!
//! A closed stdout (`agent-flow drill | head -1`) stops the output and
//! nothing else: the verb runs to its end and exits with its own code, with
//! no panic and no stderr line (spec "Problem Statement", the EPIPE bug).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use agent_flow_store::instance::{Instance, InstanceConfigError};

/// How a verb ends: 0 success, 1 refused or failed, 2 usage error (VRB-2),
/// or a result code where the verb declares one (VRB-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit(pub u8);

impl Exit {
    pub const OK: Exit = Exit(0);
    pub const FAILED: Exit = Exit(1);
    pub const USAGE: Exit = Exit(2);
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> ExitCode {
        ExitCode::from(exit.0)
    }
}

/// The process's world, as a verb sees it.
#[derive(Debug)]
pub struct Io {
    /// The environment the process started with (its UTF-8 variables).
    pub env: BTreeMap<String, String>,
    /// The working directory the process started in.
    pub cwd: PathBuf,
    instance: Option<Instance>,
    out_closed: bool,
}

impl Io {
    /// The real process's environment, working directory and streams.
    pub fn from_process() -> Io {
        let env = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        Io {
            env,
            cwd: std::env::current_dir().unwrap_or_default(),
            instance: None,
            out_closed: false,
        }
    }

    /// The `Instance`, built from `env` on first use. A verb asks for it only
    /// after its arguments parse, so a usage error needs no instance (VRB-3).
    pub fn instance(&mut self) -> Result<&Instance, InstanceConfigError> {
        match self.instance {
            Some(ref instance) => Ok(instance),
            None => Ok(self.instance.insert(Instance::from_env(&self.env)?)),
        }
    }

    /// The process's stdin.
    pub fn stdin(&mut self) -> std::io::StdinLock<'static> {
        std::io::stdin().lock()
    }

    /// Prints one line to stdout. Once stdout is closed, prints nothing more.
    pub fn out(&mut self, line: &str) {
        if self.out_closed {
            return;
        }
        let mut stdout = std::io::stdout().lock();
        if stdout
            .write_all(line.as_bytes())
            .and_then(|()| stdout.write_all(b"\n"))
            .is_err()
        {
            self.out_closed = true;
        }
    }

    /// Whether stdout was closed, so a verb with more to print may stop early.
    pub fn out_closed(&self) -> bool {
        self.out_closed
    }

    /// Prints one line to stderr.
    pub fn err(&mut self, line: &str) {
        ErrSink.line(line);
    }

    /// A handle that prints lines to stderr without borrowing `Io`, for
    /// `failer` (VRB-12).
    pub fn err_sink(&self) -> ErrSink {
        ErrSink
    }

    /// Flushes stdout before the process exits; a closed stdout is not an error.
    pub fn flush(&mut self) {
        let _ = std::io::stdout().lock().flush();
    }
}

/// Prints lines to stderr. The panic hook and `failer` print through it.
#[derive(Debug, Clone, Copy)]
pub struct ErrSink;

impl ErrSink {
    /// Prints one line to stderr. A closed stderr is not an error.
    pub fn line(self, line: &str) {
        let mut stderr = std::io::stderr().lock();
        let _ = stderr
            .write_all(line.as_bytes())
            .and_then(|()| stderr.write_all(b"\n"));
    }
}

/// Panics with this message. `test-probe panic` is its one caller, so Seam 1
/// sees the panic hook's line (RS-6); RS-3 keeps the `allow` in this file.
#[allow(
    clippy::panic,
    reason = "test-probe's panic case proves the panic hook (RS-6)"
)]
pub fn panic_on_purpose(message: &str) -> ! {
    panic!("{message}")
}
