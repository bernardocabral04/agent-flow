//! The idle budget (ticket 68; RS-9, RS-8; ADR 0034; spec "Named defaults",
//! Idle budget): the daemon at rest over the fixture allocates at most 20 MB
//! (`RssAnon`) and uses under 1 % CPU over 10 s. Its `VmRSS` and its parts
//! are printed, never asserted: the binary's file-backed pages are shared
//! and reclaimable, and move with what code a read touched (ADR 0034's
//! amendment of 2026-12-18, after a Release read 33.3 MB of `VmRSS`, half of
//! it the binary's pages).
//!
//! The fixture is the one RS-9 names, at the live Instance's size (ticket
//! 35, after a Release measured 68.7 MB on the box where this test read
//! 24 MB):
//!
//! - 10 efforts, each the `lanes` world of `fixtures/worlds/`: a build with
//!   two lanes and a room, every thread shown idle on the fake T3.
//! - The fake T3's shell as a real one: [`SHELL_THREADS`] threads and
//!   [`SHELL_PROJECTS`] Projects in one whole snapshot, after
//!   `synthetic-projects`' five. Most Projects hold an image icon of a real
//!   icon's size, fetched and held in the project cache before the window,
//!   its bytes on disk, never in memory; T3 refuses a few, finds none for
//!   one, and fails one's GET ([`show_realistic_shell`]). The project cache
//!   is empty at the start: every start here is a first one.
//! - Legacy efforts of real weight, where the Cutover leaves them, as many
//!   as the live Instance holds ([`legacy_ids`], 63): the real matt-board
//!   journal of `fixtures/matt-board-journals/`, one copy of it whose main
//!   recorded every build ticket again [`GARDEN_REWRITES`] times with
//!   [`OWNS`] owned paths each (the live Instance's largest journal,
//!   8.3 MB, is three quarters `owns` lists), [`MORE_LEGACY`] lighter ones
//!   and [`LIGHT_LEGACY`] light ones ([`place_heavy_legacy`]). All but
//!   [`UNFINISHED`] of them finished, so every live effort's ETA learns
//!   from each, and each holds [`COPIES`] folders of the Mod era's document
//!   copies, which nothing reads ([`place_copies`]).
//!
//! The daemon runs on the test clock, past its start grace.
//!
//! At rest means every pass the fixture's T3 pushes and writes asked for
//! has run ([`at_rest_board`] says how it knows, never a timer). Nothing then asks the daemon for anything: no request, no subscriber, no
//! clock move, so what it does over the window is its own.
//!
//! A Release's rest window is not that quiet: Bernardo's Board reconnects
//! at once and reads `home`, which compiles every Legacy effort's Settled
//! row. The second case reads `home` inside the window and holds the
//! daemon to the same `RssAnon` at its end. Its CPU is printed, never
//! asserted: the first `home` after a start reads every Legacy journal, and
//! that one read is more than 1 % of the window.
//!
//! Nor does the Board read `home` alone (ticket 41, after a Release
//! measured 41.2 MB where the second case read 22 MB): it reads `hello`,
//! opens its stream and reads `home`, the effort it shows and that effort's
//! room at once.
//! The third case makes those reads inside the window, and holds the daemon
//! to the same `RssAnon` at its end, the stream still open.
//!
//! The fourth case is a Board under load (ticket 50): on 2026-12-21 the live
//! daemon ran at three cores and 88 MB while other efforts' lanes worked,
//! since each thread that moved compiled every held model and `home` again,
//! and an effort of 1 300 writes cost 0.8 s a compile. Beside the fixture
//! lies an effort of that weight ([`lay_loaded`]), a Board holds it (its
//! stream, `home`, the effort and a room, each read again on the topics that
//! touch it), and another effort's lane works for [`LOAD_WINDOW`]
//! ([`work_elsewhere`]). The daemon stays within [`LOAD_CPU_PERCENT`] and
//! [`LOAD_ANON_KB`], and answers `home` and the effort within [`LOAD_READ`].
//!
//! The budget is a value the check takes, so a test lowers it without the
//! daemon knowing: [`Budget::idle`] is RS-9's, and a lowered one lives only in
//! this test module.
//!
//! The 20 MB is a release figure (RS-9; the Release measures the release
//! build on the box). A debug build carries more (unoptimised code, debug
//! assertions): there the memory half is printed and not asserted, as in
//! `legacy.rs`'s memory case, and the CPU half is asserted in both builds.
//! The three cases that read inside the window read Records of a weight that
//! outlasts a request's wait in a debug build, so they run only in a release
//! build. Run the release
//! figure with `cargo nextest run --release -E 'test(/^budget::/)'`, as
//! the sweep's release-budget step does (RS-15).
#![cfg(target_os = "linux")] // /proc: the daemon's own counts

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::fake_t3::{Asset, Dir, PNG_ICON, Serve, project_row, whole_snapshot};
use crate::fixture::HttpAnswer;
use crate::fixture_worlds::{Board, GRACE, IDLE, TURN};
use crate::support::frames;

/// RS-9's limit on the memory the daemon allocates (`RssAnon`), in kB: a
/// release figure.
const RS9_ANON_KB: u64 = 20 * 1024;

/// RS-9's CPU limit over the window, in percent of one core.
const RS9_CPU_PERCENT: u64 = 1;

/// The window the CPU is measured over (RS-9).
const WINDOW: Duration = Duration::from_secs(10);

/// How many live efforts the fixture holds (RS-9).
const EFFORTS: usize = 10;

/// The fixture's Legacy effort: matt-board's journal folder.
const LEGACY: &str = "mod-int-2026-10-07";

/// The Legacy effort whose main recorded its build tickets again and again.
const GARDEN: &str = "garden-like-2026-10-07";

/// How many times `GARDEN`'s main recorded each build ticket again: with
/// the journal's 28 build headers, 1 624 header writes, as the live
/// Instance's largest journal holds 1 631.
const GARDEN_REWRITES: usize = 58;

/// How heavy a placed Legacy effort is beyond the fixture's journal.
#[derive(Debug, Clone, Copy)]
struct Weight {
    /// How many times its main recorded each build ticket's header again.
    rewrites: usize,
    /// How many build tickets it holds beyond the journal's
    /// ([`with_more_tickets`]).
    tickets: usize,
}

impl Weight {
    /// [`GARDEN`]'s: the live Instance's largest, of 204 tickets.
    const GARDEN: Weight = Weight {
        rewrites: GARDEN_REWRITES,
        tickets: 168,
    };
    /// A lighter one's.
    const MORE: Weight = Weight {
        rewrites: MORE_REWRITES,
        tickets: 60,
    };
    /// A light one's: the live Instance's median, of 53 tickets.
    const LIGHT: Weight = Weight {
        rewrites: LIGHT_REWRITES,
        tickets: 17,
    };
}

/// How many paths each of those headers owns: that journal's mean.
const OWNS: usize = 45;

/// How many lighter Legacy efforts join it, each recorded again
/// [`MORE_REWRITES`] times.
const MORE_LEGACY: usize = 6;

/// How many times each lighter one's main recorded its build tickets again.
const MORE_REWRITES: usize = 10;

/// How many light Legacy efforts join those, each recorded again
/// [`LIGHT_REWRITES`] times: with the fixture's own, the heavy one and the
/// lighter ones, the live Instance's 63.
const LIGHT_LEGACY: usize = 55;

/// How many times each light one's main recorded its build tickets again.
const LIGHT_REWRITES: usize = 4;

/// How many of the light ones never finished: the live Instance's 18 of 63.
const UNFINISHED: usize = 18;

/// How many folders of document copies each Legacy effort holds: with its
/// Records' folders, the live Instance's 1 669 folders over 63 efforts.
const COPIES: usize = 18;

