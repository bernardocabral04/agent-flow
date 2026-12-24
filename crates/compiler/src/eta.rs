//! The ETA (ADR 0004, amended 2026-10-12; spec "Crate: compiler", "The
//! verbs"): when the effort is likely done, with the range its own track
//! record gives. Computed for the live model only, after `crate::compile`,
//! from the compiled model (its Finished flag, liveness and Requires-attention
//! set) and the sources of this Environment's finished efforts (store's
//! history): it learns only from those, so a new Environment starts at "not
//! enough history yet". `text` is exactly what the Status band shows and
//! `agent-flow eta` prints.
//!
//! - **What is left**, per ticket kind: the open tickets over the kind's
//!   throughput, tickets finished per *active hour*. The rate is this
//!   effort's once it has [`OWN_FROM`] tickets of the kind that ended after
//!   being under way, else the median of the earlier finished efforts' (those
//!   opened before this one). A decision's rate includes Bernardo's answering,
//!   so his pace is in it. No rate for a kind with open tickets: "not enough
//!   history yet".
//! - **The build before it is planned** (no build ticket yet, some
//!   decision): as many build tickets as the earlier finished efforts had
//!   (their median), at their build rate: "build not planned yet: 14 tickets
//!   assumed".
//! - **Active time.** An effort is being worked between two of its writes
//!   (its Status Records' and its rooms' Records') no further apart than
//!   [`ACTIVE_GAP`]; a longer silence (a night, a quota stop) is not work.
//! - **Under way and ended.** A ticket is under way from its owner's first
//!   state write at or past claimed (a decision) or working (a build ticket),
//!   and ended at its owner's first terminal one (resolved or dropped; merged,
//!   cancelled or superseded). A write by a Record that did not own the ticket
//!   then does not count; a ticket's state at a moment is its owner's latest
//!   state write by then.
//! - **The calendar**: for each hour of the day, the share of it this
//!   effort and the finished efforts were being worked, out of the time one of
//!   them was open (first write to merge, or to now). The active work left is
//!   laid on it from now, so the finish is a time. Hours are the caller's
//!   zone's, as matt-board's were the server's: `store` reads the system
//!   zone and passes it in, so the compiler reads none (RS-16). In UTC (the
//!   fallback when no zone can be read) every clock time says so.
//! - **The correction and the range**: each finished effort is replayed at
//!   [`CALIBRATION_POINTS`] of its span, this same forecast made from what was
//!   known then, and set against when it really finished. The likely figure
//!   is divided by the typical miss (the median), and the 10th and 90th
//!   percentile misses give the 80% range. With fewer than
//!   [`MIN_CALIBRATION`] misses, [`DEFAULT_BAND`] stands in, with no
//!   correction. Worked out on every call: the compiler keeps nothing, but
//!   [`eta_from`] hands its caller the range's [`BandKey`], what it
//!   reads beyond the history, so a caller can keep the band and work it
//!   out again only when the key or the history changes.
//! - **Stalled** (the model's `stalled`): Main down (liveness says so), or
//!   Parked, nothing written for [`STALL_QUIET`] with nothing in the
//!   Requires-attention set, while work is left. The text then names the
//!   active work left, never a finish time: "Main down for 4d 9h · then ~11h
//!   of active work", "parked: nothing written for 3h · then …" (CONTEXT's
//!   words: never a "stalled effort").
//! - **The text**: "likely done Wed 14:00 (between today 18:00 and Thu 10:00)
//!   · ~11h of active work", then "waiting on you now: 2 rooms, 1 hard stop
//!   and Drill late" while the Requires-attention set holds any, then the
//!   build's planning state. A Finished effort has "no agent work left".
//!
//! Ported from matt-board's `server/src/compiler/eta.ts`, `eta-throughput.ts`
//! and `eta-progress.ts`, with four changes: it learns from the finished
//! efforts of this Environment only (the calendar too); the misses are not
//! cached in a file (the compiler does no IO); a ticket's state at a moment
//! is its owner's latest state write, with no conflict check; and a stall is
//! worded "Main down for …" or "parked: …", CONTEXT's terms.

use std::collections::BTreeMap;
use std::sync::Arc;

use agent_flow_schema::journal::Write;
use agent_flow_schema::model::{
    AlarmKind, AttentionItem, AttentionSubject, BannerKind, EffortModel, Eta, EtaPart,
    EtaStallReason, EtaStalled, EtaYourTime, Millis, age_text,
};
use agent_flow_schema::vocab::{AskKind, EffortId, EpochMs, TicketKind, TicketState};
use agent_flow_schema::words;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use strum::VariantArray;

use crate::compile::{Entry, Sources, fold_records};
use crate::graph::is_done;
use crate::ownership::{WriteKey, compare_writes, owner_at, tickets_of};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// This effort's own rate counts from this many finished tickets of a kind.
pub const OWN_FROM: usize = 3;
/// A silence longer than this is not active time *(spec choice; 1–3h score alike)*.
pub const ACTIVE_GAP: Millis = Millis(90 * MINUTE);
/// Nothing written this long, nothing waiting on Bernardo: stalled *(spec choice)*.
pub const STALL_QUIET: Millis = Millis(3 * HOUR);
/// Where each finished effort is replayed to calibrate the range.
pub const CALIBRATION_POINTS: [f64; 9] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
/// Fewer misses than this, and the range is [`DEFAULT_BAND`] *(spec choice)*.
pub const MIN_CALIBRATION: usize = 20;
/// With too few misses: no correction, and the 80% range matt-board's
/// backtest of 2026-10-12 measured (44 moments, 5 Finished efforts).
pub const DEFAULT_BAND: Band = Band {
    centre: 1.0,
    low: 0.3,
    high: 2.64,
};
/// The calendar's floor for an hour never worked yet, so a forecast always ends.
const CALENDAR_FLOOR: f64 = 0.02;
/// How far the calendar walks before giving up: a year.
const WALK_LIMIT: u64 = 365 * DAY;
/// The forecast's typical miss (likely / actual), and its 80% range as
/// multiples of the corrected likely figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// The median miss: the likely figure is divided by it.
    pub centre: f64,
    /// The optimistic end, as a multiple of the likely figure.
    pub low: f64,
    /// The pessimistic end, as a multiple of the likely figure.
    pub high: f64,
}

/// The live model's ETA: `model` compiled live from `sources`, learning from
/// `history`, this Environment's finished efforts, its hours and clock times
/// in `zone`. Pure; `None` when it has nothing to say: a model compiled at a
/// moment carries no ETA.
pub fn eta(
    model: &EffortModel,
    sources: &Sources,
    history: &[Sources],
    now: EpochMs,
    zone: &TimeZone,
) -> Option<Eta> {
    if !model.live {
        return None;
    }
    let history: Vec<Learned> = history.iter().map(Learned::of).collect();
    eta_learned(model, sources, &history, now, zone)
}

/// What the ETA learns from one effort: its open, every write's stamp, its
/// merge, and each ticket's kind and owned state changes. Built once from
/// the effort's sources, it is a few numbers a write, so a caller can keep
/// it for a finished effort in place of its Records (RS-9).
#[derive(Debug, Clone)]
pub struct Learned(Timeline);

impl Learned {
    /// What the ETA learns from `sources`.
    pub fn of(sources: &Sources) -> Self {
        Self(Timeline::of(sources))
    }
}

impl AsRef<Self> for Learned {
    fn as_ref(&self) -> &Self {
        self
    }
}

/// [`eta`], learning from `history` as each finished effort's [`Learned`]
/// (owned, or kept behind an `Arc`): the same ETA as [`eta`] over the same
/// efforts' sources.
pub fn eta_learned<H: AsRef<Learned>>(
    model: &EffortModel,
    sources: &Sources,
    history: &[H],
    now: EpochMs,
    zone: &TimeZone,
) -> Option<Eta> {
    if !model.live {
        return None;
    }
    let past = Past::at(history.iter().collect(), now, zone);
    let own = Learned::of(sources);
    eta_from(&EtaModel::of(model), &own, &past, |_, band| band())
}

/// What the range ([`Band`]) of an ETA reads beyond `history` itself: the
/// effort's own open, writes, tickets and merge up to the latest moment a
/// finished effort is replayed at (where its timeline enters the
/// calibration), which of the history is finished at `now`, and the zone.
/// Over the same `history`, an equal key is the same band, so a caller may
/// keep a band by its key and its history and compute it again only when
/// either changes: the ETA is exactly what [`eta_learned`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct BandKey {
    effort: EffortId,
    opened: Option<u64>,
    writes: Vec<u64>,
    tickets: Vec<TicketLine>,
    merged: Option<u64>,
    finished: Vec<bool>,
    zone: TimeZone,
}

/// The finished efforts an ETA learns from, as every ETA at one moment reads
/// them: each one's throughput then, and the hours they were worked and
/// open. A read of many efforts at one moment (home) works it out once and
/// hands it to each one's ETA ([`eta_from`]).
#[derive(Debug)]
pub struct Past<H> {
    then: Arc<Then<H>>,
    now: u64,
}

/// What [`Past`] works out.
#[derive(Debug)]
struct Then<H> {
    /// The efforts handed in, the merged ones alone.
    learned: Vec<H>,
    /// Each of them at that moment.
    reads: Vec<Read>,
    worked: Vec<Interval>,
    open: Vec<Interval>,
    /// The last thing that happened to any of them: from then on, every
    /// moment reads them the same.
    last: u64,
    zone: TimeZone,
}

impl<H: AsRef<Learned>> Past<H> {
    /// `history` at `now`, its hours in `zone`. Only a finished effort
    /// teaches: an open one handed in is ignored.
    pub fn at(mut history: Vec<H>, now: EpochMs, zone: &TimeZone) -> Self {
        history.retain(|learned| learned.as_ref().0.merged.is_some());
        let now = now.0;
        let timelines: Vec<&Timeline> = history.iter().map(|l| &l.as_ref().0).collect();
        let reads = timelines.iter().map(|t| t.read_at(now)).collect();
        let (worked, open) = hours_of(&timelines, now);
        let last = timelines.iter().map(|t| t.last_at()).max().unwrap_or(0);
        let then = Then {
            reads,
            worked,
            open,
            last,
            zone: zone.clone(),
            learned: history,
        };
        Self {
            then: Arc::new(then),
            now,
        }
    }

    /// The same efforts at `now`, with nothing worked out again; `None` when
    /// something happened to one of them after it or `now`, or when the hours
    /// are not `zone`'s.
    pub fn moved_to(&self, now: EpochMs, zone: &TimeZone) -> Option<Self> {
        let stands = self.then.last <= self.now.min(now.0) && self.then.zone == *zone;
        stands.then(|| Self {
            then: Arc::clone(&self.then),
            now: now.0,
        })
    }

    /// The efforts it was worked out from, in the order handed in: what a
    /// kept [`Band`] was worked out over.
    pub fn learned(&self) -> &[H] {
        &self.then.learned
    }

