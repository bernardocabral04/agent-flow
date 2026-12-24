//! `agent-flow daemon`: the API, the event stream, the T3 reach's user, the
//! watchdog and pushes (spec "Crate: daemon"; ADR 0034). Its interface is
//! [`run`] plus the local socket the verbs ask ([`socket`]).
//!
//! - **One runtime** (RS-7): [`run`] builds the only one, tokio
//!   `current_thread`. A store write or watch blocks (its `flock` waits up to
//!   `store::journal_write::LOCK_WAIT`), so every caller runs it through
//!   [`tokio::task::spawn_blocking`], never inline.
//! - **A panic ends one task** (RS-6): each request, socket answer and
//!   subsystem runs as its own task. main's one panic hook prints the panic's
//!   one line; the request that panicked answers `internal`, and the daemon
//!   keeps serving.
//! - **Logs** (RS-11): only through `tracing`, one line per event on stderr,
//!   at the level in `AGENT_FLOW_LOG` (default `info`). No line holds a
//!   secret, a Card answer, a Pairing code, a device key, a URL's query or a
//!   Record body.
//! - **Subsystems.** Each module below has a frozen `start(&Base) ->
//!   Result<State, StartError>`, which builds its state before anything
//!   listens and may refuse the start, and a frozen `serve(Arc<Daemon>)`, its
//!   own long-running work, spawned once everything has started. A feature
//!   ticket fills its module and never edits this file. A subsystem reaches
//!   another through the [`Daemon`] its hooks take.
//!
//! The start order: the identity, the [`outbound::Outbound`] client and the
//! [`deadlines::Deadlines`] clock, then every subsystem in [`Daemon`]'s field
//! order, then the handlers of the stop signals, the API and Prototype
//! listeners, and last the local socket, so a verb that reaches the socket
//! finds the HTTP listeners up, and a signal that comes once anything can
//! reach the daemon stops it cleanly. It stops on
//! SIGTERM or SIGINT: the listeners close, every task is dropped (and with
//! it every in-flight program call, whose process group is killed, EXE-1),
//! the socket file is removed, and `run` returns.

pub mod api;
pub mod asks;
pub mod deadlines;
pub mod events;
pub mod facts;
pub mod gate;
pub mod operate;
pub mod outbound;
pub mod pr_watch;
pub mod presence;
pub mod programs;
pub mod prototype;
pub mod push;
pub mod reach;
pub mod ring;
pub mod send;
pub mod session;
pub mod socket;
pub mod t3_app;
pub mod tickets;
pub mod watchdog;

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use agent_flow_schema::error::Reason;
use agent_flow_schema::routes::Listener;
use agent_flow_schema::version::BUILD_VERSION;
use agent_flow_schema::vocab::{EnvironmentId, Line};
use agent_flow_store::instance::Instance;
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tracing_subscriber::EnvFilter;

use crate::deadlines::Deadlines;
use crate::outbound::Outbound;

/// The variable that sets the log level (RS-11), an `EnvFilter` directive.
pub const LOG_VAR: &str = "AGENT_FLOW_LOG";

/// The log level when [`LOG_VAR`] is unset or unreadable.
pub const DEFAULT_LOG: &str = "info";

/// How long a stop waits for blocking store calls before the runtime goes.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// The most threads `spawn_blocking` runs at once (store writes and
/// watches, RS-7): the daemon's budget (RS-9), not tokio's default 512.
pub const MAX_BLOCKING_THREADS: usize = 4;

/// Why the daemon did not start, or stopped on a fault: one line, which the
/// verb prints as `agent-flow daemon: <line>` and exits 1.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DaemonError {
    /// A subsystem refused the start (the Funnel check, say).
    #[error("{0}")]
    Start(#[from] StartError),
    /// The runtime could not be built.
    #[error("the runtime: {reason}")]
    Runtime {
        /// Why.
        reason: Reason,
    },
    /// A listener could not bind its port or socket.
    #[error("{what} {address}: {reason}")]
    Listen {
        /// `the API`, `the Prototype listener`, `the local socket`.
        what: &'static str,
        /// Its address or path.
        address: String,
        /// Why.
        reason: Reason,
    },
    /// A listener failed while serving.
    #[error("{what} stopped: {reason}")]
    Serve {
        /// Which listener.
        what: &'static str,
        /// Why.
        reason: Reason,
    },
}

/// A subsystem's refusal to start: `<subsystem>: <reason>`, one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{subsystem}: {reason}")]
pub struct StartError {
    /// The subsystem, as its module names it (`gate`, `reach`).
    pub subsystem: &'static str,
    /// Why, one line, quoting no secret.
    pub reason: Reason,
}

impl StartError {
    /// A refusal of `subsystem`, for `reason`.
    pub fn new(subsystem: &'static str, reason: impl Into<Reason>) -> StartError {
        StartError {
            subsystem,
            reason: reason.into(),
        }
    }
}

