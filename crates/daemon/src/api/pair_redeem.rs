//! `pair-redeem`: trade the code for this device's pairing (ADR 0034,
//! pairing step 3). The code is used up, and from then on the device signs
//! every request with the key it sent. Refused 403 `pairing-code` for a code
//! that is unknown, used or lapsed.

use std::sync::Arc;

use agent_flow_schema::routes::PairRedeemRequest;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `pair-redeem`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let body: PairRedeemRequest = request.json()?;
    let redeemed =
        crate::session::redeem(&daemon, &body.code, body.key, body.name, body.pushes).await?;
    Ok(json(&redeemed))
}
