//! The ask pipeline (spec "The ask pipeline"; ADR 0028, 0030): an answer is
//! appended to the ask log, checked against it, and dispatched to main's
//! thread as `ANSWER …`; a Secret Card's value goes straight to its file.
//!
//! [`answer`] is the one function both answer routes call (`ask-answer` on
//! a tap, `ask-allow` after the hold; API-4):
//!
//! 1. the device that signed the request is named, as the log holds it;
//! 2. T3 must answer the reach, else nothing is logged (`unavailable`): an
//!    answer that cannot reach main at once is not taken;
//! 3. the answer is appended to the ask log (`store::ask_log::append_answer`,
//!    which checks it against main's Record and the log under the lock; the
//!    same answer sent again is the line already logged);
//! 4. it is read back from the log (`store::ask_log::logged_answer`), and
//!    only that line is dispatched, headed by `dispatch_text` (RCH-4), to
//!    main's thread as main's Record names it now. Nothing is staged across
//!    asks: each answer is dispatched alone, at once.
//!
//! A dispatch T3 refuses leaves the line logged, which main reads in `ask
//! pending`; the route answers `unavailable` saying so, and the page sends
//! the same answer again, which dispatches that line again. No log line
//! holds an answer's words (RS-11): a T3 refusal is named by its method and
//! tag, never its message.
//!
//! [`secret`] is the one function both Secret Card routes call (`secret`
//! for its first value, `secret-replace` for a new one; ADR 0030): with T3
//! answering, the value goes straight to its 0600 file and the ask log
//! records `stored` (`store::secrets::store`); then main is told only the
//! path, as an `ANSWER` read back from that line, which `ask pending`
//! confirms. The value reaches no log line, no response and no dispatch
//! (RS-11). A notice T3 refuses leaves the secret stored; Replace tells
//! main again.

use std::sync::Arc;

use agent_flow_schema::logs::AskAnswer;
use agent_flow_schema::routes::{
    AskAnswerResponse, ErrorCode, RouteParam, SecretResponse, SecretValue,
};
use agent_flow_schema::vocab::{AskNumber, EffortId, Line};
use agent_flow_store::ask_log::{AnswerRoute, AskLogRefused, append_answer, logged_answer};
use agent_flow_store::secrets::{Placing, SecretError, store};
use agent_flow_t3::{Dispatch, T3Error, dispatch_text};

use crate::api::{Refusal, Request};
use crate::session::Caller;
use crate::{Base, Daemon, StartError};

/// What the ask pipeline holds between answers: nothing, since the ask log
/// is the only record and nothing is staged.
#[derive(Debug, Default)]
pub struct Asks {}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Asks, StartError> {
    let _ = base;
    Ok(Asks::default())
}

/// Its own long-running work, spawned once every subsystem has started.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// Logs `caller`'s answer to main's ask `ask` in `effort`, which came by
/// `route`, and dispatches it to main's thread at once (see the module doc).
pub async fn answer(
    daemon: &Arc<Daemon>,
    caller: &Caller,
    effort: EffortId,
    ask: AskNumber,
    answer: AskAnswer,
    route: AnswerRoute,
) -> Result<AskAnswerResponse, Refusal> {
    let device = device_name(daemon, caller)?;
    let Some(client) = daemon.reach.client() else {
        return Err(Refusal::new(
            ErrorCode::Unavailable,
            "T3 does not answer, so main cannot have the answer now; nothing was logged",
        ));
    };
    let n = blocking(
        daemon,
        {
            let effort = effort.clone();
            move |instance| append_answer(instance, &effort, ask, answer, route, device)
        },
        refusal,
    )
    .await?;
    let logged = blocking(
        daemon,
        {
            let effort = effort.clone();
            move |instance| logged_answer(instance, &effort, n)
        },
        refusal,
    )
    .await?;
    let text = dispatch_text(Dispatch::Answer {
        ask: logged.ask,
        words: &logged.words,
    });
    if let Err(err) = client.dispatch(&logged.main, &text).await {
        let why = untold(&err);
        tracing::warn!(effort = %effort, ask = %ask, n = %n, error = %why, "ask answer not dispatched");
        return Err(Refusal::new(
            ErrorCode::Unavailable,
            format!(
                "the answer is ask log line {n}, but T3 did not take it ({why}); send it again"
            ),
        ));
    }
    tracing::info!(effort = %effort, ask = %ask, n = %n, "ask answer dispatched");
    Ok(AskAnswerResponse { n })
}

