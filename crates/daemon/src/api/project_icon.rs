//! `project-icon`: a Project's icon by its content hash, from the daemon's
//! project cache (ADR 0043), on the device session.

use std::sync::Arc;

use agent_flow_schema::routes::RouteParam;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request};

/// Answers `project-icon`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let project: String = request.param(RouteParam::Project)?;
    let hash: String = request.param(RouteParam::Hash)?;
    crate::prototype::project_icon(&daemon, project, hash).await
}
