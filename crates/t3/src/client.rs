//! `T3Client` (RCH-10; spec "Crate: t3"): the client of T3's WebSocket RPC.
//!
//! - **The socket** is `<t3_address>?orchestrationProtocol=2`, opened with
//!   `Authorization: Bearer <token>` ([`crate::auth`]). One task of its own
//!   owns it: it numbers requests, answers each stream chunk with T3's `Ack`
//!   (T3 holds a stream's next chunk until it gets one), and pings every
//!   [`HEARTBEAT`]. A socket that says nothing for two heartbeats is dropped.
//! - **When the socket drops,** every open request fails with
//!   [`T3Error::Closed`] and every subscription ends. The client does not
//!   reconnect itself: the daemon's reach does, on [`backoff`], and resyncs
//!   the whole shell with a new [`T3Client::subscribe_shell`] (RCH-6).
//! - **What crosses out** is the schema's vocabulary or this module's own
//!   types, never a wire type or a method name: no other crate names either
//!   (RCH-10, RS-16).
//! - **The shell's projects are kept whole** (RCH-10, ADR 0043): each
//!   project's id, title, workspace root and explicit icon, as
//!   [`ShellView::projects`] hands them out, and each thread keeps its
//!   project ([`ThreadState::project`]). The connection holds them, so every
//!   shell subscription on it sees the same ones: the whole shell's
//!   snapshot replaces them, an enrichment and `project.updated` change the
//!   ones they name, `project.removed` drops one. A new connection starts
//!   with none until its whole snapshot (RCH-6). Each view also names the
//!   projects T3 sent whole since the last one ([`ShellView::refreshed`]):
//!   every project of a whole snapshot, and each `project.updated`'s, the
//!   ones whose icon the daemon asks for again (ticket 25).
//! - **A Project's icon URL** (RCH-10, ADR 0043): [`T3Client::project_icon`]
//!   asks `assets.createUrl` on the resource `project-favicon` with the
//!   Project's workspace root, and reads T3's answer: its relative URL's
//!   file name is `v<sha256 hex>-<file name>` for an icon T3 found, or T3's
//!   missing marker for none. It answers the signed URL on T3's own origin
//!   and fetches no bytes: the daemon does, through its `Outbound` client.
//! - **The Machine kind is read raw** (ADR 0050; main's call on ticket 15,
//!   a deviation from RCH-2): `subscribeServerConfig` has no generated
//!   entry, because its snapshot carries T3's whole `ServerConfig`; only
//!   `EnvironmentMachineKind` is generated. [`T3Client::subscribe_server_config`]
//!   opens that stream with no option, and its [`ServerConfigSubscription`]
//!   takes `config.environment.platform.machine` and
//!   `config.settings.environmentIcon` of a `snapshot`, and
//!   `payload.settings.environmentIcon` of a `settingsUpdated`, from the raw
//!   JSON (as `ENRICHMENT_ROOTS` is read), decodes each with that enum, and
//!   resolves them as T3 does (`resolveEnvironmentMachineKind`: the icon,
//!   else the machine, else `server`). A value the enum does not hold reads
//!   as none, as T3's own forward-compatible decode reads it, so an unknown
//!   icon falls back to the machine and an unknown machine to `server`.
//!   The stream's other events are skipped. T3 authorises the stream on
//!   `orchestration:read` alone (`apps/server/src/auth/RpcAuthorization.ts`,
//!   0.1.15), so the token needs no other scope; with no option asked, it
//!   sends whole `snapshot`s and `settingsUpdated`, never the compact or
//!   patched forms.
//! - **T3's scratch root is read raw from the same stream** (main's call
//!   on ticket 39, ADR 0043's 2026-12-17 amendment; the same deviation
//!   from RCH-2 as the Machine kind's): a `snapshot`'s
//!   `config.scratchWorkspaceRoot`, resolved as T3's `path.resolve` does,
//!   held across `settingsUpdated` (which never carries it). T3 sends a
//!   whole `snapshot` again once its scratch root resolves. A Project is
//!   T3's scratch "No project" one when its workspace root resolves to it
//!   ([`is_scratch`]; T3 0.1.16's `ManagedProjectFolders.isScratchRoot`).
//!   With no scratch root (an older T3), no Project is.
//! - **T3 sends two kinds of shell `snapshot`.** One without
//!   `resolvedRepositoryIdentityRoots` is the whole shell, and replaces what
//!   the client knew. One with it is a project enrichment: only the projects
//!   whose repository identity just resolved, and no threads (T3's
//!   `shellStreamItemFromEnrichmentRefresh`, 0.1.15 and later). It changes those projects and
//!   nothing else, as T3's own web client merges it (ticket 108).
//! - **A large frame leaves no memory behind** (RS-9, ticket 56). T3's whole
//!   shell is one frame of megabytes. The socket reads it through
//!   [`Pieces`], which hands the WebSocket library every large frame as
//!   continuation frames of at most [`PIECE`] bytes: the library keeps its
//!   read buffer at the size of the largest frame it ever read. A shell
//!   chunk is then read straight into what the client keeps of it
//!   ([`ShellRow`]), one thread row at a time and with no JSON tree in
//!   between: what is kept would otherwise lie scattered among what is
//!   freed, a few bytes holding each page. The frame's text is freed before
//!   the subscriber hears of what it carried, so the daemon hands its pages
//!   back to the system once it has folded the whole shell.
//! - **Every dispatch** goes out as `createdBy: "user"`,
//!   `creationSource: "server"`, the pair ticket 24 proved reaches the model
//!   verbatim on T3 0.1.15; **every launch** as `creationSource: "server"`
//!   (its input takes no `createdBy`). Neither ever carries a
//!   `scheduledTaskId` (the one field that makes T3 add a sender note;
//!   fixtures README, "Consent").

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::time::{Duration, Instant};

use agent_flow_schema::journal::AgentModel;
use agent_flow_schema::model::IconHash;
use agent_flow_schema::socket::{
    FailureCause, InstanceId, MessageAuthor, ProjectIcon, ReplyWord, StepKind, ThreadItem,
    ThreadMessage, ThreadRead, ThreadRun,
};
use agent_flow_schema::vocab::{
    AbsPath, EpochMs, Line, MachineKind, ModelId, ProjectIconColor, ProjectId, Provider, ThreadId,
};
use futures_util::{SinkExt, StreamExt};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncRead, AsyncWrite, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::error::UrlError;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message, Utf8Bytes};

use crate::auth::{Token, epoch_ms};
use crate::dispatch::DispatchText;
use crate::environment::Origin;
use crate::error::{T3Error, one_line};
use crate::wire::generated as wire;

/// The orchestration protocol the client speaks, as the socket's query names it.
pub const PROTOCOL_QUERY: &str = "orchestrationProtocol=2";

/// How long the WebSocket handshake may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a request may wait for T3's answer.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How often the client pings T3; two heartbeats of silence drop the socket.
pub const HEARTBEAT: Duration = Duration::from_secs(20);

/// The T3 reconnect backoff's first wait, after a dropped socket (RS-8).
pub const RECONNECT_FIRST: Duration = Duration::from_secs(1);

/// The T3 reconnect backoff's cap: the wait doubles up to it.
pub const RECONNECT_CAP: Duration = Duration::from_secs(30);

/// The wait before reconnect attempt `attempt` (0 for the first after a
/// drop): 1 s, doubling, capped at 30 s.
pub fn backoff(attempt: u32) -> Duration {
    let doubled = RECONNECT_FIRST.saturating_mul(1u32.checked_shl(attempt).unwrap_or(u32::MAX));
    doubled.min(RECONNECT_CAP)
}

const SUBSCRIBE_SHELL: &str = "orchestration.subscribeShell";
const SUBSCRIBE_THREAD: &str = "orchestration.subscribeThread";
const LAUNCH_THREAD: &str = "orchestration.launchThread";
const DISPATCH_COMMAND: &str = "orchestration.dispatchCommand";
const GET_THREAD_PROJECTION: &str = "orchestration.getThreadProjection";
const PROJECTS_MUTATE: &str = "projects.mutate";
const ASSETS_CREATE_URL: &str = "assets.createUrl";
const SUBSCRIBE_SERVER_CONFIG: &str = "subscribeServerConfig";

/// T3's file name for a Project with no icon in its root
/// (`PROJECT_FAVICON_FALLBACK_MARKER`, `packages/shared/src/projectFavicon.ts`).
const NO_ICON_MARKER: &str = "project-favicon-missing";

/// What starts the file name of an icon T3 found, before its hash
/// (`PROJECT_FAVICON_VERSION_PREFIX`, `apps/server/src/assets/AssetAccess.ts`).
const ICON_VERSION_PREFIX: &str = "v";