/// Stores `value` as main's Secret Card `ask` in `effort`, by `placing`,
/// and tells main its path at once (see the module doc).
pub async fn secret(
    daemon: &Arc<Daemon>,
    effort: EffortId,
    ask: AskNumber,
    value: SecretValue,
    placing: Placing,
) -> Result<SecretResponse, Refusal> {
    let Some(client) = daemon.reach.client() else {
        return Err(Refusal::new(
            ErrorCode::Unavailable,
            "T3 does not answer, so main cannot be told now; nothing was stored",
        ));
    };
    let stored = blocking(
        daemon,
        {
            let effort = effort.clone();
            move |instance| store(instance, &effort, ask, &value, placing)
        },
        secret_refusal,
    )
    .await?;
    let n = stored.logged.n;
    let words = format!(
        "stored at {}; take it with: agent-flow secret take {} --effort {effort} --to <destination>",
        stored.path, stored.logged.ask
    );
    let text = dispatch_text(Dispatch::Answer {
        ask: stored.logged.ask,
        words: &words,
    });
    if let Err(err) = client.dispatch(&stored.logged.main, &text).await {
        let why = untold(&err);
        tracing::warn!(effort = %effort, ask = %ask, n = %n, error = %why, "secret notice not dispatched");
        return Err(Refusal::new(
            ErrorCode::Unavailable,
            format!(
                "the secret is stored, as ask log line {n}, but T3 did not take main's notice ({why}); Replace it to tell main again"
            ),
        ));
    }
    tracing::info!(effort = %effort, ask = %ask, n = %n, "secret stored, main told");
    Ok(SecretResponse {
        at: stored.logged.at,
    })
}

/// The path's ask number, from 1; refused `invalid` when it is not one.
pub fn ask_param(request: &Request) -> Result<AskNumber, Refusal> {
    let number: u32 = request.param(RouteParam::Ask)?;
    AskNumber::try_from(number)
        .map_err(|err| Refusal::new(ErrorCode::Invalid, format!("the ask: {err}")))
}

/// A failed dispatch in one line that cannot quote the text dispatched: a
/// refusal by T3's method and tag alone, since its message is T3's own words.
fn untold(err: &T3Error) -> String {
    match err {
        T3Error::Refused { method, tag, .. } => format!("T3 refused {method}: {tag}"),
        other => other.to_string(),
    }
}

/// The name of the paired device that signed the request, as the ask log
/// records it.
fn device_name(daemon: &Daemon, caller: &Caller) -> Result<Line, Refusal> {
    let now = daemon.deadlines.now();
    caller
        .device
        .as_ref()
        .and_then(|device| {
            daemon
                .sessions
                .devices(now)
                .into_iter()
                .find(|paired| paired.device == *device)
        })
        .map(|paired| paired.name)
        .ok_or_else(|| Refusal::new(ErrorCode::Session, "the device is not paired"))
}

/// Runs a store call on the blocking pool (RS-7), its refusal as the API's
/// by `refused`.
async fn blocking<T: Send + 'static, E: Send + 'static>(
    daemon: &Daemon,
    call: impl FnOnce(&agent_flow_store::instance::Instance) -> Result<T, E> + Send + 'static,
    refused: fn(&E) -> Refusal,
) -> Result<T, Refusal> {
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || call(&instance))
        .await
        .map_err(|_| Refusal::internal())?
        .map_err(|err| refused(&err))
}

/// A secret's refusal as the route answers it: the ask log's own, or the
/// code of its kind.
fn secret_refusal(err: &SecretError) -> Refusal {
    match err {
        SecretError::Log(err) => refusal(err),
        other => Refusal::of_kind(other.kind(), other),
    }
}

/// An ask log refusal as the route answers it: the code of its kind, or a
/// finer code of that same kind.
fn refusal(err: &AskLogRefused) -> Refusal {
    let code = match err {
        AskLogRefused::Legacy { .. } => ErrorCode::Legacy,
        AskLogRefused::Closed { .. } | AskLogRefused::Answered { .. } => ErrorCode::AskClosed,
        AskLogRefused::Consent { .. } => ErrorCode::Consent,
        _ => return Refusal::of_kind(err.kind(), err),
    };
    Refusal::new(code, err.to_string())
}
