//! The ETA's history (spec "The verbs", `eta`; "Each Environment's ETA
//! learns only from its own efforts"): this Environment's finished efforts,
//! which the ETA learns its throughput, its calendar and its range from. The
//! Mac starts at "not enough history yet"; the box learns from its Legacy
//! efforts too.
//!
//! A finished effort is one whose PR facts hold the merged fact
//! (`crate::pr_fact`). Every folder of the efforts directory is checked by
//! its PR facts first, and only a finished one is read whole
//! (`crate::sources::read_folder`), so an open effort costs one small read; then
//! every finished Legacy effort (`crate::legacy::finished_learned`; one with
//! no board file is passed over by `stat`), unless a folder of this
//! agent-flow has its id. A broken effort is left out. An ETA reads them
//! through a [`History`], listed when a first live model asks and shared by
//! every model of one read: a `home` read lists them once, not once per
//! effort (ticket 53). `crate::live` hands it to
//! `agent_flow_compiler::eta::eta_from`, which leaves the effort
//! itself out, with [`system_zone`]: the ETA's
//! hours and clock times are this machine's, as matt-board's were its
//! server's, and the pure compiler reads no zone itself (RS-16).
//!
//! What the ETA learns from a finished effort (`eta::Learned`, a few numbers
//! a write, never its Records) is kept for the process's life, checked
//! before each use against the stamps of the files its read opened
//! (`crate::sources::KeptReads`, which opens none), as matt-board kept
//! `eta-misses.json`: a daemon reads each finished effort's journals once
//! for the ETA, and again only when its files change (RS-8, RS-9). Nothing
//! is copied per ETA: each is handed on behind its `Arc`.
//!
//! The ETA's range (`eta::Band`), the costly part of an ETA (it replays
//! every finished effort against all the others), is kept too, one per live
//! effort ([`kept_band`]): worked out again only when the history (each
//! finished effort's kept read, by identity) or what the range reads of
//! the effort itself (`eta::BandKey`) changed, so every ETA is the one
//! worked out on every call, at a fraction of its cost (ticket 40).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use agent_flow_compiler::eta::{Band, BandKey, Learned, Past};
use agent_flow_schema::vocab::{EffortId, EpochMs};
use jiff::tz::TimeZone;

use crate::instance::Instance;
use crate::sources::KeptReads;
use crate::{legacy, pr_fact, sources};

/// What the ETAs of one read learn from: this Environment's finished
/// efforts and the system's zone, both read when a first ETA asks.
#[derive(Debug)]
pub struct History<'a> {
    instance: &'a Instance,
    read: OnceCell<Past<Arc<Learned>>>,
}

impl<'a> History<'a> {
    /// `instance`'s, nothing read yet.
    pub const fn of(instance: &'a Instance) -> Self {
        Self {
            instance,
            read: OnceCell::new(),
        }
    }

    /// What each finished effort teaches at `now`, the moment of every ETA
    /// of the read, whose stamps of the Legacy efforts' files are `stamps`.
    pub fn at(&self, now: EpochMs, stamps: &legacy::Stamps) -> &Past<Arc<Learned>> {
        self.read
            .get_or_init(|| past_of(finished_efforts(self.instance, stamps), now, &system_zone()))
    }
}

/// `learned` at `now` in `zone`: what the last ETA read worked out, when it
/// read the same efforts and nothing happened to one of them since.
fn past_of(learned: Vec<Arc<Learned>>, now: EpochMs, zone: &TimeZone) -> Past<Arc<Learned>> {
    static KEPT: Mutex<Option<Past<Arc<Learned>>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let stands = kept
        .as_ref()
        .filter(|past| same_reads(past.learned(), &learned))
        .and_then(|past| past.moved_to(now, zone));
    if let Some(past) = stands {
        return past;
    }
    let fresh = Past::at(learned, now, zone);
    *kept = fresh.moved_to(now, zone);
    fresh
}