/// The field that makes a shell `snapshot` a project enrichment, not the
/// whole shell (the module's doc). Its presence says so, never its length,
/// which the generated type would give: T3 sends enrichments whose list is
/// empty (`shell-subscribe.jsonl`'s second snapshot).
const ENRICHMENT_ROOTS: &str = "resolvedRepositoryIdentityRoots";

// ---------------------------------------------------------------------------
// The client

/// What `create_thread` makes (RCH-10): a thread with the caller's id, in the
/// T3 project rooted at `repo_root`, on `instance` and `model`, launched with
/// `first_message` in the same call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateThread {
    /// The id the daemon minted (and logged in the operate log first, RCH-9).
    pub thread: ThreadId,
    /// The repo: its T3 project is found by its workspace root, or created.
    pub repo_root: AbsPath,
    /// The provider instance (`claude-<pool>`, `codex-<pool>`).
    pub instance: InstanceId,
    /// The model.
    pub model: ModelId,
    /// The thread's title in T3.
    pub title: String,
    /// The first message, as given: a `dispatch_text` or init's slash command.
    pub first_message: String,
}

/// A connection to T3. Cheap to clone; every clone shares the one socket.
#[derive(Debug, Clone)]
pub struct T3Client {
    commands: mpsc::UnboundedSender<Command>,
    projects: watch::Receiver<Option<Projects>>,
    closed: Arc<AtomicBool>,
    /// T3's own web origin, for the URLs it signs; none for a `wss` address.
    origin: Option<String>,
}

/// The projects T3's shell holds, whole, by project id.
type Projects = BTreeMap<String, wire::OrchestrationProjectShell>;

impl T3Client {
    /// Opens the socket at `address` (`ws://host:port/ws`) with `token`.
    /// A handshake answered 401 or 403 is [`T3Error::TokenRefused`].
    pub async fn connect(address: &str, token: &Token) -> Result<T3Client, T3Error> {
        let unreachable = |reason: String| T3Error::Unreachable {
            address: address.to_owned(),
            reason,
        };
        let separator = if address.contains('?') { '&' } else { '?' };
        let url = format!("{address}{separator}{PROTOCOL_QUERY}");
        let mut request = url
            .into_client_request()
            .map_err(|err| unreachable(one_line(&err.to_string())))?;
        let bearer = HeaderValue::from_str(&token.bearer())
            .map_err(|_| unreachable("the token is not a header value".to_owned()))?;
        request.headers_mut().insert(header::AUTHORIZATION, bearer);
        let connected = tokio::time::timeout(CONNECT_TIMEOUT, handshake(request))
            .await
            .map_err(|_| {
                unreachable(format!("no answer within {} s", CONNECT_TIMEOUT.as_secs()))
            })?;
        let socket = connected.map_err(|err| match err {
            tungstenite::Error::Http(response)
                if matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                ) =>
            {
                T3Error::TokenRefused {
                    address: address.to_owned(),
                }
            }
            other => unreachable(one_line(&other.to_string())),
        })?;
        let (commands, receiver) = mpsc::unbounded_channel();
        let (projects_tx, projects) = watch::channel(None);
        let closed = Arc::new(AtomicBool::new(false));
        tokio::spawn(Connection::new(socket, projects_tx, Arc::clone(&closed)).run(receiver));
        Ok(T3Client {
            commands,
            projects,
            closed,
            origin: Origin::of(address).map(|origin| origin.url),
        })
    }

    /// Whether the socket has dropped: every request now fails.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst) || self.commands.is_closed()
    }

    /// The shell subscription: every thread T3 holds and its status, kept
    /// current. Opened again after a reconnect, it resyncs the whole shell.
    pub async fn subscribe_shell(&self) -> Result<ShellSubscription, T3Error> {
        let payload = encode(&wire::OrchestrationV2SubscribeShellInput {
            accept_shell_deltas: None,
            after_sequence: None,
            compact_ids: None,
            compact_shell: None,
            http_snapshot_fallback: None,
            known_project_identities: None,
            omit_idle_subagents: None,
            omit_older_settled: None,
            request_completion_marker: Some(true),
        })?;
        let (items, receiver) = mpsc::unbounded_channel();
        let id = self
            .open(SUBSCRIBE_SHELL, payload, StreamSink::Shell(items))
            .await?;
        Ok(ShellSubscription {
            id,
            commands: self.commands.clone(),
            items: receiver,
            projects: self.projects.clone(),
            threads: BTreeMap::new(),
            synchronized: false,
            refreshed: Vec::new(),
        })
    }

    /// A thread subscription: its snapshot, then its events.
    pub async fn subscribe_thread(&self, thread: &ThreadId) -> Result<ThreadSubscription, T3Error> {
        let payload = encode(&wire::OrchestrationV2SubscribeThreadInput {
            accept_bounded_snapshot: None,
            accept_compact_ids: None,
            accept_compact_item_bodies: None,
            accept_compact_turn_items: None,
            accept_deduped_bodies: None,
            accept_deferred_turns: None,
            accept_deferred_work: None,
            accept_pruned_off_window_messages: None,
            accept_text_deltas: None,
            after_sequence: None,
            request_completion_marker: None,
            thread_id: thread.as_str().to_owned(),
        })?;
        let (items, receiver) = mpsc::unbounded_channel();
        let id = self
            .open(SUBSCRIBE_THREAD, payload, StreamSink::Values(items))
            .await?;
        Ok(ThreadSubscription {
            id,
            commands: self.commands.clone(),
            items: receiver,
        })
    }

    /// Creates the thread (RCH-10): finds the T3 project rooted at the repo,
    /// creating it with `projects.mutate` when T3 has none, then one
    /// `orchestration.launchThread` with the caller's id and first message.
    /// Waits for the shell's first snapshot to know the projects, so a shell
    /// subscription must be open.
    pub async fn create_thread(&self, create: CreateThread) -> Result<ThreadId, T3Error> {
        let project = match self.project_at(&create.repo_root).await? {
            Some(project) => project,
            None => self.create_project(&create.repo_root).await?,
        };
        let input = wire::OrchestrationV2ThreadLaunchInput {
            command_id: mint(),
            creation_source: Some(wire::OrchestrationV2CreationSource::Server),
            generate_title: None,
            initial_message: Some(wire::OrchestrationV2ThreadLaunchInputInitialMessage {
                attachments: Vec::new(),
                context: None,
                message_id: None,
                text: create.first_message,
            }),
            interaction_mode: wire::ProviderInteractionMode::Default,
            model_selection: model_selection(&create.instance, &create.model),
            project_id: project,
            reuse_existing_thread: None,
            runtime_mode: wire::RuntimeMode::FullAccess,
            thread_id: Some(create.thread.as_str().to_owned()),
            title: create.title,
            workspace_strategy: wire::OrchestrationV2ThreadLaunchWorkspaceStrategy::Root {
                branch: None,
            },
        };
        let answer = self.call(LAUNCH_THREAD, encode(&input)?).await?;
        let launched: wire::OrchestrationV2ThreadLaunchResult =
            decode(answer, "launchThread answer")?;
        let thread = thread_id(&launched.thread_id)?;
        if thread != create.thread {
            return Err(T3Error::Invalid {
                what: "a launched thread id",
                reason: format!("{thread} is not the id asked for"),
            });
        }
        Ok(thread)
    }

    /// Dispatches `text`, built by `dispatch_text`, to the thread as one user
    /// message.
    pub async fn dispatch(&self, thread: &ThreadId, text: &DispatchText) -> Result<(), T3Error> {
        let command = json!({
            "type": "message.dispatch",
            "commandId": mint(),
            "createdBy": "user",
            "creationSource": "server",
            "threadId": thread.as_str(),
            "messageId": mint(),
            "text": text.as_str(),
            "attachments": [],
            "dispatchMode": { "type": "start_immediately" },
        });
        self.command(command).await
    }

    /// Reads the thread once (RCH-10): one `orchestration.getThreadProjection`.
    pub async fn read_thread(&self, thread: &ThreadId) -> Result<ThreadRead, T3Error> {
        let payload = encode(&wire::OrchestrationV2GetThreadProjectionInput {
            accept_pruned_off_window_messages: None,
            fields: Vec::new(),
            omit_checkpoint_files: None,
            subagent_id: None,
            thread_id: thread.as_str().to_owned(),
        })?;
        let answer = self.call(GET_THREAD_PROJECTION, payload).await?;
        let projection: wire::OrchestrationV2ThreadProjection =
            decode(answer, "getThreadProjection answer")?;
        read(&projection)
    }

    /// Archives the thread.
    pub async fn archive(&self, thread: &ThreadId) -> Result<(), T3Error> {
        let command = json!({
            "type": "thread.archive",
            "commandId": mint(),
            "threadId": thread.as_str(),
        });
        self.command(command).await
    }

    /// The Machine kind of T3's machine and T3's scratch root, followed
    /// (RCH-10, ADR 0050; ticket 39): one `subscribeServerConfig`, its
    /// snapshots then each Settings change T3 pushes (the module's doc).
    /// Opened at each connect, never on a timer.
    pub async fn subscribe_server_config(&self) -> Result<ServerConfigSubscription, T3Error> {
        let (items, receiver) = mpsc::unbounded_channel();
        let id = self
            .open(
                SUBSCRIBE_SERVER_CONFIG,
                json!({}),
                StreamSink::Values(items),
            )
            .await?;
        Ok(ServerConfigSubscription {
            id,
            commands: self.commands.clone(),
            items: receiver,
            machine: None,
            icon: None,
            scratch_root: None,
        })
    }

    /// The icon T3 finds for the Project rooted at `root` (RCH-10, ADR
    /// 0043): one `assets.createUrl` on the resource `project-favicon`.
    /// `root` is the Project's workspace root, never a worktree's: T3 finds
    /// the Project by it. No bytes are fetched here.
    pub async fn project_icon(&self, root: &AbsPath) -> Result<ProjectIconUrl, T3Error> {
        let payload = encode(&wire::AssetCreateUrlInput {
            resource: wire::AssetResource::ProjectFavicon {
                cwd: root.as_str().to_owned(),
                path: None,
            },
        })?;
        let answer = self.call(ASSETS_CREATE_URL, payload).await?;
        let created: wire::AssetCreateUrlResult = decode(answer, "assets.createUrl answer")?;
        icon_url(self.origin.as_deref(), &created.relative_url)
    }

    /// One `dispatchCommand`, checked against the generated command type.
    async fn command(&self, command: Value) -> Result<(), T3Error> {
        let checked: wire::OrchestrationV2Command =
            serde_json::from_value(command).map_err(|_| T3Error::Unsendable {
                what: "dispatchCommand command",
            })?;
        let answer = self.call(DISPATCH_COMMAND, encode(&checked)?).await?;
        let _: wire::OrchestrationV2DispatchCommandResult =
            decode(answer, "dispatchCommand answer")?;
        Ok(())
    }

    /// The project rooted at `root`, from the shell's projects.
    async fn project_at(&self, root: &AbsPath) -> Result<Option<String>, T3Error> {
        let mut projects = self.projects.clone();
        let known = tokio::time::timeout(REQUEST_TIMEOUT, projects.wait_for(Option::is_some))
            .await
            .map_err(|_| T3Error::Timeout {
                method: SUBSCRIBE_SHELL,
                timeout: REQUEST_TIMEOUT,
            })?
            .map_err(|_| T3Error::Closed)?;
        Ok(known.as_ref().and_then(|projects| {
            projects
                .values()
                .find(|project| project.workspace_root == root.as_str())
                .map(|project| project.id.clone())
        }))
    }

    /// Creates the T3 project rooted at `root`, titled by its folder's name.
    /// T3 refuses a root another project already holds (its
    /// `ProjectConflictError`, 0.1.15 and later, sent as a
    /// `ProjectMutationError`): the shell's projects missed it, so they are
    /// read again and that project is used. Any `ProjectMutationError` is
    /// read again, since the client reads no cause; the refusal stands when
    /// the read shows no project there.
    async fn create_project(&self, root: &AbsPath) -> Result<String, T3Error> {
        let title = std::path::Path::new(root.as_str()).file_name().map_or_else(
            || root.as_str().to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let mutation = json!({
            "type": "project.create",
            "commandId": mint(),
            "projectId": mint(),
            "title": title,
            "workspaceRoot": root.as_str(),
        });
        let checked: wire::ProjectMutation =
            serde_json::from_value(mutation).map_err(|_| T3Error::Unsendable {
                what: "projects.mutate mutation",
            })?;
        let refusal = match self.call(PROJECTS_MUTATE, encode(&checked)?).await {
            Ok(answer) => {
                let project: wire::Project = decode(answer, "projects.mutate answer")?;
                return Ok(project.id);
            }
            Err(refusal) if mutation_refused(&refusal) => refusal,
            Err(other) => return Err(other),
        };
        tracing::info!(error = %refusal, "t3: the project is read again");
        match self.read_project_at(root).await? {
            Some(project) => Ok(project),
            None => Err(refusal),
        }
    }

    /// The project rooted at `root`, read again from T3's whole shell: a
    /// shell subscription of its own, interrupted once its snapshot came.
    /// That snapshot also replaces the projects `project_at` reads.
    async fn read_project_at(&self, root: &AbsPath) -> Result<Option<String>, T3Error> {
        let mut shell = self.subscribe_shell().await?;
        let whole = async {
            while let Some(item) = shell.items.recv().await {
                if let ShellItem::Whole { projects, .. } = item {
                    return Some(projects);
                }
            }
            None
        };
        let projects = tokio::time::timeout(REQUEST_TIMEOUT, whole)
            .await
            .map_err(|_| T3Error::Timeout {
                method: SUBSCRIBE_SHELL,
                timeout: REQUEST_TIMEOUT,
            })?
            .ok_or(T3Error::Closed)?;
        Ok(projects
            .into_iter()
            .find(|project| project.workspace_root == root.as_str())
            .map(|project| project.id))
    }

    /// Sends a request and waits for its `Exit`.
    async fn call(&self, method: &'static str, payload: Value) -> Result<Value, T3Error> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Call {
                method,
                payload,
                reply,
            })
            .map_err(|_| T3Error::Closed)?;
        tokio::time::timeout(REQUEST_TIMEOUT, answer)
            .await
            .map_err(|_| T3Error::Timeout {
                method,
                timeout: REQUEST_TIMEOUT,
            })?
            .map_err(|_| T3Error::Closed)?
    }

    /// Opens a stream; its request id, for its `Interrupt`.
    async fn open(
        &self,
        method: &'static str,
        payload: Value,
        sink: StreamSink,
    ) -> Result<String, T3Error> {
        let (opened, id) = oneshot::channel();
        self.commands
            .send(Command::Open {
                method,
                payload,
                sink,
                opened,
            })
            .map_err(|_| T3Error::Closed)?;
        id.await.map_err(|_| T3Error::Closed)
    }
}

