//! `send`: Send the room's staged items (`crate::send::send`).

use std::sync::Arc;

use agent_flow_schema::routes::{RouteParam, SendRequest};
use agent_flow_schema::vocab::{EffortId, RoomNumber};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `send`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let room: RoomNumber = request.param(RouteParam::Room)?;
    let body: SendRequest = request.json()?;
    let sent = crate::send::send(&daemon, effort, room, body).await?;
    Ok(json(&sent))
}
