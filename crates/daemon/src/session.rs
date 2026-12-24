//! The device session and Pairing codes (ADR 0034; spec "The device
//! session", "Pairing"): every request signed by the paired device's key,
//! DPoP-style, checked once for the whole router by [`authorise`]; the
//! pairing routes take a Pairing code instead (their handlers check it,
//! through [`Sessions::check_code`] and [`redeem`]); the ticket routes take a
//! ticket (`crate::tickets`). The local socket's `pair` and `pair revoke`
//! arms call [`pair`] and [`revoke`].
//!
//! **The proof** is RFC 9449's DPoP shape: a `DPoP` header holding a compact
//! ES256 JWS whose header is `typ: dpop+jwt`, `alg: ES256` and the device's
//! public `jwk`, and whose claims are `htm` (the method), `htu` (the
//! Instance config's `serve_url` and the request's path, the address the
//! page dials, without query or fragment), `iat` (seconds, within
//! [`PROOF_SKEW`] of the daemon's clock) and `jti` (refused on repeat for
//! [`JTI_MEMORY`]). The JWK's RFC 7638 thumbprint names the session: no
//! session holds it, and the request is refused 401 `session`. So a request
//! the gate let through is still refused here unless it carries a paired
//! device's signature.
//!
//! **401 against 400** (ticket 86): the page forgets an Environment on a 401,
//! so 401 `session` means only that no live session signed the request: no
//! proof the daemon can read, a key no live session holds (unknown, revoked
//! or lapsed), or a signature that does not verify. A proof a live session
//! signed that fails a freshness or binding check (its claims, `htm`, `htu`,
//! `iat`, `jti`) is the device's clock or a retried request, and is refused
//! 400 `invalid` with one line naming the check; the device stays paired.
//!
//! **Sessions** live in memory, loaded at start from the store
//! (`store::pairing`) and written back whole on a pair, a revoke, a lapse,
//! and when a session's last use moved [`LAST_USED_STEP`] past what the file
//! holds. A session lapses [`PAIRING_IDLE_EXPIRY`] after its last use: it is
//! refused at once, and the `session-expiry` deadline drops it from the file.
//!
//! **Pairing codes** live only in memory, as SHA-256 digests: single use,
//! [`PAIRING_CODE_LIFE`]. A used code is kept until it lapses, so its
//! refusal can say it was used.
//!
//! No log line or refusal holds a Pairing code, a key, a proof or a
//! signature (RS-11).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_schema::model::WebLink;
use agent_flow_schema::protocol::PROTOCOL;
use agent_flow_schema::push::B64Url;
use agent_flow_schema::routes::{
    DeviceId, DeviceJwk, DevicePushes, DeviceView, DevicesResponse, ErrorCode, JwkCrv, JwkKty,
    PairCodeResponse, PairInfoResponse, PairRedeemResponse, PairingCode, Route, RouteAuth,
    TicketQuery,
};
use agent_flow_schema::socket::SocketAnswer;
use agent_flow_schema::vocab::{EpochMs, Line};
use agent_flow_store::pairing::{PairedDevice, read_paired_devices, write_paired_devices};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http::request::Parts;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::api::Refusal;
use crate::gate::Admitted;
use crate::{Base, Daemon, StartError};

/// How long a Pairing code lives (a named default, ADR 0034).
pub const PAIRING_CODE_LIFE: Duration = Duration::from_secs(10 * 60);

/// How long a session lives unused (Pairing idle expiry, ADR 0034).
pub const PAIRING_IDLE_EXPIRY: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// How far a proof's `iat` may lie from the daemon's clock, either way.
pub const PROOF_SKEW: Duration = Duration::from_secs(60);

/// How long a proof's `jti` is remembered, and refused on repeat.
pub const JTI_MEMORY: Duration = Duration::from_secs(120);

/// How far a session's last use may run ahead of the file before it is written.
pub const LAST_USED_STEP: Duration = Duration::from_secs(60 * 60);

/// A day, in seconds, as a refusal names [`PAIRING_IDLE_EXPIRY`].
const DAY_SECS: u64 = 24 * 60 * 60;

