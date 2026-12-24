//! `events`: the event stream: `ready`, then one `change` per topic that
//! changed, then heartbeats (API-6). The session has already spent the
//! ticket from `events-ticket`; the stream is `crate::events::stream`.

use std::sync::Arc;

use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request};

/// Answers `events`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    crate::events::stream(&daemon, &request.caller).await
}
