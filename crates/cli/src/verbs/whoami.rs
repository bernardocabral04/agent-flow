//! `agent-flow whoami`
//!
//! The Re-read rule's verb (ADR 0037): finds the caller's Record by
//! `T3CODE_THREAD_ID` (`store::lookup`) and prints one line per fact:
//!
//! ```text
//! role: <main | room | Orch | lane | Reviewer>
//! effort: <effort id>
//! environment: <its Environment | none>
//! ticket: <label | none>
//! skill: agent-flow:<role skill> (<plugin root>/skills/<role skill>/SKILL.md)
//! brief: <abs path | none>
//! harness: <harness in words> (<plugin root>/harness/<harness>.md)
//! ```
//!
//! The ticket is none for main. The Role skill is `init` for main, then
//! `build` on a second `skill` line during the build (the effort's phase);
//! `orch` then `build` for an Orch; `room`, `lane` or `review`. The brief is
//! main's notebook, `<SCRATCH>/INDEX.md`, or the brief the Sub-session's
//! `attach` names. The plugin root is the current Release's plugin tree
//! (`store::lookup::plugin_root`), whose files every harness installs. A thread
//! no Record names now (a detached Sub-session, the old main once
//! `main-thread` moves) is refused with one line, exit 1, as is a shell
//! without `T3CODE_THREAD_ID`, and an effort whose Records cannot be read
//! when no other names the thread; an `Instance` refused is exit 2 (VRB-5).
//! It reads the Records and writes nothing.

use agent_flow_schema::model::EffortPhase;
use agent_flow_schema::vocab::{AgentRole, ThreadId};
use agent_flow_schema::words::{harness_word, role_word};
use agent_flow_store::lookup::{Caller, CallerRole, LookupError, lookup_caller, plugin_root};

use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::open::THREAD_VAR;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "whoami";

/// It takes no argument: the caller is its `T3CODE_THREAD_ID`.
#[derive(Debug, clap::Args)]
pub struct Args {}

/// Prints who the caller is.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args {} = args;
    let fail = failer(io, "whoami");
    let thread = match io.env.get(THREAD_VAR).filter(|t| !t.is_empty()) {
        Some(thread) => thread.clone(),
        None => return fail.fail(format!("run it from a T3 thread ({THREAD_VAR} is not set)")),
    };
    let thread = match ThreadId::try_from(thread.as_str()) {
        Ok(thread) => thread,
        Err(err) => return fail.fail(format!("{THREAD_VAR}: {err}")),
    };
    // VRB-5: an instance refused is exit 2.
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let caller = match lookup_caller(&instance, &thread) {
        Ok(Some(caller)) => caller,
        Ok(None) => {
            return fail.fail(format!(
                "thread {thread} is no effort's main, room, Orch, lane or Reviewer"
            ));
        }
        Err(err @ LookupError::Instance(_)) => return fail.code(Exit::USAGE).fail(err),
        Err(err) => return fail.fail(err),
    };
    let root = plugin_root(&instance).display().to_string();
    for line in lines(&caller, &root) {
        io.out(&line);
    }
    Exit::OK
}

/// The caller's lines, in the module doc's order, under the plugin `root`.
fn lines(caller: &Caller, root: &str) -> Vec<String> {
    let none = || "none".to_owned();
    let role = match caller.role {
        CallerRole::Main => "main",
        CallerRole::Agent(role) => role_word(role),
    };
    let mut lines = vec![
        format!("role: {role}"),
        format!("effort: {}", caller.effort),
        format!(
            "environment: {}",
            caller
                .environment
                .as_ref()
                .map_or_else(none, ToString::to_string)
        ),
        format!(
            "ticket: {}",
            caller.ticket.as_ref().map_or_else(none, |t| t.label())
        ),
    ];
    lines.extend(
        skills(caller)
            .iter()
            .map(|skill| format!("skill: agent-flow:{skill} ({root}/skills/{skill}/SKILL.md)")),
    );
    lines.push(format!(
        "brief: {}",
        caller.brief.as_ref().map_or_else(none, ToString::to_string)
    ));
    lines.push(match caller.harness {
        Some(harness) => format!(
            "harness: {} ({root}/harness/{harness}.md)",
            harness_word(harness)
        ),
        None => "harness: none".to_owned(),
    });
    lines
}

/// The Role skills to re-read, in order.
fn skills(caller: &Caller) -> &'static [&'static str] {
    match caller.role {
        CallerRole::Main if caller.phase == EffortPhase::Build => &["init", "build"],
        CallerRole::Main => &["init"],
        CallerRole::Agent(AgentRole::Orch) => &["orch", "build"],
        CallerRole::Agent(AgentRole::Room) => &["room"],
        CallerRole::Agent(AgentRole::Lane) => &["lane"],
        CallerRole::Agent(AgentRole::Reviewer) => &["review"],
        // A helper has no thread, so no Record names one as a caller.
        CallerRole::Agent(AgentRole::Helper) => &[],
    }
}