/// What an ETA learns from each of this Environment's finished efforts, by
/// id.
fn finished_efforts(instance: &Instance, stamps: &legacy::Stamps) -> Vec<Arc<Learned>> {
    let mut ids = BTreeSet::new();
    let mut out = Vec::new();
    // A directory that cannot be listed teaches nothing: the ETA says so,
    // and what is kept stays for when it lists again.
    let listing = std::fs::read_dir(instance.efforts_dir());
    let listed = listing.is_ok();
    let names = listing
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok());
    for name in names {
        let Ok(id) = EffortId::try_from(name) else {
            continue;
        };
        ids.insert(id.clone());
        if pr_fact::read_pr_fact(instance, &id).merged.is_none() {
            continue;
        }
        if let Some(learned) = kept_finished(instance, &id) {
            out.push((id, learned));
        }
    }
    for id in legacy::legacy_ids(instance) {
        if ids.contains(&id) {
            continue;
        }
        if let Some(learned) = legacy::finished_learned(instance, &id, stamps) {
            out.push((id, learned));
        }
    }
    // A folder no longer listed keeps nothing (RS-9).
    if listed {
        let dirs: Vec<_> = ids
            .iter()
            .filter_map(|id| instance.effort_dir(id.as_str()).ok())
            .collect();
        kept_reads().keep_only(&dirs);
        bands()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|dir, _| dirs.contains(dir));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter().map(|(_, learned)| learned).collect()
}

/// What the ETA learned from each finished effort of this agent-flow an ETA
/// asked about, by folder.
fn kept_reads() -> &'static KeptReads<Option<Arc<Learned>>> {
    static KEPT: LazyLock<KeptReads<Option<Arc<Learned>>>> = LazyLock::new(KeptReads::default);
    &KEPT
}

/// What the ETA learns from the finished effort `id` of this agent-flow:
/// kept, or read now when nothing is kept or its files changed since;
/// `None` when it is broken or gone.
fn kept_finished(instance: &Instance, id: &EffortId) -> Option<Arc<Learned>> {
    let dir = instance.effort_dir(id.as_str()).ok()?;
    // Every file of the effort's folder its read opens
    // (`crate::sources::read_folder`); the Harness results it reads too
    // teach the ETA nothing.
    let effort = id.as_str();
    let roots = [
        instance.status_journal(effort).ok()?,
        instance.orchs_dir(effort).ok()?,
        instance.rooms_dir(effort).ok()?,
        instance.ask_log(effort).ok()?,
        instance.pr_fact(effort).ok()?,
        instance.settled_fact(effort).ok()?,
        instance.former_settled_fact(effort).ok()?,
    ];
    // A broken one is kept as teaching nothing, so it is not read again
    // until its files change.
    let read = || -> Result<Option<Option<Arc<Learned>>>, std::convert::Infallible> {
        Ok(match sources::read_folder(instance, id) {
            None => None,
            Some(Err(_)) => Some(None),
            Some(Ok(found)) => Some(Some(Arc::new(Learned::of(&found)))),
        })
    };
    let kept = match kept_reads().get_or_read(&dir, sources::file_times(&roots), read) {
        Ok(kept) => kept?,
        Err(never) => match never {},
    };
    kept.as_ref().clone()
}

/// The range an effort's ETA last used: what it was worked out for, and
/// how many times it was.
struct KeptBand {
    key: BandKey,
    /// The history it was worked out over, held so each read is told by
    /// its identity: a kept read is replaced, never changed.
    history: Vec<Arc<Learned>>,
    band: Band,
    worked_out: u64,
}

/// The range each live effort's ETA last used, by the effort's folder.
fn bands() -> &'static Mutex<BTreeMap<PathBuf, KeptBand>> {
    static KEPT: LazyLock<Mutex<BTreeMap<PathBuf, KeptBand>>> = LazyLock::new(Mutex::default);
    &KEPT
}

/// The range of `effort`'s ETA, learning from `history` (as
/// [`History::at`] gave it) with `key`: the one kept when neither
/// changed, else `band()` now, then kept. `band` runs with nothing locked.
pub fn kept_band(
    instance: &Instance,
    effort: &EffortId,
    history: &[Arc<Learned>],
    key: BandKey,
    band: &dyn Fn() -> Band,
) -> Band {
    let Ok(dir) = instance.effort_dir(effort.as_str()) else {
        return band();
    };
    let lock = || bands().lock().unwrap_or_else(PoisonError::into_inner);
    let worked_out = match lock().get(&dir) {
        Some(kept) if kept.key == key && same_reads(&kept.history, history) => return kept.band,
        Some(kept) => kept.worked_out,
        None => 0,
    };
    let fresh = band();
    lock().insert(
        dir,
        KeptBand {
            key,
            history: history.to_vec(),
            band: fresh,
            worked_out: worked_out + 1,
        },
    );
    fresh
}

/// Forgets the range kept for `effort`, whose ETA asked for none (it is
/// finished, or has no forecast): what it was worked out over is not held
/// for an ETA that may never ask again.
pub fn forget_band(instance: &Instance, effort: &EffortId) {
    let Ok(dir) = instance.effort_dir(effort.as_str()) else {
        return;
    };
    bands()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&dir);
}

