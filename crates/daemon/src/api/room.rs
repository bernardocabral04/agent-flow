//! `room`: a room's Record, Sends, staged items and the "you are here" strip.

use std::sync::Arc;

use agent_flow_schema::routes::RouteParam;
use agent_flow_schema::vocab::{EffortId, RoomNumber};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json_compiled};

/// Answers `room`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let room: RoomNumber = request.param(RouteParam::Room)?;
    let view = crate::events::read_room(&daemon, &request.caller, &effort, &room).await?;
    json_compiled(view).await
}
