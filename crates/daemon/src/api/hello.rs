//! `hello`: the protocol, the Release version, the Environment id, the
//! hostname, the Machine kind of its T3 (ADR 0050) and whether the asking
//! device opens T3 links in the desktop app (`t3_app`), which the page checks
//! once per Environment connection (GEN-4).

use std::sync::Arc;

use agent_flow_schema::protocol::PROTOCOL;
use agent_flow_schema::routes::Hello;
use axum::response::Response;

use crate::api::{Refusal, Request, json};
use crate::{Daemon, t3_app};

/// Answers `hello`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let identity = &daemon.identity;
    Ok(json(&Hello {
        protocol: PROTOCOL,
        version: identity.version.clone(),
        environment: identity.environment.clone(),
        hostname: identity.hostname.clone(),
        machine_kind: Some(daemon.reach.machine_kind()),
        t3_app: Some(t3_app::opens_here(&daemon, &request.parts.headers).await),
    }))
}
