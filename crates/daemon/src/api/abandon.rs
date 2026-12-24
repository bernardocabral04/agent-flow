//! `abandon`: Abandon a Main-down effort that is not Finished, and purge its
//! remaining secrets (`agent_flow_store::settled`; refused `main-live` while
//! main is not down, `read-only` on a Finished effort). It comes back when
//! a main registers again.

use std::sync::Arc;

use agent_flow_store::settled;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request};

/// Answers `abandon`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    crate::api::settle::write(&daemon, &request, settled::abandon).await
}