// ---------------------------------------------------------------------------
// The shell

/// One thread as the shell shows it, in the schema's words (spec "Liveness").
/// The daemon adds when it first saw each fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadState {
    /// The thread.
    pub thread: ThreadId,
    /// Its launcher's thread.
    pub parent: Option<ThreadId>,
    /// The T3 project it belongs to, when the schema takes T3's id.
    pub project: Option<ProjectId>,
    /// Its provider and model, when the instance names a known provider.
    pub agent: Option<AgentModel>,
    /// Its provider instance.
    pub instance: Option<InstanceId>,
    /// Its run state. `completed` with awaited background work reads
    /// `waiting`, as T3's own thread list calls it.
    pub run: ThreadRun,
    /// Why it failed, when `run` is `failed`.
    pub failure: Option<FailureCause>,
    /// A runtime request (a permission prompt) waits on a person in T3.
    pub pending_runtime_request: bool,
    /// When T3 raised that request.
    pub pending_since: Option<EpochMs>,
    /// Its running steps: background commands, monitors and tasks.
    pub steps: Vec<StepKind>,
    /// Its item count.
    pub item_count: u32,
    /// How its last visible message opens, when it is the model's and opens
    /// with a reply word.
    pub last_reply: Option<ReplyWord>,
    /// When its last visible message was written, when it is the model's.
    pub last_assistant_at: Option<EpochMs>,
    /// Archived.
    pub archived: bool,
}

/// The whole shell, after one or more updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellView {
    /// T3 has sent its whole snapshot (its completion marker).
    pub synchronized: bool,
    /// Every thread, active and archived, by id.
    pub threads: Vec<ThreadState>,
    /// Every project the shell holds, by id, kept whole (RCH-10); none
    /// until T3's whole snapshot came on this connection.
    pub projects: Vec<Project>,
    /// The projects T3 sent whole since the last view, by id: each one of
    /// a whole snapshot, and each `project.updated`'s (ticket 25).
    pub refreshed: Vec<ProjectId>,
}

