//! Who a thread is (ADR 0037; spec `agent-flow whoami`): the Record that
//! names a T3 thread, read across every effort of this agent-flow. A Legacy
//! effort has no live thread, so none is read (RS-8), and a broken
//! matt-board folder changes no answer. Main is
//! the thread its effort's latest `open` or `main-thread` names; a room,
//! Orch, lane or Reviewer is the thread an `attach --thread` names, until
//! its `detach` or the state write that detaches it
//! (`agent_flow_compiler::ownership::agents_of`). A detached Sub-session and
//! an old main are no one.
//!
//! [`lookup_caller`] says so with an error when an effort's Records cannot
//! be read and no readable effort names the thread: the thread might be in
//! the unreadable one, so "no one" would be a guess. [`find_caller`], whose
//! signature is frozen, reads that case as `None`.
//!
//! The effort's phase is its live compile's, as `crate::live` compiles it,
//! so `whoami` can name both `init` and `build` for main during the build.
//! It is compiled from the sources discovery read, without the ETA, whose
//! history would read every finished effort, matt-board's included. The
//! skills and Harness files it names are under [`plugin_root`].

use std::path::PathBuf;

use agent_flow_compiler::compile::{Moment, Sources, compile, fold_records};
use agent_flow_compiler::ownership::agents_of;
use agent_flow_schema::model::EffortPhase;
use agent_flow_schema::vocab::{
    AbsPath, AgentRole, EffortId, EnvironmentId, Harness, Line, ThreadId, TicketId,
};

use crate::instance::{Instance, InstanceConfigError};
use crate::live::{self, LiveRefused};
use crate::sources::{SourcesError, discover};

/// Main's notebook, in the effort's scratch dir (frozen brief lines).
const NOTEBOOK: &str = "INDEX.md";

/// The role a thread plays in its effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerRole {
    /// The effort's main.
    Main,
    /// A Sub-session or helper attached to a ticket: room, orch, lane or
    /// reviewer.
    Agent(AgentRole),
}

/// What the Records say about one thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// Its effort.
    pub effort: EffortId,
    /// The effort's Environment; `None` only on a Legacy effort.
    pub environment: Option<EnvironmentId>,
    /// The effort's phase now, in the live model.
    pub phase: EffortPhase,
    /// Its role.
    pub role: CallerRole,
    /// Its ticket; none for main.
    pub ticket: Option<TicketId>,
    /// The Harness it runs in.
    pub harness: Option<Harness>,
    /// The brief to re-read: main's notebook, or the Sub-session's brief.
    pub brief: Option<AbsPath>,
}

/// Why the Records cannot say who a thread is: each one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LookupError {
    /// The `Instance` refused a path or its clock.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// The efforts directory, or an effort folder's facts, cannot be read.
    #[error("{0}")]
    Unreadable(SourcesError),
    /// An effort's Records cannot be read, and no readable effort names the
    /// thread.
    #[error(
        "effort {effort} is broken, so whether it names thread {thread} cannot be read: {error}"
    )]
    Broken {
        /// The broken effort.
        effort: EffortId,
        /// The thread asked.
        thread: ThreadId,
        /// Why it is broken, in one line.
        error: Line,
    },
    /// The caller's effort has no model.
    #[error("{0}")]
    Model(LiveRefused),
}

impl From<SourcesError> for LookupError {
    fn from(err: SourcesError) -> Self {
        match err {
            SourcesError::Instance(err) => Self::Instance(err),
            err => Self::Unreadable(err),
        }
    }
}

impl From<LiveRefused> for LookupError {
    fn from(err: LiveRefused) -> Self {
        match err {
            LiveRefused::Instance(err) => Self::Instance(err),
            err => Self::Model(err),
        }
    }
}

/// The plugin tree of the current Release, `<install dir>/current/plugin`
/// (laid out by `scripts/release.ts`): it holds `skills/<role>/SKILL.md`
/// and `harness/<harness>.md`, the same files every harness installs.
pub fn plugin_root(instance: &Instance) -> PathBuf {
    instance.install_dir().join("current/plugin")
}

/// The Record that names `thread` now, or `None` when none does. An
/// unreadable Record reads as `None` here: [`lookup_caller`] names it.
pub fn find_caller(instance: &Instance, thread: &ThreadId) -> Option<Caller> {
    lookup_caller(instance, thread).ok().flatten()
}

/// The Record that names `thread` now; `None` when every effort of this
/// agent-flow was read and none names it; an error when the Records cannot
/// say. No Legacy journal is opened.
pub fn lookup_caller(
    instance: &Instance,
    thread: &ThreadId,
) -> Result<Option<Caller>, LookupError> {
    let found = discover(instance)?;
    for sources in &found.efforts {
        if let Some(caller) = named_in(instance, sources, thread)? {
            return Ok(Some(caller));
        }
    }
    match found.broken.into_iter().next() {
        Some(broken) => Err(LookupError::Broken {
            effort: broken.effort,
            thread: thread.clone(),
            error: broken.error,
        }),
        None => Ok(None),
    }
}

/// What one effort's Records say `thread` is, if they name it.
fn named_in(
    instance: &Instance,
    sources: &Sources,
    thread: &ThreadId,
) -> Result<Option<Caller>, LookupError> {
    let folds = fold_records(sources, None);
    let main = &folds.set.main;
    let (role, ticket, harness, brief) = match main.main_address() {
        Some(address) if &address.thread_id == thread => {
            (CallerRole::Main, None, Some(address.harness), None)
        }
        _ => {
            let agents = agents_of(&folds.set);
            let Some(attachment) = agents
                .attached
                .into_iter()
                .find(|a| a.attach.thread.as_ref() == Some(thread))
            else {
                return Ok(None);
            };
            let a = attachment.attach;
            (
                CallerRole::Agent(a.role),
                Some(a.ticket),
                a.harness,
                a.brief,
            )
        }
    };
    let now = live::now(instance)?;
    let model = compile(sources, None, Moment::Live { now }).map_err(LiveRefused::from)?;
    let brief = match role {
        CallerRole::Main => notebook(&model.scratch_dir),
        CallerRole::Agent(_) => brief,
    };
    Ok(Some(Caller {
        effort: model.effort,
        environment: model.environment,
        phase: model.phase,
        role,
        ticket,
        harness,
        brief,
    }))
}

/// Main's notebook, `<SCRATCH>/INDEX.md`.
fn notebook(scratch: &AbsPath) -> Option<AbsPath> {
    let dir = scratch.as_str().trim_end_matches('/');
    AbsPath::try_from(format!("{dir}/{NOTEBOOK}")).ok()
}
