//! `agent-flow open --repo <path> --scratch <path> [--title <text>]`
//!
//! Main, at charting: mints the effort id (the repo's name and the charting
//! date in UTC, with `-2`, `-3`, … on a collision, a Legacy effort's id
//! included) and writes main's first Status Record line, the effort's
//! manifest (ADR 0004, 0030, 0031, 0032). It
//! stamps main's address from `T3CODE_THREAD_ID` (and
//! `CLAUDE_CODE_SESSION_ID` on Claude), refusing "run it from a T3 thread"
//! without it, and the Environment's id from `Instance::environment_id()`,
//! never the hostname; every later write checks that Environment. The repo
//! must be a directory other than `/`, and the scratch dir must lie inside
//! it. Prints the effort id. Writes only through `append_status_write`
//! (VRB-7), whose fold claims the id: a second `open` of the same id is
//! refused there, and takes the next suffix.
//!
//! It stamps main's T3 project too (ADR 0043): it asks the daemon for its
//! facts within the Board answer wait (VRB-6), finds main's thread and its
//! project there, and writes `project {id, title}` as T3 names it now. With
//! no answer, or a thread or project the daemon cannot name, it writes no
//! stamp and still opens. Nor does it stamp T3's scratch "No project"
//! Project (ticket 39; ADR 0043's 2026-12-17 amendment), which names no
//! effort: the effort then follows main's current Project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use agent_flow_compiler::project::thread_project;
use agent_flow_schema::error::WriteRefused;
use agent_flow_schema::journal::RecordAddress;
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::status_record::{OpenOp, OpenProject, StatusOp};
use agent_flow_schema::vocab::{
    AbsPath, ClaudeSessionId, EffortId, EnvironmentId, EpochMs, Harness, Line, ThreadId, Writer,
};
use agent_flow_store::instance::{BOARD_ANSWER_WAIT, Instance};
use agent_flow_store::journal_write::{AppendRefused, append_status_write};
use agent_flow_store::legacy::is_legacy_id;

use crate::daemon_client::ask_facts;
use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "open --repo /home/you/Projects/acme --scratch /home/you/Projects/acme/.scratch/acme --title \"Offline sync\"";

/// The variable every T3 thread's shell carries: the thread's id (ADR 0030).
pub const THREAD_VAR: &str = "T3CODE_THREAD_ID";

/// The variable a Claude shell carries: the session that names the
/// thread's transcript (ADR 0030).
pub const CLAUDE_SESSION_VAR: &str = "CLAUDE_CODE_SESSION_ID";

/// The variable Claude Code sets in every shell it runs.
pub const CLAUDE_CODE_VAR: &str = "CLAUDECODE";

/// The most repo-name characters an effort id keeps.
const MAX_NAME: usize = 100;

/// The effort's repo and scratch dir, and its title.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort's repository root, an absolute path.
    #[arg(long, value_name = "PATH")]
    pub repo: AbsPath,
    /// The effort's scratch dir in the repo, an absolute path.
    #[arg(long, value_name = "PATH")]
    pub scratch: AbsPath,
    /// The effort in a few words, shown after its Project's name.
    #[arg(long)]
    pub title: Option<Line>,
}

impl Args {
    /// The op, with what the command stamps: the Environment, main's
    /// address and main's T3 project when the daemon names it.
    pub fn op(
        self,
        environment: EnvironmentId,
        main: RecordAddress,
        project: Option<OpenProject>,
    ) -> OpenOp {
        OpenOp {
            repo_root: self.repo,
            scratch_dir: self.scratch,
            title: self.title,
            environment: Some(environment),
            main: Some(main),
            project,
        }
    }
}

