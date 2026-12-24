//! `ssh` (EXE-3, EXE-4): the only way a command runs on the Mac. The
//! Cutover reads and removes the Mac's `board.tail` redirect agent through
//! it.
//!
//! [`remote`] runs `ssh -o BatchMode=yes <host> <command>`, where the
//! command is every argument shell-quoted into the one string the remote
//! shell reads, as `remote` in `scripts/lib/exec.ts` does. `BatchMode=yes`
//! is ssh's non-interactive switch: no password or host-key prompt. The host
//! is the `Instance`'s `mac_host()`, never typed into a step.
//!
//! ssh exits 255 on its own failure (no route, a refused key) and otherwise
//! with the remote command's code, so a yes/no question ([`exists`],
//! [`agent_loaded`]) reads only its command's own "no" code as no (`test -e`
//! exits 1, `launchctl print` 113 for a service launchd does not hold); any
//! other failure is the error.

use std::time::Duration;

use agent_flow_exec::{Call, ExecError, run_blocking};

/// The program's name on the PATH.
pub const PROGRAM: &str = "ssh";

/// How long one remote command may take, the connection included.
pub const REMOTE_TIMEOUT: Duration = Duration::from_secs(30);

/// ssh's switch that turns every prompt into a failure.
const NON_INTERACTIVE: [&str; 2] = ["-o", "BatchMode=yes"];

/// `test -e`'s exit for a path that does not exist.
const TEST_ABSENT: i32 = 1;

/// `launchctl print`'s exit for a service launchd does not hold.
const LAUNCHCTL_NO_SERVICE: i32 = 113;

/// Runs `args` on `host` as one shell-quoted command; its stdout.
pub fn remote(host: &str, args: &[&str]) -> Result<String, ExecError> {
    let command = args
        .iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let argv = NON_INTERACTIVE
        .iter()
        .copied()
        .chain([host, command.as_str()]);
    run_blocking(&Call::new(PROGRAM, argv, REMOTE_TIMEOUT))
}

/// The user's id on `host` (`id -u`), for its launchd GUI domain.
pub fn uid(host: &str) -> Result<u32, ExecError> {
    let out = remote(host, &["id", "-u"])?;
    out.trim().parse().map_err(|_| ExecError::Unreadable {
        program: PROGRAM.to_owned(),
        what: "id -u gave no uid".to_owned(),
    })
}

/// Whether `path` exists on `host` (`test -e`; relative to the home).
pub fn exists(host: &str, path: &str) -> Result<bool, ExecError> {
    yes_or_no(remote(host, &["test", "-e", path]), TEST_ABSENT)
}

/// Whether launchd on `host` holds the service `target`
/// (`gui/<uid>/<label>`), by `launchctl print`.
pub fn agent_loaded(host: &str, target: &str) -> Result<bool, ExecError> {
    yes_or_no(
        remote(host, &["launchctl", "print", target]),
        LAUNCHCTL_NO_SERVICE,
    )
}

/// Unloads the service `target` (`gui/<uid>/<label>`) from launchd on `host`.
pub fn bootout(host: &str, target: &str) -> Result<(), ExecError> {
    remote(host, &["launchctl", "bootout", target]).map(drop)
}

/// Removes the file `path` on `host` (`rm -f --`; relative to the home).
pub fn remove_file(host: &str, path: &str) -> Result<(), ExecError> {
    remote(host, &["rm", "-f", "--", path]).map(drop)
}

/// A remote yes/no question: exit 0 is yes, the command's own `no` exit is
/// no, and anything else (ssh's own 255 among it) is the error.
fn yes_or_no(answer: Result<String, ExecError>, no: i32) -> Result<bool, ExecError> {
    match answer {
        Ok(_) => Ok(true),
        Err(ExecError::Exited { code, .. }) if code == no => Ok(false),
        Err(err) => Err(err),
    }
}

/// Quotes one argument for a POSIX shell, as `shellQuote` in
/// `scripts/lib/exec.ts` does.
fn shell_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}