/// The deadline that drops lapsed sessions.
pub const EXPIRY_DEADLINE: &str = "session-expiry";

/// The request header that carries the proof.
pub const DPOP_HEADER: &str = "dpop";

/// A Pairing code's random bytes: 16, so 22 base64url characters.
const CODE_BYTES: usize = 16;

/// The most Pairing codes kept at once. Minting past it drops the oldest,
/// live or not (a choice of this ticket: 32 codes in 10 minutes is no real
/// use, and a refusal would lock pairing out for the rest of them).
const MAX_CODES: usize = 32;

/// The longest `jti` taken, in bytes.
const MAX_JTI: usize = 256;

/// The longest proof read, in bytes.
const MAX_PROOF: usize = 4096;

/// One paired device, as the daemon holds it. No `Debug`: it holds a key.
struct Session {
    record: PairedDevice,
    /// The last use the file holds.
    written_last_used: EpochMs,
}

/// Whether a session is alive at a moment, or lapsed unused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Liveness {
    Live,
    Lapsed,
}

/// One Pairing code: its digest, never the code.
struct Code {
    digest: [u8; 32],
    expires_at: EpochMs,
    used: bool,
}

/// Everything behind the lock. No `Debug`: [`Sessions`]' own prints counts.
#[derive(Default)]
struct Inner {
    sessions: BTreeMap<DeviceId, Session>,
    codes: Vec<Code>,
    /// Each `jti` seen, and when it may be forgotten.
    seen: BTreeMap<String, EpochMs>,
}

/// The device sessions, the Pairing codes and the proofs' replay memory.
#[derive(Default)]
pub struct Sessions {
    inner: Mutex<Inner>,
    /// Serialises the file's writes, so the last write holds the latest state.
    writing: Arc<tokio::sync::Mutex<()>>,
}

/// The one write of the sessions file that may run: held by the change and
/// by the write itself, so it ends with the write, though the request that
/// asked for it is gone (a `home` read's page may close; ticket 66).
type Writing = Arc<tokio::sync::OwnedMutexGuard<()>>;

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.lock();
        f.debug_struct("Sessions")
            .field("sessions", &inner.sessions.len())
            .field("codes", &inner.codes.len())
            .field("seen", &inner.seen.len())
            .finish()
    }
}

/// Who sent a request: what the gate and the device session found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caller {
    /// The gate's finding.
    pub admitted: Admitted,
    /// The paired device whose session signed it (or minted its ticket);
    /// `None` on the pairing routes.
    pub device: Option<DeviceId>,
}

/// The proof's JWS header, as RFC 9449 shapes it. No `Debug`: it holds a key.
#[derive(Deserialize)]
struct ProofHeader {
    typ: String,
    alg: String,
    jwk: serde_json::Map<String, serde_json::Value>,
}