/// How many of the live efforts are of a real weight, as four of the live
/// Instance's eight were when the Release measured it ([`lay_real_weight`]):
/// 235 writes to main's Record, a third of their bytes `documents` lists
/// and a third ticket headers, and 14 rooms of 140 writes, 330 kB of Cards.
/// The rest are the `lanes` world alone.
const HEAVY_EFFORTS: usize = 4;

/// The live effort the Board shows in the third case, a heavy one, and its
/// room.
const SHOWN: &str = "budget-01-2026-12-13";
const SHOWN_ROOM: &str = "04";

/// How many `documents` writes a heavy effort's main made, and how many
/// paths each lists.
const HEAVY_DOCUMENTS: usize = 17;
const HEAVY_DOCUMENT_PATHS: usize = 40;

/// How many build tickets a heavy effort holds beyond the world's, and how
/// many paths each owns.
const HEAVY_TICKETS: usize = 80;
const HEAVY_TICKET_OWNS: usize = 12;

/// A heavy effort's rooms beyond the world's one, by number; how many
/// rounds each asked, and how many Cards a round.
const HEAVY_ROOMS: std::ops::RangeInclusive<usize> = 5..=17;
const HEAVY_ROUNDS: usize = 5;
const HEAVY_ROUND_CARDS: usize = 3;

/// How many threads the fake T3's shell shows: the live Instance's count
/// when the Release measured it.
const SHELL_THREADS: usize = 273;

/// How many Projects that shell holds, beyond `synthetic-projects`' five.
const SHELL_PROJECTS: usize = 14;

/// The sizes of the icons the live Instance's project cache held, in
/// bytes: each image icon of the shell takes one in turn.
const ICON_BYTES: [usize; 5] = [8_481, 295, 32_668, 1_626, 3_156];

/// The effort of the White-label's weight a Board under load shows, and the
/// room of it that the Board reads.
const LOADED: &str = "loaded-2026-12-18";
const LOADED_ROOM: &str = "04";

/// [`LOADED`]'s least writes, as the White-label's 1 307 when investigation
/// 50 measured it.
const LOADED_WRITES: usize = 1_300;

/// How many build tickets [`LOADED`] holds, each with three headers (the
/// White-label's 387), and how many paths each header owns.
const LOADED_TICKETS: usize = 129;
const LOADED_OWNS: usize = 40;

/// How many of them a lane still works on.
const LOADED_LANES: usize = 3;

/// The effort whose lane works while the Board shows [`LOADED`]: a heavy one.
const FOREIGN: &str = "budget-02-2026-12-13";

/// How long the foreign lane works, one move of its thread a second.
const LOAD_WINDOW: Duration = Duration::from_secs(30);
const LOAD_EVERY: Duration = Duration::from_secs(1);

/// The least passes of [`FOREIGN`] and `home` reads over [`LOAD_WINDOW`] that
/// say its lane's moves reached the daemon and the Board: half the moves,
/// and more than its main's six toggles make.
const LOAD_MOVES_SEEN: usize = 15;

/// How many of those moves pass between two toggles of a main's turn.
const LOAD_TOGGLE: u32 = 5;

/// The least effort reads and the least room reads over [`LOAD_WINDOW`] that
/// say how long each takes under load.
const LOAD_READS_SEEN: usize = 3;

/// The most CPU the daemon may use over [`LOAD_WINDOW`], in percent of one
/// core. The same work takes more of a slower core: on 2026-12-22 the box
/// read 6.6 to 7.3 %, and GitHub's runner (`ubuntu-24.04`, 2 CPUs of an AMD
/// EPYC 7763), which runs this case on every PR, 10.99 to 11.39 % over six
/// runs. So the ceiling is no tighter: at 10 % the runner failed all six,
/// and it needs room above its slowest one.
const LOAD_CPU_PERCENT: u64 = 15;

/// The most the daemon may allocate (`RssAnon`) over [`LOAD_WINDOW`], in kB:
/// what it may at rest.
const LOAD_ANON_KB: u64 = RS9_ANON_KB;

/// The longest a `home` read or an effort read may take under load.
const LOAD_READ: Duration = Duration::from_secs(1);

/// `/proc/self/auxv`'s key for the clock ticks per second that `/proc`'s CPU
/// times count in (`AT_CLKTCK`).
const AT_CLKTCK: u64 = 17;

/// A limit on the daemon at rest.
#[derive(Debug, Clone, Copy)]
struct Budget {
    /// The most it may allocate (`RssAnon`), in kB; `None` where it is
    /// not asserted.
    anon_kb: Option<u64>,
    /// The most CPU it may use over the window, in percent of one core;
    /// `None` where it is not asserted.
    cpu_percent: Option<u64>,
}

impl Budget {
    /// RS-9's idle budget for this build: its `RssAnon` limit only in a
    /// release build, the build the 20 MB is a figure of.
    fn idle() -> Budget {
        Budget {
            anon_kb: (!cfg!(debug_assertions)).then_some(RS9_ANON_KB),
            cpu_percent: Some(RS9_CPU_PERCENT),
        }
    }

    /// RS-9's `RssAnon` limit alone, for a window something was asked in:
    /// the request's own CPU is no part of the daemon at rest.
    fn memory() -> Budget {
        Budget {
            cpu_percent: None,
            ..Budget::idle()
        }
    }

    /// The budget of a Board under load, in a release build:
    /// [`LOAD_ANON_KB`] and [`LOAD_CPU_PERCENT`].
    fn load() -> Budget {
        Budget {
            anon_kb: Some(LOAD_ANON_KB),
            cpu_percent: Some(LOAD_CPU_PERCENT),
        }
    }
}

/// A limit the daemon at rest is above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    /// What it allocated (`RssAnon`), in kB, above this limit.
    Anon { kb: u64, limit_kb: u64 },
    /// Its CPU, in hundredths of a percent, above this limit in percent.
    Cpu {
        centi_percent: u128,
        limit_percent: u64,
    },
}

/// What the daemon used over a window: at rest, or under load
/// ([`work_elsewhere`]).
#[derive(Debug, Clone, Copy)]
struct AtRest {
    /// Its `VmRSS` at the window's end (under load, the most any sample
    /// read), in kB: printed, never asserted.
    rss_kb: u64,
    /// The part of it the daemon allocated (`RssAnon`), read at the same
    /// time, in kB: the figure RS-9 holds it to; the rest is the binary's
    /// pages and other files.
    anon_kb: u64,
    /// Its CPU time (every thread's, user and system) over the window.
    cpu: Duration,
    /// The window's wall time.
    window: Duration,
}

impl AtRest {
    /// Its CPU over the window, in hundredths of a percent of one core.
    fn cpu_centi_percent(&self) -> u128 {
        self.cpu.as_micros() * 10_000 / self.window.as_micros().max(1)
    }

    /// Every limit of `budget` it is above; none within it.
    fn over(&self, budget: Budget) -> Vec<Over> {
        let mut over = Vec::new();
        if let Some(limit_kb) = budget.anon_kb.filter(|&limit| self.anon_kb > limit) {
            over.push(Over::Anon {
                kb: self.anon_kb,
                limit_kb,
            });
        }
        let centi_percent = self.cpu_centi_percent();
        if let Some(limit_percent) = budget
            .cpu_percent
            .filter(|&limit| centi_percent > u128::from(limit) * 100)
        {
            over.push(Over::Cpu {
                centi_percent,
                limit_percent,
            });
        }
        over
    }

    /// The line the test prints, naming the build it measured.
    fn line(&self) -> String {
        self.line_of("idle", RS9_ANON_KB)
    }

