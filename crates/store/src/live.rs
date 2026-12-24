//! `live_model` (VRB-13): the one way a verb or a route gets an effort's
//! model. It finds the effort (`crate::sources`, Legacy efforts included),
//! adds what only the live view and a device have, compiles it, and returns
//! the `EffortModel` or a named refusal: its kind and one line
//! ([`LiveRefused`], RS-5). No verb reads or compiles an effort itself, and
//! a projection such as a snapshot is built over it.
//!
//! What it reads beyond the effort's sources, each through its store
//! module's reader, called here up front so a ticket that fills one edits
//! no line of this file (ownership decision C15):
//!
//! - the device's display choices (`crate::display`; a verb has none);
//! - live only: the watchdog's rows and alarm (`crate::watch_state`), and
//!   the ETA's history and the system's zone (`crate::history`), from which
//!   the live model's ETA is computed after the compile
//!   (`agent_flow_compiler::eta`), its range kept by `crate::history`
//!   while neither it nor what it reads of the effort changed;
//! - for a room view: the room's staged set (`crate::staged`).
//!
//! The moment comes from the `Instance`'s clock (the test clock on a test
//! instance). The T3 facts come from the caller: the daemon's, or none when
//! it does not answer (VRB-6), so a down daemon never reads as a down main.
//! A verb's facts ([`live_model`]) carry only the projects T3's shell holds:
//! it reads the daemon's project cache (`crate::project_cache`) once and
//! puts it behind them, as the daemon does for its own compiles, so `show`
//! names a Project T3 removed, or one T3 has not shown since the daemon
//! restarted while T3 is away, as the Board does (ticket 24). With no facts
//! (the daemon down) it reads the cache only for the Projects T3 last
//! marked as its scratch "No project" one (ticket 39), so a stamp on it
//! counts as no stamp: the stamp, then the Repo name.

use std::cell::{OnceCell, RefCell};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use agent_flow_compiler::compile::{
    CompileError, Moment, Sources, WatchFacts, compile_room, compile_with_scratch, move_to,
    room_of, show_on,
};
use agent_flow_compiler::eta::{EtaModel, Learned, Past, eta_from};
use agent_flow_compiler::home::{EffortRow, LegacyRow};
use agent_flow_compiler::project::known_projects;
use agent_flow_schema::model::{AttentionItem, BrokenEffort, EffortModel, Eta, RoomView};
use agent_flow_schema::routes::DeviceId;
use agent_flow_schema::socket::T3Facts;
use agent_flow_schema::vocab::{EffortId, EpochMs, Line, ProjectId, RefusalKind, RoomNumber};

use jiff::tz::TimeZone;

use crate::history::History;
use crate::instance::{Instance, InstanceConfigError};
use crate::legacy::{self, Stamps};
use crate::sources::{self, FileTimes, file_times};
use crate::watch_state::WatchState;
use crate::{display, history, project_cache, staged, watch_state};

/// Why there is no model (RS-5): each one line, with its kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LiveRefused {
    /// No effort of this agent-flow, and no Legacy effort, has the id.
    #[error("no effort {effort}")]
    NoEffort {
        /// The effort asked.
        effort: EffortId,
    },
    /// The effort's folder holds Records but no readable manifest.
    #[error("effort {effort} is broken: {error}")]
    Broken {
        /// The effort.
        effort: EffortId,
        /// Why, in one line.
        error: Line,
    },
    /// The `Instance` refused a path or its clock.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
    /// The compiler refused the effort.
    #[error("{0}")]
    Compile(#[from] CompileError),
}

impl LiveRefused {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NoEffort { .. } => RefusalKind::NotFound,
            Self::Compile(err) => err.kind(),
            Self::Broken { .. } | Self::Instance(_) => RefusalKind::Internal,
        }
    }
}