/// The icon T3 finds for a Project, as `assets.createUrl` answers it
/// (RCH-10, ADR 0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectIconUrl {
    /// T3 finds no icon in the Project's root: its missing marker.
    None,
    /// An icon T3 found.
    Image {
        /// T3's signed URL for its bytes, on T3's own origin: the path is
        /// the credential, so the GET carries no token.
        url: String,
        /// Its content hash, from the URL's file name.
        hash: IconHash,
        /// The icon file's own name, URL-decoded (`favicon.png`): its
        /// extension names its type.
        file_name: String,
    },
}

/// One project of T3's shell, in the schema's words (RCH-10, ADR 0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// T3's id for it.
    pub id: ProjectId,
    /// Its title in T3.
    pub title: Line,
    /// Its workspace root: the folder whose icon T3 finds.
    pub workspace_root: AbsPath,
    /// The icon set on it in T3, if any.
    pub icon: Option<ProjectIcon>,
}

/// The open shell subscription. Dropping it interrupts the stream.
#[derive(Debug)]
pub struct ShellSubscription {
    id: String,
    commands: mpsc::UnboundedSender<Command>,
    items: mpsc::UnboundedReceiver<ShellItem>,
    projects: watch::Receiver<Option<Projects>>,
    /// Every thread T3 showed, by T3's id ([`KeptThread`]).
    threads: BTreeMap<String, KeptThread>,
    synchronized: bool,
    /// The projects T3 sent whole since the last view.
    refreshed: Vec<String>,
}

impl ShellSubscription {
    /// The shell after the next updates T3 sent (every one waiting is
    /// applied), or `None` once the stream or the socket has ended.
    pub async fn next(&mut self) -> Option<ShellView> {
        let item = self.items.recv().await?;
        self.apply(item);
        while let Ok(item) = self.items.try_recv() {
            self.apply(item);
        }
        let view = self.view();
        self.refreshed.clear();
        Some(view)
    }

    fn apply(&mut self, item: ShellItem) {
        match item {
            ShellItem::Whole { projects, threads } => {
                self.refreshed
                    .extend(projects.into_iter().map(|project| project.id));
                self.threads = threads.into_iter().collect();
            }
            ShellItem::Synchronized => self.synchronized = true,
            ShellItem::ThreadUpdated { id, thread } => {
                self.threads.insert(id, thread);
            }
            ShellItem::ThreadRemoved { id, archived } => {
                if self
                    .threads
                    .get(&id)
                    .is_some_and(|held| held.archived == archived)
                {
                    self.threads.remove(&id);
                }
            }
            // Projects are the connection's; an update is only noted.
            ShellItem::ProjectUpdated(project) => self.refreshed.push(project.id),
            // An enrichment holds projects only, which the connection keeps.
            ShellItem::Enriched(_) | ShellItem::ProjectRemoved(_) | ShellItem::Other => {}
        }
    }

    fn view(&self) -> ShellView {
        ShellView {
            synchronized: self.synchronized,
            threads: self
                .threads
                .values()
                .filter_map(|thread| thread.state.clone())
                .collect(),
            projects: self
                .projects
                .borrow()
                .iter()
                .flat_map(|projects| projects.values())
                .filter_map(project)
                .collect(),
            refreshed: self
                .refreshed
                .iter()
                .filter_map(|id| ProjectId::try_from(id.as_str()).ok())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
        }
    }
}

impl Drop for ShellSubscription {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Interrupt {
            id: self.id.clone(),
        });
    }
}

/// A thread as the shell holds it, or `None` for an id the schema refuses.
fn thread_state(thread: &wire::OrchestrationV2ThreadShell, archived: bool) -> Option<ThreadState> {
    let id = thread_id(&thread.id).ok()?;
    let parent = thread
        .lineage
        .parent_thread_id
        .as_deref()
        .and_then(|parent| thread_id(parent).ok());
    let project = ProjectId::try_from(thread.project_id.as_str()).ok();
    let (instance, model) = selection(&thread.model_selection, &thread.provider_instance_id);
    let awaited = thread
        .pending_background_tasks
        .iter()
        .flatten()
        .any(task_awaited);
    let run = match run_status(&thread.status) {
        ThreadRun::Completed if awaited => ThreadRun::Waiting,
        run => run,
    };
    let failure = (run == ThreadRun::Failed)
        .then(|| failure_cause(thread.last_error_class, thread.last_error_code.as_deref()));
    let assistant = thread.latest_visible_message.as_ref().filter(|message| {
        matches!(
            message.role,
            wire::OrchestrationV2LatestVisibleMessageSummaryRole::Assistant
        )
    });
    Some(ThreadState {
        thread: id,
        parent,
        project,
        agent: agent(instance.as_ref(), model.as_ref()),
        instance,
        run,
        failure,
        pending_runtime_request: thread.pending_runtime_request.is_some(),
        pending_since: thread
            .pending_runtime_request
            .as_ref()
            .and_then(|request| epoch_ms(&request.created_at)),
        steps: thread
            .pending_background_tasks
            .iter()
            .flatten()
            .filter_map(step_kind)
            .collect(),
        item_count: u32::try_from(thread.item_count.max(0)).unwrap_or(u32::MAX),
        last_reply: assistant.and_then(|message| reply_word(&message.text)),
        last_assistant_at: assistant.and_then(|message| epoch_ms(&message.updated_at)),
        archived: archived || thread.archived_at.is_some(),
    })
}

/// A project as the shell holds it, or `None` for one whose id, title or
/// workspace root the schema refuses.
fn project(row: &wire::OrchestrationProjectShell) -> Option<Project> {
    Some(Project {
        id: ProjectId::try_from(row.id.as_str()).ok()?,
        title: Line::try_from(row.title.as_str()).ok()?,
        workspace_root: AbsPath::try_from(row.workspace_root.as_str()).ok()?,
        icon: row.project_icon.as_ref().and_then(explicit_icon),
    })
}

/// A project's explicit icon as T3 reads it (`ReceivedProjectIcon`): a
/// Lucide icon with legacy monogram text is that monogram, and a kind T3
/// added later, or a value the schema refuses, is no icon.
fn explicit_icon(icon: &wire::OrchestrationProjectShellProjectIcon) -> Option<ProjectIcon> {
    use wire::OrchestrationProjectShellProjectIcon as Icon;
    let line = |text: &str| Line::try_from(text).ok();
    match icon {
        Icon::Variant0 {
            color,
            monogram,
            monogram_text,
            name,
            ..
        } => {
            let color = icon_color(*color)?;
            match monogram_text.as_deref().or(monogram.as_deref()) {
                Some(text) => Some(ProjectIcon::Monogram {
                    text: line(text)?,
                    color,
                }),
                None => Some(ProjectIcon::Lucide {
                    name: line(name)?,
                    color,
                }),
            }
        }
        Icon::Variant1(emoji) => Some(ProjectIcon::Emoji {
            emoji: line(&emoji.emoji)?,
        }),
        Icon::Variant2(monogram) => Some(ProjectIcon::Monogram {
            text: line(&monogram.text)?,
            color: icon_color(monogram.color)?,
        }),
        Icon::Variant3 { .. } => None,
    }
}

/// `assets.createUrl`'s relative URL, read: its last segment is T3's
/// missing marker, or `v<hash>-<file name>` URL-encoded; the URL is joined
/// to T3's own origin.
fn icon_url(origin: Option<&str>, relative: &str) -> Result<ProjectIconUrl, T3Error> {
    let invalid = |reason: &str| T3Error::Invalid {
        what: "an icon URL",
        reason: reason.to_owned(),
    };
    let path = relative.split(['?', '#']).next().unwrap_or_default();
    let last = path.rsplit('/').next().unwrap_or_default();
    if last == NO_ICON_MARKER {
        return Ok(ProjectIconUrl::None);
    }
    if !path.starts_with('/') {
        return Err(invalid("not a path on T3's origin"));
    }
    let name = percent_decoded(last).ok_or_else(|| invalid("its file name is not URL-encoded"))?;
    let (hash, file_name) = name
        .strip_prefix(ICON_VERSION_PREFIX)
        .and_then(|rest| rest.split_once('-'))
        .ok_or_else(|| invalid("its file name is not v<hash>-<name>"))?;
    let hash = IconHash::try_from(hash).map_err(|err| invalid(&err.to_string()))?;
    let origin = origin.ok_or_else(|| invalid("T3's address has no web origin"))?;
    Ok(ProjectIconUrl::Image {
        url: format!("{origin}{relative}"),
        hash,
        file_name: file_name.to_owned(),
    })
}

/// `text` with its `%XX` escapes decoded, as `encodeURIComponent` wrote
/// them; `None` when one is not an escape or the bytes are not UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let pair = [rest.next()?, rest.next()?];
            let hex = std::str::from_utf8(&pair).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

