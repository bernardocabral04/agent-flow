//! `settle`: settle a Finished effort, putting it on the Settled shelf
//! (`agent_flow_store::settled`; refused `not-finished` otherwise). Settled
//! again, the first time stands.

use std::sync::Arc;

use agent_flow_schema::routes::{EmptyRequest, OkResponse, RouteParam};
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::vocab::EffortId;
use agent_flow_store::instance::Instance;
use agent_flow_store::settled::{self, SettledRefused};
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `settle`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    write(&daemon, &request, settled::settle).await
}

/// One settled-fact write for the route's effort (`settle`, `unsettle`,
/// `abandon`): the empty body, then `apply` on the blocking pool (RS-7)
/// over the reach's T3 facts now, its refusal with its own code.
pub(crate) async fn write(
    daemon: &Daemon,
    request: &Request,
    apply: fn(&Instance, &EffortId, Option<&T3Facts>) -> Result<(), SettledRefused>,
) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let EmptyRequest {} = request.json()?;
    let facts = crate::events::t3_facts(daemon);
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || apply(&instance, &effort, Some(&facts)))
        .await
        .map_err(|_| Refusal::internal())?
        .map_err(|err| Refusal::new(err.code(), err.to_string()))?;
    Ok(json(&OkResponse { ok: true }))
}