/// The effort's live model, as a verb reads it: compiled now, with the T3
/// facts when the daemon answered, the project cache behind their projects
/// (see the module doc), and no device's display choices.
pub fn live_model(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
) -> Result<EffortModel, LiveRefused> {
    let cache = project_cache::read_project_cache(instance);
    let Some(facts) = facts else {
        return compiled(instance, effort, None, &cache.scratch(), None, None);
    };
    let facts = T3Facts {
        projects: known_projects(&facts.projects, &cache.facts()),
        ..facts.clone()
    };
    effort_model(instance, effort, Some(&facts), None, None)
}

/// The effort's model as `device` sees it: live when `at` is `None`, else
/// replayed at that moment (the Scrubber), when nothing live is read.
pub fn effort_model(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
    at: Option<EpochMs>,
    device: Option<&DeviceId>,
) -> Result<EffortModel, LiveRefused> {
    compiled(instance, effort, facts, &[], at, device)
}

/// [`effort_model`], `scratch` naming the Projects known to be T3's scratch
/// one besides the facts' marks (`compile_with_scratch`).
fn compiled(
    instance: &Instance,
    effort: &EffortId,
    facts: Option<&T3Facts>,
    scratch: &[ProjectId],
    at: Option<EpochMs>,
    device: Option<&DeviceId>,
) -> Result<EffortModel, LiveRefused> {
    let mut sources = effort_sources(instance, effort)?;
    if let Some(t) = at {
        sources.display = display::read_display(instance, device, effort);
        return Ok(compile_with_scratch(
            &sources,
            facts,
            scratch,
            Moment::At(t),
        )?);
    }
    let reads = Reads::of(instance);
    let mut model = live_of(sources, facts, scratch, &reads)?.model;
    show_on(&mut model, &display::read_display(instance, device, effort));
    Ok(model)
}

/// What the live compiles of one read share, each part read when a first
/// one asks: a `home` read lists the finished efforts and takes its moment
/// once, not once per effort (ticket 53). The watchdog's file, whose alarms
/// no reader may show late, is looked at again for each effort and read
/// again when it changed.
#[derive(Debug)]
pub struct Reads<'a> {
    instance: &'a Instance,
    now: OnceCell<EpochMs>,
    history: History<'a>,
    stamps: Stamps,
    watch: RefCell<Option<(FileTimes, WatchState)>>,
}

impl<'a> Reads<'a> {
    /// A read of `instance`, nothing read yet.
    pub fn of(instance: &'a Instance) -> Self {
        Self {
            instance,
            now: OnceCell::new(),
            history: History::of(instance),
            stamps: Stamps::default(),
            watch: RefCell::default(),
        }
    }

    /// The Instance it reads.
    pub const fn instance(&self) -> &'a Instance {
        self.instance
    }

    /// Home's Settled row of the Legacy effort `effort`
    /// (`crate::legacy::home_row`).
    pub fn legacy_row(&self, effort: &EffortId) -> Option<Result<LegacyRow, BrokenEffort>> {
        legacy::home_row(self.instance, effort, &self.stamps)
    }

    /// Its moment, which every effort it compiles is compiled at.
    fn now(&self) -> Result<EpochMs, InstanceConfigError> {
        if let Some(now) = self.now.get() {
            return Ok(*now);
        }
        let now = now(self.instance)?;
        Ok(*self.now.get_or_init(|| now))
    }

    /// What the watchdog keeps of `effort` now.
    fn watch_of(&self, effort: &EffortId) -> WatchFacts {
        // Taken before the read: a write during it is read at the next look.
        let times = file_times(&[self.instance.watchdog_state()]);
        let mut read = self.watch.borrow_mut();
        if let Some((read_at, state)) = read.as_ref()
            && *read_at == times
        {
            return state.facts_of(effort);
        }
        let state = watch_state::read_watch_state(self.instance);
        let facts = state.facts_of(effort);
        *read = Some((times, state));
        facts
    }
}

/// What a live compile of one effort of this agent-flow reads of the
/// Instance, told without opening a Record: the stamps of the effort's
/// files, and what the watchdog keeps of it. While it is unchanged, and so
/// is what the compile reads of T3's facts, a compile gives the same model
/// but for its moment and its ETA ([`Compiled::shown`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    files: FileTimes,
    watch: WatchFacts,
}