/// T3's icon colour in the schema's vocabulary, which holds T3's 18 values.
fn icon_color(color: wire::ProjectIconColor) -> Option<ProjectIconColor> {
    color.to_string().parse().ok()
}

/// A shell status in the schema's words. `rolled_back` ends idle.
fn run_status(status: &wire::OrchestrationV2ShellThreadStatus) -> ThreadRun {
    use wire::OrchestrationV2RunStatus as Run;
    match status {
        wire::OrchestrationV2ShellThreadStatus::ShellThreadStatusVariant0(_) => ThreadRun::Idle,
        wire::OrchestrationV2ShellThreadStatus::RunStatus(run) => match run {
            Run::Preparing => ThreadRun::Preparing,
            Run::Queued => ThreadRun::Queued,
            Run::Starting => ThreadRun::Starting,
            Run::Running => ThreadRun::Running,
            Run::Waiting => ThreadRun::Waiting,
            Run::Completed => ThreadRun::Completed,
            Run::Interrupted => ThreadRun::Interrupted,
            Run::Failed => ThreadRun::Failed,
            Run::Cancelled => ThreadRun::Cancelled,
            Run::RolledBack => ThreadRun::Idle,
        },
    }
}

/// Why a thread failed (ticket 24's finding): `lastErrorCode`
/// `api_error_<status>` or a usage limit is an API error; an unknown or
/// missing class is unreadable; any other cause is another failure.
fn failure_cause(
    class: Option<wire::OrchestrationV2ProviderFailureClass>,
    code: Option<&str>,
) -> FailureCause {
    use wire::OrchestrationV2ProviderFailureClass as Class;
    if code.is_some_and(|code| code.starts_with("api_error_"))
        || matches!(class, Some(Class::UsageLimit))
    {
        return FailureCause::ApiError;
    }
    match class {
        None | Some(Class::Unknown) => FailureCause::Unreadable,
        Some(_) => FailureCause::Other,
    }
}

/// A background task's step kind; a subagent is not a step.
fn step_kind(
    task: &wire::OrchestrationV2ThreadShellPendingBackgroundTasksItem,
) -> Option<StepKind> {
    use wire::OrchestrationV2ThreadShellPendingBackgroundTasksItem as Task;
    match task {
        Task::Variant1 { .. } => Some(StepKind::Command),
        Task::Variant2 { .. } => Some(StepKind::Monitor),
        Task::Variant3 { .. } => Some(StepKind::BackgroundTask),
        Task::Variant0 { .. } | Task::Variant4 { .. } => None,
    }
}

/// Whether the run waits on this background task.
fn task_awaited(task: &wire::OrchestrationV2ThreadShellPendingBackgroundTasksItem) -> bool {
    use wire::OrchestrationV2ThreadShellPendingBackgroundTasksItem as Task;
    let awaited = match task {
        Task::Variant0 { awaited, .. }
        | Task::Variant1 { awaited, .. }
        | Task::Variant2 { awaited, .. }
        | Task::Variant3 { awaited, .. }
        | Task::Variant4 { awaited, .. } => awaited,
    };
    awaited.unwrap_or(false)
}

/// The reply word a message opens with (ADR 0033).
fn reply_word(text: &str) -> Option<ReplyWord> {
    let first = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|word| !word.is_empty())?;
    match first {
        "READY" => Some(ReplyWord::Ready),
        "BLOCKED" => Some(ReplyWord::Blocked),
        "QUESTION" => Some(ReplyWord::Question),
        _ => None,
    }
}

/// The provider instance and model a model selection names.
fn selection(
    selection: &wire::OrchestrationProjectShellDefaultModelSelection,
    fallback_instance: &str,
) -> (Option<InstanceId>, Option<ModelId>) {
    let instance = selection
        .instance_id
        .as_ref()
        .and_then(Value::as_str)
        .unwrap_or(fallback_instance);
    (
        InstanceId::try_from(instance.to_owned()).ok(),
        selection
            .model
            .as_str()
            .and_then(|model| ModelId::try_from(model.to_owned()).ok()),
    )
}

/// The provider an instance's name says (`claude-<pool>`, `codex-<pool>`).
fn agent(instance: Option<&InstanceId>, model: Option<&ModelId>) -> Option<AgentModel> {
    let provider = match instance?.as_str().split(['-', '_', '.']).next()? {
        "claude" => Provider::Anthropic,
        "codex" => Provider::Openai,
        _ => return None,
    };
    Some(AgentModel {
        provider,
        model: model?.clone(),
    })
}

// ---------------------------------------------------------------------------
// The server config: the Machine kind and the scratch root

/// What the daemon reads of T3's `ServerConfig` (the module's doc).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// The Machine kind of T3's machine, as T3 resolves it.
    pub machine_kind: MachineKind,
    /// T3's scratch root, resolved; `None` when T3 names none.
    pub scratch_root: Option<AbsPath>,
}

/// Whether `project` is T3's scratch "No project" Project: its workspace
/// root resolves to T3's scratch root `scratch_root` (T3's own rule; both
/// are resolved). None is with no scratch root.
pub fn is_scratch(scratch_root: Option<&AbsPath>, project: &Project) -> bool {
    scratch_root == Some(&project.workspace_root)
}

/// The open `subscribeServerConfig` stream, read for the Machine kind and
/// the scratch root alone. Dropping it interrupts the stream.
#[derive(Debug)]
pub struct ServerConfigSubscription {
    id: String,
    commands: mpsc::UnboundedSender<Command>,
    items: mpsc::UnboundedReceiver<Value>,
    /// The machine T3 detected for its platform, from the snapshot.
    machine: Option<MachineKind>,
    /// The Icon set in T3's Settings.
    icon: Option<MachineKind>,
    /// T3's scratch root, from the snapshot.
    scratch_root: Option<AbsPath>,
}

impl ServerConfigSubscription {
    /// The config as T3 resolves it after a snapshot or its next Settings
    /// change, or `None` once the stream or the socket has ended.
    pub async fn next(&mut self) -> Option<ServerConfig> {
        loop {
            let item = self.items.recv().await?;
            match item.get("type").and_then(Value::as_str) {
                Some("snapshot") => {
                    let config = &item["config"];
                    self.machine = machine_kind(&config["environment"]["platform"]["machine"]);
                    self.icon = machine_kind(&config["settings"]["environmentIcon"]);
                    self.scratch_root = config["scratchWorkspaceRoot"].as_str().and_then(resolved);
                }
                Some("settingsUpdated") => {
                    self.icon = machine_kind(&item["payload"]["settings"]["environmentIcon"]);
                }
                _ => continue,
            }
            return Some(ServerConfig {
                machine_kind: self.icon.or(self.machine).unwrap_or(MachineKind::Server),
                scratch_root: self.scratch_root.clone(),
            });
        }
    }
}

/// An absolute path resolved as Node's `path.resolve` resolves one: `.`
/// and empty segments dropped, `..` taking the one before, no trailing
/// `/`. `None` for a relative path, or one the schema refuses.
fn resolved(path: &str) -> Option<AbsPath> {
    let rest = path.strip_prefix('/')?;
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    AbsPath::try_from(format!("/{}", parts.join("/")).as_str()).ok()
}

impl Drop for ServerConfigSubscription {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Interrupt {
            id: self.id.clone(),
        });
    }
}

/// A Machine kind on T3's wire, decoded with the generated enum; none for
/// one it does not hold, or no value.
fn machine_kind(value: &Value) -> Option<MachineKind> {
    let kind: wire::EnvironmentMachineKind = serde_json::from_value(value.clone()).ok()?;
    kind.to_string().parse().ok()
}

// ---------------------------------------------------------------------------
// A thread subscription and a thread read

/// One thing a thread subscription heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadChange {
    /// The thread's whole state, first.
    Snapshot,
    /// An event: its kind (`thread.archived`, …).
    Event {
        /// T3's event type.
        kind: Line,
    },
    /// Anything else the stream carries (text deltas, markers).
    Other,
}

/// An open thread subscription. Dropping it interrupts the stream.
#[derive(Debug)]
pub struct ThreadSubscription {
    id: String,
    commands: mpsc::UnboundedSender<Command>,
    items: mpsc::UnboundedReceiver<Value>,
}

