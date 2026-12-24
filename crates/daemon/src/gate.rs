//! The gate (ADR 0005; spec "The gate"): through `tailscale serve`,
//! the Allowed login, no Funnel header, and a whois naming an Allowed device,
//! with the Whois memory. `api/mod.rs` calls [`admit`] once for every
//! request, routed or not, on both listeners: no route skips it, and there
//! is no loopback read (ADR 0038). The Funnel check runs in [`start`].
//! Ported from matt-board's `server/src/http/gate.ts`,
//! `server/src/gate/whois.ts` and `server/src/startup/funnel-check.ts`.
//!
//! A request passes only if all of these hold, checked in this order:
//!
//! 1. it carries no `Tailscale-Funnel-Request` header, whatever its value;
//! 2. it carries `Tailscale-User-Login`, exactly the Allowed login: the one
//!    in the Instance's `allowed_login()`, read on every request
//!    (`store::allowed`). No login is compiled in. A file that is missing,
//!    unreadable, empty or holds more than one login refuses every request,
//!    with one line naming the file and what to write;
//! 3. it carries one `X-Forwarded-For` holding exactly one IP, as serve sets it;
//! 4. a whois over tailscaled's LocalAPI socket (`Instance::whois_socket`)
//!    names the device at that IP; where that socket does not exist (the
//!    Mac's GUI Tailscale, whose LocalAPI is a TCP port), `tailscale whois
//!    --json <ip>` through `programs::tailscale` names it instead, from the
//!    same JSON (ADR 0034, 0040). Its sameuserproof file is never read;
//!    a socket that exists but fails never falls back;
//! 5. that device's StableID is on the Allowed-device list, read on every
//!    request (`store::allowed`).
//!
//! The first three stop a request before whois runs: no line added to the
//! list could admit it. A refusal is 403 `gate`, one line; when whois named
//! the device it carries ADR 0007's 403 content, the device's name, its
//! StableID and the one line to add to the list, which comes before the
//! list's path so a cut line keeps it (a name and a StableID are at most 64
//! characters each, and the path is bounded by the Instance's socket bound,
//! so the line stays well under a `Line`'s 500).
//!
//! matt-board's gate also checked `Host` against the Board's origin, against
//! DNS rebinding. ADR 0034's page lives on another origin and every request
//! is signed by the paired device key (the device session, after the gate),
//! which is what guards against DNS rebinding here.
//!
//! **The Whois memory** ([`WHOIS_MEMORY`], 1 min on the Instance's clock):
//! the device whois named for an IP is kept, so a page load asks once, and
//! requests asking about one IP at once share the whois in flight, on
//! either path. A whois that fails is never kept, and its line names the path
//! that failed ([`Via`]). A whois in flight always ends within
//! [`WHOIS_TIMEOUT`], both paths together: every request runs as its own
//! task to its end, even when its client goes (`api/mod.rs`), so a shared
//! whois is never left unpolled. A whois whose answer has arrived is never
//! failed by its deadline because the daemon was busy: `tokio::time::timeout`
//! polls the whois before its clock. A `tailscale whois` that fails or runs
//! out of time is also logged once at warn (EXE-5), never quoting its stdout.
//!
//! **The Funnel check** (EXE-5's one exception): `tailscale serve status
//! --json` through `programs::tailscale`. Funnel is on for this daemon when
//! a serve config (the node's, a foreground session's or a Service's) has
//! `AllowFunnel` on a `host:port` that is the Instance's `serve_url`, or
//! whose web handler proxies to this daemon's API or Prototype port on
//! loopback (an Instance with no `serve_url` checks the second alone). A
//! live instance then refuses to start (`agent-flow daemon: gate: <line>`,
//! exit 1), and so it does when the check cannot run: it cannot prove
//! Funnel is off. A test instance logs one warning and starts.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use agent_flow_exec::ExecError;
use agent_flow_schema::routes::ErrorCode;
use agent_flow_schema::vocab::{EpochMs, Line};
use agent_flow_store::allowed::{read_allowed_devices, read_allowed_login};
use agent_flow_store::instance::Instance;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use http::HeaderMap;
use http::request::Parts;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::api::Refusal;
use crate::deadlines::later;
use crate::programs::tailscale::{self, ServeConfig, Whois};
use crate::{Base, Daemon, StartError};

/// The login `tailscale serve` stamps on a request it proxies.
pub const LOGIN_HEADER: &str = "tailscale-user-login";