impl Seen {
    /// What a live compile of `effort` would read now. Taken before the
    /// read it is kept for, so a write during that read makes the next look
    /// compile again.
    pub fn now(effort: &EffortId, reads: &Reads<'_>) -> Result<Self, InstanceConfigError> {
        Ok(Self {
            files: sources::effort_times(reads.instance, effort)?,
            watch: reads.watch_of(effort),
        })
    }
}

/// An effort compiled live: what a reader keeps to show it again at a later
/// moment with no Record read.
#[derive(Debug)]
pub struct Compiled {
    /// Its model, as no device chose to see it, with its ETA then.
    pub model: EffortModel,
    /// What its ETA reads of its own Records.
    pub own: Arc<Learned>,
}

impl Compiled {
    /// The model as `device` sees it now: what [`effort_model`] gives while
    /// nothing the compile read changed.
    pub fn shown(
        &self,
        device: Option<&DeviceId>,
        reads: &Reads<'_>,
    ) -> Result<EffortModel, LiveRefused> {
        let mut model = self.model.clone();
        let now = reads.now()?;
        move_to(&mut model, now);
        if model.live {
            model.eta = eta_now(&model.effort, &EtaModel::of(&model), &self.own, now, reads);
        }
        let display = display::read_display(reads.instance, device, &model.effort);
        show_on(&mut model, &display);
        Ok(model)
    }

    /// One of its rooms' live view now, as [`live_room`] gives it: only the
    /// room's own Record and Sends are read. `None` when they cannot be: the
    /// effort's whole read says why.
    pub fn room(
        &self,
        room: &RoomNumber,
        environment_attention: &[AttentionItem],
        reads: &Reads<'_>,
    ) -> Result<Option<RoomView>, LiveRefused> {
        let effort = &self.model.effort;
        let Ok(source) = sources::read_room(reads.instance, effort, room) else {
            return Ok(None);
        };
        let staged = staged::read_staged(reads.instance, effort, room);
        let now = reads.now()?;
        Ok(Some(room_of(
            &self.model,
            &source,
            &staged,
            now,
            environment_attention,
        )?))
    }
}

/// `sources` compiled live now, as no device chose to see it: what
/// [`effort_model`] reads for one effort, for a reader that read its
/// Records already and compiles many over one `reads`.
pub fn compile_live(
    sources: Sources,
    facts: Option<&T3Facts>,
    reads: &Reads<'_>,
) -> Result<Compiled, LiveRefused> {
    live_of(sources, facts, &[], reads)
}

/// [`compile_live`], `scratch` as [`compiled`] takes it.
fn live_of(
    mut sources: Sources,
    facts: Option<&T3Facts>,
    scratch: &[ProjectId],
    reads: &Reads<'_>,
) -> Result<Compiled, LiveRefused> {
    let now = reads.now()?;
    sources.watch = Some(reads.watch_of(&sources.effort));
    let mut model = compile_with_scratch(&sources, facts, scratch, Moment::Live { now })?;
    let own = Arc::new(Learned::of(&sources));
    if model.live {
        model.eta = eta_now(&sources.effort, &EtaModel::of(&model), &own, now, reads);
    }
    Ok(Compiled { model, own })
}

/// Home's row of a live effort, kept since an earlier read as `row` with
/// its `own`: the same, its ETA worked out now.
pub fn row_now(
    row: &EffortRow,
    own: &Learned,
    reads: &Reads<'_>,
) -> Result<EffortRow, LiveRefused> {
    let mut row = row.clone();
    if let EffortRow::Shown(shown) = &mut row {
        let now = reads.now()?;
        shown.card.eta = eta_now(&shown.card.effort, &shown.eta_model(), own, now, reads);
    }
    Ok(row)
}

