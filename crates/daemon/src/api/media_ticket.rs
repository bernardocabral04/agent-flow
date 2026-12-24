//! `media-ticket`: a short-lived ticket for one image or one Prototype, and
//! its URL, for the device whose signed request asked (an `<img>` or an
//! `<iframe>` cannot carry the proof's header). The ticket opens one
//! request to that image or that Prototype within `tickets::TICKET_LIFE`.

use std::sync::Arc;

use agent_flow_schema::routes::{MediaTicketRequest, RouteParam};
use agent_flow_schema::vocab::EffortId;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `media-ticket`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let MediaTicketRequest { media } = request.json()?;
    let minted = crate::prototype::mint(&daemon, &request.caller, &effort, &media)?;
    Ok(json(&minted))
}
