//! Operate requests (RCH-9; spec "Operate requests"): the local socket's
//! create, dispatch, read and archive of a T3 thread, limited to threads
//! the operate log holds; and `check`'s answer: the daemon's version and
//! whether its T3 reach answers. The API has no operate request.
//!
//! - **Create.** The daemon mints the thread's id, appends it to the
//!   operate log (store), and only then has T3 launch it with its first
//!   message in one call (`T3Client::create_thread`, which adds the repo as
//!   a T3 project when T3 has none). `start`'s first message is init's
//!   invocation (`/agent-flow:init …` or `$agent-flow:init …`), sent with no
//!   header; a `harness verify` thread's first message is headed by
//!   `dispatch_text` (`VERIFY · …`, RCH-4).
//! - **Read and archive** go only to a thread the log holds; any other is
//!   refused before T3 hears of it.
//! - **Dispatch** goes only to a verification thread this daemon minted
//!   for a `harness verify` create (it keeps them, [`Operate`]): never to
//!   `start`'s thread, a derived child, or a thread minted before the
//!   daemon restarted. A dispatched text is headed `VERIFY · …` by
//!   `dispatch_text` (RCH-4).
//! - **Derived threads.** A `harness verify` thread's `delegate_task`
//!   children were made by no operate request. A thread whose launcher is a
//!   verification thread this daemon minted (in that thread's read, or in
//!   the shell's facts) is logged as created by `harness verify` before it
//!   is read or archived. Nothing else widens the log: no child of a
//!   derived thread (no grandchildren), and no child of `start`'s thread,
//!   which is main.
//! - **Check** answers the daemon's version, whether its T3 reach answers
//!   on its token, and the T3 version the reach reads ([`crate::facts`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use agent_flow_schema::routes::ErrorCode;
use agent_flow_schema::socket::{
    CheckAnswer, CreateThreadRequest, OperateRequest, SocketAnswer, ThreadRead,
};
use agent_flow_schema::vocab::{OperateCaller, RefusalKind, ThreadId};
use agent_flow_store::instance::Instance;
use agent_flow_store::journal_write::AppendRefused;
use agent_flow_store::operate_log;
use agent_flow_t3::{CreateThread, Dispatch, T3Client, T3Error, dispatch_text};

use crate::api::Refusal;
use crate::{Base, Daemon, StartError};

/// init's invocation on Claude in T3, which `start`'s first message opens.
pub const INIT_SLASH: &str = "/agent-flow:init";

/// init's invocation on Codex in T3.
pub const INIT_DOLLAR: &str = "$agent-flow:init";

/// What the operate requests hold beyond the operate log: the threads
/// this daemon minted, each for its caller's request.
#[derive(Debug, Default)]
pub struct Operate {
    minted: Mutex<BTreeMap<ThreadId, OperateCaller>>,
}

impl Operate {
    fn minted(&self) -> MutexGuard<'_, BTreeMap<ThreadId, OperateCaller>> {
        self.minted
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// How the operate log holds a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// This daemon minted it for `caller`'s create request.
    Minted(OperateCaller),
    /// The log holds it, but this daemon did not mint it: a `delegate_task`
    /// child derived from a verification thread, or one minted before the
    /// daemon restarted. Read and archive only.
    Logged,
}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Operate, StartError> {
    let _ = base;
    Ok(Operate::default())
}

/// Its own long-running work: none, it answers requests only.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// The local socket's `operate` (`Created`, `Dispatched`, `Thread`,
/// `Archived`, or `Refused`).
pub async fn request(
    daemon: &Arc<Daemon>,
    request: OperateRequest,
) -> Result<SocketAnswer, Refusal> {
    match request {
        OperateRequest::Create(create) => created(daemon, create).await,
        OperateRequest::Dispatch { thread, text } => {
            match held(daemon, &thread).await? {
                Held::Minted(OperateCaller::HarnessVerify) => {}
                Held::Minted(OperateCaller::Start) => {
                    return Err(Refusal::of_kind(
                        RefusalKind::Forbidden,
                        format!(
                            "thread {thread} is start's: it takes no dispatch; nothing was sent to T3"
                        ),
                    ));
                }
                Held::Logged => {
                    return Err(Refusal::of_kind(
                        RefusalKind::Forbidden,
                        format!(
                            "thread {thread} was not created for this verification: it is read and archived only; nothing was sent to T3"
                        ),
                    ));
                }
            }
            let client = client(daemon, "nothing was sent")?;
            let text = dispatch_text(Dispatch::Verify { prompt: &text });
            client.dispatch(&thread, &text).await.map_err(t3_refusal)?;
            Ok(SocketAnswer::Dispatched { thread })
        }
        OperateRequest::Read { thread } => {
            let held = held(daemon, &thread).await?;
            let client = client(daemon, "nothing was read")?;
            let read = client.read_thread(&thread).await.map_err(t3_refusal)?;
            if held == Held::Minted(OperateCaller::HarnessVerify) {
                derive_children(daemon, &read).await?;
            }
            Ok(SocketAnswer::Thread { thread: read })
        }
        OperateRequest::Archive { thread } => {
            held(daemon, &thread).await?;
            let client = client(daemon, "nothing was archived")?;
            client.archive(&thread).await.map_err(t3_refusal)?;
            let logged = thread.clone();
            blocking(daemon, move |instance| {
                operate_log::append_archive(instance, &logged)
            })
            .await?;
            Ok(SocketAnswer::Archived { thread })
        }
    }
}

