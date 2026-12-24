//! `devices`: the devices paired with this Environment, oldest pairing
//! first, the one asking marked `current` (ADR 0034, pairing step 6). Each
//! device's pushes are as its push settings last said, else as it chose
//! when it paired; a device whose Web Push subscription expired (a 404 or
//! 410, PSH-6) reads `expired`, which the page shows as `pushes off:
//! subscription expired`, until it sends a new subscription.

use std::sync::Arc;

use agent_flow_store::push_settings::read_device_push_settings;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `devices`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let mut answer = crate::session::device_views(&daemon, &request.caller);
    let instance = daemon.instance.clone();
    let settings = tokio::task::spawn_blocking(move || read_device_push_settings(&instance))
        .await
        .unwrap_or_default();
    for view in &mut answer.devices {
        if let Some(entry) = settings.get(&view.device) {
            view.pushes = entry.pushes();
        }
    }
    Ok(json(&answer))
}