/// The ETA at `now` of the live effort `effort`, its range kept while what
/// it was worked out from stands. The finished efforts are read only for an
/// effort that is not Finished: the ETA of one that is reads none.
fn eta_now(
    effort: &EffortId,
    model: &EtaModel<'_>,
    own: &Learned,
    now: EpochMs,
    reads: &Reads<'_>,
) -> Option<Eta> {
    let none;
    let past = if model.finished {
        none = Past::at(Vec::new(), now, &TimeZone::UTC);
        &none
    } else {
        reads.history.at(now, &reads.stamps)
    };
    let mut asked = false;
    let eta = eta_from(model, own, past, |key, band| {
        asked = true;
        history::kept_band(reads.instance, effort, past.learned(), key, band)
    });
    if !asked {
        history::forget_band(reads.instance, effort);
    }
    eta
}

/// One room's live view (the `room` route): its Record, Sends and staged
/// set, and the "you are here" strip over `environment_attention`, the
/// Environment's items.
pub fn live_room(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    facts: Option<&T3Facts>,
    environment_attention: &[AttentionItem],
) -> Result<RoomView, LiveRefused> {
    let sources = effort_sources(instance, effort)?;
    let staged = staged::read_staged(instance, effort, room);
    let now = now(instance)?;
    Ok(compile_room(
        &sources,
        room,
        &staged,
        facts,
        now,
        environment_attention,
    )?)
}

/// The `Instance`'s clock in epoch milliseconds: the test clock on a test
/// instance that names one.
pub fn now(instance: &Instance) -> Result<EpochMs, InstanceConfigError> {
    let millis = instance
        .now()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    Ok(EpochMs(millis))
}