/// Mints the effort and prints its id.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let fail = failer(io, "open");
    let main = match thread_address(&io.env) {
        Ok(main) => main,
        Err(reason) => return fail.fail(reason),
    };
    if let Err(reason) = repo_and_scratch(&args.repo, &args.scratch) {
        return fail.fail(reason);
    }
    // VRB-5: an instance refused, its clock or its Environment id
    // unreadable, is exit 2.
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let environment = match instance.environment_id() {
        Ok(environment) => environment,
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let now = match agent_flow_store::live::now(&instance) {
        Ok(now) => now,
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let base = match base_id(now, &args.repo) {
        Ok(base) => base,
        Err(reason) => return fail.fail(reason),
    };
    // No answer, or a refusal: no facts, and no stamp (VRB-6).
    let facts = ask_facts(&instance, None, BOARD_ANSWER_WAIT).ok();
    let project = facts
        .as_ref()
        .and_then(|facts| main_project(facts, &main.thread_id));
    let op = args.op(environment, main, project);
    match mint(&instance, &base, &op) {
        Ok(effort) => {
            io.out(effort.as_str());
            Exit::OK
        }
        Err(AppendRefused::Instance(err)) => fail.code(Exit::USAGE).fail(err),
        Err(refused) => fail.fail(refused),
    }
}

/// The calling thread's address (ADR 0030): `threadId` from
/// `T3CODE_THREAD_ID`, refused without it; on Claude, `claudeSessionId`
/// from `CLAUDE_CODE_SESSION_ID` when the shell has it. The Harness is
/// Claude's when the shell is Claude Code's (`CLAUDECODE`, or a Claude
/// session id), else Codex's. `status main-thread` stamps the same.
pub fn thread_address(env: &BTreeMap<String, String>) -> Result<RecordAddress, String> {
    let set = |key: &str| env.get(key).map(String::as_str).filter(|v| !v.is_empty());
    let thread = set(THREAD_VAR)
        .ok_or_else(|| format!("run it from a T3 thread ({THREAD_VAR} is not set)"))?;
    let thread_id = ThreadId::try_from(thread).map_err(|err| format!("{THREAD_VAR}: {err}"))?;
    let claude_session_id = set(CLAUDE_SESSION_VAR)
        .map(ClaudeSessionId::try_from)
        .transpose()
        .map_err(|err| format!("{CLAUDE_SESSION_VAR}: {err}"))?;
    let harness = if claude_session_id.is_some() || set(CLAUDE_CODE_VAR).is_some() {
        Harness::ClaudeT3
    } else {
        Harness::CodexT3
    };
    Ok(RecordAddress {
        harness,
        thread_id,
        claude_session_id,
    })
}

/// Main's T3 project as the daemon's facts name it: its thread's project,
/// with that project's title now; `None` when either is unknown, or the
/// project is T3's scratch one.
fn main_project(facts: &T3Facts, main: &ThreadId) -> Option<OpenProject> {
    let id = thread_project(facts, main)?;
    let project = facts.projects.iter().find(|p| &p.id == id && !p.scratch)?;
    Some(OpenProject {
        id: project.id.clone(),
        title: project.title.clone(),
    })
}

/// Refuses a repo that is not a directory or is `/`, and a scratch dir
/// outside the repo: the effort's Documents are served only from its repo.
fn repo_and_scratch(repo: &AbsPath, scratch: &AbsPath) -> Result<(), String> {
    let repo_path = Path::new(repo.as_str());
    if !repo_path.is_dir() {
        return Err(format!("--repo {repo} is not a directory"));
    }
    let root = realish(repo_path);
    if root == Path::new("/") {
        return Err(format!("--repo {repo} is the root directory, not a repo"));
    }
    if !realish(Path::new(scratch.as_str())).starts_with(&root) {
        return Err(format!("--scratch {scratch} is outside --repo {repo}"));
    }
    Ok(())
}

/// The path with its symbolic links resolved, as far as it exists.
fn realish(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(real) = existing.canonicalize() {
            return missing.iter().rev().fold(real, |acc, part| acc.join(part));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// The id before any suffix: `<repo name>-<YYYY-MM-DD>`, the date of `now`
/// (the `Instance`'s clock), in UTC. The name keeps letters, digits, `.`,
/// `_` and `-`, so the id is one safe segment.
fn base_id(now: EpochMs, repo: &AbsPath) -> Result<String, String> {
    let millis = i64::try_from(now.0).map_err(|_| "the clock is out of range".to_owned())?;
    let date = jiff::Timestamp::from_millisecond(millis)
        .map_err(|err| format!("the clock is out of range: {err}"))?
        .strftime("%Y-%m-%d")
        .to_string();
    let base = Path::new(repo.as_str())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // A run of other characters becomes one `-`, a run of dots one `.`.
    let mut name = String::new();
    let mut in_run = false;
    for c in base.chars() {
        let keep = c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if !keep {
            if !in_run {
                name.push('-');
            }
            in_run = true;
            continue;
        }
        in_run = false;
        if !(c == '.' && name.ends_with('.')) {
            name.push(c);
        }
    }
    let name: String = name
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .chars()
        .take(MAX_NAME)
        .collect();
    let name = if name.is_empty() {
        "effort".to_owned()
    } else {
        name
    };
    Ok(format!("{name}-{date}"))
}

/// Writes `op` as the `open` line of the first free id among `base`,
/// `base-2`, `base-3`, …: an id whose folder exists, or that names a Legacy
/// effort (ADR 0032), is taken, and an `open` the store refuses because
/// another landed first takes the next.
fn mint(instance: &Instance, base: &str, op: &OpenOp) -> Result<EffortId, AppendRefused> {
    let mut n: u32 = 1;
    loop {
        let text = if n == 1 {
            base.to_owned()
        } else {
            format!("{base}-{n}")
        };
        n = n.saturating_add(1);
        let effort = EffortId::try_from(text.as_str())
            .map_err(|err| WriteRefused::invalid("effort", err.to_string()))?;
        let taken = || {
            is_legacy_id(instance, &effort)
                || instance
                    .effort_dir(effort.as_str())
                    .is_ok_and(|dir| dir.exists())
        };
        if taken() {
            continue;
        }
        match append_status_write(
            instance,
            &effort,
            &Writer::main(),
            StatusOp::Open(op.clone()),
        ) {
            Ok(_) => return Ok(effort),
            Err(AppendRefused::Refused(WriteRefused::Conflict { .. })) if taken() => {}
            Err(refused) => return Err(refused),
        }
    }
}
