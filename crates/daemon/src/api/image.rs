//! `image`: an image of the effort (ADR 0012), on a ticket from `media-ticket`.

use std::sync::Arc;

use agent_flow_schema::routes::RouteParam;
use agent_flow_schema::vocab::EffortId;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request};

/// Answers `image`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let image: String = request.param(RouteParam::Image)?;
    crate::prototype::image(&daemon, effort, image).await
}