/// The proof's claims. No `Debug`: nothing of a proof reaches a log.
#[derive(Deserialize)]
struct ProofClaims {
    htm: String,
    htu: String,
    iat: i64,
    jti: String,
}

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits until no write of the sessions file runs, and holds the next.
    async fn write_turn(&self) -> Writing {
        Arc::new(Arc::clone(&self.writing).lock_owned().await)
    }

    /// Checks a Pairing code without using it up: refused 403
    /// `pairing-code` when it is unknown, used or lapsed.
    pub fn check_code(&self, code: &PairingCode, now: EpochMs) -> Result<(), Refusal> {
        let mut inner = self.lock();
        find_code(&mut inner.codes, code, now).map(|_| ())
    }

    /// The sessions alive at `now`, oldest pairing first.
    pub fn devices(&self, now: EpochMs) -> Vec<PairedDevice> {
        let inner = self.lock();
        let mut devices: Vec<PairedDevice> = inner
            .sessions
            .values()
            .filter(|session| !lapsed(&session.record, now))
            .map(|session| session.record.clone())
            .collect();
        devices.sort_by(|a, b| {
            a.paired_at
                .cmp(&b.paired_at)
                .then_with(|| a.device.cmp(&b.device))
        });
        devices
    }

    /// Mints a Pairing code, living [`PAIRING_CODE_LIFE`] from `now`.
    fn mint_code(&self, now: EpochMs) -> Result<(PairingCode, EpochMs), Refusal> {
        let text = random_b64url(CODE_BYTES)?;
        let code = PairingCode::try_from(text.as_str()).map_err(|_| Refusal::internal())?;
        let expires_at = after(now, PAIRING_CODE_LIFE);
        let mut inner = self.lock();
        inner.codes.retain(|code| code.expires_at > now);
        if inner.codes.len() >= MAX_CODES {
            inner.codes.remove(0);
        }
        inner.codes.push(Code {
            digest: digest(code.as_str()),
            expires_at,
            used: false,
        });
        Ok((code, expires_at))
    }

    /// The paired device `device`, when its session is alive at `now`; its
    /// last use becomes `now`. Answers whether the file should be written.
    fn touch(&self, device: &DeviceId, now: EpochMs) -> Result<bool, Refusal> {
        let mut inner = self.lock();
        let Some(session) = inner.sessions.get_mut(device) else {
            return Err(unauthorised("no paired device holds this key"));
        };
        // `by_proof` checks the lapse first, so it outranks a proof fault;
        // this one holds for a ticket's session.
        if lapsed(&session.record, now) {
            return Err(lapse_refused());
        }
        if now > session.record.last_used {
            session.record.last_used = now;
        }
        Ok(now.0.saturating_sub(session.written_last_used.0) >= millis(LAST_USED_STEP))
    }

    /// Whether `device` holds a session alive at `now`: not revoked, not
    /// lapsed. Its last use is not touched.
    pub fn alive(&self, device: &DeviceId, now: EpochMs) -> bool {
        self.lock()
            .sessions
            .get(device)
            .is_some_and(|session| !lapsed(&session.record, now))
    }

    /// The key of `device`'s session, and whether it is alive at `now`.
    fn key_of(&self, device: &DeviceId, now: EpochMs) -> Option<(DeviceJwk, Liveness)> {
        self.lock().sessions.get(device).map(|session| {
            let liveness = if lapsed(&session.record, now) {
                Liveness::Lapsed
            } else {
                Liveness::Live
            };
            (session.record.key.clone(), liveness)
        })
    }

    /// Remembers the `jti` of a proof issued at `iat` (seconds) and seen at
    /// `now`; refuses one still remembered. It is kept [`JTI_MEMORY`], and
    /// past the moment its proof's `iat` leaves [`PROOF_SKEW`], so a proof
    /// dated ahead cannot pass again once its `jti` is forgotten.
    fn remember(&self, jti: &str, iat: i64, now: EpochMs) -> Result<(), Refusal> {
        let mut inner = self.lock();
        inner.seen.retain(|_, forget_at| *forget_at > now);
        if inner.seen.contains_key(jti) {
            return Err(proof_fault("the proof's jti was already used"));
        }
        let iat_ends = u64::try_from(iat)
            .unwrap_or(0)
            .saturating_add(PROOF_SKEW.as_secs() + 1)
            .saturating_mul(1000);
        let forget_at = after(now, JTI_MEMORY).max(EpochMs(iat_ends));
        inner.seen.insert(jti.to_owned(), forget_at);
        Ok(())
    }

    /// The sessions as the file should hold them.
    fn snapshot(&self) -> Vec<PairedDevice> {
        self.lock()
            .sessions
            .values()
            .map(|session| session.record.clone())
            .collect()
    }

    /// Notes the last uses `written` now holds.
    fn mark_written(&self, written: &[PairedDevice]) {
        let mut inner = self.lock();
        for record in written {
            if let Some(session) = inner.sessions.get_mut(&record.device) {
                session.written_last_used = record.last_used;
            }
        }
    }

    /// The earliest moment a session lapses, if any is paired.
    fn next_lapse(&self) -> Option<EpochMs> {
        self.lock()
            .sessions
            .values()
            .map(|session| after(session.record.last_used, PAIRING_IDLE_EXPIRY))
            .min()
    }
}