    /// The same, of the budget `name`, whose `RssAnon` limit is `anon_kb`.
    fn line_of(&self, name: &str, anon_kb: u64) -> String {
        let build = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let centi = self.cpu_centi_percent();
        format!(
            "{name} budget ({build} build): RssAnon {} kB (budget {anon_kb} kB); VmRSS {} kB ({} kB of files); CPU {:?} over {:?} ({}.{:02} %)",
            self.anon_kb,
            self.rss_kb,
            self.rss_kb.saturating_sub(self.anon_kb),
            self.cpu,
            self.window,
            centi / 100,
            centi % 100
        )
    }
}

/// The board RS-9 names, its daemon at rest.
///
/// Rest comes in two steps. T3's pushes reach the daemon in the order the
/// fake sends them, so a pass that read the last effort's main put in a
/// turn and back to idle comes after the daemon read every thread the
/// laying showed. Then a Record written to the last effort, whose id sorts
/// after every other, has its pass after every pass an earlier store event
/// asked for ([`Board::barrier`]'s argument, on one of the ten so no
/// eleventh effort joins the fixture).
fn at_rest_board() -> Board {
    at_rest_board_with(|_| Vec::new())
}

/// [`at_rest_board`], with what `more` lays before the daemon starts; it
/// returns the threads the fake T3 then shows idle.
fn at_rest_board_with(more: impl FnOnce(&Board) -> Vec<String>) -> Board {
    let mut board = Board::with_project_icons(1);
    place_legacy(&board);
    place_heavy_legacy(&board, GARDEN, Weight::GARDEN, before_the_clock(0));
    for (n, id) in more_legacy().iter().enumerate() {
        place_heavy_legacy(&board, id, Weight::MORE, before_the_clock(1 + n));
    }
    for (n, id) in light_legacy().iter().enumerate() {
        let back = before_the_clock(1 + MORE_LEGACY + n);
        place_heavy_legacy(&board, id, Weight::LIGHT, back);
        if n < UNFINISHED {
            unfinish(&board, id);
        }
    }
    for id in legacy_ids() {
        place_copies(&board, &id);
    }
    show_realistic_shell(&board);
    // The heavy efforts' Records are there when the daemon starts, so its
    // start reads them once: written after it, each of their writes would
    // ask for a pass.
    let efforts: Vec<String> = (1..=EFFORTS)
        .map(|n| format!("budget-{n:02}-2026-12-13"))
        .collect();
    assert_eq!(efforts[0], SHOWN);
    let (heavy, light) = efforts.split_at(HEAVY_EFFORTS);
    let mut heavy_threads: Vec<String> = heavy
        .iter()
        .flat_map(|effort| lay_real_weight(&board, effort))
        .collect();
    heavy_threads.extend(more(&board));
    board.start();
    icons_held(&board);
    board.advance(GRACE);
    for thread in &heavy_threads {
        board.show(thread, IDLE);
    }
    for effort in light {
        let main = format!("t-{effort}-main");
        board.show(&main, IDLE);
        board.lay("lanes", effort, &main);
    }
    let last = efforts.last().expect("an effort");
    let last_main = format!("t-{last}-main");
    board.after(last, "main=busy", || board.show(&last_main, TURN));
    board.after(last, "main=idle", || board.show(&last_main, IDLE));
    board.after(last, "", || {
        board.write(last, "main", json!({ "verb": "next", "line": "at rest" }));
    });
    board
}

/// Lays `effort` down at a real weight (see [`HEAVY_EFFORTS`]): the
/// `lanes` world, then main's `documents` lists and more build tickets,
/// each with its `owns` list, and a room per number of [`HEAVY_ROOMS`],
/// each asking [`HEAVY_ROUNDS`] rounds of Cards. Returns every thread it
/// names, for the fake T3 to show once the daemon's reach follows it.
fn lay_real_weight(board: &Board, effort: &str) -> Vec<String> {
    let main = format!("t-{effort}-main");
    let scratch = format!("/home/b/{effort}/.scratch/e");
    board.lay("lanes", effort, &main);
    let mut threads = vec![
        main.clone(),
        format!("{main}-lane-1"),
        format!("{main}-lane-2"),
        format!("{main}-room-{SHOWN_ROOM}"),
    ];
    for n in 0..HEAVY_DOCUMENTS {
        let paths: Vec<String> = (0..HEAVY_DOCUMENT_PATHS)
            .map(|k| {
                format!(
                    "{scratch}/research/area-{n:02}/a-document-of-a-real-name-s-length-{k:02}.md"
                )
            })
            .collect();
        board.write(
            effort,
            "main",
            json!({ "verb": "documents", "paths": paths }),
        );
    }
    for n in 0..HEAVY_TICKETS {
        let number = 20 + n;
        let owns: Vec<String> = (0..HEAVY_TICKET_OWNS)
            .map(|k| format!("crates/area-{n:02}/src/a_module_of_a_real_name_s_length_{k:02}.rs"))
            .collect();
        board.write(
            effort,
            "main",
            json!({
                "verb": "ticket",
                "path": format!("{scratch}/build-issues/{number:02}-a-ticket.md"),
                "id": format!("build:{number:02}"),
                "title": format!("Ticket {number}, with a title that runs to a real one's length"),
                "type": null, "blockers": [], "owns": owns
            }),
        );
    }
    let text = "A paragraph of a Card as a room writes it, which runs on for a few lines \
                and says what is asked and why it matters to the effort. ";
    for room in HEAVY_ROOMS {
        let ticket = format!("decision:{room:02}");
        let thread = format!("{main}-room-{room:02}");
        let agent = json!({ "provider": "anthropic", "model": "claude-opus-5-5" });
        let address = json!({ "harness": "claude-t3", "threadId": thread });
        board.write(
            effort,
            "main",
            json!({
                "verb": "ticket", "path": format!("{scratch}/issues/{room:02}-question.md"),
                "id": ticket, "title": format!("Question {room}"), "type": null, "blockers": []
            }),
        );
        board.write(
            effort,
            "main",
            json!({ "verb": "state", "ticket": ticket, "state": "claimed" }),
        );
        board.write(
            effort,
            "main",
            json!({
                "verb": "attach", "name": format!("Room-{room:02}"), "role": "room",
                "ticket": ticket, "agent": agent, "harness": "claude-t3", "thread": thread,
                "brief": format!("{scratch}/ROOM-{room:02}-BRIEF.md")
            }),
        );
        let writer = format!("room:{room:02}");
        board.write(
            effort,
            &writer,
            json!({
                "verb": "create", "address": address, "agent": agent, "ticket": ticket,
                "name": format!("Room-{room:02}"), "kind": "grilling", "type": "domain",
                "resolvedPath": format!("{scratch}/ROOM-{room:02}-RESOLVED.md")
            }),
        );
        for round in 1..=HEAVY_ROUNDS {
            let cards: Vec<serde_json::Value> = (1..=HEAVY_ROUND_CARDS)
                .map(|card| {
                    json!({
                        "id": format!("{round}.{card}"), "round": round,
                        "title": format!("Question {round}.{card} of room {room}"),
                        "body": format!("{}\n\n- {}\n- {}\n", text.repeat(4), text.repeat(2), text.repeat(2)),
                        "options": [
                            { "letter": "A", "text": text.trim() },
                            { "letter": "B", "text": "The other way." }
                        ],
                        "recommendation": { "option": "A", "text": "Take A.", "why": text.repeat(2) }
                    })
                })
                .collect();
            board.write(
                effort,
                &writer,
                json!({ "verb": "patch", "address": address,
                        "patch": { "status": "waiting", "cards": cards } }),
            );
        }
        threads.push(thread);
    }
    threads
}

