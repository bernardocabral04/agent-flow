//! The daemon's process adapters (EXE-3): one module per program, one typed
//! function per use, each with a named timeout, every call through
//! `agent_flow_exec::run`.

pub mod gh;
pub mod git;
pub mod tailscale;
