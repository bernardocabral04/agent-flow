//! `effort`: the effort model, live or at `?at=<epoch ms>`. A live read is
//! the effort's open (`crate::events::open_effort`).

use std::sync::Arc;

use agent_flow_schema::routes::{EffortQuery, RouteParam};
use agent_flow_schema::vocab::EffortId;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json_compiled};

/// Answers `effort`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let EffortQuery { at } = request.query()?;
    let model = crate::events::open_effort(&daemon, &request.caller, &effort, at).await?;
    json_compiled(model).await
}