/// Who this daemon is: what `hello` and `pair-info` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The Release version, [`BUILD_VERSION`] (REL-4).
    pub version: Line,
    /// This Environment's id.
    pub environment: EnvironmentId,
    /// This machine's hostname.
    pub hostname: Line,
}

impl Identity {
    /// This machine's identity: its hostname, and T3's Environment id
    /// (`Instance::environment_id`, ADR 0031). Refuses the start without one.
    pub fn of_this_machine(instance: &Instance) -> Result<Identity, StartError> {
        let raw = gethostname::gethostname().to_string_lossy().into_owned();
        let hostname = Line::try_from(raw.trim())
            .map_err(|err| StartError::new("identity", format!("the hostname: {err}")))?;
        let environment = instance
            .environment_id()
            .map_err(|err| StartError::new("identity", err.to_string()))?;
        let version = Line::try_from(BUILD_VERSION)
            .map_err(|err| StartError::new("identity", format!("the version: {err}")))?;
        Ok(Identity {
            version,
            environment,
            hostname,
        })
    }
}

/// What every subsystem's `start` is given: what exists before any of them.
#[derive(Debug, Clone, Copy)]
pub struct Base<'a> {
    /// The Instance: every path, port, socket, origin and the test clock (RS-10).
    pub instance: &'a Instance,
    /// The one outbound HTTP client (PSH-3).
    pub outbound: &'a Outbound,
    /// The clock and its named deadlines (RS-8).
    pub deadlines: &'a Deadlines,
    /// Who this daemon is.
    pub identity: &'a Identity,
}

/// The running daemon: what every handler and hook is given. Fields start
/// in this order.
#[derive(Debug)]
pub struct Daemon {
    /// The Instance (RS-10).
    pub instance: Instance,
    /// The one outbound HTTP client (PSH-3).
    pub outbound: Outbound,
    /// The clock and its named deadlines (RS-8).
    pub deadlines: Deadlines,
    /// Who this daemon is.
    pub identity: Identity,
    /// The gate (ticket 42).
    pub gate: gate::Gate,
    /// Device sessions and Pairing codes (ticket 43).
    pub sessions: session::Sessions,
    /// Short-lived tickets (ticket 43).
    pub tickets: tickets::AccessTickets,
    /// The T3 reach (ticket 50).
    pub reach: reach::Reach,
    /// The T3 facts (tickets 51, 52, 65).
    pub facts: facts::Facts,
    /// The PR watch (ticket 61).
    pub pr_watch: pr_watch::PrWatch,
    /// The watchdog (tickets 62, 63, 64).
    pub watchdog: watchdog::Watchdog,
    /// The ring (ticket 62).
    pub ring: ring::Rings,
    /// Presence (ticket 58).
    pub presence: presence::Presence,
    /// Pushes (ticket 64).
    pub push: push::Pushes,
    /// The Send pipeline (ticket 55).
    pub sends: send::Sends,
    /// The ask pipeline (tickets 56, 57).
    pub asks: asks::Asks,
    /// Operate requests (ticket 65).
    pub operate: operate::Operate,
    /// The Prototype listener (ticket 60).
    pub prototypes: prototype::Prototypes,
    /// The event stream (ticket 44).
    pub events: events::Events,
    /// The look for the T3 Code desktop app (ticket 62).
    pub t3_app: t3_app::Look,
}

/// Runs the daemon until SIGTERM or SIGINT. Builds the only runtime (RS-7).
pub fn run(instance: Instance) -> Result<(), DaemonError> {
    init_logs();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(MAX_BLOCKING_THREADS)
        .build()
        .map_err(|err| DaemonError::Runtime {
            reason: Reason::from(err.to_string()),
        })?;
    let result = runtime.block_on(serve(instance));
    // Every task still running is dropped here, in-flight program calls with them.
    runtime.shutdown_timeout(SHUTDOWN_GRACE);
    // A failure is the verb's one line, not a log line too.
    if result.is_ok() {
        tracing::info!("daemon stopped");
    }
    result
}

/// One line per event on stderr, at [`LOG_VAR`]'s level (RS-11).
fn init_logs() {
    let filter = EnvFilter::try_from_env(LOG_VAR).unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_target(false)
        .without_time()
        .try_init();
}

