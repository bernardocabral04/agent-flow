//! `agent-flow start <instance> <model> -- <arguments>…`
//!
//! init's terminal path (spec "The verbs"; ADR 0027, 0040): asks the daemon over its local
//! socket to create a thread for the current repo on that provider instance
//! and model, adding the repo as a T3 project when needed, with init as its
//! first message in the same call (`/agent-flow:init <arguments>` on
//! claude-t3, `$agent-flow:init <arguments>` on codex-t3, no header), and
//! never a dispatch. Prints the thread's T3 link (its id when the daemon
//! knows no link).
//!
//! - **The current repo** is the nearest folder holding `.git`, from the
//!   working directory up.
//! - **The harness** is the instance's: `claude-<pool>` is Claude in T3,
//!   `codex-<pool>` Codex in T3 (each Harness file's Launch section); clap
//!   refuses any other instance (VRB-4).
//! - **The arguments** are passed as typed: joined by spaces, an argument
//!   holding a space, a quote or a backslash in double quotes with `"` and
//!   `\` escaped, so `-- --plan-only "offline sync"` reads back as typed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_daemon::operate::{INIT_DOLLAR, INIT_SLASH};
use agent_flow_schema::socket::{
    CreateThreadRequest, InstanceId, OperateRequest, SocketAnswer, SocketRequest,
};
use agent_flow_schema::vocab::{AbsPath, Harness, ModelId, OperateCaller};

use crate::daemon_client::{self, AskError};
use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str =
    "start claude-main claude-opus-5-5 -- --plan-only \"offline sync for the editor\"";

/// How long the verb waits for the daemon's answer: a T3 project's
/// creation and the launch, each up to the T3 request timeout.
pub const ANSWER_WAIT: Duration = Duration::from_secs(75);

/// The provider instance, the model, and init's arguments.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The T3 provider instance (claude-<pool>, codex-<pool>).
    #[arg(value_parser = harness_instance)]
    pub instance: HarnessInstance,
    /// The model, as its provider names it.
    pub model: ModelId,
    /// init's arguments, after --, passed as typed.
    #[arg(last = true, value_name = "ARGUMENTS")]
    pub arguments: Vec<String>,
}

/// Starts the effort's thread and prints its T3 link.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let fail = failer(io, "start");
    let invocation = match args.instance.harness {
        Harness::ClaudeT3 => INIT_SLASH,
        Harness::CodexT3 => INIT_DOLLAR,
    };
    let Some(repo) = repo_of(&io.cwd) else {
        return fail.fail(format!(
            "{} is not in a git repo: run start from the repo the effort is for",
            io.cwd.display()
        ));
    };
    let repo = match AbsPath::try_from(repo.display().to_string()) {
        Ok(repo) => repo,
        Err(err) => return fail.fail(format!("the repo's path: {err}")),
    };
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        // VRB-5: an instance refused is exit 2.
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let request = SocketRequest::Operate {
        request: OperateRequest::Create(CreateThreadRequest {
            caller: OperateCaller::Start,
            repo,
            instance: args.instance.instance,
            model: args.model,
            first_message: first_message(invocation, &args.arguments),
        }),
    };
    match daemon_client::ask(&instance, &request, ANSWER_WAIT) {
        Ok(SocketAnswer::Created { thread, t3 }) => {
            match t3 {
                Some(link) => io.out(link.as_str()),
                None => io.out(thread.as_str()),
            }
            Exit::OK
        }
        Ok(SocketAnswer::Refused { error, .. }) => fail.fail(AskError::Refused {
            error: error.as_str().into(),
        }),
        Ok(_) => fail.fail("the daemon's answer is not one to this request"),
        Err(err) => fail.fail(err),
    }
}

/// The Harness a provider instance runs: `claude-<pool>` Claude in T3,
/// `codex-<pool>` Codex in T3 (each Harness file's Launch section).
pub(crate) fn instance_harness(instance: &InstanceId) -> Option<Harness> {
    match instance.as_str().split(['-', '_', '.']).next()? {
        "claude" => Some(Harness::ClaudeT3),
        "codex" => Some(Harness::CodexT3),
        _ => None,
    }
}

/// A provider instance and the Harness it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessInstance {
    /// The Harness.
    pub harness: Harness,
    /// The instance.
    pub instance: InstanceId,
}

/// clap's parser of an instance argument: a provider instance of a Harness.
pub(crate) fn harness_instance(text: &str) -> Result<HarnessInstance, String> {
    let instance: InstanceId = text.parse().map_err(|err| format!("{err}"))?;
    match instance_harness(&instance) {
        Some(harness) => Ok(HarnessInstance { harness, instance }),
        None => Err("not a claude-<pool> or codex-<pool> instance".to_owned()),
    }
}

/// The nearest folder holding `.git`, from `cwd` up.
pub(crate) fn repo_of(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_path_buf)
}

/// init's invocation and its arguments, as typed.
fn first_message(invocation: &str, arguments: &[String]) -> String {
    std::iter::once(invocation.to_owned())
        .chain(arguments.iter().map(|argument| as_typed(argument)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One argument as it was typed: quoted when it holds a space, a quote or
/// a backslash (or is empty).
fn as_typed(argument: &str) -> String {
    let plain = !argument.is_empty()
        && !argument
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\'));
    if plain {
        return argument.to_owned();
    }
    let escaped: String = argument
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            c => vec![c],
        })
        .collect();
    format!("\"{escaped}\"")
}