    /// Their timelines.
    fn timelines(&self) -> Vec<&Timeline> {
        self.learned().iter().map(|l| &l.as_ref().0).collect()
    }
}

/// What an ETA reads of the effort's live model; everything else it reads
/// of the effort is its own [`Learned`]. Neither moves with the clock, so a
/// caller that keeps both asks for the ETA again at a later moment with no
/// Record read ([`eta_from`]).
#[derive(Debug, Clone, Copy)]
pub struct EtaModel<'a> {
    /// The effort is Finished.
    pub finished: bool,
    /// What waits on Bernardo.
    pub attention: &'a [AttentionItem],
    /// Main down, since when.
    pub main_down_since: Option<EpochMs>,
}

impl<'a> EtaModel<'a> {
    /// What an ETA reads of `model`.
    pub fn of(model: &'a EffortModel) -> Self {
        Self {
            finished: model.flags.finished.is_some(),
            attention: &model.attention,
            main_down_since: main_down_since(model),
        }
    }
}

/// Since when main is down; `None` while it is live.
pub fn main_down_since(model: &EffortModel) -> Option<EpochMs> {
    model
        .liveness
        .as_ref()
        .filter(|live| !live.main_live)
        .and_then(|live| live.main_down_since)
}

/// The ETA, at the moment of `past`, of a live effort of which `model` and
/// `own` are kept: what [`eta_learned`] gives over the sources both came from.
/// Its range is `band`'s: handed the range's [`BandKey`] and the computation,
/// it returns the band, computed now or kept from an earlier call over the
/// same history with an equal key. Asked only when the ETA has a range to
/// give. The compiler itself keeps nothing.
pub fn eta_from<H: AsRef<Learned>>(
    model: &EtaModel<'_>,
    own: &Learned,
    past: &Past<H>,
    band: impl FnOnce(BandKey, &dyn Fn() -> Band) -> Band,
) -> Option<Eta> {
    let (now, then) = (past.now, &past.then);
    let zone = &then.zone;
    let itself = |l: &Learned| l.0.effort == own.0.effort;
    if then.learned.iter().any(|l| itself(l.as_ref())) {
        // An effort learns nothing from itself.
        let others = then.learned.iter().map(AsRef::as_ref);
        let others = others.filter(|l| !itself(l)).cloned().map(Arc::new);
        let past = Past::at(others.collect(), EpochMs(now), zone);
        return eta_from(model, own, &past, band);
    }
    let own = &own.0;
    let your_time = your_time_of(model.attention);
    let waiting = your_time_text(&your_time)
        .map(|yours| format!(" · waiting on you now: {yours}"))
        .unwrap_or_default();
    if model.finished {
        return Some(Eta {
            text: NO_WORK_LEFT.to_owned(),
            at: EpochMs(now),
            likely: Some(Millis(0)),
            optimistic: Some(Millis(0)),
            pessimistic: Some(Millis(0)),
            active: Some(Millis(0)),
            decision: EtaPart::Done,
            build: EtaPart::Done,
            your_time,
            stalled: None,
        });
    }
    let others = past.timelines();
    let priors: Vec<&Read> = others
        .iter()
        .zip(&then.reads)
        .filter(|(theirs, _)| opened_before(theirs, own))
        .map(|(_, read)| read)
        .collect();
    let work = work_left(&own.read_at(now), &priors);
    let moving = [&work.decision, &work.build]
        .iter()
        .any(|p| !matches!(p, EtaPart::Done | EtaPart::NoTicketsYet));
    let stalled = if moving {
        stall_of(own, model, now)
    } else {
        None
    };
    let build = build_text(&work.build);
    let mut out = Eta {
        text: String::new(),
        at: EpochMs(now),
        likely: None,
        optimistic: None,
        pessimistic: None,
        active: work.active.map(Millis),
        decision: work.decision.clone(),
        build: work.build.clone(),
        your_time,
        stalled: stalled.clone(),
    };
    let Some(active) = work.active else {
        let head = stalled
            .as_ref()
            .map(|s| format!("{} · then ", stall_text(s, now)))
            .unwrap_or_default();
        out.text = format!("{head}{NOT_ENOUGH_HISTORY}{waiting}{build}");
        return Some(out);
    };
    if active == 0 {
        let any_done =
            matches!(work.decision, EtaPart::Done) || matches!(work.build, EtaPart::Done);
        let head = if any_done {
            NO_WORK_LEFT
        } else {
            "no agent work registered"
        };
        out.likely = Some(Millis(0));
        out.optimistic = Some(Millis(0));
        out.pessimistic = Some(Millis(0));
        out.text = format!("{head}{waiting}{build}");
        return Some(out);
    }
    // The raw forecast, corrected by how it has typically missed.
    let band = band(band_key(own, &others, &then.reads, zone), &|| {
        band_of(own, &others, now, zone)
    });
    let (mut worked, mut open) = hours_of(&[own], now);
    worked.extend_from_slice(&then.worked);
    open.extend_from_slice(&then.open);
    let calendar = calendar_from(&union(worked), &union(open), zone);
    let raw = on_calendar(now, active, &calendar, zone);
    let likely = round(raw / band.centre);
    let optimistic = round(likely as f64 * band.low);
    let pessimistic = round(likely as f64 * band.high);
    out.likely = Some(Millis(likely));
    out.optimistic = Some(Millis(optimistic));
    out.pessimistic = Some(Millis(pessimistic));
    let work_words = format!("{} of active work", roughly(active));
    let head = match &stalled {
        None => format!(
            "likely done {} (between {} and {}) · {work_words}",
            when_text(now + likely, now, zone),
            when_text(now + optimistic, now, zone),
            when_text(now + pessimistic, now, zone),
        ),
        Some(s) => format!("{} · then {work_words}", stall_text(s, now)),
    };
    out.text = format!("{head}{waiting}{build}");
    Some(out)
}

const NO_WORK_LEFT: &str = "no agent work left";
const NOT_ENOUGH_HISTORY: &str = "not enough history yet";

// ---------------------------------------------------------------------------
// Words

/// How long something has lasted: the model's [`age_text`], so an ETA and a
/// Banner never word the same span two ways (CHIP-10).
pub fn duration_text(ms: u64) -> String {
    age_text(Millis(ms))
}