/// The code `code` among `codes`, alive and unused at `now`.
fn find_code<'a>(
    codes: &'a mut [Code],
    code: &PairingCode,
    now: EpochMs,
) -> Result<&'a mut Code, Refusal> {
    let wanted = digest(code.as_str());
    let Some(found) = codes.iter_mut().find(|known| known.digest == wanted) else {
        return Err(code_refused("the Pairing code is not one this daemon made"));
    };
    if found.used {
        return Err(code_refused("the Pairing code was already used"));
    }
    if found.expires_at <= now {
        return Err(code_refused("the Pairing code expired"));
    }
    Ok(found)
}

/// Builds the state before anything listens: the sessions the store holds.
pub async fn start(base: &Base<'_>) -> Result<Sessions, StartError> {
    let instance = base.instance.clone();
    let devices = tokio::task::spawn_blocking(move || read_paired_devices(&instance))
        .await
        .map_err(|_| StartError::new("session", "the pairing sessions could not be read"))?;
    let sessions = Sessions::default();
    {
        let mut inner = sessions.lock();
        for record in devices {
            inner.sessions.insert(
                record.device.clone(),
                Session {
                    written_last_used: record.last_used,
                    record,
                },
            );
        }
    }
    Ok(sessions)
}

/// Its own long-running work: arms the `session-expiry` deadline.
pub async fn serve(daemon: Arc<Daemon>) {
    arm_expiry(&daemon);
}

/// Arms [`EXPIRY_DEADLINE`] at the next lapse, or cancels it with none paired.
fn arm_expiry(daemon: &Daemon) {
    match daemon.sessions.next_lapse() {
        Some(at) => daemon
            .deadlines
            .arm(EXPIRY_DEADLINE, at, |daemon| async move {
                expire(&daemon).await;
            }),
        None => {
            daemon.deadlines.cancel(EXPIRY_DEADLINE);
        }
    }
}

/// Drops every lapsed session, writes the file, and arms the next lapse.
async fn expire(daemon: &Arc<Daemon>) {
    let now = daemon.deadlines.now();
    let dropped: Vec<Line> = {
        let mut inner = daemon.sessions.lock();
        let lapsed_ids: Vec<DeviceId> = inner
            .sessions
            .iter()
            .filter(|(_, session)| lapsed(&session.record, now))
            .map(|(id, _)| id.clone())
            .collect();
        lapsed_ids
            .iter()
            .filter_map(|id| inner.sessions.remove(id))
            .map(|session| session.record.name)
            .collect()
    };
    for name in &dropped {
        tracing::info!(device = %name, "a pairing lapsed unused");
    }
    if !dropped.is_empty()
        && let Err(refusal) = persist(daemon).await
    {
        tracing::warn!(error = %refusal, "the pairing sessions were not written");
    }
    arm_expiry(daemon);
}

/// The device session of a request to `route`, after the gate: a valid
/// proof on a device route, a valid ticket on a ticket route, nothing on a
/// pairing route. Refuses 401 `session` (or 403 `ticket`), or 400 `invalid`
/// for a faulty proof of a live session.
pub async fn authorise(
    daemon: &Daemon,
    route: &'static Route,
    request: &Parts,
    admitted: Admitted,
) -> Result<Caller, Refusal> {
    let device = match route.auth {
        RouteAuth::PairingCode => None,
        RouteAuth::Ticket => Some(by_ticket(daemon, route, request)?),
        RouteAuth::Device => Some(by_proof(daemon, request)?),
    };
    if let Some(device) = &device {
        let now = daemon.deadlines.now();
        // A last use not written is a lapse up to LAST_USED_STEP early after
        // a restart, never a refused request: `persist` logs its failure.
        if daemon.sessions.touch(device, now)? {
            let _ = persist(daemon).await;
        }
    }
    Ok(Caller { admitted, device })
}

