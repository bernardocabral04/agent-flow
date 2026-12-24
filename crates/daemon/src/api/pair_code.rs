//! `pair-code`: a Pairing code link, for "Pair another device" (ADR 0034):
//! the page's `/environments/add` with the Instance config's `serve_url` and
//! the code after its `#`.

use std::sync::Arc;

use agent_flow_schema::routes::EmptyRequest;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `pair-code`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let EmptyRequest {} = request.json()?;
    Ok(json(&crate::session::pairing_link(&daemon)?))
}