/// Roughly, for an amount of active work: "~11h", "~40m", "~2d", in
/// `words.rs`'s age units.
fn roughly(ms: u64) -> String {
    let f = ms as f64;
    if ms < HOUR {
        format!("~{}{}", round(f / MINUTE as f64).max(1), words::AGE_MINUTES)
    } else if ms < 48 * HOUR {
        format!("~{}{}", round(f / HOUR as f64), words::AGE_HOURS)
    } else {
        format!("~{}{}", round(f / DAY as f64), words::AGE_DAYS)
    }
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A moment in `zone`, to the half hour: "today 14:00", "tomorrow 09:30",
/// "Wed 14:00", or "Oct 21" a week out or more ("Jan 3 2027" in another
/// year). In UTC a clock time says so: "today 14:00 UTC".
pub fn when_text(t: u64, now: u64, zone: &TimeZone) -> String {
    // To the half hour: the forecast is no finer than that.
    let half = 30 * MINUTE;
    let t = round(t as f64 / half as f64) * half;
    let (Some(at), Some(today)) = (civil(t, zone), civil(now, zone)) else {
        return String::new();
    };
    let days = today
        .date()
        .until(at.date())
        .map_or(0, |span| span.get_days());
    let utc = if is_utc(zone) { " UTC" } else { "" };
    let clock = format!("{:02}:{:02}{utc}", at.hour(), at.minute());
    if days <= 0 {
        return format!("today {clock}");
    }
    if days == 1 {
        return format!("tomorrow {clock}");
    }
    if days < 7 {
        let weekday = WEEKDAYS
            .get(usize::from(
                at.weekday().to_monday_zero_offset().unsigned_abs(),
            ))
            .copied()
            .unwrap_or_default();
        return format!("{weekday} {clock}");
    }
    let month = MONTHS
        .get(usize::from(at.month().unsigned_abs()).saturating_sub(1))
        .copied()
        .unwrap_or_default();
    let year = if at.year() == today.year() {
        String::new()
    } else {
        format!(" {}", at.year())
    };
    format!("{month} {}{year}", at.day())
}

/// An epoch moment as a civil time in `zone`.
fn civil(t: u64, zone: &TimeZone) -> Option<jiff::civil::DateTime> {
    Some(zone.to_datetime(timestamp(t)?))
}

/// An epoch moment as a jiff timestamp.
fn timestamp(t: u64) -> Option<Timestamp> {
    Timestamp::from_millisecond(i64::try_from(t).ok()?).ok()
}

/// Whether `zone` is UTC: the fallback when no system zone can be read.
fn is_utc(zone: &TimeZone) -> bool {
    *zone == TimeZone::UTC || matches!(zone.iana_name(), Some("UTC" | "Etc/UTC"))
}

/// "N thing" or "N things".
fn counted(n: u32, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// The rooms, the asks, the permission prompts and the alarm in the
/// Requires-attention set.
fn your_time_of(attention: &[AttentionItem]) -> EtaYourTime {
    let mut out = EtaYourTime {
        rooms: 0,
        asks: Vec::new(),
        prompts: 0,
        alarm: None,
    };
    for item in attention {
        match &item.subject {
            AttentionSubject::Room { .. } => out.rooms += 1,
            AttentionSubject::Ask { ask_kind, .. } => out.asks.push(*ask_kind),
            AttentionSubject::Prompt { .. } => out.prompts += 1,
            AttentionSubject::Down { .. } => {
                out.alarm.get_or_insert(AlarmKind::MainDown);
            }
            AttentionSubject::Late { .. } => {
                out.alarm.get_or_insert(AlarmKind::DrillLate);
            }
        }
    }
    out
}

/// "2 rooms, 1 hard stop and Drill late"; `None` when nothing waits.
fn your_time_text(yours: &EtaYourTime) -> Option<String> {
    let mut parts = Vec::new();
    if yours.rooms > 0 {
        parts.push(counted(yours.rooms, "room"));
    }
    for kind in AskKind::VARIANTS {
        let n = yours.asks.iter().filter(|a| *a == kind).count();
        if n > 0 {
            parts.push(counted(
                u32::try_from(n).unwrap_or(u32::MAX),
                words::ask_kind_word(*kind),
            ));
        }
    }
    if yours.prompts > 0 {
        parts.push(counted(yours.prompts, "permission prompt"));
    }
    if let Some(alarm) = yours.alarm {
        parts.push(words::banner_title(alarm_banner(alarm)).to_owned());
    }
    let (last, rest) = parts.split_last()?;
    Some(if rest.is_empty() {
        last.clone()
    } else {
        format!("{} and {last}", rest.join(", "))
    })
}

/// The Banner an alarm kind shows as, whose title names it.
const fn alarm_banner(alarm: AlarmKind) -> BannerKind {
    match alarm {
        AlarmKind::MainDown => BannerKind::MainDown,
        AlarmKind::DrillLate => BannerKind::DrillLate,
    }
}

fn build_text(build: &EtaPart) -> String {
    match build {
        EtaPart::NoTicketsYet => " · build: no tickets yet".to_owned(),
        EtaPart::Assumed { tickets, .. } => format!(
            " · build not planned yet: {} assumed",
            counted(*tickets, "ticket")
        ),
        EtaPart::Estimate { .. } | EtaPart::InsufficientData | EtaPart::Done => String::new(),
    }
}

fn stall_text(stalled: &EtaStalled, now: u64) -> String {
    let lasted = duration_text(now.saturating_sub(stalled.since.0));
    match stalled.reason {
        EtaStallReason::MainDown => {
            format!("{} for {lasted}", words::banner_title(BannerKind::MainDown))
        }
        EtaStallReason::Quiet => format!("parked: nothing written for {lasted}"),
    }
}

/// Main down by liveness; else quiet for [`STALL_QUIET`] with nothing waiting
/// on Bernardo; else not stalled.
fn stall_of(own: &Timeline, model: &EtaModel<'_>, now: u64) -> Option<EtaStalled> {
    if let Some(since) = model.main_down_since {
        return Some(EtaStalled {
            reason: EtaStallReason::MainDown,
            since,
        });
    }
    let last = own.writes.iter().copied().filter(|w| *w <= now).max()?;
    (model.attention.is_empty() && last > 0 && now.saturating_sub(last) >= STALL_QUIET.0).then_some(
        EtaStalled {
            reason: EtaStallReason::Quiet,
            since: EpochMs(last),
        },
    )
}

// ---------------------------------------------------------------------------
// One effort as the forecast reads it

/// One ticket's history, as its owner wrote it: what a [`BandKey`] keeps
/// of each of the effort's own tickets.
#[derive(Debug, Clone, PartialEq)]
struct TicketLine {
    kind: TicketKind,
    /// When it was first recorded.
    since: u64,
    /// Its owner's state writes, in the write order.
    states: Vec<(u64, TicketState)>,
}

/// One ticket of a [`Timeline`], its owner's state writes a run of the
/// timeline's.
#[derive(Debug, Clone, Copy)]
struct Ticket {
    kind: TicketKind,
    /// When it was first recorded.
    since: u64,
    /// Where its run ends in [`Timeline::states`]; it begins where the run
    /// of the ticket before it ends.
    states_end: usize,
}

/// One ticket of a [`Timeline`] with its owner's state writes, in the
/// write order.
#[derive(Debug, Clone, Copy)]
struct TicketRead<'a> {
    kind: TicketKind,
    since: u64,
    states: &'a [(u64, TicketState)],
}

/// One effort, read once: its writes, its open, its merge and its tickets.
///
/// Beside its id it is three lists of numbers, each of its exact length,
/// whatever the effort's tickets: a caller keeps one for each finished effort for a
/// process's life ([`Learned`]), built while the effort's Records are still
/// read in, and a list a ticket left as many small allocations among them
/// as the effort had tickets, each holding the page it sat on after the
/// Records were freed (RS-9, ticket 41: 3.5 MB held by 0.8 MB of them over
/// the live Instance's 45 finished Legacy efforts).
#[derive(Debug, Clone)]
struct Timeline {
    effort: EffortId,
    /// The `open` write's time.
    opened: Option<u64>,
    /// Every write to its Records, in order.
    writes: Vec<u64>,
    /// When its PR merged.
    merged: Option<u64>,
    /// Its tickets, in [`tickets_of`]'s order.
    tickets: Vec<Ticket>,
    /// Every ticket's state writes by its owner, ticket after ticket, each
    /// ticket's in the write order ([`Ticket::states_end`]).
    states: Vec<(u64, TicketState)>,
}

/// One ticket at a moment.
#[derive(Debug, Clone, Copy)]
struct Progress {
    kind: TicketKind,
    /// Its state then ends it: no work left.
    terminal: bool,
    started: Option<u64>,
    ended: Option<u64>,
}

/// One effort at a moment, as the forecast reads it.
#[derive(Debug, Clone)]
struct Read {
    progress: Vec<Progress>,
    rate: BTreeMap<TicketKind, f64>,
    finished: bool,
}

const fn started(kind: TicketKind, state: TicketState) -> bool {
    match kind {
        TicketKind::Decision => matches!(state, TicketState::Claimed | TicketState::Resolved),
        TicketKind::Build => matches!(
            state,
            TicketState::Working
                | TicketState::Blocked
                | TicketState::Ready
                | TicketState::Accepted
                | TicketState::Merged
        ),
    }
}

impl Timeline {
    fn of(sources: &Sources) -> Self {
        let mut writes: Vec<u64> = sources
            .status_sources()
            .flat_map(|s| s.journal.iter().filter_map(stamp_of))
            .chain(
                sources
                    .rooms
                    .iter()
                    .flat_map(|r| r.record.iter().filter_map(stamp_of)),
            )
            .collect();
        writes.sort_unstable();
        let set = fold_records(sources, None).set;
        let opened = set.main.open.as_ref().map(|o| o.at.0);
        let mut sound: Vec<(
            WriteKey<'_>,
            &agent_flow_schema::vocab::TicketId,
            TicketState,
        )> = Vec::new();
        for record in set.records() {
            for w in &record.state_log {
                let at = w.record.at;
                if w.record.writer == owner_at(&set.main, &w.ticket, Some(at)) {
                    sound.push((
                        WriteKey {
                            at,
                            writer: &w.record.writer,
                            seq: w.seq,
                        },
                        &w.ticket,
                        w.record.state,
                    ));
                }
            }
        }
        sound.sort_by(|a, b| compare_writes(a.0, b.0));
        let mut states: Vec<(u64, TicketState)> = Vec::with_capacity(sound.len());
        let mut tickets: Vec<Ticket> = tickets_of(&set)
            .into_iter()
            .map(|(id, header)| {
                states.extend(
                    sound
                        .iter()
                        .filter(|(_, t, _)| **t == id)
                        .map(|(key, _, state)| (key.at.0, *state)),
                );
                Ticket {
                    kind: id.kind(),
                    since: header.since.0,
                    states_end: states.len(),
                }
            })
            .collect();
        // Each list at its exact length: a kept timeline holds no spare.
        writes.shrink_to_fit();
        tickets.shrink_to_fit();
        states.shrink_to_fit();
        Timeline {
            effort: sources.effort.clone(),
            opened,
            writes,
            merged: sources.pr.merged.as_ref().map(|m| m.at.0),
            tickets,
            states,
        }
    }

    /// Its tickets, each with its owner's state writes.
    fn tickets(&self) -> impl Iterator<Item = TicketRead<'_>> + '_ {
        let mut from = 0;
        self.tickets.iter().map(move |ticket| {
            let states = self.states.get(from..ticket.states_end).unwrap_or_default();
            from = ticket.states_end;
            TicketRead {
                kind: ticket.kind,
                since: ticket.since,
                states,
            }
        })
    }

    /// When it opened: its `open` write, else its first write.
    fn opened_at(&self) -> Option<u64> {
        self.opened.or_else(|| self.writes.first().copied())
    }

    /// Its tickets as they stood at `t`.
    fn progress_at(&self, t: u64) -> Vec<Progress> {
        self.tickets()
            .filter(|ticket| ticket.since <= t)
            .map(|ticket| {
                let by_then = || ticket.states.iter().filter(|(at, _)| *at <= t);
                Progress {
                    kind: ticket.kind,
                    terminal: by_then().next_back().is_some_and(|(_, s)| is_done(*s)),
                    started: by_then()
                        .find(|(_, s)| started(ticket.kind, *s))
                        .map(|(at, _)| *at),
                    ended: by_then().find(|(_, s)| is_done(*s)).map(|(at, _)| *at),
                }
            })
            .collect()
    }

    /// The last moment anything of it happened: from then on it reads the
    /// same at every moment, once merged.
    fn last_at(&self) -> u64 {
        let writes = self.writes.last().copied();
        let tickets = self.tickets.iter().map(|ticket| ticket.since);
        let states = self.states.iter().map(|(at, _)| *at);
        let once = writes.into_iter().chain(self.merged).chain(self.opened);
        once.chain(tickets).chain(states).max().unwrap_or(0)
    }

    /// Its writes at or before `t`.
    fn writes_by(&self, t: u64) -> impl Iterator<Item = u64> + '_ {
        self.writes.iter().copied().take_while(move |w| *w <= t)
    }

    /// It as the forecast reads it at `now`.
    fn read_at(&self, now: u64) -> Read {
        let progress = self.progress_at(now);
        let active = active_of(&self.writes_by(now).collect::<Vec<_>>());
        let rate = TicketKind::VARIANTS
            .iter()
            .filter_map(|kind| {
                rate_of(&progress, &active, *kind, now, OWN_FROM).map(|r| (*kind, r))
            })
            .collect();
        Read {
            finished: self.merged.is_some_and(|m| m <= now) && !progress.is_empty(),
            progress,
            rate,
        }
    }
}

/// A journal line's time, when it was read.
fn stamp_of<Op>(entry: &Entry<Write<Op>>) -> Option<u64> {
    match entry {
        Entry::Read { read, .. } => Some(read.write.at.0),
        Entry::Broken { .. } => None,
    }
}

/// The efforts among `others` opened before `own`.
fn earlier_than<'t>(
    others: &'t [&'t Timeline],
    own: &'t Timeline,
) -> impl Iterator<Item = &'t Timeline> {
    others
        .iter()
        .copied()
        .filter(move |o| opened_before(o, own))
}

/// Whether `other`, another effort, was opened before `own`.
fn opened_before(other: &Timeline, own: &Timeline) -> bool {
    other.effort != own.effort
        && match (other.opened_at(), own.opened_at()) {
            (Some(theirs), Some(mine)) => theirs < mine,
            _ => false,
        }
}

// ---------------------------------------------------------------------------
// Throughput and what is left

type Interval = (u64, u64);

/// The intervals between consecutive writes no further apart than [`ACTIVE_GAP`].
fn active_of(writes: &[u64]) -> Vec<Interval> {
    writes
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] if b > a && b - a <= ACTIVE_GAP.0 => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// The union of intervals, merged and in order.
fn union(mut intervals: Vec<Interval>) -> Vec<Interval> {
    intervals.sort_unstable();
    let mut out: Vec<Interval> = Vec::new();
    for (a, b) in intervals {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ if b > a => out.push((a, b)),
            _ => {}
        }
    }
    out
}