/// The device whose ticket opens this request (403 `ticket`).
fn by_ticket(daemon: &Daemon, route: &Route, request: &Parts) -> Result<DeviceId, Refusal> {
    let query = axum::extract::Query::<TicketQuery>::try_from_uri(&request.uri)
        .map_err(|_| Refusal::new(ErrorCode::Ticket, "no ticket in the query"))?;
    daemon.tickets.take(
        &query.0.ticket,
        route.id,
        request.uri.path(),
        daemon.deadlines.now(),
    )
}

/// The device whose proof signs this request: 401 `session` unless a live
/// session signed it, then 400 `invalid` for a proof that fails a check.
fn by_proof(daemon: &Daemon, request: &Parts) -> Result<DeviceId, Refusal> {
    let mut proofs = request.headers.get_all(DPOP_HEADER).iter();
    let (Some(proof), None) = (proofs.next(), proofs.next()) else {
        return Err(unauthorised("the request carries no single DPoP proof"));
    };
    let proof = proof
        .to_str()
        .ok()
        .filter(|proof| proof.len() <= MAX_PROOF)
        .ok_or_else(|| unauthorised("the DPoP proof is not a compact JWS"))?;
    let mut parts = proof.split('.');
    let (Some(head), Some(body), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(unauthorised("the DPoP proof is not a compact JWS"));
    };
    let header: ProofHeader =
        decode_json(head).ok_or_else(|| unauthorised("the DPoP proof's header is unreadable"))?;
    if header.typ != "dpop+jwt" || header.alg != "ES256" {
        return Err(unauthorised(
            "the DPoP proof is not typ dpop+jwt with alg ES256",
        ));
    }
    let key = proof_key(&header.jwk)?;
    let device = thumbprint(&key)?;
    // The session's own key verifies, not the header's: they match by thumbprint.
    let now = daemon.deadlines.now();
    let (key, liveness) = daemon
        .sessions
        .key_of(&device, now)
        .ok_or_else(|| unauthorised("no paired device holds this key"))?;
    let verifying =
        verifying_key(&key).ok_or_else(|| unauthorised("the session's key is not a P-256 key"))?;
    let signature = URL_SAFE_NO_PAD
        .decode(signature)
        .ok()
        .and_then(|bytes| Signature::from_slice(&bytes).ok())
        .ok_or_else(|| unauthorised("the DPoP proof's signature does not verify"))?;
    let signed = &proof[..head.len() + 1 + body.len()];
    verifying
        .verify(signed.as_bytes(), &signature)
        .map_err(|_| unauthorised("the DPoP proof's signature does not verify"))?;
    // A lapsed session outranks any fault of its proof: the page forgets it.
    if liveness == Liveness::Lapsed {
        return Err(lapse_refused());
    }

    // From here a live session signed the proof: a fault is 400, never 401.
    let claims: ProofClaims =
        decode_json(body).ok_or_else(|| proof_fault("the DPoP proof's claims are unreadable"))?;
    if claims.htm != request.method.as_str() {
        return Err(proof_fault("the proof's htm is not this request's method"));
    }
    // RFC 9449: the URI without query and fragment, compared once normalised.
    let wanted = format!("{}{}", serve_url(daemon)?, request.uri.path());
    let claimed = url::Url::parse(&claims.htu)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .map(|url| format!("{}{}", url.origin().ascii_serialization(), url.path()));
    if claimed.as_deref() != Some(wanted.as_str()) {
        return Err(proof_fault("the proof's htu is not this request's URL"));
    }
    let now_secs = i64::try_from(now.0 / 1000).unwrap_or(i64::MAX);
    if claims.iat.abs_diff(now_secs) > PROOF_SKEW.as_secs() {
        // Both clocks, in seconds, so the page can say the device's is off.
        return Err(proof_fault(&format!(
            "the proof's iat {} is more than {} s from the daemon's clock {now_secs}",
            claims.iat,
            PROOF_SKEW.as_secs()
        )));
    }
    if claims.jti.is_empty() || claims.jti.len() > MAX_JTI {
        return Err(proof_fault("the proof's jti is empty or too long"));
    }
    daemon.sessions.remember(&claims.jti, claims.iat, now)?;
    Ok(device)
}