/// The header `tailscale serve` adds to a request Funnel relayed.
pub const FUNNEL_HEADER: &str = "tailscale-funnel-request";

/// The device address `tailscale serve` forwards: one IP.
pub const FORWARDED_FOR: &str = "x-forwarded-for";

/// The Whois memory: how long the device whois named for an IP is kept
/// (ADR 0005; spec's named defaults).
pub const WHOIS_MEMORY: Duration = Duration::from_secs(60);

/// How long one whois may take, connect to last byte, before the gate refuses.
pub const WHOIS_TIMEOUT: Duration = Duration::from_secs(3);

/// The longest whois answer read: tailscaled's is a few KiB.
pub const MAX_WHOIS_BYTES: usize = 256 * 1024;

/// The longest device name kept from a whois, in characters.
pub const MAX_DEVICE_NAME: usize = 64;

/// The longest StableID taken from a whois, in characters.
pub const MAX_STABLE_ID: usize = 64;

/// The host name tailscaled's LocalAPI answers to.
const LOCAL_API_HOST: &str = "local-tailscaled.sock";

/// A tailnet device, as whois names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its StableID: letters and digits, at most [`MAX_STABLE_ID`].
    pub stable_id: Line,
    /// Its short name, one word of at most [`MAX_DEVICE_NAME`] characters.
    pub name: Line,
}

impl Device {
    /// The Allowed-device list's line that admits it (ADR 0007).
    pub fn line(&self) -> String {
        format!("{} {}", self.stable_id, self.name)
    }
}

/// The path a whois took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// tailscaled's LocalAPI socket.
    Socket,
    /// `tailscale whois --json`, where there is no such socket.
    Cli,
}

impl std::fmt::Display for Via {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Via::Socket => "tailscaled's socket",
            Via::Cli => "`tailscale whois`",
        })
    }
}

/// Why whois named no device for an IP: one line, naming the path that failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WhoisError {
    /// tailscaled knows no device at that IP.
    #[error("whois knows no device at {ip}")]
    Unknown {
        /// The forwarded IP.
        ip: IpAddr,
    },
    /// No answer within [`WHOIS_TIMEOUT`].
    #[error("whois for {ip} through {via} gave no answer within {} s", WHOIS_TIMEOUT.as_secs())]
    Timeout {
        /// The forwarded IP.
        ip: IpAddr,
        /// The path still asking.
        via: Via,
    },
    /// The socket could not be reached or read, or `tailscale whois` failed.
    #[error("whois for {ip} through {via} failed: {reason}")]
    Failed {
        /// The forwarded IP.
        ip: IpAddr,
        /// The path that failed.
        via: Via,
        /// Why: one line, never the answer's bytes.
        reason: String,
    },
    /// An answer that is not a whois naming a device.
    #[error("whois for {ip} through {via} named no device: {what}")]
    Unreadable {
        /// The forwarded IP.
        ip: IpAddr,
        /// The path that answered.
        via: Via,
        /// What was wrong with it, never its bytes.
        what: String,
    },
}

type Asking = Shared<BoxFuture<'static, Result<Device, WhoisError>>>;

/// What the gate holds for one IP.
enum Slot {
    /// The device whois named, until then.
    Known { device: Device, until: EpochMs },
    /// The whois in flight, which every request asking now shares.
    Asking(Asking),
}

/// The gate's state: the Whois memory. The Allowed devices are read on
/// every request, never kept.
#[derive(Default)]
pub struct Gate {
    memory: Mutex<BTreeMap<IpAddr, Slot>>,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let known = self
            .lock()
            .values()
            .filter(|slot| matches!(slot, Slot::Known { .. }))
            .count();
        f.debug_struct("Gate").field("known", &known).finish()
    }
}

/// What the gate found of a request it let through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Admitted {
    /// The Allowed device's name, from the whois.
    pub name: Option<Line>,
    /// The Allowed device's StableID, from the whois.
    pub stable_id: Option<Line>,
}

/// Builds the gate and runs the Funnel check; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Gate, StartError> {
    funnel_check(base.instance).await?;
    Ok(Gate::default())
}

