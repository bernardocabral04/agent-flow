//! The compiler: Records folded into one effort model, the drill, attention
//! and pushes, as pure functions with no IO (spec "Crate: compiler"; RS-16).
//! No module here reads a file, a socket, a process or a clock: store hands
//! every source in, and the caller passes the moment.
//!
//! - [`compile`]: `compile(sources, facts, at)`, the effort model (ADR 0002),
//!   and the room view; `compile_with_scratch` also takes the Projects
//!   known to be T3's scratch one (ticket 39), for a verb with the daemon
//!   down.
//! - [`fold_status`], [`fold_room`]: one Record folded (OP-6).
//! - [`ownership`]: ownership across Records, the write order, attach and
//!   detach, owned files and Stray paths.
//! - [`graph`]: nodes, edges, lanes, Groups and stages.
//! - [`project`]: the effort's Project, its Repo name, T3's derived
//!   monogram and the effort name.
//! - [`liveness`], [`attention`], [`banners`], [`drill`], [`eta`], [`home`],
//!   [`pushes`], [`snapshot`], [`staged`], [`markdown`]: each described in
//!   its module.

pub mod attention;
pub mod banners;
pub mod compile;
pub mod drill;
pub mod eta;
pub mod fold_room;
pub mod fold_status;
pub mod graph;
pub mod home;
pub mod liveness;
pub mod markdown;
pub mod ownership;
pub mod project;
pub mod pushes;
pub mod snapshot;
pub mod staged;