/// Whether two histories are the same kept reads, in the same order.
fn same_reads(a: &[Arc<Learned>], b: &[Arc<Learned>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
}

/// How many times the range of `effort`'s ETA was worked out while kept.
#[cfg(test)]
pub(crate) fn bands_worked_out(instance: &Instance, effort: &EffortId) -> u64 {
    let Ok(dir) = instance.effort_dir(effort.as_str()) else {
        return 0;
    };
    bands()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&dir)
        .map_or(0, |kept| kept.worked_out)
}

/// The system's zone file.
const LOCALTIME: &str = "/etc/localtime";

/// The zone the ETA's calendar and clock times are in: the system's. `TZ`
/// first (an IANA name, with or without a leading `:`, a zone file's path,
/// or a POSIX rule), then `/etc/localtime`; UTC when neither reads, which
/// the ETA's words then name.
pub fn system_zone() -> TimeZone {
    zone_from(std::env::var("TZ").ok().as_deref(), Path::new(LOCALTIME))
}

/// The zone `TZ` names, else the zone file at `localtime`, else UTC.
fn zone_from(tz: Option<&str>, localtime: &Path) -> TimeZone {
    let named = tz
        .map(|tz| tz.trim().trim_start_matches(':'))
        .filter(|tz| !tz.is_empty())
        .and_then(|tz| {
            if tz.starts_with('/') {
                zone_file(Path::new(tz))
            } else {
                TimeZone::get(tz).or_else(|_| TimeZone::posix(tz)).ok()
            }
        });
    named
        .or_else(|| zone_file(localtime))
        .unwrap_or(TimeZone::UTC)
}

/// A TZif zone file, named by its path under `zoneinfo/` when it links
/// there (`/etc/localtime` -> `.../zoneinfo/Europe/Lisbon`).
fn zone_file(path: &Path) -> Option<TimeZone> {
    let data = std::fs::read(path).ok()?;
    let target = std::fs::canonicalize(path).ok();
    let name = target
        .as_ref()
        .and_then(|t| t.to_str())
        .and_then(|t| t.split_once("zoneinfo/"))
        .map_or("Local", |(_, name)| name);
    TimeZone::tzif(name, &data).ok()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "a table test fails on its first bad row"
    )]

    use jiff::Timestamp;

    use super::*;

    /// 2025-12-12 00:40 UTC, the Seam 1 clock's T0.
    fn t0() -> Timestamp {
        Timestamp::from_millisecond(1_765_500_000_000).unwrap()
    }

    #[test]
    fn the_zone_is_tz_then_the_zone_file_then_utc() {
        let none = Path::new("/nonexistent/localtime");
        let offset = |zone: &TimeZone| zone.to_offset(t0()).seconds() / 3600;
        let named = zone_from(Some("America/Sao_Paulo"), none);
        assert_eq!(named.iana_name(), Some("America/Sao_Paulo"));
        assert_eq!(offset(&named), -3);
        assert_eq!(
            zone_from(Some(":Asia/Tokyo"), none).iana_name(),
            Some("Asia/Tokyo")
        );
        assert_eq!(offset(&zone_from(Some("EST5EDT,M3.2.0,M11.1.0"), none)), -5);
        // Nothing reads: UTC, the fallback the ETA's words name.
        assert_eq!(zone_from(None, none), TimeZone::UTC);
        assert_eq!(zone_from(Some("  "), none), TimeZone::UTC);
        assert_eq!(zone_from(Some("not a zone!"), none), TimeZone::UTC);
        assert_eq!(zone_from(Some("/nonexistent/zone"), none), TimeZone::UTC);
    }

    /// A TZif (version 1) zone file of one fixed offset, three hours behind
    /// UTC, abbreviated `-03`.
    fn minus_three() -> Vec<u8> {
        let mut out = b"TZif".to_vec();
        out.extend([0_u8; 16]);
        // isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt
        for count in [0_u32, 0, 0, 0, 1, 4] {
            out.extend(count.to_be_bytes());
        }
        out.extend((-3 * 3600_i32).to_be_bytes());
        out.extend([0, 0]);
        out.extend(b"-03\0");
        out
    }

    #[test]
    fn with_no_tz_the_zone_file_names_its_zone() {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let root = std::env::temp_dir().join(format!("af-tz-{}", &id[..12]));
        let file = root.join("zoneinfo/Etc/Test");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, minus_three()).unwrap();
        let localtime = root.join("localtime");
        std::os::unix::fs::symlink(&file, &localtime).unwrap();
        let zone = zone_from(None, &localtime);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(zone.iana_name(), Some("Etc/Test"));
        assert_eq!(zone.to_offset(t0()).seconds(), -3 * 3600);
    }
}
