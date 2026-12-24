//! The one outbound HTTP client (PSH-3): every HTTP request the daemon
//! makes goes through [`Outbound`], built once in `run`. reqwest without
//! default features, rustls with `ring`, one named timeout
//! ([`OUTBOUND_TIMEOUT`]), no redirects. A Web Push payload is encrypted by
//! `web-push-native`, and the `http` request it builds is sent as it is by
//! [`Outbound::send`]. No other module builds an HTTP client.
//!
//! A Project's icon (ticket 25; ADR 0043) is a plain GET of T3's signed
//! URL, with no token: [`Outbound::get`] answers its status and its body
//! chunk by chunk ([`Download`]), so the reach writes it to the project
//! cache as it comes, within the same timeout, and stops at its byte cap.
//!
//! An endpoint can carry a token (a push subscription's URL, Pushover's), so
//! no error names the URL (PSH-4, RS-11).

use std::time::Duration;

use agent_flow_schema::error::Reason;
use agent_flow_schema::version::BUILD_VERSION;

/// How long one outbound request may take, connect to last byte.
pub const OUTBOUND_TIMEOUT: Duration = Duration::from_secs(10);

/// The most bytes of an answer's body kept; the rest is dropped.
pub const MAX_ANSWER_BYTES: usize = 64 * 1024;

/// Why an outbound request gave no answer, as one line naming no URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OutboundError {
    /// The client could not be built.
    #[error("the outbound client: {reason}")]
    Build {
        /// Why.
        reason: Reason,
    },
    /// The request is not one the client can send.
    #[error("not a request: {reason}")]
    Request {
        /// Why.
        reason: Reason,
    },
    /// No answer within [`OUTBOUND_TIMEOUT`].
    #[error("no answer within {} s", OUTBOUND_TIMEOUT.as_secs())]
    Timeout,
    /// The endpoint could not be reached.
    #[error("could not connect")]
    Connect,
    /// Anything else, without its URL.
    #[error("{reason}")]
    Failed {
        /// Why.
        reason: Reason,
    },
}

impl From<reqwest::Error> for OutboundError {
    fn from(err: reqwest::Error) -> OutboundError {
        if err.is_timeout() {
            OutboundError::Timeout
        } else if err.is_connect() {
            OutboundError::Connect
        } else if err.is_builder() {
            OutboundError::Request {
                reason: Reason::from(err.without_url().to_string()),
            }
        } else {
            OutboundError::Failed {
                reason: Reason::from(err.without_url().to_string()),
            }
        }
    }
}

/// An endpoint's answer: its status and at most [`MAX_ANSWER_BYTES`] of its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: http::StatusCode,
    /// The body's first bytes.
    pub body: Vec<u8>,
}

/// The one outbound HTTP client.
#[derive(Debug, Clone)]
pub struct Outbound {
    client: reqwest::Client,
}

impl Outbound {
    /// Builds the client, with `ring` as rustls's provider. Its
    /// `expect` is a recorded RS-3 exception for ticket 41.
    pub fn new() -> Result<Outbound, OutboundError> {
        #[expect(
            deprecated,
            reason = "rustls 0.23.48+ deprecates the ring provider; PSH-3 requires ring and reqwest is rustls-no-provider"
        )]
        let provider = rustls::crypto::ring::default_provider();
        // Already installed is fine: the provider is the same.
        let _ = provider.install_default();
        let client = reqwest::Client::builder()
            .timeout(OUTBOUND_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(format!("agent-flow/{BUILD_VERSION}"))
            .build()
            .map_err(|err| OutboundError::Build {
                reason: Reason::from(err.without_url().to_string()),
            })?;
        Ok(Outbound { client })
    }

    /// Sends a request as it was built (a Web Push from `web-push-native`).
    pub async fn send(&self, request: http::Request<Vec<u8>>) -> Result<Answer, OutboundError> {
        let request = reqwest::Request::try_from(request)?;
        let response = self.client.execute(request).await?;
        answer(response).await
    }

    /// GETs `url`, carrying no credential: its status, and its body to read
    /// chunk by chunk, all within [`OUTBOUND_TIMEOUT`].
    pub async fn get(&self, url: &str) -> Result<Download, OutboundError> {
        let response = self.client.get(url).send().await?;
        Ok(Download {
            status: response.status(),
            response,
        })
    }

    /// POSTs `body` as JSON to `url`.
    pub async fn post_json<T: serde::Serialize + ?Sized>(
        &self,
        url: &str,
        body: &T,
    ) -> Result<Answer, OutboundError> {
        let response = self.client.post(url).json(body).send().await?;
        answer(response).await
    }
}

/// A GET's answer, its body read as it comes.
#[derive(Debug)]
pub struct Download {
    /// The status.
    pub status: http::StatusCode,
    response: reqwest::Response,
}

impl Download {
    /// The body's next chunk, or `None` at its end.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.response.chunk().await?.map(|chunk| chunk.to_vec()))
    }
}

/// The status and the body's first [`MAX_ANSWER_BYTES`].
async fn answer(mut response: reqwest::Response) -> Result<Answer, OutboundError> {
    let status = response.status();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let room = MAX_ANSWER_BYTES.saturating_sub(body.len());
        body.extend(chunk.iter().take(room));
        if body.len() >= MAX_ANSWER_BYTES {
            break;
        }
    }
    Ok(Answer { status, body })
}
