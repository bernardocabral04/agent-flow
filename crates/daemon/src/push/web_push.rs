//! Normal pushes by Web Push (PSH-2, PSH-3): the payload encrypted by
//! `web-push-native` (aes128gcm, VAPID) with this Environment's key pair,
//! sent as the `http` request it builds through `crate::outbound`. A 404 or
//! 410 drops that subscription (PSH-6), and the device's line reads
//! `pushes off: subscription expired`.
//!
//! The endpoint is the `Instance`'s: the subscription's own on a live
//! instance, a test's fake, or none (nothing is sent). No line here names
//! the endpoint, a key or the payload (PSH-4, RS-11).

use std::time::Duration;

use agent_flow_store::instance::{Instance, PAGE_ORIGIN};
use agent_flow_store::push_keys::vapid_key;
use agent_flow_store::push_settings::expire_subscription;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use web_push_native::jwt_simple::algorithms::ES256KeyPair;
use web_push_native::{Auth, WebPushBuilder};

use super::{Push, PushOutcome, not_sent};
use crate::outbound::Outbound;

/// How long the push service keeps a push for a device it cannot reach.
pub const WEB_PUSH_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// The VAPID subject the push services may contact: the Board's origin.
pub const VAPID_SUBJECT: &str = PAGE_ORIGIN;

/// Sends `push` to its subscription: sent, or not sent and why in one line.
pub async fn send(out: &Outbound, instance: &Instance, push: &Push) -> PushOutcome {
    let Some(subscription) = &push.subscription else {
        return not_sent("the device has no subscription");
    };
    let Some(endpoint) = instance.web_push_endpoint(subscription.endpoint.as_str()) else {
        return not_sent("no Web Push endpoint is configured");
    };
    let request = {
        let key = {
            let instance = instance.clone();
            match tokio::task::spawn_blocking(move || vapid_key(&instance)).await {
                Ok(Ok(key)) => key,
                _ => return not_sent("the VAPID key cannot be read"),
            }
        };
        let Ok(key_pair) = ES256KeyPair::from_bytes(&key.to_bytes()) else {
            return not_sent("the VAPID key cannot be read");
        };
        let Some(ua_public) = URL_SAFE_NO_PAD
            .decode(subscription.keys.p256dh.as_str())
            .ok()
            .and_then(|bytes| web_push_native::p256::PublicKey::from_sec1_bytes(&bytes).ok())
        else {
            return not_sent("the subscription's key is not a P-256 point");
        };
        let Some(auth) = URL_SAFE_NO_PAD
            .decode(subscription.keys.auth.as_str())
            .ok()
            .and_then(|bytes| Auth::try_from(bytes.as_slice()).ok())
        else {
            return not_sent("the subscription's auth secret is not 16 bytes");
        };
        let Ok(uri) = endpoint.parse::<http::Uri>() else {
            return not_sent("the Web Push endpoint is not a URL");
        };
        let Ok(body) = serde_json::to_vec(&push.payload) else {
            return not_sent("the payload was not serialised");
        };
        let built = WebPushBuilder::new(uri, ua_public, auth)
            .with_valid_duration(WEB_PUSH_TTL)
            .with_vapid(&key_pair, VAPID_SUBJECT)
            .build(body);
        match built {
            Ok(request) => request,
            Err(_) => return not_sent("the payload was not encrypted"),
        }
    };
    let answer = match out.send(request).await {
        Ok(answer) => answer,
        Err(err) => return not_sent(&format!("the Web Push endpoint did not answer ({err})")),
    };
    let status = answer.status.as_u16();
    if answer.status.is_success() {
        return PushOutcome::Sent;
    }
    if matches!(status, 404 | 410) {
        let instance = instance.clone();
        let gone = subscription.endpoint.as_str().to_owned();
        let dropped =
            tokio::task::spawn_blocking(move || expire_subscription(&instance, &gone)).await;
        match dropped {
            Ok(Ok(devices)) => {
                tracing::info!(
                    devices = devices.len(),
                    "push subscription expired, dropped"
                );
            }
            Ok(Err(err)) => {
                tracing::warn!(error = %err, "an expired push subscription was not dropped");
            }
            Err(_) => tracing::warn!("an expired push subscription was not dropped"),
        }
        return not_sent(&format!("the subscription expired (HTTP {status})"));
    }
    not_sent(&format!("the Web Push endpoint refused it (HTTP {status})"))
}
