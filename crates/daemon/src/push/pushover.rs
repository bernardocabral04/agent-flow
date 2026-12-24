//! Emergency pushes by Pushover (PSH-2, PSH-4; ADR 0035): the effort, a
//! one-line reason and the link, never anything from a Card, at Pushover's
//! emergency priority (it rings through Do Not Disturb and repeats every
//! [`EMERGENCY_RETRY`] until acknowledged or [`EMERGENCY_EXPIRE`] passed),
//! with the keys read from `pushover.conf` at each push, sent through
//! `crate::outbound`.
//!
//! The endpoint is the `Instance`'s: Pushover's own on a live instance, a
//! test's fake, or none (nothing is sent). The keys go into the request body
//! and nowhere else: no line here names them, the endpoint or the payload
//! (PSH-4, RS-11).
//!
//! Ported from matt-board's `server/src/watch/push.ts`.

use std::time::Duration;

use agent_flow_store::instance::{Instance, PAGE_ORIGIN};
use agent_flow_store::push_keys::read_pushover_conf;
use serde::Serialize;

use super::{Push, PushOutcome, not_sent};
use crate::outbound::Outbound;

/// How often Pushover rings an Emergency push again until acknowledged.
pub const EMERGENCY_RETRY: Duration = Duration::from_secs(30);

/// How long Pushover keeps ringing an Emergency push.
pub const EMERGENCY_EXPIRE: Duration = Duration::from_secs(10 * 60);

/// Pushover's emergency priority.
const EMERGENCY_PRIORITY: u8 = 2;

/// What Pushover's message API takes. No `Debug`: it holds the keys.
#[derive(Serialize)]
struct Message<'a> {
    token: &'a str,
    user: &'a str,
    title: &'a str,
    message: &'a str,
    url: String,
    url_title: &'static str,
    priority: u8,
    retry: u64,
    expire: u64,
}

/// Sends `push` at emergency priority: sent, or not sent and why in one
/// line.
pub async fn send(out: &Outbound, instance: &Instance, push: &Push) -> PushOutcome {
    let Some(endpoint) = instance.pushover_endpoint() else {
        return not_sent("no Pushover endpoint is configured");
    };
    let keys = {
        let instance = instance.clone();
        match tokio::task::spawn_blocking(move || read_pushover_conf(&instance)).await {
            Ok(Ok(keys)) => keys,
            Ok(Err(err)) => return not_sent(&err.to_string()),
            Err(_) => return not_sent("pushover.conf cannot be read"),
        }
    };
    let message = Message {
        token: &keys.token,
        user: &keys.user,
        title: push.payload.title.as_str(),
        message: push.payload.body.as_str(),
        url: format!("{PAGE_ORIGIN}{}", push.payload.link.as_str()),
        url_title: "Open on the Board",
        priority: EMERGENCY_PRIORITY,
        retry: EMERGENCY_RETRY.as_secs(),
        expire: EMERGENCY_EXPIRE.as_secs(),
    };
    let answer = match out.post_json(endpoint, &message).await {
        Ok(answer) => answer,
        Err(err) => return not_sent(&format!("the Pushover endpoint did not answer ({err})")),
    };
    let accepted = serde_json::from_slice::<serde_json::Value>(&answer.body)
        .ok()
        .and_then(|body| body.get("status").and_then(serde_json::Value::as_u64))
        == Some(1);
    if answer.status.is_success() && accepted {
        PushOutcome::Sent
    } else {
        not_sent(&format!(
            "Pushover refused the push (HTTP {})",
            answer.status.as_u16()
        ))
    }
}