/// Its own long-running work, spawned once every subsystem has started:
/// none, since the Whois memory is pruned as it is read.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// Lets a request through, or refuses it 403 `gate` with ADR 0007's
/// content. `request` holds the headers `tailscale serve` adds and, in its
/// extensions, the peer's `ConnectInfo<SocketAddr>`.
pub async fn admit(daemon: &Daemon, request: &Parts) -> Result<Admitted, Refusal> {
    not_funnelled(&request.headers)?;
    let login = allowed_login(daemon).await?;
    let ip = through_serve(&request.headers, &login)?;
    let device = daemon
        .gate
        .device_at(daemon, ip)
        .await
        .map_err(|err| refused(err.to_string()))?;
    let instance = daemon.instance.clone();
    let allowed = tokio::task::spawn_blocking(move || read_allowed_devices(&instance))
        .await
        .map_err(|_| {
            // main's panic hook printed the panic's line (RS-6); no device passes.
            refused("the Allowed-device list could not be read")
        })?;
    if !allowed.contains(device.stable_id.as_str()) {
        let list = daemon.instance.allowed_devices();
        return Err(refused(format!(
            "{} ({}) is not an Allowed device; to allow it, add the line `{}` to {}",
            device.name,
            device.stable_id,
            device.line(),
            list.display()
        )));
    }
    Ok(Admitted {
        name: Some(device.name),
        stable_id: Some(device.stable_id),
    })
}

/// Check 1: Funnel did not relay the request. It comes before the Allowed
/// login is read, so nobody outside the tailnet is told where its file is.
fn not_funnelled(headers: &HeaderMap) -> Result<(), Refusal> {
    if headers.contains_key(FUNNEL_HEADER) {
        return Err(refused("the request was relayed through Tailscale Funnel"));
    }
    Ok(())
}

/// The Allowed login as its file holds it now; the refusal's line gives what
/// to write before the path, so a cut line keeps it.
async fn allowed_login(daemon: &Daemon) -> Result<String, Refusal> {
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || {
        read_allowed_login(&instance).map_err(|err| {
            refused(format!(
                "no Allowed login: write the one Tailscale login to let through, alone on a line, in {}: {err}",
                instance.allowed_login().display()
            ))
        })
    })
    .await
    .unwrap_or_else(|_| {
        // main's panic hook printed the panic's line (RS-6); no request passes.
        Err(refused("the Allowed login could not be read"))
    })
}

/// Checks 2 and 3: the request came through `tailscale serve` with the
/// Allowed `login`; the one IP it forwards.
fn through_serve(headers: &HeaderMap, login: &str) -> Result<IpAddr, Refusal> {
    let Some(theirs) = headers.get(LOGIN_HEADER) else {
        return Err(refused(
            "the request did not come through tailscale serve: it carries no Tailscale login",
        ));
    };
    if theirs.as_bytes() != login.as_bytes() {
        return Err(refused(
            "the request's Tailscale login is not the Allowed login",
        ));
    }
    let mut forwarded = headers.get_all(FORWARDED_FOR).iter();
    let (Some(address), None) = (forwarded.next(), forwarded.next()) else {
        return Err(refused(
            "the request did not come through tailscale serve: it forwards no one device address",
        ));
    };
    address
        .to_str()
        .ok()
        .and_then(|text| text.trim().parse::<IpAddr>().ok())
        .ok_or_else(|| refused("the request's forwarded device address is not one IP address"))
}

