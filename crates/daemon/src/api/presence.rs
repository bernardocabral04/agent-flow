//! `presence`: the effort this page shows and whether it is visible
//! (`crate::presence`). The page renews it on every visibility change and
//! every 30 s while visible.

use std::sync::Arc;

use agent_flow_schema::routes::{OkResponse, PresenceRequest};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `presence`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let page: PresenceRequest = request.json()?;
    // A device route always carries its device (`session::authorise`).
    let Some(device) = request.caller.device.clone() else {
        return Err(Refusal::internal());
    };
    crate::presence::renew(&daemon, device, page);
    Ok(json(&OkResponse { ok: true }))
}