/// Lays [`LOADED`] down at the White-label's weight: four decision tickets
/// with a room each, then [`LOADED_TICKETS`] build tickets, a third of them
/// an Orch's, each header recorded three times with [`LOADED_OWNS`] paths,
/// its lane attached, its states and its detach; the last [`LOADED_LANES`]
/// are still being worked. A write a minute up to now, straight to the
/// Records: the store's own append would check each one against all before
/// it. Returns the threads it still names.
fn lay_loaded(board: &Board) -> Vec<String> {
    let main = format!("t-{LOADED}-main");
    let root = format!("/home/b/{LOADED}");
    let scratch = format!("{root}/.scratch/e");
    let agent = json!({ "provider": "anthropic", "model": "claude-opus-5-5" });
    let mut threads = vec![main.clone()];
    // Each write as its Record's writer and its op, in order.
    let mut ops: Vec<(String, serde_json::Value)> = Vec::new();
    let mut write = |writer: &str, op| ops.push((writer.to_owned(), op));
    write(
        "main",
        json!({
            "verb": "open", "repoRoot": root, "scratchDir": scratch, "title": LOADED,
            "environment": board.environment(),
            "main": { "harness": "claude-t3", "threadId": main }
        }),
    );
    let state = |ticket: &str, state: &str| {
        let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
        if ["ready", "accepted", "merged"].contains(&state) {
            op["sha"] = json!("abc1234");
        }
        if state == "resolved" {
            op["resolution"] = json!({ "kind": "terms-only" });
        }
        op
    };
    let text = "A paragraph of a Card as a room writes it, which runs on for a few lines. ";
    for n in 1..=4 {
        let (ticket, room) = (format!("decision:{n:02}"), format!("room:{n:02}"));
        let thread = format!("{main}-room-{n:02}");
        let address = json!({ "harness": "claude-t3", "threadId": thread });
        write(
            "main",
            json!({
                "verb": "ticket", "path": format!("{scratch}/issues/{n:02}-question.md"),
                "id": ticket, "title": format!("Question {n}"), "type": null, "blockers": []
            }),
        );
        write("main", state(&ticket, "claimed"));
        write(
            "main",
            json!({
                "verb": "attach", "name": format!("Room-{n:02}"), "role": "room",
                "ticket": ticket, "agent": agent, "harness": "claude-t3", "thread": thread,
                "brief": format!("{scratch}/ROOM-{n:02}-BRIEF.md")
            }),
        );
        write(
            &room,
            json!({
                "verb": "create", "address": address, "agent": agent, "ticket": ticket,
                "name": format!("Room-{n:02}"), "kind": "grilling", "type": "domain",
                "resolvedPath": format!("{scratch}/ROOM-{n:02}-RESOLVED.md")
            }),
        );
        for round in 1..=10 {
            let card = json!({
                "id": format!("{round}.1"), "round": round,
                "title": format!("Question {round} of room {n}"), "body": text.repeat(8)
            });
            write(
                &room,
                json!({ "verb": "patch", "address": address,
                        "patch": { "status": "waiting", "cards": [card] } }),
            );
        }
        write(
            &room,
            json!({ "verb": "patch", "address": address,
                    "patch": { "status": "resolved", "resolution": { "kind": "terms-only" } } }),
        );
        write("main", state(&ticket, "resolved"));
        threads.push(thread);
    }
    let header = |n: usize, version: usize| {
        let owns: Vec<String> = (0..LOADED_OWNS)
            .map(|k| {
                format!(
                    "packages/backend/src/modules/area-{version}/bounded-contexts/context-{n:03}-{k:02}/domain/"
                )
            })
            .collect();
        let mut op = json!({
            "verb": "ticket", "path": format!("{scratch}/build-issues/{n:02}-a-ticket.md"),
            "id": format!("build:{n:02}"), "type": null, "blockers": [], "owns": owns,
            "title": format!("Ticket {n}, with a title that runs to a real one's length")
        });
        if n.is_multiple_of(3) {
            op["group"] = json!("orch-a");
        }
        op
    };
    for n in 1..=LOADED_TICKETS {
        write("main", header(n, 0));
    }
    write("orch:orch-a", json!({ "verb": "group", "title": "A" }));
    for n in 1..=LOADED_TICKETS {
        let ticket = format!("build:{n:02}");
        let owner = if n.is_multiple_of(3) {
            write(
                "main",
                json!({ "verb": "delegate", "ticket": ticket, "orch": "orch-a" }),
            );
            "orch:orch-a"
        } else {
            "main"
        };
        let (lane, thread) = (format!("Lane-{n:02}"), format!("{main}-lane-{n:02}"));
        write(
            owner,
            json!({
                "verb": "attach", "name": lane, "role": "lane", "ticket": ticket,
                "agent": agent, "harness": "claude-t3", "thread": thread,
                "brief": format!("{scratch}/LANE-{n:02}-BRIEF.md"),
                "worktree": format!("{root}/.worktrees/{n:02}"),
                "branch": format!("feat/{n:02}"), "base": "main"
            }),
        );
        write("main", header(n, 1));
        write(owner, state(&ticket, "working"));
        write("main", header(n, 2));
        if n > LOADED_TICKETS - LOADED_LANES {
            threads.push(thread);
            continue;
        }
        for each in ["ready", "accepted", "merged"] {
            write(owner, state(&ticket, each));
        }
        write(owner, json!({ "verb": "detach", "name": lane }));
        write(
            "main",
            json!({ "verb": "next", "line": format!("ticket {n} is merged") }),
        );
    }
    assert!(ops.len() >= LOADED_WRITES, "{} writes", ops.len());

    let instance = board.fixture.instance();
    let from = board.now() - 60_000 * u64::try_from(ops.len()).expect("a count");
    let mut records = std::collections::BTreeMap::<String, String>::new();
    for (minute, (writer, op)) in (0_u64..).zip(ops) {
        let line = json!({
            "v": agent_flow_schema::version::CURRENT_VERSION, "at": from + 60_000 * minute,
            "effort": LOADED, "writer": writer, "op": op
        });
        let record = records.entry(writer).or_default();
        record.push_str(&line.to_string());
        record.push('\n');
    }
    for (writer, text) in records {
        let path = match writer.split_once(':') {
            Some(("room", room)) => instance.room_journal(LOADED, room),
            Some((_, orch)) => instance.orch_status_journal(LOADED, orch),
            None => instance.status_journal(LOADED),
        }
        .expect("the Record's path");
        std::fs::create_dir_all(path.parent().expect("its folder")).expect("the folder");
        std::fs::write(&path, text).expect("the Record");
    }
    threads
}

/// The lighter Legacy efforts' ids.
fn more_legacy() -> Vec<String> {
    (1..=MORE_LEGACY)
        .map(|n| format!("legacy-more-{n:02}-2026-10-07"))
        .collect()
}

/// How far back the `n`th placed Legacy effort's stamps move: a year, so
/// it finished two months before the test clock's first reading, and `n`
/// days more, so no two ran over the same hours.
fn before_the_clock(n: usize) -> Duration {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    DAY * u32::try_from(365 + n).expect("a day count")
}

/// The light Legacy efforts' ids.
fn light_legacy() -> Vec<String> {
    (1..=LIGHT_LEGACY)
        .map(|n| format!("legacy-light-{n:02}-2026-10-07"))
        .collect()
}

/// Every Legacy effort of the fixture, in id order.
fn legacy_ids() -> Vec<String> {
    let mut ids = more_legacy();
    ids.extend(light_legacy());
    ids.extend([LEGACY.to_owned(), GARDEN.to_owned()]);
    ids.sort();
    ids
}

/// The Legacy effort `id`'s folder, where the Cutover leaves it.
fn legacy_dir(board: &Board, id: &str) -> std::path::PathBuf {
    board
        .fixture
        .instance()
        .matt_board_state_dir()
        .join("efforts")
        .join(id)
}

