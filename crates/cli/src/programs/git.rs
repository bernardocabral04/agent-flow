//! `git` (EXE-3): the drill reads a lane's worktree through [`lane_git`]:
//! its branch's last commit since its base, the paths its branch changes
//! against the merge base with its base, and its uncommitted files (ADR
//! 0022 "What counts"). Git is never read to decide whether a lane is
//! moving.
//!
//! - Every call is `git -C <worktree> --no-optional-locks …`, run by
//!   `agent_flow_exec::run_blocking` (EXE-1), so git never rewrites the index
//!   under a lock another process may need, and the worktree is in the argv
//!   (Seam 1's fake answers per worktree, EXE-6). `GIT_TERMINAL_PROMPT=0`
//!   keeps it from prompting, `LC_ALL=C` keeps its words fixed.
//! - The last commit is read from the range `<base>..<branch>`, so a fresh
//!   branch has none, never its branch point's.
//! - The changed paths are the branch against its merge base with the base
//!   (`<base>...<branch>`, a rename under both names), so what a merge of the
//!   integration head brought never counts, plus the worktree's changed,
//!   staged and untracked files (each untracked file, not its folder).
//!   Ignored files never count.
//! - All of one lane's calls run inside one bound, the caller's, at most
//!   [`LANE_GIT_BOUND`]: a call past it is killed (EXE-1) and the read fails
//!   as [`GitError::Late`], naming the bound it had.
//! - `git log` runs with `--no-show-signature`, so a `log.showSignature`
//!   setting never puts gpg's lines in its answer.
//! - Seam 1's git fake ends each answer in a newline, which a real `-z`
//!   answer never does: the parsers drop one last newline.
//!
//! Ported from matt-board's `server/src/liveness/drill/git-files.ts`.
//!
//! The Cutover reads one more thing through [`index_notebooks`] (ticket
//! 67): whether the matt-board repo's `INDEX*.md` notebooks at its root are
//! tracked, clean and pushed, before the repo is archived for good.

use std::fmt;
use std::time::{Duration, Instant};

use crate::daemon_client::wait_text;

use agent_flow_compiler::drill::LaneGit;
use agent_flow_exec::{Call, ExecError, run_blocking};
use agent_flow_schema::vocab::{AbsPath, BranchName, EpochMs, RepoPath};

/// The program's name on the PATH.
pub const PROGRAM: &str = "git";

/// How long one lane's git reads may take, all its calls together.
pub const LANE_GIT_BOUND: Duration = Duration::from_secs(2);

/// git's switches that keep it from prompting and fix its words.
const QUIET_ENV: [(&str, &str); 3] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("LC_ALL", "C"),
];

/// A lane's address, as its `attach` recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// Its worktree.
    pub worktree: AbsPath,
    /// Its branch.
    pub branch: BranchName,
    /// The branch it forked from.
    pub base: BranchName,
}

/// Why a lane's worktree could not be read, as one line naming it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    /// Its calls did not end within the bound.
    Late {
        /// The worktree.
        worktree: AbsPath,
        /// The bound it had.
        bound: Duration,
    },
    /// A call failed.
    Failed {
        /// The worktree.
        worktree: AbsPath,
        /// git's one line (EXE-2).
        error: ExecError,
    },
    /// git answered with a path that is not a repo path.
    Unreadable {
        /// The worktree.
        worktree: AbsPath,
        /// Why, in one line.
        why: String,
    },
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Late { worktree, bound } => write!(
                f,
                "git in {worktree} did not answer within {}",
                wait_text(*bound)
            ),
            Self::Failed { worktree, error } => {
                write!(f, "git cannot be read in {worktree}: {error}")
            }
            Self::Unreadable { worktree, why } => {
                write!(f, "git cannot be read in {worktree}: {why}")
            }
        }
    }
}

/// One lane's worktree, every call within `bound` of now.
pub fn lane_git(address: &Address, bound: Duration) -> Result<LaneGit, GitError> {
    let until = Bound {
        at: Instant::now() + bound,
        bound,
    };
    let Address {
        worktree,
        branch,
        base,
    } = address;
    let range = format!("{base}..{branch}");
    let three_dots = format!("{base}...{branch}");
    let log = git(
        worktree,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%ct",
            &range,
            "--",
        ],
        &until,
    )?;
    let diff = git(
        worktree,
        &["diff", "--name-status", "-z", "-M", &three_dots, "--"],
        &until,
    )?;
    let status = git(
        worktree,
        &["status", "--porcelain=v1", "-z", "-uall"],
        &until,
    )?;
    let unreadable = |why: String| GitError::Unreadable {
        worktree: worktree.clone(),
        why,
    };
    let uncommitted = repo_paths(status_paths(&status)).map_err(unreadable)?;
    let mut changed = repo_paths(diff_paths(&diff)).map_err(unreadable)?;
    changed.extend(uncommitted.iter().cloned());
    changed.sort();
    changed.dedup();
    let last_commit = match log.trim() {
        "" => None,
        secs => Some(EpochMs(
            secs.parse::<u64>()
                .map_err(|_| unreadable(format!("git log gave no commit time: {secs}")))?
                .saturating_mul(1000),
        )),
    };
    Ok(LaneGit {
        changed,
        uncommitted,
        last_commit,
    })
}

