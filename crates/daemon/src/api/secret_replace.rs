//! `secret-replace`: store a new value for a Secret Card and tell main again
//! (`crate::asks::secret`). The value goes straight to its 0600 file; the
//! answer holds only when it was stored (ADR 0030, RS-11).

use std::sync::Arc;

use agent_flow_schema::routes::{RouteParam, SecretRequest};
use agent_flow_store::secrets::Placing;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `secret-replace`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort = request.param(RouteParam::Effort)?;
    let ask = crate::asks::ask_param(&request)?;
    let SecretRequest { value } = request.json()?;
    let stored = crate::asks::secret(&daemon, effort, ask, value, Placing::Replace).await?;
    Ok(json(&stored))
}
