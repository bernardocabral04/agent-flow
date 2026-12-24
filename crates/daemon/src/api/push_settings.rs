//! `push-settings`: this device's push subscription, opt-in and quiet hours
//! (ADR 0035; spec "Pushes"), kept by `agent_flow_store::push_settings`. A
//! subscription sent clears an expired one's mark. The answer is this
//! Environment's VAPID public key, which a page subscribes with: no
//! subscription, endpoint or private key is ever sent back (PSH-4).

use std::sync::Arc;

use agent_flow_schema::routes::{PushSettingsRequest, PushSettingsResponse};
use agent_flow_store::push_settings::write_push_settings;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `push-settings`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let settings: PushSettingsRequest = request.json()?;
    // A device route always carries its device (`session::authorise`).
    let Some(device) = request.caller.device.clone() else {
        return Err(Refusal::internal());
    };
    let (opt_in, subscribed, quiet) = (
        settings.opt_in,
        settings.subscription.is_some(),
        settings.quiet_hours.is_some(),
    );
    let instance = daemon.instance.clone();
    let written = {
        let device = device.clone();
        tokio::task::spawn_blocking(move || write_push_settings(&instance, &device, settings)).await
    };
    match written {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "push settings not written");
            return Err(Refusal::internal());
        }
        Err(_) => return Err(Refusal::internal()),
    }
    tracing::info!(opt_in, subscribed, quiet, "push settings set");
    let Some(vapid_public_key) = crate::push::public_key(&daemon) else {
        return Err(Refusal::internal());
    };
    Ok(json(&PushSettingsResponse { vapid_public_key }))
}