impl ThreadSubscription {
    /// The next thing the stream carried, or `None` once it ended.
    pub async fn next(&mut self) -> Option<ThreadChange> {
        let item = self.items.recv().await?;
        let change =
            match serde_json::from_value::<wire::OrchestrationV2ThreadStreamItem>(item.clone()) {
                Err(_) => ThreadChange::Other,
                Ok(_) => match item["kind"].as_str() {
                    Some("snapshot") => ThreadChange::Snapshot,
                    Some("event") => item["event"]["type"]
                        .as_str()
                        .and_then(|kind| Line::try_from(kind).ok())
                        .map_or(ThreadChange::Other, |kind| ThreadChange::Event { kind }),
                    _ => ThreadChange::Other,
                },
            };
        Some(change)
    }
}

impl Drop for ThreadSubscription {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Interrupt {
            id: self.id.clone(),
        });
    }
}

/// A thread projection in the schema's words.
fn read(projection: &wire::OrchestrationV2ThreadProjection) -> Result<ThreadRead, T3Error> {
    let thread = &projection.thread;
    let (instance, model) = selection(&thread.model_selection, &thread.provider_instance_id);
    let run = projection.runs.last().map_or(ThreadRun::Idle, |run| {
        run_status(&wire::OrchestrationV2ShellThreadStatus::RunStatus(
            run.status,
        ))
    });
    let messages = projection
        .messages
        .iter()
        .map(|message| ThreadMessage {
            author: match message.role {
                wire::OrchestrationV2ConversationMessageRole::User => MessageAuthor::User,
                wire::OrchestrationV2ConversationMessageRole::Assistant => MessageAuthor::Assistant,
                wire::OrchestrationV2ConversationMessageRole::System => MessageAuthor::System,
            },
            text: message.text.clone(),
            sender_thread: message
                .sender_thread_id
                .as_deref()
                .and_then(|sender| thread_id(sender).ok()),
            created_by: Line::try_from(message.created_by.to_string()).ok(),
            at: epoch_ms(&message.created_at).unwrap_or(EpochMs(0)),
        })
        .collect();
    let items = projection
        .turn_items
        .iter()
        .filter_map(|item| turn_item(&serde_json::to_value(item).ok()?))
        .collect();
    let children = projection
        .subagents
        .iter()
        .filter_map(|subagent| subagent.child_thread_id.as_deref())
        .filter_map(|child| thread_id(child).ok())
        .collect();
    Ok(ThreadRead {
        thread: thread_id(&thread.id)?,
        run,
        parent: thread
            .lineage
            .parent_thread_id
            .as_deref()
            .and_then(|parent| thread_id(parent).ok()),
        instance,
        model,
        runtime_mode: Line::try_from(thread.runtime_mode.to_string()).ok(),
        messages,
        items,
        children,
    })
}

/// One turn item, read from the generated type's own fields: its `type`, its
/// tool or title, its status and its output.
fn turn_item(item: &Value) -> Option<ThreadItem> {
    let text = |key: &str| item.get(key).and_then(Value::as_str);
    let kind = Line::try_from(text("type")?).ok()?;
    let name = ["toolName", "name", "title"]
        .into_iter()
        .find_map(text)
        .and_then(|name| Line::try_from(one_line(name)).ok());
    Some(ThreadItem {
        kind,
        name,
        status: text("status").and_then(|status| Line::try_from(status).ok()),
        output: ["output", "result", "text"]
            .into_iter()
            .find_map(text)
            .map(str::to_owned),
    })
}

// ---------------------------------------------------------------------------
// The connection

/// What the client keeps of one thread row of the shell. The wire row
/// itself is not kept: it is kilobytes a thread, and a shell holds hundreds
/// (RS-9, ticket 35).
#[derive(Debug)]
struct KeptThread {
    /// Its location is the archive.
    archived: bool,
    /// What the daemon reads of it ([`thread_state`]); `None` for an id the
    /// schema refuses.
    state: Option<ThreadState>,
}

impl KeptThread {
    /// What is kept of `row`, shown in the archive or among the active
    /// ones, by T3's id.
    fn of(row: wire::OrchestrationV2ThreadShell, archived: bool) -> (String, KeptThread) {
        let state = thread_state(&row, archived);
        (row.id, KeptThread { archived, state })
    }
}

/// A shell stream item: what the client keeps of it.
#[derive(Debug)]
enum ShellItem {
    /// The whole shell.
    Whole {
        projects: Vec<wire::OrchestrationProjectShell>,
        /// The active threads, then the archived ones.
        threads: Vec<(String, KeptThread)>,
    },
    /// A `snapshot` that enriches projects (the module's doc).
    Enriched(Vec<wire::OrchestrationProjectShell>),
    Synchronized,
    ThreadUpdated {
        id: String,
        thread: KeptThread,
    },
    ThreadRemoved {
        id: String,
        archived: bool,
    },
    ProjectUpdated(Box<wire::OrchestrationProjectShell>),
    ProjectRemoved(String),
    /// What the client reads nothing of. Patches come only with
    /// `acceptShellDeltas`, which it never asks for.
    Other,
}

/// A shell stream item as T3 sends it: the fields the client reads, of
/// every kind of [`wire::OrchestrationV2ShellStreamItemBase`]. That type
/// tells its kinds apart by a tag inside the item, so serde reads the whole
/// item into a tree of its own first; for a shell of megabytes that tree is
/// the hole ticket 56 closed. The rows and the locations stay the wire's
/// (RCH-2); this envelope and [`ShellSnapshot`]'s are read by hand, and a
/// field the client reads nothing of is not checked.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellRow {
    kind: String,
    snapshot: Option<ShellSnapshot>,
    /// [`ENRICHMENT_ROOTS`].
    #[serde(default, deserialize_with = "json_serde::deserialize_some")]
    resolved_repository_identity_roots: Option<Vec<String>>,
    /// Active or archive, the same two for every kind.
    location: Option<wire::OrchestrationV2ShellStreamItemBaseThreadUpdatedLocation>,
    thread: Option<wire::OrchestrationV2ThreadShell>,
    thread_id: Option<String>,
    project: Option<wire::OrchestrationProjectShell>,
    project_id: Option<String>,
}

/// A shell `snapshot`'s own fields, each thread row reduced as it is read.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellSnapshot {
    projects: Vec<wire::OrchestrationProjectShell>,
    #[serde(deserialize_with = "active_threads")]
    threads: Vec<(String, KeptThread)>,
    #[serde(deserialize_with = "archived_threads")]
    archived_threads: Vec<(String, KeptThread)>,
}

fn active_threads<'de, D>(rows: D) -> Result<Vec<(String, KeptThread)>, D::Error>
where
    D: Deserializer<'de>,
{
    rows.deserialize_seq(ThreadRows { archived: false })
}

fn archived_threads<'de, D>(rows: D) -> Result<Vec<(String, KeptThread)>, D::Error>
where
    D: Deserializer<'de>,
{
    rows.deserialize_seq(ThreadRows { archived: true })
}

/// Reads thread rows one at a time, keeping of each what [`KeptThread`]
/// holds before it reads the next.
struct ThreadRows {
    archived: bool,
}

impl<'de> Visitor<'de> for ThreadRows {
    type Value = Vec<(String, KeptThread)>;

    fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("a list of thread rows")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
        let mut kept = Vec::new();
        while let Some(row) = rows.next_element()? {
            kept.push(KeptThread::of(row, self.archived));
        }
        Ok(kept)
    }
}

impl ShellRow {
    /// What the client keeps of it; `None` for a kind it does not know, or
    /// one that lacks what its kind names.
    fn kept(self) -> Option<ShellItem> {
        use wire::OrchestrationV2ShellStreamItemBaseThreadUpdatedLocation as Location;
        let archived = self
            .location
            .map(|location| matches!(location, Location::Archive));
        Some(match self.kind.as_str() {
            "snapshot" => {
                let snapshot = self.snapshot?;
                if self.resolved_repository_identity_roots.is_some() {
                    return Some(ShellItem::Enriched(snapshot.projects));
                }
                let mut threads = snapshot.threads;
                threads.extend(snapshot.archived_threads);
                ShellItem::Whole {
                    projects: snapshot.projects,
                    threads,
                }
            }
            "synchronized" => ShellItem::Synchronized,
            "thread.updated" => {
                let (id, thread) = KeptThread::of(self.thread?, archived?);
                ShellItem::ThreadUpdated { id, thread }
            }
            "thread.removed" => ShellItem::ThreadRemoved {
                id: self.thread_id?,
                archived: archived?,
            },
            "project.updated" => ShellItem::ProjectUpdated(Box::new(self.project?)),
            "project.removed" => ShellItem::ProjectRemoved(self.project_id?),
            "thread.patched" | "snapshot-required" | "cursor" => ShellItem::Other,
            _ => return None,
        })
    }
}