/// Tickets of `kind` ended after being under way, per active hour while
/// that kind was under way; `None` with fewer than `min` or no such time.
fn rate_of(
    progress: &[Progress],
    active: &[Interval],
    kind: TicketKind,
    now: u64,
    min: usize,
) -> Option<f64> {
    let mine: Vec<&Progress> = progress.iter().filter(|p| p.kind == kind).collect();
    // A ticket closed without ever being under way (dropped at a re-plan) is not throughput.
    let done = mine
        .iter()
        .filter(|p| p.terminal && p.started.is_some())
        .count();
    if done < min {
        return None;
    }
    let under_way = union(
        mine.iter()
            .filter_map(|p| p.started.map(|s| (s, p.ended.unwrap_or(now))))
            .collect(),
    );
    let mut time = 0_u64;
    for (a, b) in active {
        for (c, d) in &under_way {
            time += (*b).min(*d).saturating_sub((*a).max(*c));
        }
    }
    (time > 0).then(|| done as f64 / (time as f64 / HOUR as f64))
}

/// The median; with an even count, the mean of the two middle values.
fn median(mut xs: Vec<f64>) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    let mid = xs.len() / 2;
    if xs.len() % 2 == 1 {
        xs.get(mid).copied()
    } else {
        Some((xs.get(mid - 1)? + xs.get(mid)?) / 2.0)
    }
}

/// Each kind's part, and the active time left (`None` when some part has no rate).
struct WorkLeft {
    decision: EtaPart,
    build: EtaPart,
    active: Option<u64>,
}

fn work_left(own: &Read, priors: &[&Read]) -> WorkLeft {
    let part = |kind: TicketKind| -> EtaPart {
        let rate = own.rate.get(&kind).copied().or_else(|| {
            median(
                priors
                    .iter()
                    .filter_map(|p| p.rate.get(&kind).copied())
                    .collect(),
            )
        });
        let mine: Vec<&Progress> = own.progress.iter().filter(|p| p.kind == kind).collect();
        if mine.is_empty() {
            // The build before it is planned: as many as the earlier finished
            // efforts had, once some decision exists.
            let any_decision = own.progress.iter().any(|p| p.kind == TicketKind::Decision);
            if kind != TicketKind::Build || !any_decision {
                return EtaPart::NoTicketsYet;
            }
            let builds = median(
                priors
                    .iter()
                    .filter(|p| p.finished)
                    .map(|p| {
                        p.progress
                            .iter()
                            .filter(|t| t.kind == TicketKind::Build)
                            .count() as f64
                    })
                    .collect(),
            );
            return match (builds.map(round), rate) {
                (Some(n), Some(rate)) if n > 0 => EtaPart::Assumed {
                    tickets: u32::try_from(n).unwrap_or(u32::MAX),
                    active: Millis(round(n as f64 / rate * HOUR as f64)),
                },
                _ => EtaPart::NoTicketsYet,
            };
        }
        let open = mine.iter().filter(|p| !p.terminal).count();
        if open == 0 {
            return EtaPart::Done;
        }
        let Some(rate) = rate else {
            return EtaPart::InsufficientData;
        };
        EtaPart::Estimate {
            tickets: u32::try_from(open).unwrap_or(u32::MAX),
            active: Millis(round(open as f64 / rate * HOUR as f64)),
        }
    };
    let (decision, build) = (part(TicketKind::Decision), part(TicketKind::Build));
    let active_of = |p: &EtaPart| match p {
        EtaPart::Estimate { active, .. } | EtaPart::Assumed { active, .. } => Some(active.0),
        EtaPart::InsufficientData => None,
        EtaPart::NoTicketsYet | EtaPart::Done => Some(0),
    };
    let active = active_of(&decision)
        .zip(active_of(&build))
        .map(|(a, b)| a + b);
    WorkLeft {
        decision,
        build,
        active,
    }
}

// ---------------------------------------------------------------------------
// The calendar

/// The hour of the day `t` falls in, in `zone`, and the time from `t` to
/// that hour's end.
fn local_hour(t: u64, zone: &TimeZone) -> (usize, u64) {
    let offset = timestamp(t).map_or(0, |at| i64::from(zone.to_offset(at).seconds()) * 1000);
    let local = (i128::from(t) + i128::from(offset)).rem_euclid(i128::from(DAY));
    let into = u64::try_from(local).unwrap_or(0);
    (
        usize::try_from(into / HOUR).unwrap_or(0) % 24,
        HOUR - into % HOUR,
    )
}

/// For each hour of the day, the share of it the efforts were worked, over
/// the time one of them was open, before `now`.
fn calendar_of(efforts: &[&Timeline], now: u64, zone: &TimeZone) -> [f64; 24] {
    let (worked, open) = hours_of(efforts, now);
    calendar_from(&worked, &open, zone)
}

/// When some of `efforts` was worked before `now`, and when some was open
/// (its first write to its merge, or to now: a day with no effort is not a
/// day off).
fn hours_of(efforts: &[&Timeline], now: u64) -> (Vec<Interval>, Vec<Interval>) {
    let worked = union(
        efforts
            .iter()
            .flat_map(|e| active_of(&e.writes_by(now).collect::<Vec<_>>()))
            .collect(),
    );
    let open = union(
        efforts
            .iter()
            .filter_map(|e| {
                let first = e.writes_by(now).next()?;
                let end = e.merged.filter(|m| *m <= now).unwrap_or(now);
                (end > first).then_some((first, end))
            })
            .collect(),
    );
    (worked, open)
}

/// The calendar of efforts `worked` and `open` at those intervals.
fn calendar_from(worked: &[Interval], open: &[Interval], zone: &TimeZone) -> [f64; 24] {
    let (worked, open) = (bin_hours(worked, zone), bin_hours(open, zone));
    let mut out = [0.0; 24];
    for (h, share) in out.iter_mut().enumerate() {
        let (w, o) = (worked[h], open[h]);
        if o > 0 {
            *share = (w as f64 / o as f64).min(1.0);
        }
    }
    out
}

/// Milliseconds of `intervals` in each hour of the day, in `zone`.
fn bin_hours(intervals: &[Interval], zone: &TimeZone) -> [u64; 24] {
    let mut bins = [0_u64; 24];
    for (a, b) in intervals {
        let mut x = *a;
        while x < *b {
            let (hour, to_next) = local_hour(x, zone);
            let next = (*b).min(x + to_next);
            bins[hour] += next - x;
            x = next;
        }
    }
    bins
}

/// Wall time from `now` until `active` ms of work is done at the calendar's
/// rate, unrounded: the caller rounds once.
fn on_calendar(now: u64, active: u64, calendar: &[f64; 24], zone: &TimeZone) -> f64 {
    let mut left = active as f64;
    let mut x = now;
    while left > 0.0 && x - now < WALK_LIMIT {
        let (hour, to_next) = local_hour(x, zone);
        let next = x + to_next;
        let rate = calendar[hour].max(CALENDAR_FLOOR);
        let can = (next - x) as f64 * rate;
        if can >= left {
            return (x - now) as f64 + left / rate;
        }
        left -= can;
        x = next;
    }
    (x - now) as f64
}

// ---------------------------------------------------------------------------
// The range, from the forecast's own track record

/// The likely finish, in wall time from `now`, for `own` among `others`
/// (no range, no stall); `None` with no rate.
fn forecast(own: &Timeline, others: &[&Timeline], now: u64, zone: &TimeZone) -> Option<f64> {
    let priors: Vec<Read> = earlier_than(others, own).map(|t| t.read_at(now)).collect();
    let priors: Vec<&Read> = priors.iter().collect();
    let active = work_left(&own.read_at(now), &priors).active?;
    let mut all = vec![own];
    all.extend(others.iter().copied());
    Some(on_calendar(
        now,
        active,
        &calendar_of(&all, now, zone),
        zone,
    ))
}

/// The span a finished effort is replayed over to calibrate the range: its
/// first write, and its tickets' last end (or start); `None` when it is not
/// merged or has no ticket or no write, so it is never replayed.
fn calibration_span(s: &Timeline) -> Option<(u64, u64)> {
    s.merged?;
    let whole = s.progress_at(u64::MAX);
    if whole.is_empty() {
        return None;
    }
    let end = whole
        .iter()
        .map(|t| t.ended.or(t.started).unwrap_or(0))
        .max()
        .unwrap_or(0);
    Some((s.writes.first().copied()?, end))
}

/// The moment the effort `s` is replayed at for calibration point `f`.
fn calibration_moment(start: u64, end: u64, f: f64) -> u64 {
    start + round(end.saturating_sub(start) as f64 * f)
}

/// How the forecast missed on one finished effort: likely / actual at each
/// calibration point, made from what was known then.
fn misses_of(s: &Timeline, others: &[&Timeline], zone: &TimeZone) -> Vec<f64> {
    let mut out = Vec::new();
    let Some((start, end)) = calibration_span(s) else {
        return out;
    };
    for f in CALIBRATION_POINTS {
        let t = calibration_moment(start, end, f);
        if s.progress_at(t).iter().all(|p| p.terminal) {
            continue;
        }
        if let Some(likely) = forecast(s, others, t, zone)
            && likely > 0.0
            && end > t
        {
            out.push(likely / (end - t) as f64);
        }
    }
    out
}

/// The 80% range as multiples of the likely figure, from the misses on the
/// finished efforts among `others`.
fn band_of(own: &Timeline, others: &[&Timeline], now: u64, zone: &TimeZone) -> Band {
    let mut m: Vec<f64> = Vec::new();
    for s in others {
        if !s.read_at(now).finished {
            continue;
        }
        let rest: Vec<&Timeline> = std::iter::once(own)
            .chain(others.iter().copied().filter(|o| o.effort != s.effort))
            .collect();
        m.extend(
            misses_of(s, &rest, zone)
                .into_iter()
                .filter(|x| x.is_finite() && *x > 0.0),
        );
    }
    if m.len() < MIN_CALIBRATION {
        return DEFAULT_BAND;
    }
    let Some(centre) = median(m.clone()) else {
        return DEFAULT_BAND;
    };
    let mut r: Vec<f64> = m.iter().map(|x| x / centre).collect();
    r.sort_by(f64::total_cmp);
    let q = |p: f64| {
        let i = ((p * r.len() as f64).floor() as usize).min(r.len() - 1);
        r.get(i).copied().unwrap_or(1.0)
    };
    // actual = likely / miss: the low end divides by the 90th percentile
    // miss, the high end by the 10th.
    Band {
        centre,
        low: (1.0 / q(0.9)).min(1.0),
        high: (1.0 / q(0.1)).max(1.0),
    }
}

