//! The local socket the verbs ask (RS-7; spec "Crate: daemon"): the
//! Instance's `local_socket`, 0600. One JSON line per
//! [`SocketRequest`], answered by one JSON line, a [`SocketAnswer`]
//! (`schema::socket`), then the connection closes. Each connection is a
//! task of its own (RS-6).
//!
//! Each request goes to the module that answers it (ownership decision
//! O8): `ping` here, `facts` to [`crate::facts`], `check` and `operate` to
//! [`crate::operate`], `pair` and `pair revoke` to [`crate::session`].
//! Each arm answers `Result<SocketAnswer, Refusal>`; a refusal is written as
//! `SocketAnswer::Refused` with its line and its code's kind.
//!
//! On a test instance alone, `ping` also wakes the clock
//! ([`crate::deadlines::Deadlines::wake`]), so a test that moved the test
//! clock and pings gets its `pong` only after every deadline then due has
//! fired and its `fire` has finished. On a live instance a `ping` just
//! answers: its deadlines fire from their timers.

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;

use agent_flow_schema::error::Reason;
use agent_flow_schema::routes::ErrorCode;
use agent_flow_schema::socket::{SocketAnswer, SocketRequest};
use agent_flow_store::instance::Instance;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::api::Refusal;
use crate::{Daemon, DaemonError};

/// The longest request line read, in bytes.
pub const MAX_REQUEST_BYTES: u64 = 1024 * 1024;

/// How long a connection may take to send its request line.
pub const REQUEST_WAIT: Duration = Duration::from_secs(10);

/// The answer line written when an answer cannot be written as itself (a
/// refusal whose text is not a `Line`, say): a constant, so nothing panics.
const FALLBACK_ANSWER: &[u8] =
    br#"{"kind":"refused","error":"no reason given","refusal":"internal"}"#;

/// An arm's answer, or its refusal, as the one line written back.
fn answer_line(answer: Result<SocketAnswer, Refusal>) -> Vec<u8> {
    let answer = match answer {
        Ok(answer) => Some(answer),
        Err(refusal) => refusal.line().map(|error| SocketAnswer::Refused {
            error,
            refusal: refusal.kind(),
        }),
    };
    let mut bytes = answer
        .and_then(|answer| serde_json::to_vec(&answer).ok())
        .unwrap_or_else(|| FALLBACK_ANSWER.to_vec());
    bytes.push(b'\n');
    bytes
}

/// Refuses the start when a daemon already answers on the local socket:
/// checked first, before any port is taken.
pub fn refuse_if_answered(instance: &Instance) -> Result<(), DaemonError> {
    let path = instance.local_socket();
    if std::os::unix::net::UnixStream::connect(&path).is_ok() {
        return Err(DaemonError::Listen {
            what: "the local socket",
            address: path.display().to_string(),
            reason: Reason::from("another daemon answers on it"),
        });
    }
    Ok(())
}

/// Binds the local socket, last: a verb that reaches it finds the daemon
/// up. A socket file no daemon answers on is removed first.
pub fn bind(instance: &Instance) -> Result<UnixListener, DaemonError> {
    refuse_if_answered(instance)?;
    let path = instance.local_socket();
    let failed = |reason: String| DaemonError::Listen {
        what: "the local socket",
        address: path.display().to_string(),
        reason: Reason::from(reason),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| failed(err.to_string()))?;
    }
    if path.exists() {
        std::fs::remove_file(&path).map_err(|err| failed(err.to_string()))?;
    }
    let listener = UnixListener::bind(&path).map_err(|err| failed(err.to_string()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .map_err(|err| failed(err.to_string()))?;
    Ok(listener)
}

/// Removes the socket file, on a stop.
pub fn remove(instance: &Instance) {
    let _ = std::fs::remove_file(instance.local_socket());
}

/// Accepts connections until the listener fails.
pub async fn serve(daemon: Arc<Daemon>, listener: UnixListener) -> Result<(), DaemonError> {
    loop {
        let (stream, _) = listener.accept().await.map_err(|err| DaemonError::Serve {
            what: "the local socket",
            reason: Reason::from(err.to_string()),
        })?;
        crate::spawn_task(connection(Arc::clone(&daemon), stream));
    }
}

/// One connection: one request line, one answer line.
async fn connection(daemon: Arc<Daemon>, stream: UnixStream) {
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader.take(MAX_REQUEST_BYTES));
    let mut text = String::new();
    let read = tokio::time::timeout(REQUEST_WAIT, reader.read_line(&mut text)).await;
    let answer = match read {
        Ok(Ok(0)) | Err(_) => return,
        Ok(Err(err)) => Err(Refusal::new(
            ErrorCode::Invalid,
            format!("unreadable request: {err}"),
        )),
        Ok(Ok(_)) => match serde_json::from_str::<SocketRequest>(text.trim_end()) {
            Err(err) => Err(Refusal::new(
                ErrorCode::Invalid,
                format!("unreadable request: {}", Reason::from_serde(&err)),
            )),
            Ok(request) => {
                let op = op(&request);
                // Its own task: a panic answers `internal` (RS-6).
                match crate::spawn_task(answer(Arc::clone(&daemon), request)).await {
                    Ok(answer) => {
                        tracing::debug!(op, "socket answered");
                        answer
                    }
                    Err(_) => Err(Refusal::internal()),
                }
            }
        },
    };
    let _ = writer.write_all(&answer_line(answer)).await;
    let _ = writer.shutdown().await;
}

/// The request's op, for the log line.
fn op(request: &SocketRequest) -> &'static str {
    match request {
        SocketRequest::Ping => "ping",
        SocketRequest::Facts { .. } => "facts",
        SocketRequest::Check => "check",
        SocketRequest::Pair => "pair",
        SocketRequest::PairRevoke { .. } => "pair-revoke",
        SocketRequest::Operate { .. } => "operate",
    }
}

/// Each request to the module that answers it.
async fn answer(daemon: Arc<Daemon>, request: SocketRequest) -> Result<SocketAnswer, Refusal> {
    match request {
        SocketRequest::Ping => {
            // Only a test clock is woken: a live ping just answers (C4, RS-8).
            if daemon.instance.is_test() {
                daemon.deadlines.wake().await;
            }
            Ok(SocketAnswer::Pong {
                version: daemon.identity.version.clone(),
            })
        }
        SocketRequest::Facts { effort } => crate::facts::answer(&daemon, effort.as_ref()).await,
        SocketRequest::Check => crate::operate::check(&daemon).await,
        SocketRequest::Pair => crate::session::pair(&daemon).await,
        SocketRequest::PairRevoke { device } => crate::session::revoke(&daemon, &device).await,
        SocketRequest::Operate { request } => crate::operate::request(&daemon, request).await,
    }
}
