//! The schema: the Records, the model the page draws, the routes and every
//! vocabulary, shared by every other crate (spec "Crate: schema"; ADR 0038).
//! Its interface is types and pure functions: parse, validate, upgrade,
//! [`model::node_state_word`]. It does no IO (RS-16).

pub mod error;
pub mod journal;
pub mod logs;
pub mod model;
pub mod protocol;
pub mod push;
pub mod room_record;
pub mod routes;
pub mod socket;
pub mod status_record;
pub mod version;
pub mod vocab;
pub mod words;