/// A 403 `gate` with this line.
fn refused(line: impl AsRef<str>) -> Refusal {
    Refusal::new(ErrorCode::Gate, line)
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<IpAddr, Slot>> {
        // A panic while held leaves the memory as it was: still usable.
        self.memory
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The device at `ip`: known from a whois within [`WHOIS_MEMORY`], else
    /// asked, once for every request asking now.
    async fn device_at(&self, daemon: &Daemon, ip: IpAddr) -> Result<Device, WhoisError> {
        let asking = {
            let now = daemon.deadlines.now();
            let mut memory = self.lock();
            memory.retain(|_, slot| match slot {
                Slot::Known { until, .. } => *until > now,
                Slot::Asking(_) => true,
            });
            match memory.get(&ip) {
                Some(Slot::Known { device, .. }) => return Ok(device.clone()),
                Some(Slot::Asking(asking)) => asking.clone(),
                None => {
                    let asking = whois(daemon.instance.whois_socket().to_path_buf(), ip)
                        .boxed()
                        .shared();
                    memory.insert(ip, Slot::Asking(asking.clone()));
                    asking
                }
            }
        };
        let found = asking.clone().await;
        let mut memory = self.lock();
        let ours = matches!(memory.get(&ip), Some(Slot::Asking(slot)) if slot.ptr_eq(&asking));
        if ours {
            match &found {
                Ok(device) => {
                    let until = later(daemon.deadlines.now(), WHOIS_MEMORY);
                    let device = device.clone();
                    memory.insert(ip, Slot::Known { device, until });
                }
                // A failure is never kept: the next request asks again.
                Err(_) => {
                    memory.remove(&ip);
                }
            }
        }
        found
    }
}

/// One whois, under [`WHOIS_TIMEOUT`] from the socket's connect to the
/// CLI's exit. `tokio::time::timeout_at` polls the whois before its clock,
/// so an answer already there wins over a deadline that passed while the
/// daemon was busy. Only a socket that does not exist falls back to the CLI.
async fn whois(socket: PathBuf, ip: IpAddr) -> Result<Device, WhoisError> {
    let deadline = tokio::time::Instant::now() + WHOIS_TIMEOUT;
    let over_socket = async {
        match tokio::net::UnixStream::connect(&socket).await {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => Some(Err(WhoisError::Failed {
                ip,
                via: Via::Socket,
                reason: err.to_string(),
            })),
            Ok(stream) => Some(ask(stream, ip).await),
        }
    };
    match tokio::time::timeout_at(deadline, over_socket).await {
        Ok(Some(found)) => found,
        Ok(None) => {
            let found = tokio::time::timeout_at(deadline, ask_cli(ip))
                .await
                .unwrap_or(Err(WhoisError::Timeout { ip, via: Via::Cli }));
            // An adapter failure is logged once (EXE-5); an IP no device
            // holds is an answer, not a failure.
            if let Err(err) = &found
                && !matches!(err, WhoisError::Unknown { .. })
            {
                tracing::warn!("the gate: {err}");
            }
            found
        }
        Err(_) => Err(WhoisError::Timeout {
            ip,
            via: Via::Socket,
        }),
    }
}

/// `GET /localapi/v0/whois?addr=<ip>` over tailscaled's socket, as one
/// HTTP/1.0 exchange: the answer runs to the connection's end, unchunked.
async fn ask(mut stream: tokio::net::UnixStream, ip: IpAddr) -> Result<Device, WhoisError> {
    let failed = |err: std::io::Error| WhoisError::Failed {
        ip,
        via: Via::Socket,
        reason: err.to_string(),
    };
    let unreadable = |what: &str| WhoisError::Unreadable {
        ip,
        via: Via::Socket,
        what: what.to_owned(),
    };
    let request = format!(
        "GET /localapi/v0/whois?addr={ip} HTTP/1.0\r\nHost: {LOCAL_API_HOST}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.map_err(failed)?;
    let mut answer = Vec::new();
    let limit = u64::try_from(MAX_WHOIS_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    (&mut stream)
        .take(limit)
        .read_to_end(&mut answer)
        .await
        .map_err(failed)?;
    if answer.len() > MAX_WHOIS_BYTES {
        return Err(unreadable(&format!(
            "more than {} KiB",
            MAX_WHOIS_BYTES / 1024
        )));
    }
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| unreadable("no HTTP head"))?;
    let head = String::from_utf8_lossy(&answer[..split]);
    let body = &answer[split + 4..];
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| unreadable("no HTTP status"))?;
    let chunked = lines.any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("transfer-encoding")
                && value.trim().eq_ignore_ascii_case("chunked")
        })
    });
    match status {
        200 if chunked => Err(unreadable("a chunked answer")),
        200 => serde_json::from_slice::<Whois>(body)
            .ok()
            .and_then(device_of)
            .ok_or_else(|| unreadable("no Node with a StableID")),
        404 => Err(WhoisError::Unknown { ip }),
        other => Err(WhoisError::Failed {
            ip,
            via: Via::Socket,
            reason: format!("tailscaled answered {other}"),
        }),
    }
}

/// `tailscale whois --json <ip>`, where tailscaled has no LocalAPI socket.
async fn ask_cli(ip: IpAddr) -> Result<Device, WhoisError> {
    match tailscale::whois(ip).await {
        Ok(Some(whois)) => device_of(whois).ok_or_else(|| WhoisError::Unreadable {
            ip,
            via: Via::Cli,
            what: "no Node with a StableID".to_owned(),
        }),
        Ok(None) => Err(WhoisError::Unknown { ip }),
        Err(ExecError::Timeout { .. }) => Err(WhoisError::Timeout { ip, via: Via::Cli }),
        Err(err) => Err(WhoisError::Failed {
            ip,
            via: Via::Cli,
            reason: err.to_string(),
        }),
    }
}