/// The effort's sources, or the named refusal for a missing or broken one.
pub fn effort_sources(instance: &Instance, effort: &EffortId) -> Result<Sources, LiveRefused> {
    match sources::find(instance, effort) {
        Some(Ok(sources)) => Ok(sources),
        Some(Err(broken)) => Err(LiveRefused::Broken {
            effort: broken.effort,
            error: broken.error,
        }),
        None => Err(LiveRefused::NoEffort {
            effort: effort.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use agent_flow_schema::vocab::Writer;
    use serde_json::{Value, json};

    use super::*;
    use crate::journal_write::{append_room_write, append_status_write};
    use crate::testing::{T0, TestHome, effort, op, opened, room, room_create};

    /// A missing effort and a broken one are named refusals, each one line
    /// with its kind (VRB-13).
    #[test]
    fn a_missing_or_broken_effort_is_a_named_refusal() {
        let home = TestHome::new();
        let i = &home.instance;
        let err = live_model(i, &effort("none-2026-12-12"), None).unwrap_err();
        assert_eq!(err.kind(), RefusalKind::NotFound);
        assert_eq!(err.to_string(), "no effort none-2026-12-12");

        home.put(&i.status_journal("bad-2026-12-12").unwrap(), "not json\n");
        let err = live_model(i, &effort("bad-2026-12-12"), None).unwrap_err();
        assert!(matches!(err, LiveRefused::Broken { .. }), "{err}");
        assert_eq!(err.kind(), RefusalKind::Internal);
        assert_eq!(
            err.to_string(),
            "effort bad-2026-12-12 is broken: main's Status Record, line 1: not JSON: expected ident at line 1 column 2"
        );
    }

    /// A good effort compiles live, carrying its ETA, and at a moment; a
    /// moment before its `open` is the compiler's refusal.
    #[test]
    fn a_good_effort_compiles_live_and_at_a_moment() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        let model = live_model(i, &e, None).unwrap();
        assert_eq!(model.effort, e);
        assert_eq!(
            model.eta.map(|eta| eta.text).as_deref(),
            Some("no agent work registered · build: no tickets yet")
        );
        let at = effort_model(i, &e, None, Some(EpochMs(T0)), None).unwrap();
        assert_eq!(at.effort, e);
        let err = effort_model(i, &e, None, Some(EpochMs(T0 - 1)), None).unwrap_err();
        assert!(matches!(err, LiveRefused::Compile(_)), "{err}");
        assert_eq!(err.kind(), RefusalKind::Invalid);
    }

    /// A room's live view, and the compiler's refusal for a room the effort
    /// does not have.
    #[test]
    fn a_rooms_live_view() {
        let home = TestHome::new();
        let i = &home.instance;
        let e = opened(&home, "acme-2026-12-12");
        append_room_write(i, &e, &room("04"), room_create("t-r4")).unwrap();
        assert!(live_room(i, &e, &room("04"), None, &[]).is_ok());
        let err = live_room(i, &e, &room("05"), None, &[]).unwrap_err();
        assert_eq!(err.kind(), RefusalKind::NotFound, "{err}");
    }

    const MIN: u64 = 60_000;
    const HOUR: u64 = 60 * MIN;

    /// Main's write of `op` to `e` at `at` on the test clock.
    fn main_at(home: &TestHome, e: &EffortId, at: u64, op_json: Value) {
        home.set_clock(at);
        append_status_write(&home.instance, e, &Writer::main(), op(op_json)).unwrap();
    }

    /// Effort `id` opened at `at`, its decisions `1..=n` recorded then.
    fn with_decisions(home: &TestHome, id: &str, at: u64, n: u32) -> EffortId {
        home.set_clock(at);
        let e = opened(home, id);
        for k in 1..=n {
            main_at(
                home,
                &e,
                at,
                json!({ "verb": "ticket", "path": format!("/r/.scratch/issues/{k:02}.md"),
                    "id": format!("decision:{k:02}"), "title": format!("Ticket {k:02}"),
                    "type": null, "blockers": [] }),
            );
        }
        e
    }

    /// Effort `id`, opened at `at`, three decisions taken 30m each from an
    /// hour in, merged 3h in.
    fn finished(home: &TestHome, id: &str, at: u64) -> EffortId {
        let e = with_decisions(home, id, at, 3);
        for k in 1..=3_u64 {
            let ticket = format!("decision:{k:02}");
            let claimed = at + HOUR + (k - 1) * 30 * MIN;
            main_at(
                home,
                &e,
                claimed,
                json!({ "verb": "state", "ticket": ticket, "state": "claimed" }),
            );
            main_at(
                home,
                &e,
                claimed + 30 * MIN,
                json!({ "verb": "state", "ticket": ticket,
                "state": "resolved", "resolution": { "kind": "terms-only" } }),
            );
        }
        let merged =
            json!({ "merged": { "at": at + 3 * HOUR, "url": "https://github.com/b/r/pull/9" } });
        home.put(
            &home.instance.pr_fact(e.as_str()).unwrap(),
            &merged.to_string(),
        );
        e
    }

    /// The range of a live model's ETA is worked out once while the history
    /// and the effort stand: a second compile keeps it, and its ETA is the
    /// same (ticket 40).
    #[test]
    fn a_second_model_with_an_unchanged_history_keeps_the_etas_range() {
        let home = TestHome::new();
        let i = &home.instance;
        finished(&home, "done-2026-12-10", T0);
        let own = with_decisions(&home, "acme-2026-12-12", T0 + 24 * HOUR, 2);
        home.set_clock(T0 + 25 * HOUR);
        let first = effort_model(i, &own, None, None, None).unwrap();
        assert!(
            first.eta.as_ref().is_some_and(|eta| eta.likely.is_some()),
            "{:?}",
            first.eta
        );
        assert_eq!(history::bands_worked_out(i, &own), 1);
        let second = effort_model(i, &own, None, None, None).unwrap();
        assert_eq!(second.eta, first.eta);
        assert_eq!(history::bands_worked_out(i, &own), 1);
        // Another finished effort is another history: worked out again.
        finished(&home, "done-2026-12-11", T0 + 4 * HOUR);
        home.set_clock(T0 + 25 * HOUR);
        effort_model(i, &own, None, None, None).unwrap();
        assert_eq!(history::bands_worked_out(i, &own), 2);
        // Finished, its ETA asks for no range: nothing is kept for it.
        let merged =
            json!({ "merged": { "at": T0 + 25 * HOUR, "url": "https://github.com/b/r/pull/10" } });
        home.put(&i.pr_fact(own.as_str()).unwrap(), &merged.to_string());
        effort_model(i, &own, None, None, None).unwrap();
        assert_eq!(history::bands_worked_out(i, &own), 0);
    }
}
