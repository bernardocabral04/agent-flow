//! Presence (spec "The routes"; ADR 0035): the effort each page shows and
//! whether it is visible, from the `presence` route; a presence not renewed
//! for [`PRESENCE_LAPSE`] is dropped. The push plan reads it through
//! [`visible`]: nobody is pushed while an Allowed device's presence shows
//! that effort visible.
//!
//! One presence per paired device, the last renewal wins. It is kept in
//! memory only, never on disk: a restarted daemon knows no page until the
//! next renewal, at most 30 s later. The lapse is lazy (RS-8, no timer): a
//! presence is dropped the first time it is looked at, by a renewal or by
//! [`visible`], [`PRESENCE_LAPSE`] or more after its last renewal on the
//! daemon's clock. Each renewal logs `presence renewed` at debug, and each
//! drop `presence lapsed`, with the device's name.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_schema::routes::{DeviceId, PresenceRequest};
use agent_flow_schema::vocab::{EffortId, EpochMs};

use crate::{Base, Daemon, StartError};

/// How long a presence holds after its last renewal (the page renews every
/// 30 s while visible).
pub const PRESENCE_LAPSE: Duration = Duration::from_secs(90);

/// One page's presence.
#[derive(Debug, Clone)]
struct Page {
    /// The effort it shows, if any.
    effort: Option<EffortId>,
    /// Whether it is visible.
    visible: bool,
    /// When it was last renewed.
    renewed: EpochMs,
}

/// Each device's page and when it was last renewed.
#[derive(Debug, Default)]
pub struct Presence {
    pages: Mutex<BTreeMap<DeviceId, Page>>,
}

impl Presence {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<DeviceId, Page>> {
        self.pages
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Presence, StartError> {
    let _ = base;
    Ok(Presence::default())
}

/// Its own long-running work, spawned once every subsystem has started:
/// none, since the lapse is lazy.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// Records `device`'s page as `page` says, renewed now.
pub fn renew(daemon: &Daemon, device: DeviceId, page: PresenceRequest) {
    let now = daemon.deadlines.now();
    let mut pages = daemon.presence.lock();
    lapse(daemon, &mut pages, now);
    tracing::debug!(
        device = %name(daemon, &device, now),
        effort = page.effort.as_ref().map_or("-", EffortId::as_str),
        visible = page.visible,
        "presence renewed"
    );
    pages.insert(
        device,
        Page {
            effort: page.effort,
            visible: page.visible,
            renewed: now,
        },
    );
}

/// Whether an Allowed device's presence shows `effort` visible now.
pub fn visible(daemon: &Daemon, effort: &EffortId) -> bool {
    let now = daemon.deadlines.now();
    let mut pages = daemon.presence.lock();
    lapse(daemon, &mut pages, now);
    let allowed = daemon.sessions.devices(now);
    pages.iter().any(|(device, page)| {
        page.visible
            && page.effort.as_ref() == Some(effort)
            && allowed.iter().any(|paired| &paired.device == device)
    })
}

/// Drops every page not renewed for [`PRESENCE_LAPSE`] by `now`.
fn lapse(daemon: &Daemon, pages: &mut BTreeMap<DeviceId, Page>, now: EpochMs) {
    let lapse = u64::try_from(PRESENCE_LAPSE.as_millis()).unwrap_or(u64::MAX);
    pages.retain(|device, page| {
        let holds = now.0.saturating_sub(page.renewed.0) < lapse;
        if !holds {
            tracing::debug!(device = %name(daemon, device, now), "presence lapsed");
        }
        holds
    });
}

/// The device's name, as a log line names it; `unpaired` once it is not.
fn name(daemon: &Daemon, device: &DeviceId, now: EpochMs) -> String {
    daemon
        .sessions
        .devices(now)
        .into_iter()
        .find(|paired| &paired.device == device)
        .map_or_else(|| "unpaired".to_owned(), |paired| paired.name.to_string())
}