/// A stream's subscriber.
#[derive(Debug)]
enum StreamSink {
    Shell(mpsc::UnboundedSender<ShellItem>),
    /// A stream its subscriber reads value by value: a thread's, the
    /// server config's.
    Values(mpsc::UnboundedSender<Value>),
}

/// What a client asks of its connection.
#[derive(Debug)]
enum Command {
    Call {
        method: &'static str,
        payload: Value,
        reply: Reply,
    },
    Open {
        method: &'static str,
        payload: Value,
        sink: StreamSink,
        opened: oneshot::Sender<String>,
    },
    Interrupt {
        id: String,
    },
}

/// What a frame says it is, read past the rest of it: nothing else is
/// allocated, whatever the frame's size.
#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "_tag")]
    tag: String,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
}

/// A chunk of the shell's stream.
#[derive(Deserialize)]
struct ShellChunk {
    values: Vec<ShellRow>,
}

/// A frame from T3 (Effect RPC's socket protocol).
#[derive(Deserialize)]
#[serde(tag = "_tag")]
enum Incoming {
    Chunk {
        #[serde(rename = "requestId")]
        request_id: String,
        values: Vec<Value>,
    },
    Exit {
        #[serde(rename = "requestId")]
        request_id: String,
        exit: Exit,
    },
    Ping,
    #[serde(other)]
    Other,
}

/// A request's end.
#[derive(Deserialize)]
#[serde(tag = "_tag")]
enum Exit {
    Success {
        #[serde(default)]
        value: Value,
    },
    Failure {
        #[serde(default)]
        cause: Value,
    },
}

type Socket = tokio_tungstenite::WebSocketStream<Pieces<BufReader<TcpStream>>>;

/// Opens the socket: the connection, then the WebSocket handshake over
/// [`Pieces`]. A `wss` address is refused, as this build has no TLS for it.
async fn handshake(request: Request) -> Result<Socket, tungstenite::Error> {
    let uri = request.uri();
    if uri.scheme_str() == Some("wss") {
        return Err(UrlError::TlsFeatureNotEnabled.into());
    }
    let host = uri.host().ok_or(UrlError::NoHostName)?;
    let address = format!("{host}:{}", uri.port_u16().unwrap_or(80));
    let stream = TcpStream::connect(address).await?;
    let stream = Pieces::new(BufReader::with_capacity(usize::from(PIECE), stream));
    let config = WebSocketConfig::default().read_buffer_size(usize::from(PIECE));
    let (socket, _) =
        tokio_tungstenite::client_async_with_config(request, stream, Some(config)).await?;
    Ok(socket)
}

/// The most payload one frame hands the WebSocket library.
const PIECE: u16 = 32 * 1024;

/// What ends the handshake's answer; WebSocket frames follow it.
const HANDSHAKE_END: &[u8] = b"\r\n\r\n";

/// The bytes of a WebSocket connection to T3, each unmasked frame of more
/// than [`PIECE`] bytes rewritten as a first frame and its continuations
/// (RFC 6455, 5.4), which the library joins again into the one message. The
/// library sizes its read buffer to the largest frame it was ever handed and
/// never shrinks it, so this keeps it small whatever T3 sends (ticket 56).
#[derive(Debug)]
struct Pieces<S> {
    inner: S,
    /// How many bytes of [`HANDSHAKE_END`] the last bytes read match.
    handshake: usize,
    /// The header of the frame being read, as far as it came.
    header: Vec<u8>,
    /// Header bytes the reader has not taken yet, last first.
    owed: Vec<u8>,
    /// What is left of the piece being handed over.
    piece: u64,
    /// What is left of its frame after that piece.
    rest: u64,
    /// The frame's own FIN bit, for its last piece.
    fin: u8,
}

/// A WebSocket frame's FIN bit, in its first byte.
const FIN: u8 = 0x80;

/// A WebSocket frame's MASK bit, in its second byte; the other seven are
/// its length, or how many bytes after them hold it.
const MASK: u8 = 0x80;

impl<S> Pieces<S> {
    fn new(inner: S) -> Pieces<S> {
        Pieces {
            inner,
            handshake: 0,
            header: Vec::new(),
            owed: Vec::new(),
            piece: 0,
            rest: 0,
            fin: 0,
        }
    }

    /// Takes the next byte of a frame's header; once it is whole, the first
    /// piece is owed.
    fn header_byte(&mut self, byte: u8) {
        self.header.push(byte);
        let [first, second, length @ ..] = self.header.as_slice() else {
            return;
        };
        let (masked, short) = (second & MASK != 0, second & !MASK);
        let wide = match short {
            126 => 2,
            127 => 8,
            _ => 0,
        };
        if length.len() < wide {
            return;
        }
        let payload = match wide {
            0 => u64::from(short),
            _ => length
                .iter()
                .fold(0, |sum, byte| (sum << 8) | u64::from(*byte)),
        };
        if masked || payload <= u64::from(PIECE) {
            // As it came. T3 masks nothing (RFC 6455, 5.1): a masked frame,
            // its key of 4 bytes before the payload, is the library's to
            // refuse.
            self.piece = payload.saturating_add(if masked { 4 } else { 0 });
            self.owed = std::mem::take(&mut self.header);
            self.owed.reverse();
            return;
        }
        self.fin = first & FIN;
        self.rest = payload;
        let opcode = first & !FIN;
        self.header.clear();
        self.next_piece(opcode);
    }

    /// Starts the next piece of the frame: its header is owed, `opcode` its
    /// first byte without the FIN bit (0 for a continuation).
    fn next_piece(&mut self, opcode: u8) {
        let size = u16::try_from(self.rest).map_or(PIECE, |rest| rest.min(PIECE));
        self.piece = u64::from(size);
        self.rest -= self.piece;
        let fin = if self.rest == 0 { self.fin } else { 0 };
        let [high, low] = size.to_be_bytes();
        self.owed = match size {
            0..=125 => vec![low, fin | opcode],
            _ => vec![low, high, 126, fin | opcode],
        };
    }
}

