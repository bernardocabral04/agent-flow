//! `pair-info`: the hostname, Environment id and version, without using the
//! code up (ADR 0034, pairing step 2). Refused 403 `pairing-code` for a code
//! that is unknown, used or lapsed.

use std::sync::Arc;

use agent_flow_schema::routes::PairInfoRequest;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `pair-info`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let body: PairInfoRequest = request.json()?;
    Ok(json(&crate::session::pair_info(&daemon, &body.code)?))
}
