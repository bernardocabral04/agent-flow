//! `agent-flow daemon`
//!
//! Runs the service in the foreground until SIGTERM or SIGINT: the API and
//! the event stream on the Instance's ports, the local socket the verbs ask,
//! the T3 reach, the watchdog and pushes (spec "Crate: daemon"; ADR 0034).
//! `agent_flow_daemon::run` is the only code that builds a runtime (RS-7)
//! and logs only through `tracing` (RS-11). It prints nothing on stdout. A
//! start it refuses, or a fault that stops it, is one line, exit 1; a stop
//! on a signal exits 0.
//!
//! On Linux it first runs itself again with glibc's malloc capped at one
//! arena and keeping no cache per thread ([`lean_malloc`], tickets 94
//! and 41, RS-9).

use crate::io::{Exit, Io};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "daemon";

/// It takes no argument: every path, socket and port comes from the Instance.
#[derive(Debug, clap::Args)]
pub struct Args {}

/// Runs the daemon until a signal stops it.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args {} = args;
    #[cfg(target_os = "linux")]
    lean_malloc(io);
    let fail = failer(io, "daemon");
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        // VRB-5: an instance refused is exit 2.
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    match agent_flow_daemon::run(instance) {
        Ok(()) => Exit::OK,
        Err(err) => fail.fail(err),
    }
}

/// The variable that caps glibc's malloc arenas (the memory case in
/// `tests/seam1/legacy.rs` names it too).
#[cfg(target_os = "linux")]
const ARENA_VAR: &str = "MALLOC_ARENA_MAX";

/// The daemon's cap: one arena.
#[cfg(target_os = "linux")]
const ARENA_MAX: &str = "1";

/// The variable of glibc's tunables, `name=value` joined by `:` (the budget
/// cases in `tests/seam1/budget.rs` name it too).
#[cfg(target_os = "linux")]
const TUNABLES_VAR: &str = "GLIBC_TUNABLES";

/// The tunable that sizes glibc's malloc cache of each thread.
#[cfg(target_os = "linux")]
const THREAD_CACHE: &str = "glibc.malloc.tcache_count";

/// The daemon's: no block cached.
#[cfg(target_os = "linux")]
const THREAD_CACHE_COUNT: &str = "0";

/// Runs this binary again, same pid, same arguments and environment, with
/// glibc's malloc capped at one arena and keeping no cache per thread,
/// unless both are already set. If the exec fails, prints one line and the
/// daemon runs in this process as it is.
///
/// Why one arena (ticket 94, RS-9): glibc gives each thread that allocates
/// under contention an arena of its own, and an arena keeps its high-water
/// after a free. Each blocking-pool thread that runs a compile (home, the
/// ETA, the watchdog's pass) kept about 3.2 MB, so the daemon grew by one
/// arena per thread until all `MAX_BLOCKING_THREADS` had one. Measured on
/// 2026-12-13, release, 62 Legacy efforts, the watchdog running, 12 rounds
/// of home and the ETA after a warm-up: 27964 to 33476 kB without the cap
/// (above RS-9's 30 MB), flat at 24.2 to 24.6 MB with it.
///
/// Why no thread cache (ticket 41, RS-9): glibc keeps the blocks a thread
/// freed, up to 16 of each of 64 sizes (some 550 kB a thread), for that
/// thread's next allocations, and `malloc_trim` never reaches them. After a
/// compile they lie all over the heap its peak used, each holding its page
/// and keeping its free neighbours apart: measured on 2026-12-18 over a
/// copy of the live Instance, release, a Board's reads inside the rest
/// window, 5 000 such blocks (2.5 MB) held 2 000 pages with nothing live on
/// them, and the daemon rested at 31.4 MB with the cache and 25.2 MB
/// without. The cost is the arena's lock on every allocation: the first
/// reads after a start took 6.3 s of CPU where they took 4.8 s, and a warm
/// read as long as before.
///
/// glibc reads both only when a process starts, and `mallopt` is unsafe
/// code with no parameter for the cache, so the daemon replaces its own
/// image through `exec::replace_self`. Tunables already in the environment
/// are kept ([`tunables_without_thread_cache`]).
#[cfg(target_os = "linux")]
fn lean_malloc(io: &mut Io) {
    let capped = io
        .env
        .get(ARENA_VAR)
        .is_some_and(|value| value == ARENA_MAX);
    let set = io.env.get(TUNABLES_VAR).map(String::as_str);
    let tunables = tunables_without_thread_cache(set);
    if capped && set == Some(tunables.as_str()) {
        return;
    }
    // Returns only when the exec failed.
    let Err(err) =
        agent_flow_exec::replace_self(&[(ARENA_VAR, ARENA_MAX), (TUNABLES_VAR, &tunables)]);
    io.err(&format!(
        "agent-flow daemon: running without {ARENA_VAR}={ARENA_MAX} and {TUNABLES_VAR}={tunables}: {err}"
    ));
}

/// glibc's tunables as `set` has them, with the thread cache switched off:
/// every other tunable in its place, any setting of the cache dropped, and
/// the daemon's at the end. What it returns for its own result is that
/// result, so a daemon it was set for is not replaced again.
#[cfg(target_os = "linux")]
fn tunables_without_thread_cache(set: Option<&str>) -> String {
    let ours = format!("{THREAD_CACHE}={THREAD_CACHE_COUNT}");
    set.unwrap_or_default()
        .split(':')
        .filter(|tunable| !tunable.is_empty())
        .filter(|tunable| {
            tunable.split_once('=').map_or(*tunable, |(name, _)| name) != THREAD_CACHE
        })
        .chain([ours.as_str()])
        .collect::<Vec<_>>()
        .join(":")
}