/// Takes the merged fact from the Legacy effort `id`: it never finished.
fn unfinish(board: &Board, id: &str) {
    std::fs::remove_file(legacy_dir(board, id).join("board.json")).expect("its board file");
}

/// Gives the Legacy effort `id` its [`COPIES`] folders of document copies.
fn place_copies(board: &Board, id: &str) {
    let copies = legacy_dir(board, id).join("copies");
    for n in 0..COPIES {
        std::fs::create_dir_all(copies.join(format!("{n:02}"))).expect("a copies folder");
    }
}

/// What T3 does with the icon of the shell's Project `n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Icon {
    /// It finds an image and serves its bytes.
    Image,
    /// It refuses `assets.createUrl`: a root it cannot normalise.
    Refused,
    /// It finds none.
    Missing,
    /// It names an image whose GET fails.
    Failing,
}

/// Three refused, one missing and one failing in fourteen, as the live
/// Instance's shell had when the Release measured it; the rest images.
fn icon_of(n: usize) -> Icon {
    match n {
        8..=10 => Icon::Refused,
        11 => Icon::Missing,
        12 => Icon::Failing,
        _ => Icon::Image,
    }
}

/// The shell's Project `n`: its id in T3.
fn shell_project(n: usize) -> String {
    format!("5a7e2c1d-0000-4000-8000-00000035{n:04}")
}

/// The image in the root of the shell's Project `n`: a PNG's first bytes,
/// filled to one of [`ICON_BYTES`], under a hash of its own.
fn shell_icon(n: usize) -> Asset {
    let mut bytes = PNG_ICON.to_vec();
    bytes.resize(ICON_BYTES[n % ICON_BYTES.len()], b'i');
    Asset::new("favicon.png", &format!("{n:064x}"), &bytes)
}

/// The fake T3 shows a shell of a real one's size: [`SHELL_PROJECTS`]
/// Projects and [`SHELL_THREADS`] threads as one whole snapshot on the
/// shell stream, played after the tape's scenes, as T3 sends its shell.
/// It replaces `synthetic-projects`' five, which the project cache keeps.
fn show_realistic_shell(board: &Board) {
    let t3 = board.fixture.t3();
    let mut projects = Vec::new();
    for n in 0..SHELL_PROJECTS {
        let root = format!("/srv/t3-fixture/shell-{n:02}");
        projects.push(project_row(&shell_project(n), &root));
        match icon_of(n) {
            Icon::Image => t3.set_asset(&root, Some(shell_icon(n))),
            Icon::Refused => t3.refuse_asset(&root),
            Icon::Missing => {}
            Icon::Failing => t3.set_asset(&root, Some(shell_icon(n).served(Serve::Fail))),
        }
    }
    let threads = (0..SHELL_THREADS)
        .map(|n| {
            frames::with(
                frames::thread_row(IDLE, None),
                &[
                    ("id", json!(format!("t-shell-{n:03}"))),
                    ("projectId", json!(shell_project(n % SHELL_PROJECTS))),
                ],
            )
        })
        .collect();
    // The recorded shell subscription's request id, which the fake rewrites
    // to the daemon's own.
    let stream = crate::fake_t3::scene("shell-subscribe")
        .into_iter()
        .find_map(|(dir, frame)| (dir == Dir::Out).then(|| frame["id"].clone()))
        .expect("the recorded shell subscription");
    t3.replay(&[(
        Dir::In,
        json!({ "_tag": "Chunk", "requestId": stream,
                "values": [whole_snapshot(projects, threads)] }),
    )]);
}

/// Returns once the project cache's index names the image of each of the
/// shell's Projects that holds one: each one's bytes were fetched and
/// written before the index named them.
fn icons_held(board: &Board) {
    let index = board.fixture.instance().project_cache_index();
    let wanted: Vec<String> = (0..SHELL_PROJECTS)
        .filter(|&n| icon_of(n) == Icon::Image)
        .map(shell_project)
        .collect();
    let held = || {
        let index = std::fs::read(&index)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .unwrap_or_default();
        wanted
            .iter()
            .filter(|id| index["projects"][id.as_str()]["image"]["hash"].is_string())
            .count()
    };
    let started = Instant::now();
    while held() < wanted.len() {
        assert!(
            started.elapsed() < crate::fixture::ARRIVAL,
            "the project cache holds {} of the shell's {} icons; the daemon: {}",
            held(),
            wanted.len(),
            board.daemon().stderr()
        );
        std::thread::sleep(crate::fixture::POLL);
    }
}

/// Places the Legacy journal where the Cutover leaves matt-board's efforts.
///
/// It finished before the clock too, as every Legacy effort of a real
/// Instance did: left ten months ahead of it, it was the one effort the ETA
/// could not learn from, and what it teaches changed at each read.
fn place_legacy(board: &Board) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/matt-board-journals")
        .join(LEGACY);
    let to = legacy_dir(board, LEGACY);
    copy_dir(&from, &to);
    back_in_time(&to, before_the_clock(1 + MORE_LEGACY + LIGHT_LEGACY));
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the folder");
    for entry in std::fs::read_dir(from).expect("the fixture's folder") {
        let entry = entry.expect("an entry");
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).expect("the file");
        }
    }
}

/// Places a Legacy effort of real weight as `id`: the fixture's journal,
/// every stamp of it `back` earlier ([`back_in_time`]), then every build
/// ticket's header recorded again `rewrites` times by main, each with
/// [`OWNS`] owned paths, as matt-board's main recorded a ticket's whole
/// header on each change to it.
fn place_heavy_legacy(board: &Board, id: &str, weight: Weight, back: Duration) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/seam1/fixtures/matt-board-journals")
        .join(LEGACY);
    let to = legacy_dir(board, id);
    copy_dir(&from, &to);
    back_in_time(&to, back);
    let main = to.join("status/main.jsonl");
    let journal = std::fs::read_to_string(&main)
        .expect("the fixture's journal")
        .replace(LEGACY, id);
    let lines: Vec<serde_json::Value> = journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("a journal line"))
        .collect();
    let headers: Vec<&serde_json::Value> = lines
        .iter()
        .filter(|line| {
            line["op"]["verb"] == "ticket"
                && line["op"]["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("build:"))
        })
        .collect();
    let mut at = lines
        .iter()
        .filter_map(|line| line["at"].as_u64())
        .max()
        .expect("a stamped line");
    let mut text = with_more_tickets(&journal, weight.tickets);
    for round in 0..weight.rewrites {
        for header in &headers {
            at += 1;
            let mut line = (*header).clone();
            line["at"] = json!(at);
            line["op"]["owns"] = json!(
                (0..OWNS)
                    .map(|n| format!(
                        "packages/backend/src/modules/area-{round:02}/bounded-contexts/context-{n:02}/domain/aggregates/"
                    ))
                    .collect::<Vec<_>>()
            );
            text.push_str(&line.to_string());
            text.push('\n');
        }
    }
    std::fs::write(&main, text).expect("the heavy journal");
}

/// The fixture's build ticket whose lines a new ticket's are made from: a
/// header, its staged header, a lane's attach, then working, ready,
/// accepted and merged.
const TICKET_LIKE: &str = "13";

