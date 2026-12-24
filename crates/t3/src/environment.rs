//! T3's Environment descriptor (ADR 0031; spec "Liveness"): the
//! unauthenticated `GET /.well-known/t3/environment` on the T3 server's own
//! origin, which names the Environment's id, its label and the server's
//! version. Its id is what a thread's "Open in T3" link needs: T3's web app
//! has one thread route, `/<environmentId>/<threadId>` (proven against T3
//! 0.1.15 by ticket 51; the WebSocket never names the id).
//!
//! - [`Origin::of`] is the T3 address's web origin: `ws://host:port/ws` →
//!   `http://host:port` (port 80 when the address names none). A `wss`
//!   address has none here: the crate holds no TLS client, so it gets no
//!   descriptor and no links.
//! - [`fetch`] reads the descriptor over plain HTTP/1.0 (one request, the
//!   server closes), within [`DESCRIPTOR_TIMEOUT`] and [`MAX_DESCRIPTOR_BYTES`].
//!   Its `Err` is [`T3Error::Unreachable`] only when the server gave no
//!   answer (refused, reset, timed out): T3 is not answering. An answer it
//!   cannot read (not a 200, not the descriptor's JSON) is
//!   [`T3Error::Unreadable`]; an id the schema refuses, [`T3Error::Invalid`].
//! - [`Environment::thread_link`] builds the link.
//!
//! It sends no token: the descriptor needs none. Tested in Seam 1 through
//! the fake T3's descriptor (RCH-7).

use std::fmt::Write;
use std::time::Duration;

use agent_flow_schema::model::WebLink;
use agent_flow_schema::vocab::{EnvironmentId, ThreadId};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::error::{T3Error, one_line};

/// The descriptor's path on the T3 server.
pub const DESCRIPTOR_PATH: &str = "/.well-known/t3/environment";

/// How long the descriptor's whole exchange may take.
pub const DESCRIPTOR_TIMEOUT: Duration = Duration::from_secs(10);

/// The most bytes the descriptor's answer may hold (0.1.15's is under 3 KB).
pub const MAX_DESCRIPTOR_BYTES: u64 = 64 * 1024;

/// The port of a `ws://` address that names none.
const WS_PORT: u16 = 80;

/// The T3 server's web origin, from its `ws://` address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// `http://host[:port]`, as the address names it.
    pub url: String,
    /// `host:port`, what the descriptor's socket connects to.
    pub authority: String,
}

impl Origin {
    /// The web origin of `address`: `None` unless it is a `ws://` URL with a
    /// host (a `wss` address gets no descriptor; see the module doc).
    pub fn of(address: &str) -> Option<Origin> {
        let rest = address.strip_prefix("ws://")?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        if host.is_empty() || host.contains('@') {
            return None;
        }
        let has_port = host
            .rsplit_once(':')
            .is_some_and(|(_, port)| !port.is_empty() && !port.contains(']'));
        let authority = if has_port {
            host.to_owned()
        } else {
            format!("{host}:{WS_PORT}")
        };
        Some(Origin {
            url: format!("http://{host}"),
            authority,
        })
    }
}

/// The T3 Environment, as its descriptor names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    /// The Environment's id.
    pub id: EnvironmentId,
    /// Its label, when T3 names one.
    pub label: Option<String>,
    /// The T3 server's version, when T3 names it.
    pub server_version: Option<String>,
    /// The web app's origin, `http://host:port`.
    pub origin: String,
}

impl Environment {
    /// "Open in T3" for `thread`: `<origin>/<environment id>/<thread id>`.
    pub fn thread_link(&self, thread: &ThreadId) -> Option<WebLink> {
        // Browsers resolve dot segments even when the dots are percent-encoded.
        if matches!(thread.as_str(), "." | "..") {
            return None;
        }
        let mut link = format!("{}/{}/", self.origin, self.id);
        // Only RFC 3986 unreserved bytes pass through. A literal %3A stays %3A after decoding.
        for byte in thread.as_str().bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                link.push(char::from(byte));
            } else {
                write!(link, "%{byte:02X}").ok()?;
            }
        }
        WebLink::try_from(link).ok()
    }
}

/// The descriptor's fields the reach reads; T3 sends many more.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Descriptor {
    environment_id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    server_version: Option<String>,
}

/// Reads the descriptor of the T3 server at `origin` (see the module doc).
pub async fn fetch(origin: &Origin) -> Result<Environment, T3Error> {
    let unreachable = |reason: String| T3Error::Unreachable {
        address: format!("{}{DESCRIPTOR_PATH}", origin.url),
        reason,
    };
    let exchange = async {
        let mut stream = TcpStream::connect(&origin.authority).await?;
        let request = format!(
            "GET {DESCRIPTOR_PATH} HTTP/1.0\r\nHost: {}\r\nAccept: application/json\r\n\r\n",
            origin.authority
        );
        stream.write_all(request.as_bytes()).await?;
        let mut answer = Vec::new();
        stream
            .take(MAX_DESCRIPTOR_BYTES)
            .read_to_end(&mut answer)
            .await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = tokio::time::timeout(DESCRIPTOR_TIMEOUT, exchange)
        .await
        .map_err(|_| {
            unreachable(format!(
                "no answer within {} s",
                DESCRIPTOR_TIMEOUT.as_secs()
            ))
        })?
        .map_err(|err| unreachable(one_line(&err.to_string())))?;
    let descriptor = read_answer(&answer).map_err(|what| T3Error::Unreadable { what })?;
    let id =
        EnvironmentId::try_from(descriptor.environment_id).map_err(|err| T3Error::Invalid {
            what: "an Environment id",
            reason: one_line(&err.to_string()),
        })?;
    Ok(Environment {
        id,
        label: descriptor.label,
        server_version: descriptor.server_version,
        origin: origin.url.clone(),
    })
}

/// The descriptor from an HTTP answer: a 200 with a JSON body, cut to its
/// `Content-Length` when it names one. `Err` names what T3 sent.
fn read_answer(answer: &[u8]) -> Result<Descriptor, &'static str> {
    let split = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("Environment descriptor (an incomplete HTTP answer)")?;
    let head = String::from_utf8_lossy(&answer[..split]);
    let mut body = &answer[split + 4..];
    let mut lines = head.lines();
    let status = lines.next().unwrap_or("");
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if code != "200" {
        return Err(match code {
            "404" => "Environment descriptor (a 404: this T3 serves none)",
            _ => "Environment descriptor (an HTTP status other than 200)",
        });
    }
    let length = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    if let Some(length) = length {
        body = body.get(..length).unwrap_or(body);
    }
    serde_json::from_slice(body).map_err(|_| "Environment descriptor (not its JSON)")
}
