//! The ring (ADR 0020, 0030; RCH-4): `RING · from the Board · created by
//! agent-flow · run the drill`, dispatched to main or an Orch through the T3
//! reach. It carries no facts and no instruction: its recipient runs the
//! drill and acts on what the drill prints. A ring is not a Send and not a
//! Record, and nobody replies to it.
//!
//! The watchdog decides when to ring (`crate::watchdog`): only when a drill
//! row starts asking its recipient for an action, never while the
//! recipient's thread is in a turn, and at most once per [`RING_SPACING`]
//! for each recipient of an effort. This module only dispatches: the text is
//! `dispatch_text`'s ([`Dispatch::Ring`]), which names its maker, and the
//! client only sends it. A ring quotes no Send and no answer, so there is
//! no text of the Send or ask log to check: what it depends on in the asks
//! (an open `pr` or `fyi` ask, or hard stops with nothing left for main to
//! serve, silence it) is read from the ask log and the Records in the same
//! pass that rings (RCH-4).
//!
//! **Logs** (RS-11): one line per ring, naming the effort and its recipient
//! (`main`, `orch:<name>`). A ring T3 does not take is the caller's to log,
//! once until one succeeds (`crate::watchdog`), with T3's failure, never
//! the text.

use std::sync::Arc;
use std::time::Duration;

use agent_flow_schema::vocab::{EffortId, ThreadId, Writer};
use agent_flow_t3::{Dispatch, T3Error, dispatch_text};

use crate::{Base, Daemon, StartError};

/// At most one ring per recipient of an effort in this long (spec "Named
/// defaults": the ring spacing).
pub const RING_SPACING: Duration = Duration::from_secs(5 * 60);

/// The ring holds no state of its own: what it rang, and when, is the
/// watchdog's kept state (`agent_flow_store::watch_state`).
#[derive(Debug, Default)]
pub struct Rings {}

/// Why a ring did not reach its recipient (RS-5): one line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RingError {
    /// The T3 reach does not answer now.
    #[error("the T3 reach does not answer")]
    NotAnswering,
    /// T3 refused the dispatch.
    #[error("{0}")]
    Refused(#[from] T3Error),
}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Rings, StartError> {
    let _ = base;
    Ok(Rings::default())
}

/// Its own long-running work: none. The watchdog rings through [`ring`].
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// Rings `recipient`'s `thread` in `effort`: one `dispatchCommand` of the
/// ring's text. `Ok` once T3 took it.
pub async fn ring(
    daemon: &Daemon,
    effort: &EffortId,
    recipient: &Writer,
    thread: &ThreadId,
) -> Result<(), RingError> {
    let Some(client) = daemon.reach.client() else {
        return Err(RingError::NotAnswering);
    };
    match client
        .dispatch(thread, &dispatch_text(Dispatch::Ring))
        .await
    {
        Ok(()) => {
            tracing::info!(effort = %effort, to = %recipient, "ring dispatched");
            Ok(())
        }
        Err(err) => Err(RingError::Refused(err)),
    }
}
