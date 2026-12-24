//! `display`: this device's Sidebar fold, collapsed Groups and Stages, and
//! folded Banners (`agent_flow_store::display`). The last edit wins; a
//! collapse of `null` returns the block to its default.

use std::sync::Arc;

use agent_flow_schema::routes::{DisplayRequest, OkResponse};
use agent_flow_store::display::write_display;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `display`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let choice: DisplayRequest = request.json()?;
    // A device route always carries its device (`session::authorise`).
    let Some(device) = request.caller.device.clone() else {
        return Err(Refusal::internal());
    };
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || write_display(&instance, &device, &choice))
        .await
        .map_err(|_| Refusal::internal())?
        .map_err(|err| Refusal::of_kind(err.kind(), err))?;
    Ok(json(&OkResponse { ok: true }))
}
