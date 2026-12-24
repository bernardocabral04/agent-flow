//! `tailscale` (EXE-3): the gate's Funnel check at start reads
//! `tailscale serve status --json` through [`serve_status`], and the gate's
//! whois asks `tailscale whois --json <ip>` through [`whois`] where there is
//! no LocalAPI socket (ADR 0034, 0040: the Mac's GUI Tailscale).
//!
//! One typed function per use, run by `agent_flow_exec::run` (EXE-1) under
//! its named timeout ([`SERVE_STATUS_TIMEOUT`], [`WHOIS_TIMEOUT`]).
//! `tailscale` has no prompt to switch off: stdin is null, so it cannot ask.
//! A failure is one [`ExecError`] line headed `tailscale:` that never quotes
//! stdout (EXE-2); output that is not the JSON asked for is one too.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

use agent_flow_exec::{Call, ExecError};
use serde::{Deserialize, Deserializer};

/// The program's name on the PATH.
pub const PROGRAM: &str = "tailscale";

/// How long `tailscale serve status --json` may take: it asks the local
/// tailscaled only.
pub const SERVE_STATUS_TIMEOUT: Duration = Duration::from_secs(5);

/// How long `tailscale whois --json` may take: the gate's whois timeout
/// (`gate::WHOIS_TIMEOUT`), which bounds the whole whois anyway.
pub const WHOIS_TIMEOUT: Duration = Duration::from_secs(3);

/// What `tailscale whois` prints on stderr, exit 1, for an IP no device holds.
const PEER_NOT_FOUND: &str = "peer not found";

/// One serve config, as `tailscale serve status --json` prints it (ipn's
/// `ServeConfig`): the node's own, each foreground session's and each
/// Tailscale Service's. Unknown fields are ignored; a field Go wrote as
/// `null` reads as empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ServeConfig {
    /// The web handlers, by `host:port`.
    #[serde(rename = "Web", default, deserialize_with = "nullable")]
    pub web: BTreeMap<String, WebServer>,
    /// Whether Funnel is on, by `host:port`.
    #[serde(rename = "AllowFunnel", default, deserialize_with = "nullable")]
    pub allow_funnel: BTreeMap<String, bool>,
    /// The foreground sessions' configs, by session.
    #[serde(rename = "Foreground", default, deserialize_with = "nullable")]
    pub foreground: BTreeMap<String, ServeConfig>,
    /// The Tailscale Services' configs, by service name (`svc:agent-flow`).
    #[serde(rename = "Services", default, deserialize_with = "nullable")]
    pub services: BTreeMap<String, ServeConfig>,
}

/// One `host:port`'s web handlers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct WebServer {
    /// The handlers, by mount path.
    #[serde(rename = "Handlers", default, deserialize_with = "nullable")]
    pub handlers: BTreeMap<String, Handler>,
}

/// One web handler.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Handler {
    /// Where it proxies to (`http://127.0.0.1:4480`), when it proxies.
    #[serde(rename = "Proxy", default)]
    pub proxy: Option<String>,
}

/// This node's serve status: its own config, which holds the foreground
/// sessions' and the Services'. A node that serves nothing prints `null`,
/// read as an empty config.
pub async fn serve_status() -> Result<ServeConfig, ExecError> {
    let call = Call::new(PROGRAM, ["serve", "status", "--json"], SERVE_STATUS_TIMEOUT);
    let stdout = agent_flow_exec::run(&call).await?;
    serde_json::from_str::<Option<ServeConfig>>(&stdout)
        .map(Option::unwrap_or_default)
        .map_err(|_| ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: "not serve status JSON".to_owned(),
        })
}

/// A whois answer, as tailscaled's LocalAPI and `tailscale whois --json`
/// both print it (`apitype.WhoIsResponse`): only the node's StableID and
/// names are read; the rest is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Whois {
    /// The device.
    #[serde(rename = "Node", default)]
    pub node: Option<WhoisNode>,
}

/// The device a whois names.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WhoisNode {
    /// Its StableID.
    #[serde(rename = "StableID", default)]
    pub stable_id: Option<String>,
    /// Its short name, as the tailnet computes it.
    #[serde(rename = "ComputedName", default)]
    pub computed_name: Option<String>,
    /// The MagicDNS name, `box.tailnet.ts.net.`: its first label is the short name.
    #[serde(rename = "Name", default)]
    pub name: Option<String>,
}

/// The device at `ip`, as `tailscale whois --json <ip>` names it; `None`
/// when no device holds that IP (`peer not found`, exit 1).
pub async fn whois(ip: IpAddr) -> Result<Option<Whois>, ExecError> {
    let ip = ip.to_string();
    let call = Call::new(PROGRAM, ["whois", "--json", ip.as_str()], WHOIS_TIMEOUT);
    let stdout = match agent_flow_exec::run(&call).await {
        Ok(stdout) => stdout,
        Err(ExecError::Exited {
            code: 1,
            line: Some(line),
            ..
        }) if line.trim() == PEER_NOT_FOUND => return Ok(None),
        Err(err) => return Err(err),
    };
    serde_json::from_str::<Whois>(&stdout)
        .map(Some)
        .map_err(|_| ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: "not whois JSON".to_owned(),
        })
}

/// A map Go may have written as `null`.
fn nullable<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
