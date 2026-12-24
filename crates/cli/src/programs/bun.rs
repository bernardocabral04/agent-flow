//! `bun` (EXE-3): the Cutover runs the box's first Release, `bun run
//! release`, in the agent-flow repo (spec "The Release"; ADR 0029, 0034).
//!
//! The Release reads the repo under its working directory, so [`release`]
//! runs it there. It never prompts: its stdin is null (EXE-1). Its stdout,
//! its own progress lines and the Pairing code link it ends with, is the
//! answer; a failure is its one `release: <step>: <reason>` stderr line
//! under `bun: exited 1:` (EXE-2).

use std::path::Path;
use std::time::Duration;

use agent_flow_exec::{Call, ExecError, run_blocking};

/// The program's name on the PATH.
pub const PROGRAM: &str = "bun";

/// How long the Release may take: a `cargo build --release` from cold, the
/// plugin installs, and the daemon measured at rest.
pub const RELEASE_TIMEOUT: Duration = Duration::from_secs(45 * 60);

/// Runs `bun run release` in the repo `repo`; its stdout.
pub fn release(repo: &Path) -> Result<String, ExecError> {
    run_blocking(&Call::new(PROGRAM, ["run", "release"], RELEASE_TIMEOUT).cwd(repo))
}
