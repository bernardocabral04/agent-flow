//! `document`: a Document as a safe Markdown tree, from the live file or a
//! copy (`agent_flow_store::documents::document_view`, on the blocking pool).

use std::sync::Arc;

use agent_flow_schema::model::{DocTicket, DocumentName};
use agent_flow_schema::routes::RouteParam;
use agent_flow_schema::vocab::EffortId;
use agent_flow_store::documents::document_view;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `document`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let ticket: DocTicket = request.param(RouteParam::Ticket)?;
    let document: DocumentName = request.param(RouteParam::Document)?;
    let instance = daemon.instance.clone();
    let view =
        tokio::task::spawn_blocking(move || document_view(&instance, &effort, &ticket, &document))
            .await
            .map_err(|_| Refusal::internal())?
            .map_err(|err| Refusal::of_kind(err.kind(), err))?;
    Ok(json(&view))
}