/// What [`band_of`] reads of `own`, `others`, `now` (when each of `others`
/// reads as in `reads`) and `zone` beyond the
/// others' timelines themselves (see [`BandKey`]). `own` enters the band
/// only through the replays of the finished efforts, each at a moment no
/// later than the latest [`calibration_moment`], so of `own` the key keeps
/// what those replays read: its open, its id, and its writes, tickets,
/// states and merge up to that moment.
fn band_key(own: &Timeline, others: &[&Timeline], reads: &[Read], zone: &TimeZone) -> BandKey {
    let finished: Vec<bool> = reads.iter().map(|read| read.finished).collect();
    let horizon = others
        .iter()
        .zip(&finished)
        .filter(|(_, finished)| **finished)
        .filter_map(|(s, _)| calibration_span(s))
        .flat_map(|(start, end)| {
            CALIBRATION_POINTS
                .iter()
                .map(move |f| calibration_moment(start, end, *f))
        })
        .max();
    let by = |t: u64| horizon.is_some_and(|h| t <= h);
    BandKey {
        effort: own.effort.clone(),
        opened: own.opened_at(),
        writes: own.writes.iter().copied().filter(|w| by(*w)).collect(),
        tickets: own
            .tickets()
            .filter(|ticket| by(ticket.since))
            .map(|ticket| TicketLine {
                kind: ticket.kind,
                since: ticket.since,
                states: ticket
                    .states
                    .iter()
                    .copied()
                    .filter(|(at, _)| by(*at))
                    .collect(),
            })
            .collect(),
        merged: own.merged.filter(|m| by(*m)),
        finished,
        zone: zone.clone(),
    }
}

/// A non-negative figure rounded to the nearest whole millisecond (or count).
fn round(x: f64) -> u64 {
    if x.is_finite() && x > 0.0 {
        x.round() as u64
    } else {
        0
    }
}

