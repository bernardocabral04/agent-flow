//! `revoke`: end a device's pairing with this Environment (ADR 0034,
//! pairing step 6). Refused 404 `not-found` for a device not paired.

use std::sync::Arc;

use agent_flow_schema::routes::{OkResponse, RevokeRequest};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `revoke`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let body: RevokeRequest = request.json()?;
    crate::session::end_pairing(&daemon, &body.device).await?;
    Ok(json(&OkResponse { ok: true }))
}