/// `journal` with `more` build tickets beyond its own, each [`TICKET_LIKE`]'s
/// lines under the next free number, one after another over the hours
/// between the journal's last ticket write and its PR's open: an effort of
/// the live Instance's holds 53 tickets at the median and 204 at most,
/// each with its state changes, where the fixture's holds 36.
fn with_more_tickets(journal: &str, more: usize) -> String {
    let lines: Vec<serde_json::Value> = journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("a journal line"))
        .collect();
    let like = format!("build:{TICKET_LIKE}");
    let of_ticket: Vec<&serde_json::Value> = lines
        .iter()
        .filter(|line| line["op"]["id"] == like.as_str() || line["op"]["ticket"] == like.as_str())
        .collect();
    let pr = lines
        .iter()
        .position(|line| line["op"]["verb"] == "pr-open")
        .expect("the journal's PR");
    let at = |line: &serde_json::Value| line["at"].as_u64().expect("a stamped line");
    let (from, to) = (at(&lines[pr - 1]), at(&lines[pr]));
    let first_free = 1 + lines
        .iter()
        .filter(|line| line["op"]["verb"] == "ticket")
        .filter_map(|line| {
            line["op"]["id"]
                .as_str()?
                .strip_prefix("build:")?
                .parse::<usize>()
                .ok()
        })
        .max()
        .expect("a build ticket");
    let slot = (to - from) / u64::try_from(more + 1).expect("a count");
    let step = slot / u64::try_from(of_ticket.len() + 1).expect("a count");
    let mut out = String::with_capacity(journal.len());
    let mut push = |line: &serde_json::Value| {
        out.push_str(&line.to_string());
        out.push('\n');
    };
    lines[..pr].iter().for_each(&mut push);
    for (n, number) in (first_free..first_free + more).enumerate() {
        let begins = from + slot * u64::try_from(n).expect("a count");
        for (k, line) in of_ticket.iter().enumerate() {
            let text = line
                .to_string()
                .replace(&like, &format!("build:{number}"))
                .replace(
                    &format!("/{TICKET_LIKE}-placeholder"),
                    &format!("/{number}-placeholder"),
                )
                .replace(&format!("Lane-{TICKET_LIKE}-"), &format!("Lane-{number}-"));
            let mut line: serde_json::Value = serde_json::from_str(&text).expect("the new line");
            line["at"] = json!(begins + step * u64::try_from(k + 1).expect("a count"));
            push(&line);
        }
    }
    lines[pr..].iter().for_each(&mut push);
    out
}

/// Moves every stamp (`"at":<epoch ms>`) in the files under `dir` back by
/// `back`: the fixture's journal was written ten months after the test
/// clock's first reading, and an effort the ETA learns from finished
/// before now.
fn back_in_time(dir: &Path, back: Duration) {
    const KEY: &str = "\"at\":";
    let millis = u64::try_from(back.as_millis()).expect("milliseconds");
    for entry in std::fs::read_dir(dir).expect("the effort's folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            back_in_time(&path, back);
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a Record");
        let mut moved = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find(KEY) {
            let (before, after) = rest.split_at(at + KEY.len());
            moved.push_str(before);
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            match after[..digits].parse::<u64>() {
                Ok(stamp) => moved.push_str(&stamp.saturating_sub(millis).to_string()),
                Err(_) => moved.push_str(&after[..digits]),
            }
            rest = &after[digits..];
        }
        moved.push_str(rest);
        std::fs::write(&path, moved).expect("the moved Record");
    }
}

/// Measures the board's daemon over [`WINDOW`], asking it nothing.
fn measure(board: &Board) -> AtRest {
    measure_with(board, || {})
}

/// Measures the board's daemon over [`WINDOW`], `asked` run as the window
/// opens: its `RssAnon` and `VmRSS` are read at the window's end.
fn measure_with(board: &Board, asked: impl FnOnce()) -> AtRest {
    let pid = board.daemon().pid();
    let (started, cpu_before) = (Instant::now(), cpu_ticks(pid));
    asked();
    // The window is the measurement itself, not a wait for the daemon.
    std::thread::sleep(WINDOW.saturating_sub(started.elapsed()));
    let (cpu_after, window) = (cpu_ticks(pid), started.elapsed());
    let ticks = cpu_after.saturating_sub(cpu_before);
    AtRest {
        rss_kb: status_kb(pid, "VmRSS:"),
        anon_kb: status_kb(pid, "RssAnon:"),
        cpu: Duration::from_micros(ticks * 1_000_000 / clock_ticks()),
        window,
    }
}

/// One of the process's memory counts now, in kB: the `field` of its
/// `/proc/<pid>/status` (`VmRSS:`, its resident memory; `RssAnon:`, the
/// part of it that is no file's).
fn status_kb(pid: u32, field: &str) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .expect("the daemon's status")
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or_else(|| panic!("the daemon's {field}"))
}