/// The table tests, and the effort builder `crate::snapshot`'s tests share.
#[cfg(test)]
pub(crate) mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use std::collections::BTreeMap;

    use agent_flow_schema::room_record::RoomWrite;
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{HttpsUrl, RoomNumber, Writer};
    use serde_json::{Value, json};

    use super::*;
    use crate::compile::{
        DeviceDisplay, MergedFact, Moment, PrFact, RoomSource, SettledFact, StatusSource, compile,
    };

    /// 2025-12-12 09:00 UTC, a Friday.
    pub(crate) const T0: u64 = 1_765_530_000_000;
    pub(crate) const MIN: u64 = MINUTE;

    fn write_value(effort: &str, line: &Value) -> Value {
        json!({ "v": 2, "at": line[1], "effort": effort, "writer": line[0], "op": line[2] })
    }

    /// One effort's sources from `[writer, at, op]` lines, merged at `merged`.
    fn sources(effort: &str, lines: &[Value], merged: Option<u64>) -> Sources {
        let mut main = Vec::new();
        let mut rooms: BTreeMap<String, Vec<Entry<RoomWrite>>> = BTreeMap::new();
        for line in lines {
            let writer = line[0].as_str().unwrap();
            let value = write_value(effort, line);
            if let Some(room) = writer.strip_prefix("room:") {
                let journal = rooms.entry(room.to_owned()).or_default();
                let n = u32::try_from(journal.len()).unwrap() + 1;
                let write: RoomWrite =
                    serde_json::from_value(value).unwrap_or_else(|e| panic!("{e}: {line}"));
                journal.push(Entry::read(n, write));
            } else {
                let n = u32::try_from(main.len()).unwrap() + 1;
                let write: StatusWrite =
                    serde_json::from_value(value).unwrap_or_else(|e| panic!("{e}: {line}"));
                main.push(Entry::read(n, write));
            }
        }
        Sources {
            effort: EffortId::try_from(effort).unwrap(),
            main: StatusSource {
                writer: Writer::main(),
                journal: main,
            },
            orchs: Vec::new(),
            rooms: rooms
                .into_iter()
                .map(|(r, record)| RoomSource {
                    room: RoomNumber::try_from(r.as_str()).unwrap(),
                    record,
                    sends: Vec::new(),
                })
                .collect(),
            asks: Vec::new(),
            pr: PrFact {
                merged: merged.map(|at| MergedFact {
                    at: EpochMs(at),
                    url: HttpsUrl::try_from("https://github.com/b/fx/pull/9").unwrap(),
                }),
                check_failed: None,
            },
            settled: SettledFact::default(),
            display: DeviceDisplay::default(),
            watch: None,
            harness: Vec::new(),
            secret_paths: BTreeMap::new(),
        }
    }

    /// One effort, written line by line, as matt-board's `FxEffort` does.
    pub(crate) struct Fx {
        pub(crate) id: String,
        pub(crate) lines: Vec<Value>,
        pub(crate) merged: Option<u64>,
    }

    pub(crate) fn id(kind: &str, n: u32) -> String {
        format!("{kind}:{n:02}")
    }

    impl Fx {
        pub(crate) fn new(id: &str, opened: u64) -> Fx {
            Fx {
                id: id.to_owned(),
                lines: vec![json!(["main", opened, {
                    "verb": "open", "repoRoot": "/home/b/fx", "scratchDir": "/home/b/fx/.scratch/e",
                    "title": "fx", "environment": "box",
                    "main": { "harness": "claude-t3", "threadId": "t-main" }
                }])],
                merged: None,
            }
        }

        pub(crate) fn ticket(mut self, at: u64, kind: &str, n: u32) -> Fx {
            let id = id(kind, n);
            self.lines.push(json!(["main", at, {
                "verb": "ticket", "path": format!("/home/b/fx/.scratch/e/issues/{n:02}.md"),
                "id": id, "title": format!("Ticket {n:02}"), "type": null, "blockers": []
            }]));
            self
        }

        pub(crate) fn decision(self, at: u64, n: u32) -> Fx {
            self.ticket(at, "decision", n)
        }

        pub(crate) fn state(mut self, at: u64, ticket: &str, state: &str) -> Fx {
            let mut op = json!({ "verb": "state", "ticket": ticket, "state": state });
            if ["ready", "accepted", "merged"].contains(&state) {
                op["sha"] = json!("abc1234");
            }
            if state == "resolved" {
                op["resolution"] = json!({ "kind": "terms-only" });
            }
            self.lines.push(json!(["main", at, op]));
            self
        }

        /// A decision recorded a minute before it is claimed at `at`, resolved `took` later.
        pub(crate) fn decision_done(self, n: u32, at: u64, took: u64) -> Fx {
            let d = id("decision", n);
            self.decision(at - MIN, n)
                .state(at, &d, "claimed")
                .state(at + took, &d, "resolved")
        }

        /// A build ticket recorded a minute before `at`: working, ready, accepted, merged.
        pub(crate) fn build_done(self, n: u32, at: u64, work: u64, review: u64, merge: u64) -> Fx {
            let b = id("build", n);
            self.ticket(at - MIN, "build", n)
                .state(at, &b, "working")
                .state(at + work, &b, "ready")
                .state(at + work + review, &b, "accepted")
                .state(at + work + review + merge, &b, "merged")
        }

        /// A line as it is, `[writer, at, op]`.
        pub(crate) fn line(mut self, line: Value) -> Fx {
            self.lines.push(line);
            self
        }

        /// A hard stop opened by main.
        pub(crate) fn ask_open(mut self, at: u64) -> Fx {
            self.lines.push(json!(["main", at, {
                "verb": "ask-open", "kind": "hard-stop",
                "card": { "title": "Stop?", "body": "Pick one.", "options": [
                    { "letter": "A", "text": "Yes" }, { "letter": "B", "text": "No" }
                ] }
            }]));
            self
        }

        pub(crate) fn merged(mut self, at: u64) -> Fx {
            self.merged = Some(at);
            self
        }

        pub(crate) fn sources(&self) -> Sources {
            sources(&self.id, &self.lines, self.merged)
        }
    }

    /// Three decisions done one after another, 30m each, an hour after
    /// `at`: 3 in 1h 30m of active time is 2 an hour.
    fn two_an_hour(id: &str, at: u64) -> Fx {
        Fx::new(id, at)
            .decision_done(1, at + HOUR, 30 * MIN)
            .decision_done(2, at + HOUR + 30 * MIN, 30 * MIN)
            .decision_done(3, at + 2 * HOUR, 30 * MIN)
    }

    /// The ETA of `own` at `now`, learning from `history`, in UTC.
    fn eta_of(own: &Fx, history: &[&Fx], now: u64) -> Eta {
        eta_in(own, history, now, &TimeZone::UTC)
    }

    /// The ETA of `own` at `now`, learning from `history`, in `zone`.
    fn eta_in(own: &Fx, history: &[&Fx], now: u64, zone: &TimeZone) -> Eta {
        let sources = own.sources();
        let model = compile(&sources, None, Moment::Live { now: EpochMs(now) }).unwrap();
        let history: Vec<Sources> = history.iter().map(|f| f.sources()).collect();
        let over_sources = eta(&model, &sources, &history, EpochMs(now), zone);
        // Every table proves `eta_learned` over each effort's `Learned` (kept
        // behind an `Arc`, as the store keeps it) is `eta` over its sources.
        let learned: Vec<std::sync::Arc<Learned>> = history
            .iter()
            .map(|s| std::sync::Arc::new(Learned::of(s)))
            .collect();
        let over_learned = eta_learned(&model, &sources, &learned, EpochMs(now), zone);
        assert_eq!(over_learned, over_sources);
        // And that the effort, handed in among them as one that merged,
        // teaches itself nothing.
        let mut own_too = sources.clone();
        own_too.pr.merged = Some(MergedFact {
            at: EpochMs(now),
            url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
        });
        let mut learned = learned;
        learned.push(std::sync::Arc::new(Learned::of(&own_too)));
        let over = |learned: &[Arc<Learned>]| learned.to_vec();
        let past = Past::at(over(&learned), EpochMs(now), zone);
        let own = Learned::of(&sources);
        let over_past = eta_from(&EtaModel::of(&model), &own, &past, |_, band| band());
        assert_eq!(over_past, over_sources);
        // And that what is worked out at one moment is the finished efforts'
        // at every other it can be moved to.
        let mut moved = 0;
        for then in [now / 2, now.saturating_sub(DAY), now + MIN, now + 400 * DAY] {
            let past = Past::at(over(&learned), EpochMs(then), zone);
            if let Some(past) = past.moved_to(EpochMs(now), zone) {
                let eta = eta_from(&EtaModel::of(&model), &own, &past, |_, band| band());
                assert_eq!(eta, over_sources, "worked out at {then}");
                moved += 1;
            }
        }
        // Later than now is later than all that happened before it.
        assert!(moved > 0 || learned.iter().any(|l| l.0.last_at() > now));
        over_sources.expect("a live ETA")
    }

    /// A zone three hours behind UTC, with no daylight saving since 2019.
    fn sao_paulo() -> TimeZone {
        TimeZone::get("America/Sao_Paulo").unwrap()
    }

    fn estimate(tickets: u32, active: u64) -> EtaPart {
        EtaPart::Estimate {
            tickets,
            active: Millis(active),
        }
    }

    #[test]
    fn durations_and_moments_in_words() {
        // from server/src/compiler/eta.ts (formatDuration, whenText), the
        // durations in the model's age words (rounded down, as a Banner's).
        for (ms, text) in [
            (0, "0m"),
            (20_000, "0m"),
            (4 * DAY + 8 * HOUR + 59 * MIN, "4d 8h"),
            (55 * MIN, "55m"),
            (HOUR, "1h"),
            (100 * MIN, "1h 40m"),
            (2 * DAY + 3 * HOUR, "2d 3h"),
            (3 * DAY, "3d"),
        ] {
            assert_eq!(duration_text(ms), text, "{ms}");
            assert_eq!(duration_text(ms), age_text(Millis(ms)), "{ms}");
        }
        for (ms, text) in [
            (10 * MIN, "~10m"),
            (20_000, "~1m"),
            (11 * HOUR, "~11h"),
            (3 * DAY, "~3d"),
        ] {
            assert_eq!(roughly(ms), text, "{ms}");
        }
        // T0 is Friday 09:00 UTC: in UTC, the fallback, a clock time says so.
        for (t, text) in [
            (T0 + 2 * HOUR, "today 11:00 UTC"),
            (T0 + 2 * HOUR + 14 * MIN, "today 11:00 UTC"),
            (T0 + 2 * HOUR + 16 * MIN, "today 11:30 UTC"),
            (T0 + 15 * HOUR, "tomorrow 00:00 UTC"),
            (T0 + DAY, "tomorrow 09:00 UTC"),
            (T0 + 5 * DAY, "Wed 09:00 UTC"),
            (T0 + 10 * DAY, "Dec 22"),
            (T0 + 30 * DAY, "Jan 11 2026"),
        ] {
            assert_eq!(when_text(t, T0, &TimeZone::UTC), text, "{t}");
        }
        // In the system's zone: Friday 06:00 in Sao Paulo. "Today" and
        // "tomorrow" turn at its midnight, not UTC's.
        let zone = sao_paulo();
        for (t, text) in [
            (T0 + 2 * HOUR, "today 08:00"),
            (T0 + 15 * HOUR, "today 21:00"),
            (T0 + 18 * HOUR, "tomorrow 00:00"),
            (T0 + DAY, "tomorrow 06:00"),
            (T0 + 5 * DAY, "Wed 06:00"),
        ] {
            assert_eq!(when_text(t, T0, &zone), text, "{t}");
        }
    }

    #[test]
    fn a_model_at_a_moment_has_no_eta() {
        // from test/seam1/15-eta.test.ts ("the scrubbed model carries no ETA")
        let own = Fx::new("fx-now-2025-12-12", T0).decision(T0, 1);
        let sources = own.sources();
        let model = compile(&sources, None, Moment::At(EpochMs(T0))).unwrap();
        assert_eq!(
            eta(&model, &sources, &[], EpochMs(T0 + HOUR), &TimeZone::UTC),
            None
        );
    }

    #[test]
    fn the_forecast_is_what_is_left_at_the_throughput_laid_on_the_calendar() {
        // from test/seam1/15-eta.test.ts ("the forecast: what is left at the
        // measured throughput, laid on the calendar")
        let now = T0 + 2 * DAY;
        let before = two_an_hour("fx-before-2025-12-12", T0).merged(now - HOUR);
        // Opened an hour ago, its tickets written as it opens: its own writes add no active time.
        let own = Fx::new("fx-now-2025-12-14", now - HOUR)
            .decision(now - HOUR, 1)
            .decision(now - HOUR, 2);
        let eta = eta_of(&own, &[&before], now);
        assert_eq!(eta.decision, estimate(2, HOUR));
        assert_eq!(eta.build, EtaPart::NoTicketsYet);
        assert_eq!(eta.active, Some(Millis(HOUR)));
        // Worked 09:00–11:30 one day in the two it was open: half of 09:00
        // and 10:00, a quarter of 11:00. So an hour of work lands at 11:00.
        assert_eq!(eta.likely, Some(Millis(2 * HOUR)));
        assert_eq!(eta.at, EpochMs(now));
        assert_eq!(eta.stalled, None);
        // Fewer than 20 misses: the default band.
        let likely = eta.likely.unwrap().0;
        assert_eq!(eta.optimistic, Some(Millis(round(likely as f64 * 0.3))));
        assert_eq!(eta.pessimistic, Some(Millis(round(likely as f64 * 2.64))));
        assert_eq!(
            eta.text,
            "likely done today 11:00 UTC (between today 09:30 UTC and today 14:30 UTC) · ~1h of active work · build: no tickets yet"
        );
        // The same inputs give the same ETA.
        assert_eq!(eta_of(&own, &[&before], now), eta);
        // In the system's zone the calendar's hours are its hours: the work
        // fell 06:00–08:30 there, so the same hour of work lands at 08:00.
        let local = eta_in(&own, &[&before], now, &sao_paulo());
        assert_eq!(local.likely, eta.likely);
        assert_eq!(
            local.text,
            "likely done today 08:00 (between today 06:30 and today 11:30) · ~1h of active work · build: no tickets yet"
        );
    }

    #[test]
    fn the_calendar_is_binned_by_the_zones_hours() {
        // A zone half an hour off UTC splits each UTC hour in two: its hours,
        // not UTC's, are the calendar's.
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        let bins = bin_hours(&[(T0, T0 + HOUR)], &zone);
        // 09:00–10:00 UTC is 14:30–15:30 in Kolkata.
        assert_eq!(bins[14], 30 * MIN);
        assert_eq!(bins[15], 30 * MIN);
        assert_eq!(bins.iter().sum::<u64>(), HOUR);
        let utc = bin_hours(&[(T0, T0 + HOUR)], &TimeZone::UTC);
        assert_eq!(utc[9], HOUR);
    }

    #[test]
    fn an_open_effort_is_not_history() {
        // The ETA learns only from finished efforts: an open one with a rate teaches nothing.
        let now = T0 + 2 * DAY;
        let open = two_an_hour("fx-open-2025-12-12", T0);
        let own = Fx::new("fx-now-2025-12-14", now - HOUR).decision(now - HOUR, 1);
        let eta = eta_of(&own, &[&open], now);
        assert_eq!(eta.decision, EtaPart::InsufficientData);
        assert_eq!(eta.text, "not enough history yet · build: no tickets yet");
    }

    #[test]
    fn not_enough_history_until_a_rate_is_known() {
        // from test/seam1/15-eta.test.ts ("with no earlier effort and fewer
        // than 3 finished of its own: not enough history yet; with the third,
        // its own rate")
        let empty = Fx::new("fx-first-2025-12-12", T0);
        let eta = eta_of(&empty, &[], T0 + HOUR);
        assert_eq!(
            (eta.decision, eta.build),
            (EtaPart::NoTicketsYet, EtaPart::NoTicketsYet)
        );
        assert_eq!(eta.text, "no agent work registered · build: no tickets yet");

        let d = |n| id("decision", n);
        let two = Fx::new("fx-first-2025-12-12", T0)
            .decision(T0 + MIN, 1)
            .decision(T0 + MIN, 2)
            .decision(T0 + MIN, 3)
            .decision(T0 + MIN, 4)
            .state(T0 + 2 * MIN, &d(1), "claimed")
            .state(T0 + 12 * MIN, &d(1), "resolved")
            .state(T0 + 12 * MIN, &d(2), "claimed")
            .state(T0 + 22 * MIN, &d(2), "resolved");
        let eta = eta_of(&two, &[], T0 + HOUR);
        assert_eq!(eta.decision, EtaPart::InsufficientData);
        assert_eq!((eta.likely, eta.active), (None, None));
        assert_eq!(eta.text, "not enough history yet · build: no tickets yet");

        // The third, 10m like the others: 3 in 30m is 6 an hour; one left is 10m.
        let three =
            two.state(T0 + 22 * MIN, &d(3), "claimed")
                .state(T0 + 32 * MIN, &d(3), "resolved");
        assert_eq!(
            eta_of(&three, &[], T0 + HOUR).decision,
            estimate(1, 10 * MIN)
        );
    }

    #[test]
    fn its_own_throughput_once_it_has_three_of_a_kind() {
        // from test/seam1/15-eta.test.ts ("two of its own: the earlier
        // effort's 2 an hour; the third: its own 6 an hour")
        let slow = two_an_hour("fx-slow-2025-12-12", T0).merged(T0 + 3 * HOUR);
        let at = T0 + DAY;
        let mut fast = Fx::new("fx-fast-2025-12-13", at);
        for n in 1..=6 {
            fast = fast.decision(at + MIN, n);
        }
        let fast =
            fast.decision_done(7, at + 2 * MIN, 10 * MIN)
                .decision_done(8, at + 12 * MIN, 10 * MIN);
        assert_eq!(
            eta_of(&fast, &[&slow], at + HOUR).decision,
            estimate(6, 3 * HOUR)
        );
        let d1 = id("decision", 1);
        let fast = fast
            .state(at + 22 * MIN, &d1, "claimed")
            .state(at + 32 * MIN, &d1, "resolved");
        assert_eq!(
            eta_of(&fast, &[&slow], at + HOUR).decision,
            estimate(5, 50 * MIN)
        );
    }

    #[test]
    fn eta_learned_over_learned_is_eta_over_the_same_sources() {
        // Ticket 89 (RS-9): the store keeps each finished effort's `Learned`
        // in place of its Records; the ETA it gives is `eta`'s, row by row:
        // no history, an open effort, a later one, the effort itself, an
        // earlier rate, a moving and a quiet effort, in UTC and a zone.
        let own = Fx::new("fx-own-2025-12-12", T0).decision(T0, 1);
        let rate = two_an_hour("fx-rate-2025-12-11", T0 - DAY).merged(T0 - DAY + 3 * HOUR);
        let open = two_an_hour("fx-open-2025-12-11", T0 - DAY);
        let later = two_an_hour("fx-later-2025-12-13", T0 + DAY).merged(T0 + DAY + 3 * HOUR);
        let itself = Fx::new("fx-own-2025-12-12", T0)
            .decision(T0, 1)
            .merged(T0 + HOUR);
        let moving = two_an_hour("fx-moving-2025-12-12", T0).decision(T0 + MIN, 4);
        let zones = [TimeZone::UTC, sao_paulo()];
        let rows: [(&Fx, Vec<&Fx>, u64); 7] = [
            (&own, vec![], T0 + HOUR),
            (&own, vec![&open], T0 + HOUR),
            (&own, vec![&later], T0 + 2 * DAY),
            (&own, vec![&itself], T0 + 2 * HOUR),
            (&own, vec![&rate], T0 + HOUR),
            (&moving, vec![&rate, &open, &later], T0 + 3 * HOUR),
            (&moving, vec![&rate], T0 + DAY),
        ];
        for zone in &zones {
            for (own, history, now) in &rows {
                let sources = own.sources();
                let model = compile(&sources, None, Moment::Live { now: EpochMs(*now) }).unwrap();
                let history: Vec<Sources> = history.iter().map(|f| f.sources()).collect();
                let learned: Vec<Learned> = history.iter().map(Learned::of).collect();
                assert_eq!(
                    eta_learned(&model, &sources, &learned, EpochMs(*now), zone),
                    eta(&model, &sources, &history, EpochMs(*now), zone),
                    "{} at {now}",
                    own.id
                );
            }
        }
    }

    #[test]
    fn a_finished_effort_opened_after_this_one_lends_no_rate() {
        // from server/src/sources/discover.ts (earlierThan): the rate is the earlier efforts'.
        let own = Fx::new("fx-own-2025-12-12", T0).decision(T0, 1);
        let later = two_an_hour("fx-later-2025-12-13", T0 + DAY).merged(T0 + DAY + 3 * HOUR);
        assert_eq!(
            eta_of(&own, &[&later], T0 + 2 * DAY).decision,
            EtaPart::InsufficientData
        );
    }

    #[test]
    fn throughput_counts_only_tickets_that_were_worked() {
        // from test/seam1/15-eta.test.ts ("one decision worked and three
        // dropped unworked at a re-plan: not 3 of its own, so the earlier
        // effort's 2 an hour")
        let rate = two_an_hour("fx-rate-2025-12-12", T0).merged(T0 + 3 * HOUR);
        let at = T0 + DAY;
        let mut replanned =
            Fx::new("fx-replanned-2025-12-13", at).decision_done(1, at + 2 * MIN, 30 * MIN);
        for n in [2, 3, 4] {
            replanned =
                replanned
                    .decision(at + MIN, n)
                    .state(at + 40 * MIN, &id("decision", n), "dropped");
        }
        for n in [5, 6, 7, 8] {
            replanned = replanned.decision(at + 40 * MIN, n);
        }
        assert_eq!(
            eta_of(&replanned, &[&rate], at + HOUR).decision,
            estimate(4, 2 * HOUR)
        );
    }

    #[test]
    fn the_calendar_reads_the_finished_efforts_hours() {
        // from test/seam1/15-eta.test.ts ("the calendar reads every effort,
        // newer ones too"), with history being finished efforts only.
        let now = T0 + 2 * DAY;
        let rate = two_an_hour("fx-rate-2025-12-12", T0).merged(T0 + 3 * HOUR);
        let own = Fx::new("fx-target-2025-12-13", T0 + DAY + HOUR)
            .decision(T0 + DAY + HOUR, 1)
            .decision(T0 + DAY + HOUR, 2)
            .decision(T0 + DAY + HOUR, 3)
            .decision(T0 + DAY + HOUR, 4);
        // Finished later, worked 11:00–13:00 on the second day.
        let mut newer = Fx::new("fx-newer-2025-12-13", T0 + DAY + 2 * HOUR);
        for k in 0..=4 {
            newer = newer.decision(
                T0 + DAY + 2 * HOUR + k * 30 * MIN,
                u32::try_from(k).unwrap() + 1,
            );
        }
        let without = eta_of(&own, &[&rate], now);
        assert_eq!(without.active, Some(Millis(2 * HOUR)));
        let newer = newer.merged(T0 + DAY + 4 * HOUR);
        let with = eta_of(&own, &[&rate, &newer], now);
        assert_eq!(with.active, Some(Millis(2 * HOUR)));
        // 2h of work from 09:00: all of 09:00, half of 10:00, then 11:00
        // worked three quarters with the newer effort's hours: 11:40.
        assert_eq!(with.likely, Some(Millis(160 * MIN)));
        // Without them, 11:00 is worked a quarter and nothing after it.
        assert!(without.likely.unwrap().0 > 4 * HOUR, "{without:?}");
    }

    #[test]
    fn the_range_comes_from_the_forecasts_own_misses() {
        // from test/seam1/15-eta.test.ts ("with 20 or more misses the range
        // is drawn from them, around a corrected likely figure")
        let mut done = Vec::new();
        for day in 0..4 {
            let at = T0 + day * DAY;
            let mut fx = Fx::new(&format!("fx-done{day}-2025-12-1{}", 2 + day), at);
            for n in 1..=6 {
                fx = fx.decision(at + MIN, n);
            }
            for n in 1..=6_u32 {
                let k = u64::from(n);
                fx = fx
                    .state(
                        at + (k - 1) * 30 * MIN + 2 * MIN,
                        &id("decision", n),
                        "claimed",
                    )
                    .state(at + k * 30 * MIN + MIN, &id("decision", n), "resolved");
            }
            done.push(fx.merged(at + 4 * HOUR));
        }
        let own = Fx::new("fx-open-2025-12-16", T0 + 4 * DAY)
            .decision(T0 + 4 * DAY, 1)
            .decision(T0 + 4 * DAY, 2);
        let history: Vec<&Fx> = done.iter().collect();
        let eta = eta_of(&own, &history, T0 + 4 * DAY + HOUR);
        let likely = eta.likely.unwrap().0;
        assert!(likely > 0);
        assert!(eta.optimistic.unwrap().0 <= likely);
        assert!(eta.pessimistic.unwrap().0 >= likely);
        // Not the default band: these misses drew it.
        assert_ne!(eta.pessimistic, Some(Millis(round(likely as f64 * 2.64))));
        // At least 20 misses drew it.
        let all: Vec<Sources> = done.iter().map(Fx::sources).collect();
        let all: Vec<Timeline> = all.iter().map(Timeline::of).collect();
        let misses: usize = all
            .iter()
            .map(|s| {
                let rest: Vec<&Timeline> = all.iter().filter(|o| o.effort != s.effort).collect();
                misses_of(s, &rest, &TimeZone::UTC).len()
            })
            .sum();
        assert!(misses >= MIN_CALIBRATION, "{misses}");
    }

    #[test]
    fn the_build_before_it_is_planned_is_assumed_from_finished_efforts() {
        // from test/seam1/15-eta.test.ts ("with a decision and no build
        // ticket: as many build tickets as the earlier finished effort had,
        // at its build rate")
        let mut built = two_an_hour("fx-built-2025-12-12", T0);
        for n in 1..=4 {
            built = built.build_done(
                n,
                T0 + 3 * HOUR + u64::from(n - 1) * HOUR,
                40 * MIN,
                10 * MIN,
                10 * MIN,
            );
        }
        let built = built.merged(T0 + 7 * HOUR + 10 * MIN);
        let planning = Fx::new("fx-planning-2025-12-13", T0 + DAY).decision(T0 + DAY + MIN, 1);
        let eta = eta_of(&planning, &[&built], T0 + DAY + HOUR);
        // Four merged in 4h of active time: 1 an hour.
        assert_eq!(
            eta.build,
            EtaPart::Assumed {
                tickets: 4,
                active: Millis(4 * HOUR)
            }
        );
        assert_eq!(eta.decision, estimate(1, 30 * MIN));
        assert_eq!(eta.active, Some(Millis(4 * HOUR + 30 * MIN)));
        assert!(
            eta.text
                .ends_with(" · build not planned yet: 4 tickets assumed"),
            "{}",
            eta.text
        );
    }

    #[test]
    fn waiting_on_you_now_names_the_rooms_asks_and_alarm() {
        // from test/seam1/15-eta.test.ts ("waiting on you now: 2 rooms and 1
        // hard stop"; "the alarm is named after the rooms and asks")
        for (yours, text) in [
            (
                EtaYourTime {
                    rooms: 2,
                    asks: vec![AskKind::HardStop],
                    prompts: 0,
                    alarm: None,
                },
                Some("2 rooms and 1 hard stop"),
            ),
            (
                EtaYourTime {
                    rooms: 2,
                    asks: vec![AskKind::HardStop],
                    prompts: 0,
                    alarm: Some(AlarmKind::DrillLate),
                },
                Some("2 rooms, 1 hard stop and Drill late"),
            ),
            (
                EtaYourTime {
                    rooms: 1,
                    asks: vec![AskKind::Pr, AskKind::Fyi, AskKind::Fyi],
                    prompts: 2,
                    alarm: Some(AlarmKind::MainDown),
                },
                Some("1 room, 2 FYIs, 1 PR, 2 permission prompts and Main down"),
            ),
            (
                EtaYourTime {
                    rooms: 0,
                    asks: vec![],
                    prompts: 0,
                    alarm: None,
                },
                None,
            ),
        ] {
            assert_eq!(your_time_text(&yours).as_deref(), text);
        }
        // Through the model: an open hard stop is in the attention set.
        let own = Fx::new("fx-asking-2025-12-12", T0)
            .decision(T0 + MIN, 1)
            .ask_open(T0 + 2 * MIN);
        let eta = eta_of(&own, &[], T0 + HOUR);
        assert_eq!(eta.your_time.asks, vec![AskKind::HardStop]);
        assert_eq!(
            eta.text,
            "not enough history yet · waiting on you now: 1 hard stop · build: no tickets yet"
        );
    }

    #[test]
    fn a_finished_effort_has_no_agent_work_left() {
        // from test/seam1/15-eta.test.ts ("a Finished effort has no agent
        // work left, and its open ask and waiting room are never named")
        let own = Fx::new("fx-merged-2025-12-12", T0)
            .decision(T0 + MIN, 1)
            .ask_open(T0 + 5 * MIN)
            .merged(T0 + 10 * MIN);
        let eta = eta_of(&own, &[], T0 + HOUR);
        assert_eq!(
            eta,
            Eta {
                text: "no agent work left".to_owned(),
                at: EpochMs(T0 + HOUR),
                likely: Some(Millis(0)),
                optimistic: Some(Millis(0)),
                pessimistic: Some(Millis(0)),
                active: Some(Millis(0)),
                decision: EtaPart::Done,
                build: EtaPart::Done,
                your_time: EtaYourTime {
                    rooms: 0,
                    asks: vec![],
                    prompts: 0,
                    alarm: None
                },
                stalled: None,
            }
        );
    }

    #[test]
    fn a_quiet_effort_is_stalled_and_waiting_on_bernardo_is_not() {
        // from test/seam1/15-eta.test.ts ("nothing written for 3h with
        // nothing waiting on Bernardo: stalled, quiet since the last write;
        // waiting on him is not a stall")
        let t = T0;
        let moving = Fx::new("fx-moving-2025-12-12", t)
            .decision(t + MIN, 1)
            .decision(t + MIN, 2);
        assert_eq!(eta_of(&moving, &[], t + HOUR).stalled, None);
        let quiet = eta_of(&moving, &[], t + MIN + 3 * HOUR);
        assert_eq!(
            quiet.stalled,
            Some(EtaStalled {
                reason: EtaStallReason::Quiet,
                since: EpochMs(t + MIN)
            })
        );
        assert_eq!(
            quiet.text,
            "parked: nothing written for 3h · then not enough history yet · build: no tickets yet"
        );
        let asking = Fx::new("fx-asking-2025-12-12", t)
            .decision(t + MIN, 1)
            .ask_open(t + 2 * MIN);
        assert_eq!(eta_of(&asking, &[], t + 2 * MIN + 3 * HOUR).stalled, None);
        // Nothing left to do is never a stall.
        let idle = Fx::new("fx-idle-2025-12-12", t);
        assert_eq!(eta_of(&idle, &[], t + DAY).stalled, None);
    }

    #[test]
    fn main_down_is_a_stall_since_it_went_down() {
        // from test/seam1/15-eta.test.ts ("main down: stalled since main went
        // down, the figures what is left once it moves")
        let own = two_an_hour("fx-down-2025-12-12", T0).decision(T0 + 3 * HOUR, 4);
        let sources = own.sources();
        let now = T0 + 4 * HOUR;
        let mut model = compile(&sources, None, Moment::Live { now: EpochMs(now) }).unwrap();
        model.liveness = Some(agent_flow_schema::model::Liveness {
            t3_answers: true,
            linked: false,
            main_live: false,
            main_down_since: Some(EpochMs(T0 + 3 * HOUR + 30 * MIN)),
            harness: None,
        });
        let eta = eta(&model, &sources, &[], EpochMs(now), &TimeZone::UTC).unwrap();
        assert_eq!(
            eta.stalled,
            Some(EtaStalled {
                reason: EtaStallReason::MainDown,
                since: EpochMs(T0 + 3 * HOUR + 30 * MIN)
            })
        );
        assert_eq!(
            eta.text,
            "Main down for 30m · then ~30m of active work · build: no tickets yet"
        );
        model.liveness = Some(agent_flow_schema::model::Liveness {
            t3_answers: true,
            linked: true,
            main_live: true,
            main_down_since: None,
            harness: None,
        });
        let live = super::eta(&model, &sources, &[], EpochMs(now), &TimeZone::UTC).unwrap();
        assert_eq!(live.stalled, None, "a live main is no stall");
        assert!(live.text.starts_with("likely done "), "{}", live.text);
    }

    #[test]
    fn a_room_record_write_counts_as_activity() {
        // from server/src/compiler/eta-throughput.ts (writesOf: its Records and its rooms' Records)
        let own = Fx::new("fx-room-2025-12-12", T0).decision(T0 + MIN, 4);
        let mut with_room = Fx::new("fx-room-2025-12-12", T0).decision(T0 + MIN, 4);
        with_room.lines.push(json!(["room:04", T0 + 3 * HOUR, {
            "verb": "create", "address": { "harness": "claude-t3", "threadId": "t-r4" },
            "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
            "ticket": "decision:04", "name": "room-4", "kind": "grilling", "type": "technical",
            "resolvedPath": "/home/b/fx/.scratch/e/RESOLVED-04.md"
        }]));
        let now = T0 + 3 * HOUR + 30 * MIN;
        assert!(eta_of(&own, &[], now).stalled.is_some());
        assert_eq!(eta_of(&with_room, &[], now).stalled, None);
    }

    /// Four finished efforts, a day apart, whose 20 or more misses draw the
    /// range (as in `the_range_comes_from_the_forecasts_own_misses`).
    fn calibrated() -> Vec<Fx> {
        (0..4)
            .map(|day| {
                let at = T0 + day * DAY;
                let mut fx = Fx::new(&format!("fx-done{day}-2025-12-1{}", 2 + day), at);
                for n in 1..=6 {
                    fx = fx.decision(at + MIN, n);
                }
                for n in 1..=6_u32 {
                    let k = u64::from(n);
                    fx = fx
                        .state(
                            at + (k - 1) * 30 * MIN + 2 * MIN,
                            &id("decision", n),
                            "claimed",
                        )
                        .state(at + k * 30 * MIN + MIN, &id("decision", n), "resolved");
                }
                fx.merged(at + 4 * HOUR)
            })
            .collect()
    }

    /// A band kept by its key, as the store keeps one per effort, and how
    /// many times it was worked out.
    #[derive(Default)]
    struct Kept {
        band: Option<(BandKey, Band)>,
        computed: u32,
    }

    /// The ETA of `own` at `now` in `zone` with its band from `kept`, and
    /// the same ETA with the band worked out now: they must be equal.
    fn eta_kept(own: &Fx, history: &[Learned], now: u64, zone: &TimeZone, kept: &mut Kept) -> Eta {
        let sources = own.sources();
        let model = compile(&sources, None, Moment::Live { now: EpochMs(now) }).unwrap();
        let past = Past::at(history.iter().collect::<Vec<_>>(), EpochMs(now), zone);
        let with = eta_from(
            &EtaModel::of(&model),
            &Learned::of(&sources),
            &past,
            |key, band| {
                if let Some((held, kept_band)) = &kept.band
                    && *held == key
                {
                    return *kept_band;
                }
                kept.computed += 1;
                let fresh = band();
                kept.band = Some((key, fresh));
                fresh
            },
        );
        let fresh = eta_learned(&model, &sources, history, EpochMs(now), zone);
        assert_eq!(with, fresh, "{} at {now}", own.id);
        with.expect("a live ETA")
    }

    /// A timeline keeps every ticket's state writes in one list, and hands
    /// each ticket its own, in the write order: a ticket written to between
    /// another's writes, and one never written to (ticket 41).
    #[test]
    fn a_timeline_hands_each_ticket_its_own_state_writes() {
        let (one, two) = (id("decision", 1), id("decision", 2));
        let fx = Fx::new("fx-runs-2025-12-12", T0)
            .decision(T0 + MIN, 1)
            .decision(T0 + MIN, 2)
            .decision(T0 + MIN, 3)
            .state(T0 + 2 * MIN, &two, "claimed")
            .state(T0 + 3 * MIN, &one, "claimed")
            .state(T0 + 4 * MIN, &two, "resolved");
        let timeline = Timeline::of(&fx.sources());
        let read: Vec<(u64, Vec<(u64, TicketState)>)> = timeline
            .tickets()
            .map(|ticket| (ticket.since, ticket.states.to_vec()))
            .collect();
        assert_eq!(
            read,
            [
                (T0 + MIN, vec![(T0 + 3 * MIN, TicketState::Claimed)]),
                (
                    T0 + MIN,
                    vec![
                        (T0 + 2 * MIN, TicketState::Claimed),
                        (T0 + 4 * MIN, TicketState::Resolved)
                    ]
                ),
                (T0 + MIN, vec![]),
            ]
        );
        assert_eq!(timeline.states.len(), 3);
        // The same tickets at a moment, as the forecast reads them.
        let progress = timeline.progress_at(T0 + 3 * MIN);
        let started: Vec<Option<u64>> = progress.iter().map(|p| p.started).collect();
        assert_eq!(started, [Some(T0 + 3 * MIN), Some(T0 + 2 * MIN), None]);
        assert!(progress.iter().all(|p| !p.terminal));
        assert!(timeline.progress_at(T0 + 4 * MIN)[1].terminal);
    }

    #[test]
    fn a_kept_band_is_worked_out_once_while_its_key_holds() {
        // New in agent-flow (ticket 40): the range is the costly part of an
        // ETA, and it barely moves. A band kept by its key gives the same
        // ETA as one worked out on every call.
        let history: Vec<Learned> = calibrated()
            .iter()
            .map(|f| Learned::of(&f.sources()))
            .collect();
        let opened = T0 + 4 * DAY;
        let own = Fx::new("fx-open-2025-12-16", opened)
            .decision(opened, 1)
            .decision(opened, 2);
        let mut kept = Kept::default();
        let first = eta_kept(&own, &history, opened + HOUR, &TimeZone::UTC, &mut kept);
        assert!(first.likely.is_some(), "{first:?}");
        assert_eq!(kept.computed, 1);
        // The same inputs, then later, then the effort written on: opened
        // after every replayed moment, it enters no replay.
        eta_kept(&own, &history, opened + HOUR, &TimeZone::UTC, &mut kept);
        eta_kept(&own, &history, opened + 2 * HOUR, &TimeZone::UTC, &mut kept);
        let on = own
            .state(opened + 2 * HOUR, &id("decision", 1), "claimed")
            .decision(opened + 3 * HOUR, 3);
        eta_kept(&on, &history, opened + 4 * HOUR, &TimeZone::UTC, &mut kept);
        assert_eq!(kept.computed, 1);
        // Another zone is another calendar: worked out again.
        eta_kept(&on, &history, opened + 4 * HOUR, &sao_paulo(), &mut kept);
        assert_eq!(kept.computed, 2);
        // No range to give (nothing left, no history): never asked.
        let mut none = Kept::default();
        let empty = Fx::new("fx-empty-2025-12-16", opened);
        eta_kept(&empty, &history, opened + HOUR, &TimeZone::UTC, &mut none);
        let alone = Fx::new("fx-alone-2025-12-16", opened).decision(opened, 1);
        eta_kept(&alone, &[], opened + HOUR, &TimeZone::UTC, &mut none);
        assert_eq!(none.computed, 0);
    }

    #[test]
    fn the_band_key_moves_with_what_the_replays_read_of_the_effort() {
        // An effort open while the history ran enters its replays (the
        // calendar, and as an earlier effort's rate): each write of it up to
        // the last replayed moment is in the key, and one after it is not.
        // Every step's ETA equals the one with the band worked out now.
        let history: Vec<Learned> = calibrated()
            .iter()
            .map(|f| Learned::of(&f.sources()))
            .collect();
        let early_effort = || {
            Fx::new("fx-early-2025-12-11", T0 - DAY)
                .decision_done(1, T0 - DAY + HOUR, 30 * MIN)
                .decision_done(2, T0 - DAY + 2 * HOUR, 30 * MIN)
                .decision_done(3, T0 - DAY + 3 * HOUR, 30 * MIN)
                .decision(T0 - DAY + 4 * HOUR, 4)
        };
        let own = early_effort();
        let now = T0 + 5 * DAY;
        let mut kept = Kept::default();
        eta_kept(&own, &history, now, &TimeZone::UTC, &mut kept);
        assert_eq!(kept.computed, 1);
        // Written during the last replayed day: worked out again.
        let during = own.state(T0 + 3 * DAY + HOUR, &id("decision", 4), "claimed");
        eta_kept(&during, &history, now, &TimeZone::UTC, &mut kept);
        assert_eq!(kept.computed, 2);
        // Written after every replayed moment: kept.
        let after = during.decision(T0 + 4 * DAY + HOUR, 5);
        eta_kept(&after, &history, now + HOUR, &TimeZone::UTC, &mut kept);
        assert_eq!(kept.computed, 2);
        // A history effort not yet merged at `now` is not replayed: another
        // key.
        let early = T0 + 3 * DAY + 2 * HOUR;
        eta_kept(&early_effort(), &history, early, &TimeZone::UTC, &mut kept);
        assert_eq!(kept.computed, 3);
    }
}