/// A base64url JSON part of the proof, when it reads.
fn decode_json<T: serde::de::DeserializeOwned>(part: &str) -> Option<T> {
    URL_SAFE_NO_PAD
        .decode(part)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// The public JWK of a proof's header: an EC P-256 key, never a private one.
fn proof_key(jwk: &serde_json::Map<String, serde_json::Value>) -> Result<DeviceJwk, Refusal> {
    if jwk.contains_key("d") {
        return Err(unauthorised("the DPoP proof's jwk holds a private key"));
    }
    let field = |name: &str| jwk.get(name).and_then(serde_json::Value::as_str);
    let (Some("EC"), Some("P-256"), Some(x), Some(y)) =
        (field("kty"), field("crv"), field("x"), field("y"))
    else {
        return Err(unauthorised("the DPoP proof's jwk is not an EC P-256 key"));
    };
    let (Ok(x), Ok(y)) = (B64Url::try_from(x), B64Url::try_from(y)) else {
        return Err(unauthorised("the DPoP proof's jwk is not an EC P-256 key"));
    };
    Ok(DeviceJwk {
        kty: JwkKty::Ec,
        crv: JwkCrv::P256,
        x,
        y,
    })
}

/// The key's ECDSA verifier, when its coordinates make a P-256 point.
fn verifying_key(key: &DeviceJwk) -> Option<VerifyingKey> {
    let x = URL_SAFE_NO_PAD.decode(key.x.as_str()).ok()?;
    let y = URL_SAFE_NO_PAD.decode(key.y.as_str()).ok()?;
    if x.len() != 32 || y.len() != 32 {
        return None;
    }
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&x);
    sec1.extend_from_slice(&y);
    VerifyingKey::from_sec1_bytes(&sec1).ok()
}

/// The key's RFC 7638 thumbprint: base64url of the SHA-256 of its required
/// members in lexical order, which is the device's id.
pub fn thumbprint(key: &DeviceJwk) -> Result<DeviceId, Refusal> {
    let canonical = format!(
        r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
        key.x.as_str(),
        key.y.as_str()
    );
    // A SHA-256 is 43 base64url characters, a DeviceId's shape.
    DeviceId::try_from(URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes())))
        .map_err(|_| Refusal::internal())
}

/// Mints a Pairing code and its link: what `pair-code` and `agent-flow
/// pair` answer.
pub fn pairing_link(daemon: &Daemon) -> Result<PairCodeResponse, Refusal> {
    let serve_url = serve_url(daemon)?;
    let (code, expires_at) = daemon.sessions.mint_code(daemon.deadlines.now())?;
    let link = format!(
        "{}/environments/add#{serve_url}&{}",
        daemon.instance.page_origin(),
        code.as_str()
    );
    let link = WebLink::try_from(link).map_err(|_| Refusal::internal())?;
    tracing::info!("a Pairing code was minted");
    Ok(PairCodeResponse {
        code,
        link,
        expires_at,
    })
}

/// What the pairing page shows for a valid code, which stays unused
/// (`pair-info`). Refused 403 `pairing-code`.
pub fn pair_info(daemon: &Daemon, code: &PairingCode) -> Result<PairInfoResponse, Refusal> {
    daemon.sessions.check_code(code, daemon.deadlines.now())?;
    let identity = &daemon.identity;
    Ok(PairInfoResponse {
        hostname: identity.hostname.clone(),
        environment: identity.environment.clone(),
        version: identity.version.clone(),
        protocol: PROTOCOL,
    })
}

/// The devices paired with this Environment, oldest pairing first, the
/// one `caller` signed with marked `current` (`devices`).
pub fn device_views(daemon: &Daemon, caller: &Caller) -> DevicesResponse {
    let devices = daemon
        .sessions
        .devices(daemon.deadlines.now())
        .into_iter()
        .map(|paired| DeviceView {
            current: caller.device.as_ref() == Some(&paired.device),
            device: paired.device,
            name: paired.name,
            paired_at: paired.paired_at,
            last_used: paired.last_used,
            pushes: if paired.pushes {
                DevicePushes::On
            } else {
                DevicePushes::Off
            },
        })
        .collect();
    DevicesResponse { devices }
}

