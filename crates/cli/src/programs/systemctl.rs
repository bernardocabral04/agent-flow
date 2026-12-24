//! `systemctl` (EXE-3): the Cutover stops and disables matt-board's user
//! unit, and reloads the user manager once its unit file is gone.
//!
//! Every call is `systemctl --user --no-ask-password …`, run by
//! `agent_flow_exec::run_blocking` (EXE-1): `--no-ask-password` is its
//! non-interactive switch. systemctl offers no JSON, so a state is read as
//! one word, `systemctl --user show -p <property> --value <unit>`.

use std::time::Duration;

use agent_flow_exec::{Call, ExecError, run_blocking};

/// The program's name on the PATH.
pub const PROGRAM: &str = "systemctl";

/// How long a read or a reload may take.
pub const SYSTEMCTL_TIMEOUT: Duration = Duration::from_secs(30);

/// How long `stop` may take: systemd's own stop timeout is 90 s.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(120);

/// The switches every call carries: the user manager, never a prompt.
const SWITCHES: [&str; 2] = ["--user", "--no-ask-password"];

/// The unit's `ActiveState`: `active`, `inactive`, `failed`, … (one word).
pub fn active_state(unit: &str) -> Result<String, ExecError> {
    show(unit, "ActiveState")
}

/// The unit's `UnitFileState`: `enabled`, `disabled`, …, or empty when it
/// has no unit file.
pub fn unit_file_state(unit: &str) -> Result<String, ExecError> {
    show(unit, "UnitFileState")
}

/// The unit's `LoadState`: `loaded`, or `not-found` once its unit file is
/// gone and the user manager reloaded.
pub fn load_state(unit: &str) -> Result<String, ExecError> {
    show(unit, "LoadState")
}

/// Stops the unit.
pub fn stop(unit: &str) -> Result<(), ExecError> {
    systemctl(&["stop", unit], STOP_TIMEOUT).map(drop)
}

/// Disables the unit: it no longer starts with the user manager.
pub fn disable(unit: &str) -> Result<(), ExecError> {
    systemctl(&["disable", unit], SYSTEMCTL_TIMEOUT).map(drop)
}

/// Reloads the user manager, so a removed unit file is forgotten.
pub fn daemon_reload() -> Result<(), ExecError> {
    systemctl(&["daemon-reload"], SYSTEMCTL_TIMEOUT).map(drop)
}

/// One property of the unit, as its one word.
fn show(unit: &str, property: &str) -> Result<String, ExecError> {
    let out = systemctl(
        &["show", "-p", property, "--value", unit],
        SYSTEMCTL_TIMEOUT,
    )?;
    let mut lines = out.lines().map(str::trim).filter(|line| !line.is_empty());
    let word = lines.next().unwrap_or_default();
    if lines.next().is_some() || word.contains(char::is_whitespace) {
        return Err(ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: format!("not one {property} word"),
        });
    }
    Ok(word.to_owned())
}

fn systemctl(args: &[&str], timeout: Duration) -> Result<String, ExecError> {
    let argv = SWITCHES.iter().chain(args).copied();
    run_blocking(&Call::new(PROGRAM, argv, timeout))
}
