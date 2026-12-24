//! The T3 reach: the client of T3's WebSocket RPC (spec "Crate: t3"; ADR
//! 0030, 0034, 0040, 0043, 0050; RCH-10). Its interface is [`T3Client`]: connect,
//! the shell subscription (each thread with its project, and the shell's
//! projects kept whole), a thread subscription, `create_thread`,
//! `dispatch`, `read_thread`, archive, a Project's icon URL
//! (`project_icon`), and the Machine kind of T3's machine and T3's scratch
//! root, followed (`subscribe_server_config`). [`dispatch_text`] builds
//! every text the daemon dispatches (RCH-4). The token is issued and
//! renewed by [`auth`], kept at 0600, and never leaves the crate (RCH-5).
//!
//! It depends only on `schema` and `exec`, and only the daemon uses it
//! (RS-16). No other crate names a T3 method or a wire type: what crosses out
//! is the schema's vocabulary or this crate's own types. Its named defaults
//! (RS-8) are [`client::RECONNECT_FIRST`], [`client::RECONNECT_CAP`],
//! [`client::HEARTBEAT`], [`client::CONNECT_TIMEOUT`],
//! [`client::REQUEST_TIMEOUT`] and [`auth::ISSUE_TIMEOUT`]; the token renewal
//! is at half its life ([`auth::Token::renew_at`]).

pub mod auth;
pub mod client;
pub mod dispatch;
pub mod environment;
pub mod error;
// The wire types stay inside the crate, so no other crate can name one
// (RCH-10); most go unused because the client reads only what it needs.
#[allow(
    dead_code,
    clippy::enum_variant_names,
    reason = "generated wire types: the client uses only some, named as T3 names them"
)]
mod wire;

pub use client::{
    CreateThread, Project, ProjectIconUrl, ServerConfig, ServerConfigSubscription,
    ShellSubscription, ShellView, T3Client, ThreadChange, ThreadState, ThreadSubscription, backoff,
    is_scratch,
};
pub use dispatch::{Dispatch, DispatchText, dispatch_text};
pub use error::T3Error;
