//! `unsettle`: un-settle an effort, settled or abandoned, bringing it back
//! from the Settled shelf (`agent_flow_store::settled`).

use std::sync::Arc;

use agent_flow_store::settled;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request};

/// Answers `unsettle`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    crate::api::settle::write(&daemon, &request, settled::unsettle).await
}
