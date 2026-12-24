//! `events-ticket`: a short-lived ticket that opens the event stream, for
//! the device whose signed request asked (ADR 0034: an `EventSource` cannot
//! carry the proof's header). The ticket opens one `events` request within
//! `tickets::TICKET_LIFE`.

use std::sync::Arc;

use agent_flow_schema::routes::{EmptyRequest, RouteId, route};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};
use crate::tickets::{Scope, mint};

/// Answers `events-ticket`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let EmptyRequest {} = request.json()?;
    let events = Scope::new(RouteId::Events, route(RouteId::Events).path);
    Ok(json(&mint(&daemon, &request.caller, events)?))
}
