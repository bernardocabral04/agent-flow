//! The cli's adapters for the programs `cutover` runs (EXE-3): each wraps
//! one outside program through `exec::run_blocking`, and a command on the Mac
//! goes only through `ssh::remote` (EXE-4). Ticket 67 fills them; `bun` runs
//! the box's first Release.

pub mod bun;
pub mod gh;
pub mod git;
pub mod ssh;
pub mod systemctl;
pub mod tailscale;
