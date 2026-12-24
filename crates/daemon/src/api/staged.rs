//! `staged`: replace a room's staged items, naming the revision replaced
//! (`crate::send::stage`).

use std::sync::Arc;

use agent_flow_schema::routes::{RouteParam, StagedWriteRequest};
use agent_flow_schema::vocab::{EffortId, RoomNumber};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `staged`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let room: RoomNumber = request.param(RouteParam::Room)?;
    let body: StagedWriteRequest = request.json()?;
    let staged = crate::send::stage(&daemon, effort, room, body).await?;
    Ok(json(&staged))
}
