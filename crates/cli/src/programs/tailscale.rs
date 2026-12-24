//! `tailscale` (EXE-3): the Cutover stops serving matt-board on the box: its
//! Tailscale Service and the node's own handlers that proxy to it.
//!
//! [`serve_status`] reads `tailscale serve status --json` (ipn's
//! `ServeConfig`): its `Services` map names each Service this node serves,
//! and its `Web` map each node handler by `host:port`. [`clear_service`]
//! removes one Service's config, and [`serve_off`] one node port's handler
//! (`tailscale serve --yes --https=<port> off`, `--yes` its non-interactive
//! switch). Its stdin is null (EXE-1).

use std::collections::BTreeMap;
use std::time::Duration;

use agent_flow_exec::{Call, ExecError, run_blocking};
use serde::Deserialize;

/// The program's name on the PATH.
pub const PROGRAM: &str = "tailscale";

/// How long a `tailscale serve` call may take: one round trip to tailscaled.
pub const SERVE_TIMEOUT: Duration = Duration::from_secs(30);

/// The part of `tailscale serve status --json` the Cutover reads. Unknown
/// fields are ignored; a map Go wrote as `null` reads as empty.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServeStatus {
    /// Each Service this node serves, by its name (`svc:board`).
    #[serde(rename = "Services", default)]
    services: Option<BTreeMap<String, serde_json::Value>>,
    /// The node's own web handlers, by `host:port`.
    #[serde(rename = "Web", default)]
    web: Option<BTreeMap<String, WebServer>>,
}

/// One `host:port`'s web handlers.
#[derive(Debug, Clone, Default, Deserialize)]
struct WebServer {
    /// The handlers, by mount path.
    #[serde(rename = "Handlers", default)]
    handlers: Option<BTreeMap<String, Handler>>,
}

/// One web handler.
#[derive(Debug, Clone, Default, Deserialize)]
struct Handler {
    /// Where it proxies to, when it proxies.
    #[serde(rename = "Proxy", default)]
    proxy: Option<String>,
}

impl ServeStatus {
    /// Whether this node serves the Tailscale Service `service` (`svc:board`).
    pub fn serves(&self, service: &str) -> bool {
        self.services
            .as_ref()
            .is_some_and(|services| services.contains_key(service))
    }

    /// Where the node's own handler at `/` on `port` proxies to, if any.
    pub fn node_proxy(&self, port: u16) -> Option<&str> {
        let suffix = format!(":{port}");
        self.web
            .as_ref()?
            .iter()
            .find(|(host_port, _)| host_port.ends_with(&suffix))?
            .1
            .handlers
            .as_ref()?
            .get("/")?
            .proxy
            .as_deref()
    }
}

/// This node's serve status. A node that serves nothing prints `null`, read
/// as serving nothing.
pub fn serve_status() -> Result<ServeStatus, ExecError> {
    let out = tailscale(&["serve", "status", "--json"])?;
    serde_json::from_str::<Option<ServeStatus>>(&out)
        .map(Option::unwrap_or_default)
        .map_err(|_| ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: "not a serve status JSON".to_owned(),
        })
}

/// Removes every serve config of the Service `service` from this node.
pub fn clear_service(service: &str) -> Result<(), ExecError> {
    tailscale(&["serve", "clear", service]).map(drop)
}

/// Removes the node's own HTTPS handler on `port`.
pub fn serve_off(port: u16) -> Result<(), ExecError> {
    let https = format!("--https={port}");
    tailscale(&["serve", "--yes", &https, "off"]).map(drop)
}

fn tailscale(args: &[&str]) -> Result<String, ExecError> {
    run_blocking(&Call::new(PROGRAM, args.iter().copied(), SERVE_TIMEOUT))
}
