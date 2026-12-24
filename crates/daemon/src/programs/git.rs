//! `git` (EXE-3): the watchdog reads one lane's worktree through
//! [`lane_files`]: the paths its branch changes against its base, its
//! uncommitted files, and when its branch last took a commit (ADR 0022
//! "What counts"; the drill's `LaneGit`).
//!
//! One typed function per use, run by `agent_flow_exec::run` (EXE-1), each
//! call under the named [`GIT_TIMEOUT`], in the worktree (`git -C`), with
//! `--no-optional-locks` and git's non-interactive switch
//! ([`NON_INTERACTIVE`]): it never rewrites the index under a lock another
//! process may need, and never prompts. git prints no JSON for these reads,
//! and the drill needs every changed path, not one line: here EXE-3's "one
//! word or one line" gives way to NUL-separated output (`-z`), read as
//! paths and, from `git log -n1`, one number. A failure is one
//! [`ExecError`] line headed `git:` that never quotes stdout (EXE-2).
//!
//! Each call takes one of the caller's slots before it starts and gives it
//! back as it ends (ticket 51): the caller bounds how many run at once, and
//! the wait for a slot never counts toward [`GIT_TIMEOUT`].
//!
//! - The last commit time comes from the range `<base>..<branch>`,
//!   so a fresh branch reads as none, never as its branch point's commit.
//! - Changed paths: what differs between the branch head and its merge base
//!   with the base, a rename under both names, plus the worktree's changed,
//!   staged and untracked files (each untracked file, not its folder).
//!   Ignored files never count; what a merge of the integration head
//!   brought never counts, because the merge base moves with it.
//!
//! Ported from matt-board's `server/src/liveness/drill/git-files.ts`.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use agent_flow_compiler::drill::LaneGit;
use agent_flow_exec::{Call, ExecError};
use agent_flow_schema::vocab::{EpochMs, RepoPath};
use tokio::sync::Semaphore;

/// The program's name on the PATH.
pub const PROGRAM: &str = "git";

/// How long one git call in a worktree may take: a local read.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// git's non-interactive switch: it never prompts for a credential.
pub const NON_INTERACTIVE: (&str, &str) = ("GIT_TERMINAL_PROMPT", "0");

/// git's messages in the C locale, so a failure line reads the same
/// everywhere.
pub const LOCALE: (&str, &str) = ("LC_ALL", "C");

/// The worktree at `worktree`, its branch `branch` against `base`, each of
/// its calls in one of `slots`.
pub async fn lane_files(
    worktree: &Path,
    branch: &str,
    base: &str,
    slots: &Semaphore,
) -> Result<LaneGit, ExecError> {
    let range = format!("{base}..{branch}");
    let newest = git(
        slots,
        worktree,
        &["log", "-n1", "--format=%ct", &range, "--"],
    )
    .await?;
    let merge_base = git(slots, worktree, &["merge-base", base, branch]).await?;
    let merge_base = merge_base.trim();
    let diff = git(
        slots,
        worktree,
        &[
            "diff",
            "--name-status",
            "-z",
            "-M",
            merge_base,
            branch,
            "--",
        ],
    )
    .await?;
    let status = git(
        slots,
        worktree,
        &["status", "--porcelain=v1", "-z", "-uall"],
    )
    .await?;
    // No commit in the range prints nothing; anything else must be a time.
    let newest = newest.trim();
    let last_commit = if newest.is_empty() {
        None
    } else {
        let seconds = newest.parse::<u64>().map_err(|_| ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: "not a commit time".to_owned(),
        })?;
        Some(EpochMs(seconds.saturating_mul(1000)))
    };
    let uncommitted = repo_paths(status_paths(&status));
    let mut changed: BTreeSet<RepoPath> = repo_paths(diff_paths(&diff)).into_iter().collect();
    changed.extend(uncommitted.iter().cloned());
    Ok(LaneGit {
        changed: changed.into_iter().collect(),
        uncommitted,
        last_commit,
    })
}

/// One git call in `worktree`, in one of `slots`: its stdout.
async fn git(slots: &Semaphore, worktree: &Path, args: &[&str]) -> Result<String, ExecError> {
    let worktree = worktree.display().to_string();
    let mut all = vec!["-C", worktree.as_str(), "--no-optional-locks"];
    all.extend_from_slice(args);
    let call = Call::new(PROGRAM, all, GIT_TIMEOUT)
        .env(NON_INTERACTIVE.0, NON_INTERACTIVE.1)
        .env(LOCALE.0, LOCALE.1);
    // Fair: the slots go in the order the calls asked. Never closed, so one
    // always comes. Held until the call ends, its timeout included.
    let _slot = slots.acquire().await;
    agent_flow_exec::run(&call).await
}

/// NUL-separated fields, empty ones dropped.
fn fields(out: &str) -> impl Iterator<Item = &str> {
    out.split('\0').filter(|f| !f.is_empty())
}

/// The paths of `git diff --name-status -z`: a rename or copy under both
/// names.
fn diff_paths(out: &str) -> Vec<&str> {
    let parts: Vec<&str> = fields(out).collect();
    let mut paths = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let status = parts[i];
        let names = if status.starts_with('R') || status.starts_with('C') {
            2
        } else {
            1
        };
        paths.extend(parts.iter().skip(i + 1).take(names).copied());
        i += 1 + names;
    }
    paths
}

/// The paths of `git status --porcelain=v1 -z -uall`: a rename under both
/// names.
fn status_paths(out: &str) -> Vec<&str> {
    let parts: Vec<&str> = fields(out).collect();
    let mut paths = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let entry = parts[i];
        let xy = entry.get(..2).unwrap_or_default();
        if let Some(path) = entry.get(3..) {
            paths.push(path);
        }
        if xy.contains('R') || xy.contains('C') {
            i += 1;
            if let Some(from) = parts.get(i) {
                paths.push(from);
            }
        }
        i += 1;
    }
    paths
}

/// Each path that reads as a repo path, sorted, each once.
fn repo_paths(paths: Vec<&str>) -> Vec<RepoPath> {
    let set: BTreeSet<RepoPath> = paths
        .into_iter()
        .filter_map(|p| RepoPath::try_from(p).ok())
        .collect();
    set.into_iter().collect()
}