/// The local socket's `check` (`SocketAnswer::Check`).
pub async fn check(daemon: &Arc<Daemon>) -> Result<SocketAnswer, Refusal> {
    let facts = crate::facts::t3_facts(daemon);
    let answers = facts.answers && daemon.reach.client().is_some();
    Ok(SocketAnswer::Check {
        check: CheckAnswer {
            version: daemon.identity.version.clone(),
            t3_answers: answers,
            t3_version: facts.t3_version.filter(|_| answers),
        },
    })
}

/// Mints the thread's id, logs it, then has T3 launch it.
async fn created(
    daemon: &Arc<Daemon>,
    create: CreateThreadRequest,
) -> Result<SocketAnswer, Refusal> {
    let first_message = match create.caller {
        OperateCaller::Start => {
            if !is_init(&create.first_message) {
                return Err(Refusal::new(
                    ErrorCode::Invalid,
                    format!(
                        "start's first message is {INIT_SLASH} or {INIT_DOLLAR} and its arguments; nothing was created"
                    ),
                ));
            }
            create.first_message
        }
        OperateCaller::HarnessVerify => dispatch_text(Dispatch::Verify {
            prompt: &create.first_message,
        })
        .as_str()
        .to_owned(),
    };
    let client = client(daemon, "nothing was created")?;
    let thread = ThreadId::try_from(uuid::Uuid::new_v4().to_string())
        .map_err(|err| Refusal::new(ErrorCode::Internal, err.to_string()))?;
    let logged = thread.clone();
    let caller = create.caller;
    blocking(daemon, move |instance| {
        operate_log::append_create(instance, &logged, caller)
    })
    .await?;
    daemon.operate.minted().insert(thread.clone(), caller);
    let title = match caller {
        OperateCaller::Start => "agent-flow init",
        OperateCaller::HarnessVerify => "agent-flow harness verify",
    };
    let launched = client
        .create_thread(CreateThread {
            thread: thread.clone(),
            repo_root: create.repo,
            instance: create.instance,
            model: create.model,
            title: title.to_owned(),
            first_message,
        })
        .await
        .map_err(t3_refusal)?;
    let t3 = daemon
        .reach
        .environment()
        .and_then(|environment| environment.thread_link(&launched));
    tracing::info!(thread = %launched, by = %caller, "operate: thread created");
    Ok(SocketAnswer::Created {
        thread: launched,
        t3,
    })
}

/// Whether `text` is init's invocation: `/agent-flow:init` or
/// `$agent-flow:init`, alone or followed by a space and its arguments.
fn is_init(text: &str) -> bool {
    [INIT_SLASH, INIT_DOLLAR].iter().any(|invocation| {
        text.strip_prefix(invocation)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    })
}

/// How the operate log holds `thread`: minted by this daemon, or logged
/// (then derived first when its launcher, as the shell shows it, is a
/// verification thread this daemon minted); otherwise the refusal.
async fn held(daemon: &Arc<Daemon>, thread: &ThreadId) -> Result<Held, Refusal> {
    if let Some(caller) = daemon.operate.minted().get(thread).copied() {
        return Ok(Held::Minted(caller));
    }
    let parent = crate::facts::t3_facts(daemon)
        .threads
        .into_iter()
        .find(|facts| &facts.thread == thread)
        .and_then(|facts| facts.parent);
    let derives = parent.is_some_and(|parent| {
        daemon.operate.minted().get(&parent) == Some(&OperateCaller::HarnessVerify)
    });
    let asked = thread.clone();
    let logged = blocking(daemon, move |instance| {
        if operate_log::caller_of(instance, &asked).is_some() {
            return Ok(true);
        }
        if derives {
            operate_log::append_create(instance, &asked, OperateCaller::HarnessVerify)?;
        }
        Ok(derives)
    })
    .await?;
    if logged {
        return Ok(Held::Logged);
    }
    Err(Refusal::of_kind(
        RefusalKind::Forbidden,
        format!("thread {thread} was not created by an operate request; nothing was sent to T3"),
    ))
}

/// Logs each child a verification thread's read names, the log does not
/// hold yet, as created by `harness verify`: read and archived only, and
/// never a launcher of derived threads itself.
async fn derive_children(daemon: &Arc<Daemon>, read: &ThreadRead) -> Result<(), Refusal> {
    if read.children.is_empty() {
        return Ok(());
    }
    let children = read.children.clone();
    blocking(daemon, move |instance| {
        children.iter().try_for_each(|child| {
            operate_log::append_create(instance, child, OperateCaller::HarnessVerify)
        })
    })
    .await
}

/// The reach's open client, or the refusal saying `nothing` happened.
fn client(daemon: &Daemon, nothing: &str) -> Result<T3Client, Refusal> {
    daemon.reach.client().ok_or_else(|| {
        Refusal::new(
            ErrorCode::Unavailable,
            format!("T3 does not answer the daemon's reach; {nothing}"),
        )
    })
}

/// A T3 failure as the socket answers it.
fn t3_refusal(err: T3Error) -> Refusal {
    Refusal::of_kind(err.kind(), format!("T3: {err}"))
}

/// Runs a store call on the blocking pool (RS-7).
async fn blocking<T: Send + 'static>(
    daemon: &Daemon,
    call: impl FnOnce(&Instance) -> Result<T, AppendRefused> + Send + 'static,
) -> Result<T, Refusal> {
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || call(&instance))
        .await
        .map_err(|_| Refusal::internal())?
        .map_err(|err| Refusal::of_kind(err.kind(), format!("the operate log: {err}")))
}