/// Trades a Pairing code for a device's pairing (`pair-redeem`): the code is
/// used up and the device's session written. Refused 403 `pairing-code`, or
/// 400 `invalid` for a key that is not a P-256 point.
pub async fn redeem(
    daemon: &Daemon,
    code: &PairingCode,
    key: DeviceJwk,
    name: Line,
    pushes: bool,
) -> Result<PairRedeemResponse, Refusal> {
    if verifying_key(&key).is_none() {
        return Err(Refusal::new(
            ErrorCode::Invalid,
            "the key is not a P-256 public key",
        ));
    }
    let device = thumbprint(&key)?;
    let now = daemon.deadlines.now();
    let record = PairedDevice {
        device: device.clone(),
        name: name.clone(),
        key,
        paired_at: now,
        last_used: now,
        pushes,
    };
    // Held across the change and its write, so no other write saves a
    // change this one may undo.
    let writing = daemon.sessions.write_turn().await;
    let previous = {
        let mut inner = daemon.sessions.lock();
        find_code(&mut inner.codes, code, now)?.used = true;
        inner.sessions.insert(
            device.clone(),
            Session {
                record,
                written_last_used: EpochMs(0),
            },
        )
    };
    if let Err(refusal) = write_now(daemon, &writing).await {
        // Undo: the code may be tried again, and the old pairing stands.
        let mut inner = daemon.sessions.lock();
        match previous {
            Some(previous) => inner.sessions.insert(device.clone(), previous),
            None => inner.sessions.remove(&device),
        };
        let wanted = digest(code.as_str());
        if let Some(code) = inner.codes.iter_mut().find(|known| known.digest == wanted) {
            code.used = false;
        }
        return Err(refusal);
    }
    tracing::info!(device = %name, "a device paired");
    arm_expiry(daemon);
    let identity = &daemon.identity;
    Ok(PairRedeemResponse {
        device,
        hostname: identity.hostname.clone(),
        environment: identity.environment.clone(),
        version: identity.version.clone(),
        protocol: PROTOCOL,
    })
}

/// Ends `device`'s pairing: its session dropped and the file written. Its
/// name, or 404 `not-found` when it is not paired.
pub async fn end_pairing(daemon: &Daemon, device: &DeviceId) -> Result<Line, Refusal> {
    // Held across the change and its write, as in `redeem`.
    let writing = daemon.sessions.write_turn().await;
    end_now(daemon, device, &writing).await
}

/// [`end_pairing`], in the caller's turn to write.
async fn end_now(daemon: &Daemon, device: &DeviceId, writing: &Writing) -> Result<Line, Refusal> {
    let removed = daemon.sessions.lock().sessions.remove(device);
    let Some(removed) = removed else {
        return Err(Refusal::new(
            ErrorCode::NotFound,
            "no device with this id is paired",
        ));
    };
    if let Err(refusal) = write_now(daemon, writing).await {
        daemon
            .sessions
            .lock()
            .sessions
            .insert(device.clone(), removed);
        return Err(refusal);
    }
    tracing::info!(device = %removed.record.name, "a pairing was revoked");
    arm_expiry(daemon);
    Ok(removed.record.name)
}

/// Writes the sessions file with the sessions held now, once no other
/// write runs.
async fn persist(daemon: &Daemon) -> Result<(), Refusal> {
    let writing = daemon.sessions.write_turn().await;
    write_now(daemon, &writing).await
}

/// Writes the sessions file with the sessions held now, in the caller's turn
/// to write.
async fn write_now(daemon: &Daemon, writing: &Writing) -> Result<(), Refusal> {
    let devices = daemon.sessions.snapshot();
    let instance = daemon.instance.clone();
    let writing = Arc::clone(writing);
    let written = tokio::task::spawn_blocking(move || {
        let _writing = writing;
        write_paired_devices(&instance, &devices).map(|()| devices)
    })
    .await
    .map_err(|_| Refusal::internal())?
    .map_err(|err| {
        tracing::warn!(error = %err, "the pairing sessions were not written");
        Refusal::of_kind(err.kind(), "the pairing sessions could not be written")
    })?;
    daemon.sessions.mark_written(&written);
    Ok(())
}