/// The process's CPU time so far, every thread's (`utime` + `stime` of
/// `/proc/<pid>/stat`, ended threads included), in clock ticks.
fn cpu_ticks(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("the daemon's stat");
    // The command name, in parentheses, may hold spaces: count after it.
    let rest = &stat[stat.rfind(')').expect("its command name") + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // Fields 14 and 15 of proc(5); the state, field 3, is the first here.
    let field = |n: usize| -> u64 { fields[n - 3].parse().expect("a tick count") };
    field(14) + field(15)
}

/// The clock ticks per second `/proc` counts CPU time in, from the kernel's
/// auxiliary vector.
fn clock_ticks() -> u64 {
    let auxv = std::fs::read("/proc/self/auxv").expect("the auxiliary vector");
    let (pairs, _) = auxv.as_chunks::<16>();
    pairs
        .iter()
        .map(|pair| {
            let (key, value) = pair.split_at(8);
            let word = |bytes: &[u8]| u64::from_ne_bytes(bytes.try_into().expect("eight bytes"));
            (word(key), word(value))
        })
        .find(|&(key, _)| key == AT_CLKTCK)
        .map(|(_, ticks)| ticks)
        .filter(|&ticks| ticks > 0)
        .expect("AT_CLKTCK")
}

#[test]
fn the_daemon_at_rest_over_the_fixture_is_within_the_idle_budget() {
    let board = at_rest_board();
    let at_rest = measure(&board);
    eprintln!("{}", at_rest.line());
    let over = at_rest.over(Budget::idle());
    assert!(
        over.is_empty(),
        "{}: {over:?}; the daemon: {}",
        at_rest.line(),
        board.daemon().stderr()
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it asserts RssAnon, a release figure (RS-9); the sweep's release-budget step runs it"
)]
fn a_browsers_home_read_inside_the_window_leaves_the_daemon_within_its_memory() {
    // Ticket 35: a Release's rest window holds a browser's first `home`
    // read, which compiles every Legacy effort's Settled row. On 9bc84ed
    // that read left the daemon at 68.7 MB on the box.
    let board = at_rest_board();
    let mut rows = json!(null);
    let at_rest = measure_with(&board, || {
        let home = board.fixture.http().get("/api/home", &[]);
        assert_eq!(home.status, 200, "{home:?}");
        let settled: Vec<&str> = home.body["settled"]
            .as_array()
            .expect("the Settled shelf")
            .iter()
            .filter_map(|row| row["effort"].as_str())
            .collect();
        let legacy = legacy_ids();
        assert_eq!(settled.len(), legacy.len(), "{settled:?}");
        for id in &legacy {
            assert!(settled.contains(&id.as_str()), "{id} in {settled:?}");
        }
        assert_eq!(home.body["broken"], json!([]), "{:?}", home.body["broken"]);
        rows = home.body["settled"].clone();
    });
    eprintln!("with a home read: {}", at_rest.line());
    let over = at_rest.over(Budget::memory());
    assert!(
        over.is_empty(),
        "{}: {over:?}; the daemon: {}",
        at_rest.line(),
        board.daemon().stderr()
    );
    // After the window: the row home kept of the heavy journal, whose read
    // kept none of its `owns` lists, draws the graph the effort's own view
    // draws from its Records read whole.
    let row = rows
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["effort"] == GARDEN))
        .expect("the heavy journal's row");
    let opened = board
        .fixture
        .http()
        .get(&format!("/api/efforts/{GARDEN}"), &[]);
    assert_eq!(opened.status, 200, "{opened:?}");
    let drawn = |nodes: &serde_json::Value| -> Vec<serde_json::Value> {
        nodes
            .as_array()
            .expect("nodes")
            .iter()
            .map(|n| json!([n["lane"], n["depth"], n["phase"]]))
            .collect()
    };
    let preview = &row["preview"];
    assert!(!drawn(&preview["nodes"]).is_empty());
    assert_eq!(drawn(&preview["nodes"]), drawn(&opened.body["nodes"]));
    assert_eq!(preview["edges"], opened.body["edges"]);
    let lanes: Vec<&serde_json::Value> = opened.body["lanes"]
        .as_array()
        .expect("lanes")
        .iter()
        .map(|lane| &lane["key"])
        .collect();
    assert_eq!(
        preview["lanes"]
            .as_array()
            .expect("lanes")
            .iter()
            .collect::<Vec<_>>(),
        lanes
    );
    assert_eq!(row["flags"], opened.body["flags"]);
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it asserts RssAnon, a release figure (RS-9); the sweep's release-budget step runs it"
)]
fn a_boards_reads_inside_the_window_leave_the_daemon_within_its_memory() {
    // Ticket 41: a Release's rest window holds what Bernardo's Board does
    // as it reconnects: `hello`, its stream, then `home`, the effort it
    // shows and that effort's room, read at once. On 32f60ea those reads left the
    // daemon at 41.2 MB on the box.
    let board = at_rest_board();
    let mut stream = None;
    let at_rest = measure_with(&board, || {
        let fixture = &board.fixture;
        let hello = fixture.http().get("/api/hello", &[]);
        assert_eq!(hello.status, 200, "{hello:?}");
        stream = Some(crate::events::open(fixture));
        let paths = [
            "/api/home".to_owned(),
            format!("/api/efforts/{SHOWN}"),
            format!("/api/efforts/{SHOWN}/rooms/{SHOWN_ROOM}"),
        ];
        let answers: Vec<HttpAnswer> = std::thread::scope(|scope| {
            let reads: Vec<_> = paths
                .iter()
                .map(|path| {
                    let http = fixture.http();
                    scope.spawn(move || http.get(path, &[]))
                })
                .collect();
            reads
                .into_iter()
                .map(|read| read.join().expect("a read"))
                .collect()
        });
        let [home, effort, room] = &answers[..] else {
            panic!("three reads: {answers:?}");
        };
        for answer in &answers {
            assert_eq!(answer.status, 200, "{answer:?}");
        }
        assert_eq!(
            home.body["settled"].as_array().map(Vec::len),
            Some(legacy_ids().len()),
            "{:?}",
            home.body["settled"]
        );
        assert_eq!(home.body["efforts"].as_array().map(Vec::len), Some(EFFORTS));
        assert_eq!(effort.body["effort"], SHOWN);
        // Its ETA learned from the finished Legacy efforts: it forecasts.
        assert!(
            effort.body["eta"]["likely"].is_u64(),
            "{}",
            effort.body["eta"]
        );
        assert_eq!(room.body["room"], SHOWN_ROOM, "{:?}", room.body);
    });
    eprintln!("with a Board's reads: {}", at_rest.line());
    let over = at_rest.over(Budget::memory());
    assert!(
        over.is_empty(),
        "{}: {over:?}; the daemon: {}",
        at_rest.line(),
        board.daemon().stderr()
    );
    // The stream the reads were made under opened, and was not closed
    // before the window's end.
    assert_eq!(stream.expect("the stream").status, 200);
}

/// One read a Board made: its path and how long its answer took.
type Read = (String, Duration);

/// A Board that shows [`LOADED`], as a page does (`web/src/api/useModel.ts`):
/// `home`, the effort and its room, each read once now, then again on every
/// topic of the event stream that touches it, one read of each at a time and
/// the topics that came meanwhile answered by one more. Runs `load` once the
/// first reads are answered and returns what it returned, with every read
/// made since.
fn with_a_board<T>(board: &Board, load: impl FnOnce() -> T) -> (T, Vec<Read>) {
    let effort = json!({ "kind": "effort", "effort": LOADED });
    let room = json!({ "kind": "room", "effort": LOADED, "room": LOADED_ROOM });
    let home = json!({ "kind": "home" });
    // (path, the topics that touch it)
    let keys = [
        ("/api/home".to_owned(), vec![home.clone()]),
        (format!("/api/efforts/{LOADED}"), vec![effort]),
        (
            format!("/api/efforts/{LOADED}/rooms/{LOADED_ROOM}"),
            vec![room, home],
        ),
    ];
    let http = board.fixture.http();
    let read = move |path: &str| {
        let started = Instant::now();
        let answer = http.get(path, &[]);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        (answer, started.elapsed())
    };
    let mut wakes = Vec::new();
    let mut readers = Vec::new();
    for (path, topics) in keys {
        let (wake, woken) = mpsc::channel();
        wakes.push((topics, wake));
        readers.push((path, woken));
    }
    follow_stream(board, wakes);
    for (path, _) in &readers {
        let (answer, took) = read(path);
        eprintln!("the Board's first read of {path}: {took:?}");
        if path.ends_with(LOADED) {
            assert_eq!(
                answer.body["broken"],
                json!([]),
                "{}",
                answer.body["broken"]
            );
            let moments = answer.body["moments"].as_array().map_or(0, Vec::len);
            assert!(moments >= LOADED_WRITES, "{moments} moments");
        }
    }
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Ends the reads however `load` ends: a daemon that dies fails the
        // test there, and the scope waits for every reader.
        let ends = Ends(&over);
        let reading: Vec<_> = readers
            .into_iter()
            .map(|(path, woken): (String, Receiver<()>)| {
                let (read, over) = (read.clone(), &over);
                scope.spawn(move || {
                    // What the first reads already answered.
                    woken.try_iter().for_each(drop);
                    let mut reads = Vec::new();
                    while !over.load(Ordering::Relaxed) {
                        match woken.recv_timeout(crate::fixture::POLL) {
                            Ok(()) => {
                                woken.try_iter().for_each(drop);
                                reads.push((path.clone(), read(&path).1));
                            }
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => {
                                panic!("the event stream ended under load")
                            }
                        }
                    }
                    reads
                })
            })
            .collect();
        let loaded = load();
        drop(ends);
        let reads = reading
            .into_iter()
            .flat_map(|key| key.join().expect("a Board's reads"))
            .collect();
        (loaded, reads)
    })
}

/// Sets its flag when it is dropped, a panic's unwinding included.
struct Ends<'a>(&'a AtomicBool);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Opens the event stream on a fresh ticket and, on a thread that ends with
/// the daemon, wakes whoever a `change`'s topic touches.
fn follow_stream(board: &Board, wakes: Vec<(Vec<serde_json::Value>, Sender<()>)>) {
    use crate::support::whois::{ALLOWED_DEVICE, BERNARDO_LOGIN, FORWARDED_FOR, LOGIN_HEADER};
    let http = board.fixture.http();
    let minted = http.post("/api/events-ticket", &crate::api::WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    let ticket = minted.body["ticket"].as_str().expect("a ticket");
    let port = board.fixture.instance().api_port();
    let stream = ureq::get(format!(
        "http://127.0.0.1:{port}/api/events?ticket={ticket}"
    ))
    .header(LOGIN_HEADER, BERNARDO_LOGIN)
    .header(FORWARDED_FOR, ALLOWED_DEVICE.ip)
    .call()
    .expect("the event stream opens");
    let lines = BufReader::new(stream.into_body().into_reader()).lines();
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            let Some(data) = line
                .strip_prefix("data:")
                .and_then(|data| serde_json::from_str::<serde_json::Value>(data).ok())
            else {
                continue;
            };
            for (topics, wake) in &wakes {
                if topics.contains(&data["topic"]) {
                    let _ = wake.send(());
                }
            }
        }
    });
}

