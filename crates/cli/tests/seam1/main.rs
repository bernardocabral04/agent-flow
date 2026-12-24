//! Seam 1: the built `agent-flow` binary as a black box (RS-12; spec
//! "Testing Decisions"). One test target, one module per area. Each area runs
//! the binary against a fixture instance in a temp dir (`fixture.rs`), with
//! the daemon as a child process, T3 as `fake_t3.rs` and every outside program
//! as a fake on the fixture's PATH (EXE-6). It runs as `cargo nextest run -j 2`.
//!
//! The area list is complete: a later ticket fills its own area's file and
//! its own `support/` module, and never edits this file.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a test target: a failed step fails the test (RS-3)"
)]

// The fixture serves every area; an area with no tests yet leaves parts unused.
#[allow(
    dead_code,
    reason = "the fixture's API serves areas whose tests come later"
)]
mod fake_t3;
#[allow(
    dead_code,
    reason = "the fixture's API serves areas whose tests come later"
)]
mod fixture;
#[allow(
    dead_code,
    reason = "each support module serves areas whose tests come later"
)]
mod support;

mod agent_marks;
mod api;
mod asks;
mod attention;
mod budget;
mod check_start;
mod cutover;
mod daemon_start;
mod delivery;
mod docs;
mod documents;
mod drill;
mod drill_budget;
mod drill_e2e;
mod drill_ladder;
mod drill_lanes;
mod drill_records;
mod drill_replays;
mod drill_rows;
mod effort_graph;
mod eta;
mod events;
mod finished;
mod fixture_worlds;
mod gate;
mod harness;
mod images;
mod legacy;
mod live_watch;
mod liveness;
mod operate;
mod pairing;
mod pr_watch;
mod project_identity;
mod prototype_origin;
mod pushes;
mod replay_collapse;
mod resolution_accept;
mod revalidate;
mod room_types;
mod rooms;
mod secrets;
mod send;
mod show;
mod skeleton;
mod stage_base;
mod status_record;
mod t3_reach;
mod watch_model;
mod watchdog;
mod whoami;
