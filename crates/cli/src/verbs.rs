//! The verbs, one file each under `verbs/` (VRB-1; ownership decision O4:
//! this list is `verbs.rs`, never `verbs/mod.rs`, which C3 would read as a
//! verb). Each exports `Args`, `pub const EXAMPLE` and
//! `pub fn run(args: Args, io: &mut Io) -> Exit`.
//!
//! Below the list sit the value parsers the verbs' `Args` share: each turns
//! one argument into a schema type through the schema's own validation, so
//! no verb checks an argument by hand (VRB-4).

pub mod ask;
pub mod check;
pub mod cutover;
pub mod daemon;
pub mod docs;
pub mod drill;
pub mod eta;
pub mod harness;
pub mod open;
pub mod pair;
pub mod pushover;
pub mod room;
pub mod secret;
pub mod show;
pub mod start;
pub mod status;
pub mod whoami;

use std::str::FromStr;

use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::journal::AgentModel;
use agent_flow_schema::vocab::{AskLogNumber, AskNumber, DrillCode, ModelId, Provider};
use clap::builder::{PossibleValuesParser, TypedValueParser};
use strum::VariantArray;

/// A provider and a model given together (each flag `requires` the other), as one field.
pub fn agent_model(provider: Option<Provider>, model: Option<ModelId>) -> Option<AgentModel> {
    match (provider, model) {
        (Some(provider), Some(model)) => Some(AgentModel { provider, model }),
        _ => None,
    }
}

/// One value of a schema vocabulary, by its word; `--help` and the docs list
/// the words.
pub fn vocab<T>() -> impl TypedValueParser<Value = T>
where
    T: VariantArray + Copy + Into<&'static str> + FromStr + Clone + Send + Sync + 'static,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    let words = T::VARIANTS
        .iter()
        .map(|value| -> &'static str { (*value).into() });
    PossibleValuesParser::new(words).try_map(|word| word.parse::<T>())
}

/// A whole number, before its newtype's range.
fn whole<I: FromStr>(
    text: &str,
    what: &'static str,
    rule: &'static str,
) -> Result<I, InvalidValue> {
    text.parse()
        .map_err(|_| InvalidValue::shape(what, rule, text))
}

/// An ask's number, from 1.
pub fn ask_number(text: &str) -> Result<AskNumber, InvalidValue> {
    AskNumber::try_from(whole::<u32>(
        text,
        "an ask number",
        "a whole number from 1",
    )?)
}

/// An ask log line's number, from 1.
pub fn ask_log_number(text: &str) -> Result<AskLogNumber, InvalidValue> {
    AskLogNumber::try_from(whole::<u32>(
        text,
        "an ask log number",
        "a whole number from 1",
    )?)
}

/// A drill's result code: 0, 1 or 2.
pub fn drill_code(text: &str) -> Result<DrillCode, InvalidValue> {
    DrillCode::try_from(whole::<u8>(text, "a drill code", "0, 1 or 2")?)
}