/// When a lane's reads must have ended, and the bound that set it.
struct Bound {
    at: Instant,
    bound: Duration,
}

/// One git call in the worktree, before `until`; its stdout.
fn git(worktree: &AbsPath, args: &[&str], until: &Bound) -> Result<String, GitError> {
    let late = || GitError::Late {
        worktree: worktree.clone(),
        bound: until.bound,
    };
    let left = until
        .at
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(late)?;
    let mut argv = vec!["-C", worktree.as_str(), "--no-optional-locks"];
    argv.extend_from_slice(args);
    let mut call = Call::new(PROGRAM, argv, left);
    for (key, value) in QUIET_ENV {
        call = call.env(key, value);
    }
    run_blocking(&call).map_err(|error| match error {
        ExecError::Timeout { .. } => late(),
        error => GitError::Failed {
            worktree: worktree.clone(),
            error,
        },
    })
}

/// NUL-separated fields; a last newline (a fake's line end) is not a field.
fn fields(out: &str) -> Vec<&str> {
    out.strip_suffix('\n')
        .unwrap_or(out)
        .split('\0')
        .filter(|f| !f.is_empty())
        .collect()
}

/// The paths of `git diff --name-status -z`: a rename or copy under both names.
fn diff_paths(out: &str) -> Vec<&str> {
    let parts = fields(out);
    let mut paths = Vec::new();
    let mut i = 0;
    while let Some(status) = parts.get(i) {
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

/// The paths of `git status --porcelain=v1 -z -uall`: a rename under both names.
fn status_paths(out: &str) -> Vec<&str> {
    let parts = fields(out);
    let mut paths = Vec::new();
    let mut i = 0;
    while let Some(entry) = parts.get(i) {
        let xy = entry.get(..2).unwrap_or_default();
        paths.extend(entry.get(3..));
        if xy.contains(['R', 'C']) {
            i += 1;
            paths.extend(parts.get(i).copied());
        }
        i += 1;
    }
    paths
}

/// The paths as repo paths, sorted, each once; the first that is not one
/// is the error.
fn repo_paths(paths: Vec<&str>) -> Result<Vec<RepoPath>, String> {
    let mut out = paths
        .into_iter()
        .map(|p| RepoPath::try_from(p).map_err(|err| format!("git named {err}")))
        .collect::<Result<Vec<_>, _>>()?;
    out.sort();
    out.dedup();
    Ok(out)
}

/// How long one of [`index_notebooks`]'s git calls may take.
pub const INDEX_TIMEOUT: Duration = Duration::from_secs(10);

/// The pathspec of the notebooks: `INDEX*.md` at the repo's root only.
const INDEX_PATHSPEC: &str = ":(glob)INDEX*.md";

/// The `INDEX*.md` notebooks at a repo's root, as git sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notebooks {
    /// Every notebook at the root: tracked, or untracked, ignored or dirty.
    pub names: Vec<String>,
    /// Those untracked, ignored or with uncommitted changes.
    pub unsettled: Vec<String>,
    /// The branch holds commits its upstream lacks, or has no upstream. Only
    /// asked when there is a notebook.
    pub unpushed: bool,
}

/// The `INDEX*.md` notebooks at `repo`'s root: `git ls-files` for the
/// tracked ones, `git status --porcelain=v1 -z --ignored=matching -uall` for
/// those untracked, ignored or dirty, and `git rev-list --count @{u}..HEAD`
/// for unpushed commits, a missing upstream counted as unpushed.
pub fn index_notebooks(repo: &std::path::Path) -> Result<Notebooks, ExecError> {
    let repo = repo.display().to_string();
    let tracked = index_git(&repo, &["ls-files", "-z", "--", INDEX_PATHSPEC])?;
    let status = index_git(
        &repo,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--ignored=matching",
            "-uall",
            "--",
            INDEX_PATHSPEC,
        ],
    )?;
    let unsettled: Vec<String> = status_paths(&status)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut names: Vec<String> = fields(&tracked).into_iter().map(str::to_owned).collect();
    names.extend(unsettled.iter().cloned());
    names.sort();
    names.dedup();
    let unpushed = !names.is_empty()
        && match index_git(&repo, &["rev-list", "--count", "@{u}..HEAD"]) {
            Ok(count) => count.trim() != "0",
            // No upstream (or none git can name): never pushed.
            Err(ExecError::Exited { .. }) => true,
            Err(err) => return Err(err),
        };
    Ok(Notebooks {
        names,
        unsettled,
        unpushed,
    })
}

/// One git call in `repo` for [`index_notebooks`]; its stdout.
fn index_git(repo: &str, args: &[&str]) -> Result<String, ExecError> {
    let mut argv = vec!["-C", repo, "--no-optional-locks"];
    argv.extend_from_slice(args);
    let mut call = Call::new(PROGRAM, argv, INDEX_TIMEOUT);
    for (key, value) in QUIET_ENV {
        call = call.env(key, value);
    }
    run_blocking(&call)
}