/// The device a whois answer names, on either path: a StableID of letters
/// and digits, and a name made one word (whitespace and control characters
/// become `-`).
fn device_of(whois: Whois) -> Option<Device> {
    let node = whois.node?;
    let stable_id = node.stable_id?;
    let shaped = !stable_id.is_empty()
        && stable_id.chars().count() <= MAX_STABLE_ID
        && stable_id.chars().all(|c| c.is_ascii_alphanumeric());
    if !shaped {
        return None;
    }
    let short = node
        .name
        .as_deref()
        .and_then(|fqdn| fqdn.split('.').next())
        .map(str::to_owned);
    let name = [node.computed_name, short]
        .into_iter()
        .flatten()
        .map(|name| one_word(&name))
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| "unnamed".to_owned());
    Some(Device {
        stable_id: Line::try_from(stable_id).ok()?,
        name: Line::try_from(name).ok()?,
    })
}

/// `name` as one word of at most [`MAX_DEVICE_NAME`] characters.
fn one_word(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().take(MAX_DEVICE_NAME) {
        if c.is_whitespace() || c.is_control() {
            if !out.ends_with('-') {
                out.push('-');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The Funnel check at start: refuses a live instance whose serve port has
/// Funnel on, or whose serve status cannot be read; a test instance warns
/// once and starts.
async fn funnel_check(instance: &Instance) -> Result<(), StartError> {
    let problem = match tailscale::serve_status().await {
        Ok(status) => match funnel_on(&status, instance) {
            None => return Ok(()),
            Some(key) => {
                let port = key.rsplit(':').next().unwrap_or_default();
                format!(
                    "Tailscale Funnel is on for {key}, which serves this daemon; turn it off with `tailscale funnel --https={port} off`"
                )
            }
        },
        Err(err) => cannot_check(&err),
    };
    if instance.is_test() {
        tracing::warn!("the Funnel check: {problem}; a test instance starts anyway");
        Ok(())
    } else {
        Err(StartError::new("gate", problem))
    }
}

/// The line of a Funnel check that could not run: the adapter's one line.
fn cannot_check(err: &ExecError) -> String {
    format!("the Funnel check could not read serve status: {err}")
}

/// The first `host:port` with Funnel on that serves this daemon, in any
/// serve config the status holds.
fn funnel_on(status: &ServeConfig, instance: &Instance) -> Option<String> {
    let serve_url = instance.serve_url().ok().and_then(host_port);
    let ports = [instance.api_port(), instance.prototype_port()];
    let configs = std::iter::once(status)
        .chain(status.foreground.values())
        .chain(status.services.values());
    for config in configs {
        for (key, on) in &config.allow_funnel {
            if !on {
                continue;
            }
            let key = key.to_ascii_lowercase();
            let named = serve_url.as_deref() == Some(key.as_str());
            let proxied = config
                .web
                .iter()
                .filter(|(web, _)| web.eq_ignore_ascii_case(&key))
                .flat_map(|(_, server)| server.handlers.values())
                .filter_map(|handler| handler.proxy.as_deref())
                .any(|proxy| proxies_to(proxy, &ports));
            if named || proxied {
                return Some(key);
            }
        }
    }
    None
}

/// `<lower-case host>:<port>` of an origin, the key serve status uses
/// (443 for an `https` origin that names no port, 80 for `http`).
fn host_port(origin: &str) -> Option<String> {
    let url = url::Url::parse(origin).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let port = url.port_or_known_default()?;
    Some(format!("{host}:{port}"))
}

/// Whether a serve handler's proxy target is one of `ports` on loopback:
/// `http://127.0.0.1:4480`, `localhost:4480` or a bare `4480`.
fn proxies_to(proxy: &str, ports: &[u16]) -> bool {
    if let Ok(port) = proxy.trim().parse::<u16>() {
        return ports.contains(&port);
    }
    let with_scheme = if proxy.contains("://") {
        proxy.to_owned()
    } else {
        format!("http://{proxy}")
    };
    let Ok(url) = url::Url::parse(&with_scheme) else {
        return false;
    };
    let loopback = match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    loopback && url.port().is_some_and(|port| ports.contains(&port))
}