/// Starts every subsystem, then the listeners, and serves until a signal.
async fn serve(instance: Instance) -> Result<(), DaemonError> {
    socket::refuse_if_answered(&instance)?;
    let identity = Identity::of_this_machine(&instance)?;
    let outbound = Outbound::new().map_err(|err| StartError::new("outbound", err.to_string()))?;
    let deadlines = Deadlines::new(&instance)?;
    let base = Base {
        instance: &instance,
        outbound: &outbound,
        deadlines: &deadlines,
        identity: &identity,
    };
    let gate = gate::start(&base).await?;
    let sessions = session::start(&base).await?;
    let tickets = tickets::start(&base).await?;
    let reach = reach::start(&base).await?;
    let facts = facts::start(&base).await?;
    let pr_watch = pr_watch::start(&base).await?;
    let watchdog = watchdog::start(&base).await?;
    let ring = ring::start(&base).await?;
    let presence = presence::start(&base).await?;
    let push = push::start(&base).await?;
    let sends = send::start(&base).await?;
    let asks = asks::start(&base).await?;
    let operate = operate::start(&base).await?;
    let prototypes = prototype::start(&base).await?;
    let events = events::start(&base).await?;
    let daemon = Arc::new(Daemon {
        instance,
        outbound,
        deadlines,
        identity,
        gate,
        sessions,
        tickets,
        reach,
        facts,
        pr_watch,
        watchdog,
        ring,
        presence,
        push,
        sends,
        asks,
        operate,
        prototypes,
        events,
        t3_app: t3_app::Look::default(),
    });
    daemon.deadlines.bind(&daemon);

    // Before any listener: a daemon that takes a connection stops cleanly.
    let stop = StopSignals::install()?;
    let api = listen(Listener::Api, daemon.instance.api_port()).await?;
    let prototype = listen(Listener::Prototype, daemon.instance.prototype_port()).await?;
    let local = socket::bind(&daemon.instance)?;

    spawn_task(deadlines::serve(Arc::clone(&daemon)));
    spawn_task(gate::serve(Arc::clone(&daemon)));
    spawn_task(session::serve(Arc::clone(&daemon)));
    spawn_task(tickets::serve(Arc::clone(&daemon)));
    spawn_task(reach::serve(Arc::clone(&daemon)));
    spawn_task(facts::serve(Arc::clone(&daemon)));
    spawn_task(pr_watch::serve(Arc::clone(&daemon)));
    spawn_task(watchdog::serve(Arc::clone(&daemon)));
    spawn_task(ring::serve(Arc::clone(&daemon)));
    spawn_task(presence::serve(Arc::clone(&daemon)));
    spawn_task(push::serve(Arc::clone(&daemon)));
    spawn_task(send::serve(Arc::clone(&daemon)));
    spawn_task(asks::serve(Arc::clone(&daemon)));
    spawn_task(operate::serve(Arc::clone(&daemon)));
    spawn_task(prototype::serve(Arc::clone(&daemon)));
    spawn_task(events::serve(Arc::clone(&daemon)));

    tracing::info!(
        version = %daemon.identity.version,
        environment = %daemon.identity.environment,
        api_port = daemon.instance.api_port(),
        prototype_port = daemon.instance.prototype_port(),
        "daemon started"
    );
    let result = tokio::select! {
        served = api::serve(Arc::clone(&daemon), api, Listener::Api) => served,
        served = api::serve(Arc::clone(&daemon), prototype, Listener::Prototype) => served,
        served = socket::serve(Arc::clone(&daemon), local) => served,
        () = stop.received() => Ok(()),
    };
    socket::remove(&daemon.instance);
    result
}

/// Runs `task` as its own task: a panic there ends only it, and its handle
/// answers `Err` (RS-6). main's panic hook has already printed the panic's
/// one line, so nothing logs it again.
pub fn spawn_task<F>(task: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(task)
}

/// Binds a listener's loopback TCP port.
async fn listen(which: Listener, port: u16) -> Result<TcpListener, DaemonError> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpListener::bind(address)
        .await
        .map_err(|err| DaemonError::Listen {
            what: api::listener_name(which),
            address: address.to_string(),
            reason: Reason::from(err.to_string()),
        })
}

/// The handlers of SIGTERM and SIGINT, installed: from then on neither
/// kills the process, and one that comes before [`StopSignals::received`]
/// is awaited is kept for it.
struct StopSignals {
    terminate: Signal,
    interrupt: Signal,
}

impl StopSignals {
    /// Installs both handlers.
    fn install() -> Result<StopSignals, DaemonError> {
        let failed = |err: std::io::Error| DaemonError::Serve {
            what: "the signal handler",
            reason: Reason::from(err.to_string()),
        };
        Ok(StopSignals {
            terminate: signal(SignalKind::terminate()).map_err(failed)?,
            interrupt: signal(SignalKind::interrupt()).map_err(failed)?,
        })
    }

    /// Waits for SIGTERM or SIGINT.
    async fn received(mut self) {
        let name = tokio::select! {
            _ = self.terminate.recv() => "SIGTERM",
            _ = self.interrupt.recv() => "SIGINT",
        };
        tracing::info!(signal = name, "daemon stopping");
    }
}
