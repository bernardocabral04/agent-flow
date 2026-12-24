//! `home`: this Environment's efforts in home's order and the Settled shelf.

use std::sync::Arc;

use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json_compiled};

/// Answers `home`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    json_compiled(crate::events::read_home(&daemon, &request.caller).await?).await
}