impl<S: AsyncBufRead + Unpin> AsyncRead for Pieces<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = out.filled().len();
        loop {
            if out.remaining() == 0 {
                return Poll::Ready(Ok(()));
            }
            if let Some(byte) = this.owed.pop() {
                out.put_slice(&[byte]);
                continue;
            }
            if this.piece == 0 && this.rest > 0 {
                this.next_piece(0);
                continue;
            }
            let available = match Pin::new(&mut this.inner).poll_fill_buf(cx) {
                // What was handed over already is a read of its own; after
                // an error, the next one ends the stream.
                Poll::Pending | Poll::Ready(Err(_)) if out.filled().len() > before => {
                    return Poll::Ready(Ok(()));
                }
                polled => ready!(polled)?,
            };
            let Some(&next) = available.first() else {
                return Poll::Ready(Ok(()));
            };
            let taken = if this.handshake < HANDSHAKE_END.len() {
                out.put_slice(&[next]);
                this.handshake = if HANDSHAKE_END[this.handshake] == next {
                    this.handshake + 1
                } else {
                    usize::from(next == HANDSHAKE_END[0])
                };
                1
            } else if this.piece > 0 {
                let most = usize::try_from(this.piece).unwrap_or(usize::MAX);
                let size = available.len().min(out.remaining()).min(most);
                out.put_slice(&available[..size]);
                this.piece -= size as u64;
                size
            } else {
                this.header_byte(next);
                1
            };
            Pin::new(&mut this.inner).consume(taken);
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Pieces<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// Where a request's answer goes.
type Reply = oneshot::Sender<Result<Value, T3Error>>;

/// The socket's one owner.
struct Connection {
    socket: Socket,
    next_id: u64,
    calls: HashMap<String, (&'static str, Reply)>,
    streams: HashMap<String, StreamSink>,
    projects: watch::Sender<Option<Projects>>,
    closed: Arc<AtomicBool>,
}

impl Connection {
    fn new(
        socket: Socket,
        projects: watch::Sender<Option<Projects>>,
        closed: Arc<AtomicBool>,
    ) -> Connection {
        Connection {
            socket,
            next_id: 1,
            calls: HashMap::new(),
            streams: HashMap::new(),
            projects,
            closed,
        }
    }

    /// Serves the socket until it drops, the client is gone, or T3 falls
    /// silent for two heartbeats. Then every request fails and every
    /// subscription ends (their senders drop here).
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        heartbeat.tick().await;
        let mut heard = Instant::now();
        loop {
            let going = tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.command(command).await,
                    None => false,
                },
                frame = self.socket.next() => match frame {
                    Some(Ok(Message::Text(text))) => {
                        heard = Instant::now();
                        self.frame(text).await
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => false,
                    Some(Ok(_)) => {
                        heard = Instant::now();
                        true
                    }
                },
                _ = heartbeat.tick() => {
                    heard.elapsed() < HEARTBEAT.saturating_mul(2)
                        && self.send(json!({ "_tag": "Ping" })).await
                }
            };
            if !going {
                break;
            }
        }
        self.closed.store(true, Ordering::SeqCst);
        let _ = self.socket.close(None).await;
        for (_, (_, reply)) in self.calls.drain() {
            let _ = reply.send(Err(T3Error::Closed));
        }
        self.streams.clear();
    }

    async fn command(&mut self, command: Command) -> bool {
        match command {
            Command::Call {
                method,
                payload,
                reply,
            } => {
                let id = self.mint_id();
                if !self.request(&id, method, payload).await {
                    let _ = reply.send(Err(T3Error::Closed));
                    return false;
                }
                self.calls.insert(id, (method, reply));
                true
            }
            Command::Open {
                method,
                payload,
                sink,
                opened,
            } => {
                let id = self.mint_id();
                self.streams.insert(id.clone(), sink);
                if !self.request(&id, method, payload).await {
                    return false;
                }
                let _ = opened.send(id);
                true
            }
            Command::Interrupt { id } => {
                if self.streams.remove(&id).is_none() {
                    return true;
                }
                self.send(json!({ "_tag": "Interrupt", "requestId": id, "interruptors": [] }))
                    .await
            }
        }
    }

    /// Reads one frame. Its text is freed before anything is awaited, and
    /// before the subscriber folds what it carried.
    async fn frame(&mut self, text: Utf8Bytes) -> bool {
        if let Some((request_id, items)) = self.shell_chunk(&text) {
            drop(text);
            self.shell_items(&request_id, items);
            return self
                .send(json!({ "_tag": "Ack", "requestId": request_id }))
                .await;
        }
        let frame = serde_json::from_str::<Incoming>(&text);
        drop(text);
        let Ok(frame) = frame else {
            tracing::debug!("t3: an unreadable frame was skipped");
            return true;
        };
        match frame {
            Incoming::Chunk { request_id, values } => {
                self.chunk(&request_id, values);
                self.send(json!({ "_tag": "Ack", "requestId": request_id }))
                    .await
            }
            Incoming::Exit { request_id, exit } => {
                if let Some((method, reply)) = self.calls.remove(&request_id) {
                    let _ = reply.send(match exit {
                        Exit::Success { value } => Ok(value),
                        Exit::Failure { cause } => Err(refused(method, &cause)),
                    });
                } else if self.streams.remove(&request_id).is_some()
                    && let Exit::Failure { cause } = exit
                {
                    tracing::warn!(error = %refused("a stream", &cause), "t3: a stream ended");
                }
                true
            }
            Incoming::Ping => self.send(json!({ "_tag": "Pong" })).await,
            Incoming::Other => true,
        }
    }

    /// A chunk of the shell's stream, read straight from its text, with its
    /// request; `None` for any other frame, and for a chunk with an item the
    /// client cannot read, which [`Connection::chunk`] reads item by item.
    fn shell_chunk(&self, text: &str) -> Option<(String, Vec<ShellItem>)> {
        let frame: Envelope = serde_json::from_str(text).ok()?;
        let id = frame.request_id.filter(|_| frame.tag == "Chunk")?;
        if !matches!(self.streams.get(&id), Some(StreamSink::Shell(_))) {
            return None;
        }
        let chunk: ShellChunk = serde_json::from_str(text).ok()?;
        let items: Option<Vec<_>> = chunk.values.into_iter().map(ShellRow::kept).collect();
        Some((id, items?))
    }

    /// Hands a stream's values to its subscriber. An unreadable shell
    /// snapshot ends the shell's stream: skipped, the marker after it would
    /// show T3 synchronized over threads the client never read.
    fn chunk(&mut self, id: &str, values: Vec<Value>) {
        match self.streams.get(id) {
            None => {}
            Some(StreamSink::Values(items)) => {
                for value in values {
                    let _ = items.send(value);
                }
            }
            Some(StreamSink::Shell(_)) => {
                for value in values {
                    let whole = value.get(ENRICHMENT_ROOTS).is_none()
                        && value.get("kind").and_then(Value::as_str) == Some("snapshot");
                    let item = serde_json::from_value::<ShellRow>(value)
                        .ok()
                        .and_then(ShellRow::kept);
                    match item {
                        Some(item) => self.shell_items(id, vec![item]),
                        None if whole => {
                            tracing::warn!("t3: an unreadable shell snapshot ended the shell");
                            self.streams.remove(id);
                            return;
                        }
                        None => tracing::warn!("t3: an unreadable shell item was skipped"),
                    }
                }
            }
        }
    }

    /// Hands the shell's items to its subscriber; its projects are kept here
    /// too, for `create_thread`.
    fn shell_items(&self, id: &str, items: Vec<ShellItem>) {
        let Some(StreamSink::Shell(subscriber)) = self.streams.get(id) else {
            return;
        };
        for item in items {
            track_projects(&self.projects, &item);
            let _ = subscriber.send(item);
        }
    }

    fn mint_id(&mut self) -> String {
        let id = self.next_id.to_string();
        self.next_id += 1;
        id
    }

    async fn request(&mut self, id: &str, method: &'static str, payload: Value) -> bool {
        self.send(json!({
            "_tag": "Request",
            "id": id,
            "tag": method,
            "payload": payload,
            "headers": [],
        }))
        .await
    }

    async fn send(&mut self, frame: Value) -> bool {
        self.socket
            .send(Message::text(frame.to_string()))
            .await
            .is_ok()
    }
}

/// Keeps the shell's projects whole, by id (RCH-10). Only the whole shell's
/// snapshot sets them all; until one came they stay unknown, and every
/// other item changes the projects it names and no other.
fn track_projects(projects: &watch::Sender<Option<Projects>>, item: &ShellItem) {
    let changed: &[wire::OrchestrationProjectShell] = match item {
        ShellItem::Whole {
            projects: whole, ..
        } => {
            let known = whole
                .iter()
                .map(|project| (project.id.clone(), project.clone()))
                .collect();
            projects.send_replace(Some(known));
            return;
        }
        ShellItem::Enriched(enriched) => enriched,
        ShellItem::ProjectUpdated(project) => std::slice::from_ref(project.as_ref()),
        ShellItem::ProjectRemoved(id) => {
            projects.send_if_modified(|known| {
                known
                    .as_mut()
                    .is_some_and(|known| known.remove(id).is_some())
            });
            return;
        }
        _ => return,
    };
    projects.send_if_modified(|known| {
        let Some(known) = known else {
            return false;
        };
        for project in changed {
            known.insert(project.id.clone(), project.clone());
        }
        !changed.is_empty()
    });
}

/// Whether T3 refused a `projects.mutate` with its mutation error.
fn mutation_refused(error: &T3Error) -> bool {
    matches!(error, T3Error::Refused { tag, .. }
        if *tag == wire::ProjectMutationErrorEncodedTag::ProjectMutationError.to_string())
}

/// T3's failure as one line: its first error's tag and message.
fn refused(method: &'static str, cause: &Value) -> T3Error {
    let first = cause.get(0).unwrap_or(cause);
    let error = first.get("error").unwrap_or(first);
    let tag = error
        .get("_tag")
        .or_else(|| first.get("_tag"))
        .and_then(Value::as_str)
        .unwrap_or("Failure");
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("no message");
    T3Error::Refused {
        method,
        tag: one_line(tag),
        message: one_line(message),
    }
}

/// A new id for a command, a message or a project.
fn mint() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// A model selection for `instance` and `model`.
fn model_selection(
    instance: &InstanceId,
    model: &ModelId,
) -> wire::OrchestrationProjectShellDefaultModelSelection {
    wire::OrchestrationProjectShellDefaultModelSelection {
        instance_id: Some(Value::String(instance.as_str().to_owned())),
        model: Value::String(model.as_str().to_owned()),
        options: None,
        provider: None,
    }
}

fn thread_id(text: &str) -> Result<ThreadId, T3Error> {
    ThreadId::try_from(text).map_err(|err| T3Error::Invalid {
        what: "a thread id",
        reason: err.to_string(),
    })
}

fn encode<T: serde::Serialize>(value: &T) -> Result<Value, T3Error> {
    serde_json::to_value(value).map_err(|_| T3Error::Unsendable { what: "request" })
}

fn decode<T: serde::de::DeserializeOwned>(value: Value, what: &'static str) -> Result<T, T3Error> {
    serde_json::from_value(value).map_err(|_| T3Error::Unreadable { what })
}
