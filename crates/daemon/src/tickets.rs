//! Short-lived tickets (ADR 0034; spec "The device session"): a ticket a
//! signed request minted, carrying the session that minted it, for the event
//! stream, an image or a Prototype, because an `EventSource`, an `<img>` or
//! an `<iframe>` cannot carry the proof's header.
//!
//! A ticket lives [`TICKET_LIFE`] and opens one request: the route and path
//! its [`Scope`] names. Taking it spends it, whatever the answer, so a ticket
//! seen twice is refused the second time. Tickets live only in memory; a
//! lapsed one is dropped at the next mint, so nothing needs a timer. The
//! ticket routes reach [`AccessTickets::take`] only through
//! `session::authorise` (API-2); the minting routes (`events-ticket`,
//! `media-ticket`) call [`mint`]. No ticket reaches a log.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_schema::routes::{AccessTicket, DeviceId, ErrorCode, RouteId, TicketResponse};
use agent_flow_schema::vocab::EpochMs;

use crate::api::Refusal;
use crate::session::{Caller, millis, random_b64url};
use crate::{Base, Daemon, StartError};

/// How long a ticket lives (Ticket life, a named default).
pub const TICKET_LIFE: Duration = Duration::from_secs(60);

/// A ticket's random bytes: 24, so 32 base64url characters.
const TICKET_BYTES: usize = 24;

/// What a ticket opens: one route, at one path, exactly as the URL its
/// minter hands out names it (`/api/events`, `/api/efforts/e/images/i`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    route: RouteId,
    path: String,
}

impl Scope {
    /// The request to `route` at `path`.
    pub fn new(route: RouteId, path: impl Into<String>) -> Scope {
        Scope {
            route,
            path: path.into(),
        }
    }
}

/// One minted ticket.
struct Minted {
    device: DeviceId,
    scope: Scope,
    expires_at: EpochMs,
}

/// The tickets minted and not yet used or lapsed.
#[derive(Default)]
pub struct AccessTickets {
    minted: Mutex<BTreeMap<String, Minted>>,
}

impl std::fmt::Debug for AccessTickets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessTickets")
            .field("minted", &self.lock().len())
            .finish()
    }
}

impl AccessTickets {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Minted>> {
        self.minted
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A new ticket for `device`, opening `scope` until `now` + [`TICKET_LIFE`].
    pub fn mint(
        &self,
        device: &DeviceId,
        scope: Scope,
        now: EpochMs,
    ) -> Result<TicketResponse, Refusal> {
        let text = random_b64url(TICKET_BYTES)?;
        let ticket = AccessTicket::try_from(text.as_str()).map_err(|_| Refusal::internal())?;
        let expires_at = EpochMs(now.0.saturating_add(millis(TICKET_LIFE)));
        let mut minted = self.lock();
        minted.retain(|_, minted| minted.expires_at > now);
        minted.insert(
            text,
            Minted {
                device: device.clone(),
                scope,
                expires_at,
            },
        );
        Ok(TicketResponse { ticket, expires_at })
    }

    /// Spends `ticket` on a request to `route` at `path`: the device whose
    /// session minted it, or 403 `ticket` when it is unknown, used, lapsed
    /// or for another request.
    pub fn take(
        &self,
        ticket: &AccessTicket,
        route: RouteId,
        path: &str,
        now: EpochMs,
    ) -> Result<DeviceId, Refusal> {
        let Some(minted) = self.lock().remove(ticket.as_str()) else {
            return Err(refused("the ticket is unknown or already used"));
        };
        if minted.expires_at <= now {
            return Err(refused("the ticket expired"));
        }
        if minted.scope.route != route || minted.scope.path != path {
            return Err(refused("the ticket is for another request"));
        }
        Ok(minted.device)
    }
}

/// A ticket for the device whose signed request `caller` is, opening `scope`:
/// what `events-ticket` and `media-ticket` answer.
pub fn mint(daemon: &Daemon, caller: &Caller, scope: Scope) -> Result<TicketResponse, Refusal> {
    let Some(device) = &caller.device else {
        return Err(Refusal::new(
            ErrorCode::Session,
            "a ticket is minted only by a signed request",
        ));
    };
    daemon.tickets.mint(device, scope, daemon.deadlines.now())
}

/// A 403 `ticket`.
fn refused(line: &str) -> Refusal {
    Refusal::new(ErrorCode::Ticket, line)
}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<AccessTickets, StartError> {
    let _ = base;
    Ok(AccessTickets::default())
}

/// Its own long-running work, spawned once every subsystem has started:
/// none, a lapsed ticket is dropped at the next mint.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}