/// The Instance config's `serve_url`, or 503 `unavailable` without one.
fn serve_url(daemon: &Daemon) -> Result<&str, Refusal> {
    daemon
        .instance
        .serve_url()
        .map_err(|err| Refusal::new(ErrorCode::Unavailable, err.to_string()))
}

/// The local socket's `pair`: mints a Pairing code and its link
/// (`SocketAnswer::PairCode`).
pub async fn pair(daemon: &Arc<Daemon>) -> Result<SocketAnswer, Refusal> {
    let minted = pairing_link(daemon)?;
    Ok(SocketAnswer::PairCode {
        code: minted.code,
        link: minted.link,
        expires_at: minted.expires_at,
    })
}

/// The local socket's `pair revoke <device>`: ends that device's pairing,
/// named by its id or its name (`SocketAnswer::Revoked`). It looks the device
/// up once no write runs: a revoke whose write fails puts the pairing back,
/// and until then the sessions read as if it had ended (ticket 66).
pub async fn revoke(daemon: &Arc<Daemon>, device: &Line) -> Result<SocketAnswer, Refusal> {
    tracing::debug!("a revoke was asked");
    // Held from the look-up to the end of its own write.
    let writing = daemon.sessions.write_turn().await;
    let now = daemon.deadlines.now();
    let paired = daemon.sessions.devices(now);
    let by_id: Vec<&PairedDevice> = paired
        .iter()
        .filter(|paired| paired.device.as_str() == device.as_str())
        .collect();
    let matches = if by_id.is_empty() {
        paired
            .iter()
            .filter(|paired| paired.name.as_str() == device.as_str())
            .collect()
    } else {
        by_id
    };
    let id = match matches.as_slice() {
        [one] => one.device.clone(),
        [] => {
            return Err(Refusal::new(
                ErrorCode::NotFound,
                format!("no paired device is named {device}"),
            ));
        }
        _ => {
            return Err(Refusal::new(
                ErrorCode::Conflict,
                format!("more than one paired device is named {device}: revoke it by its id"),
            ));
        }
    };
    let name = end_now(daemon, &id, &writing).await?;
    Ok(SocketAnswer::Revoked { device: id, name })
}

/// `len` random bytes as base64url, for a Pairing code or a ticket.
pub(crate) fn random_b64url(len: usize) -> Result<String, Refusal> {
    let mut bytes = vec![0_u8; len];
    getrandom::fill(&mut bytes).map_err(|err| {
        tracing::warn!(error = %err, "the system's randomness failed");
        Refusal::internal()
    })?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Whether `device`'s session has lapsed at `now`.
fn lapsed(device: &PairedDevice, now: EpochMs) -> bool {
    now.0.saturating_sub(device.last_used.0) > millis(PAIRING_IDLE_EXPIRY)
}

/// A code's SHA-256.
fn digest(code: &str) -> [u8; 32] {
    Sha256::digest(code.as_bytes()).into()
}

/// `at` moved on by `by`.
fn after(at: EpochMs, by: Duration) -> EpochMs {
    EpochMs(at.0.saturating_add(millis(by)))
}

/// A duration in milliseconds, saturating.
pub(crate) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// A 401 `session`: no live session signed the request.
fn unauthorised(line: &str) -> Refusal {
    Refusal::new(ErrorCode::Session, line)
}

/// The 401 `session` of a session that lapsed unused.
fn lapse_refused() -> Refusal {
    unauthorised(&format!(
        "the session lapsed after {} days unused",
        PAIRING_IDLE_EXPIRY.as_secs() / DAY_SECS
    ))
}

/// A 400 `invalid`: a live session's proof failed a freshness or binding
/// check (ticket 86), which leaves the device paired.
fn proof_fault(line: &str) -> Refusal {
    Refusal::new(ErrorCode::Invalid, line)
}

/// A 403 `pairing-code`.
fn code_refused(line: &str) -> Refusal {
    Refusal::new(ErrorCode::PairingCode, line)
}