/// [`FOREIGN`]'s lane works for [`LOAD_WINDOW`]: its thread's item count
/// moves every [`LOAD_EVERY`], and every [`LOAD_TOGGLE`] of those its main
/// goes into a turn or back to idle, and so does [`LOADED`]'s own, whose
/// model then moves and is read again. Returns what the daemon used
/// meanwhile, its `RssAnon` the most any sample read.
fn work_elsewhere(board: &Board) -> AtRest {
    let pid = board.daemon().pid();
    let lane = format!("t-{FOREIGN}-main-lane-1");
    let mains = [format!("t-{FOREIGN}-main"), format!("t-{LOADED}-main")];
    let (started, cpu_before) = (Instant::now(), cpu_ticks(pid));
    let (mut rss_kb, mut anon_kb) = (0, 0);
    let mut moves = 0;
    while started.elapsed() < LOAD_WINDOW {
        if started.elapsed() >= LOAD_EVERY * moves {
            moves += 1;
            board.fixture.t3().set_thread(&frames::with(
                frames::thread_row(IDLE, None),
                &[("id", json!(lane)), ("itemCount", json!(1_000 + moves))],
            ));
            if moves.is_multiple_of(LOAD_TOGGLE) {
                let back = (moves / LOAD_TOGGLE).is_multiple_of(2);
                for main in &mains {
                    board.show(main, if back { IDLE } else { TURN });
                }
            }
        }
        rss_kb = rss_kb.max(status_kb(pid, "VmRSS:"));
        anon_kb = anon_kb.max(status_kb(pid, "RssAnon:"));
        // The window is the measurement itself, sampled as it runs.
        std::thread::sleep(crate::fixture::POLL);
    }
    let (cpu_after, window) = (cpu_ticks(pid), started.elapsed());
    let ticks = cpu_after.saturating_sub(cpu_before);
    AtRest {
        rss_kb,
        anon_kb,
        cpu: Duration::from_micros(ticks * 1_000_000 / clock_ticks()),
        window,
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it asserts RssAnon, a release figure (RS-9); the sweep's release-budget step runs it"
)]
fn a_board_under_load_leaves_the_daemon_light_and_its_reads_quick() {
    // Ticket 50: with a Board on an effort of 1 307 writes and other
    // efforts' lanes working, the daemon of 5371b35 ran at 157 to 299 % CPU
    // and 88 MB, and answered the Board's reads in 14 to 30 s.
    let board = at_rest_board_with(lay_loaded);
    let before = board.mark(FOREIGN);
    let (used, reads) = with_a_board(&board, || work_elsewhere(&board));
    let passes = board.mark(FOREIGN) - before;
    let slowest = |path: &str| {
        let of = reads.iter().filter(|(read, _)| read == path);
        let (count, most) = of.fold((0, Duration::ZERO), |(n, most), (_, took)| {
            (n + 1, most.max(*took))
        });
        (count, most)
    };
    let home = slowest("/api/home");
    let effort = slowest(&format!("/api/efforts/{LOADED}"));
    let room = slowest(&format!("/api/efforts/{LOADED}/rooms/{LOADED_ROOM}"));
    let line = format!(
        "{}; {passes} passes of {FOREIGN}; reads (count, slowest): home {home:?}, effort {effort:?}, room {room:?}",
        used.line_of("load", LOAD_ANON_KB)
    );
    eprintln!("{line}");
    assert!(
        passes >= LOAD_MOVES_SEEN && home.0 >= LOAD_MOVES_SEEN,
        "the lane's moves reached the daemon and the Board: {line}"
    );
    assert!(
        effort.0 >= LOAD_READS_SEEN && room.0 >= LOAD_READS_SEEN,
        "the Board read its effort and its room again: {line}"
    );
    let over = used.over(Budget::load());
    assert!(
        over.is_empty() && home.1 <= LOAD_READ && effort.1 <= LOAD_READ,
        "{line}: {over:?}"
    );
}

/// The variable of glibc's tunables (`verbs/daemon.rs`).
const TUNABLES_VAR: &str = "GLIBC_TUNABLES";

/// The value of `name` in the daemon's environment, as it runs now.
fn daemon_env(daemon: &crate::fixture::Spawned, name: &str) -> Option<String> {
    let environ = std::fs::read(format!("/proc/{}/environ", daemon.pid())).expect("its environ");
    environ
        .split(|byte| *byte == 0)
        .filter_map(|entry| std::str::from_utf8(entry).ok())
        .find_map(|entry| entry.strip_prefix(&format!("{name}=")).map(str::to_owned))
}

#[test]
fn the_daemon_runs_with_no_malloc_cache_per_thread() {
    // Ticket 41: glibc keeps what each thread freed where `malloc_trim`
    // never reaches it, so the daemon runs itself again with that cache
    // switched off, as it does with one arena.
    let fixture = crate::fixture::Fixture::new();
    let daemon = fixture.daemon();
    assert_eq!(
        daemon_env(&daemon, TUNABLES_VAR).as_deref(),
        Some("glibc.malloc.tcache_count=0")
    );
    assert_eq!(
        daemon_env(&daemon, "MALLOC_ARENA_MAX").as_deref(),
        Some("1")
    );
}

#[test]
fn the_daemon_keeps_the_tunables_it_was_started_with() {
    // Another tunable stays where it was; a setting of the cache gives way
    // to the daemon's own, at the end, where glibc reads the last.
    let fixture = crate::fixture::Fixture::builder()
        .env(
            TUNABLES_VAR,
            "glibc.malloc.tcache_count=7:glibc.malloc.top_pad=65536",
        )
        .build();
    let daemon = fixture.daemon();
    assert_eq!(
        daemon_env(&daemon, TUNABLES_VAR).as_deref(),
        Some("glibc.malloc.top_pad=65536:glibc.malloc.tcache_count=0")
    );
    // Started as it would start itself, it starts, in the environment it
    // was given.
    let fixture = crate::fixture::Fixture::builder()
        .env(TUNABLES_VAR, "glibc.malloc.tcache_count=0")
        .env("MALLOC_ARENA_MAX", "1")
        .build();
    let daemon = fixture.daemon();
    assert_eq!(
        daemon_env(&daemon, TUNABLES_VAR).as_deref(),
        Some("glibc.malloc.tcache_count=0")
    );
}

#[test]
fn the_check_fails_the_daemon_when_the_limit_is_lowered() {
    // A test-only budget, 1 kB below what the daemon at rest allocates and
    // no CPU at all: the same check fails it on `RssAnon`, in either build.
    let board = at_rest_board();
    let at_rest = measure(&board);
    eprintln!("{}", at_rest.line());
    let lowered = Budget {
        anon_kb: Some(at_rest.anon_kb - 1),
        cpu_percent: Some(0),
    };
    let over = at_rest.over(lowered);
    assert!(
        over.contains(&Over::Anon {
            kb: at_rest.anon_kb,
            limit_kb: at_rest.anon_kb - 1
        }),
        "{over:?}"
    );
    // A daemon at rest may use no tick of CPU, which no limit is below: the
    // CPU half is proven on the same memory with 200 ms used over 10 s.
    let busy = AtRest {
        cpu: Duration::from_millis(200),
        window: WINDOW,
        ..at_rest
    };
    assert_eq!(
        busy.over(Budget::idle())
            .into_iter()
            .filter(|o| matches!(o, Over::Cpu { .. }))
            .collect::<Vec<_>>(),
        [Over::Cpu {
            centi_percent: 200,
            limit_percent: RS9_CPU_PERCENT
        }]
    );
}
