//! `ask-answer`: answer one of main's asks on a tap, an option or
//! Bernardo's own words (`crate::asks::answer`). A Consent ask's allowing
//! option is refused here (`consent`): it goes through `ask-allow`.

use std::sync::Arc;

use agent_flow_schema::routes::{AskAnswerRequest, RouteParam};
use agent_flow_store::ask_log::AnswerRoute;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `ask-answer`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort = request.param(RouteParam::Effort)?;
    let ask = crate::asks::ask_param(&request)?;
    let AskAnswerRequest { answer } = request.json()?;
    let logged = crate::asks::answer(
        &daemon,
        &request.caller,
        effort,
        ask,
        answer,
        AnswerRoute::Tap,
    )
    .await?;
    Ok(json(&logged))
}
