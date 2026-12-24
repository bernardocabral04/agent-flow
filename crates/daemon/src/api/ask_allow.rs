//! `ask-allow`: a Consent ask's allowing option, which the page sends only
//! after the hold (`crate::asks::answer`). Any other answer, or an ask that
//! is no Consent ask, is refused (`consent`).

use std::sync::Arc;

use agent_flow_schema::logs::AskAnswer;
use agent_flow_schema::routes::{AskAllowRequest, RouteParam};
use agent_flow_store::ask_log::AnswerRoute;
use axum::response::Response;

use crate::Daemon;
use crate::api::{Refusal, Request, json};

/// Answers `ask-allow`.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort = request.param(RouteParam::Effort)?;
    let ask = crate::asks::ask_param(&request)?;
    let AskAllowRequest { option } = request.json()?;
    let answer = AskAnswer::Option { option };
    let logged = crate::asks::answer(
        &daemon,
        &request.caller,
        effort,
        ask,
        answer,
        AnswerRoute::Allow,
    )
    .await?;
    Ok(json(&logged))
}
