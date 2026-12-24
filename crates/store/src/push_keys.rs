//! The Environment's push keys (PSH-4; spec "Pushes"; ADR 0035), each 0600
//! in the config directory, through the `Instance`:
//!
//! - **The VAPID key pair**, at `push_keys()`: made on the daemon's first
//!   start when absent ([`vapid_key`]), `{"privateKey": "<base64url>"}`, its
//!   public half derived.
//! - **Pushover's keys**, at `pushover_conf()`: `KEY=value` lines,
//!   `PUSHOVER_APP_TOKEN` and `PUSHOVER_USER_KEY`, blank lines and `#`
//!   comments ignored, a value's quotes dropped (matt-board's format).
//!   Written by `agent-flow pushover set` ([`write_pushover_conf`]), read at
//!   each Emergency push ([`read_pushover_conf`]).
//!
//! No key reaches a log line, a response body or a Record (RS-11): no error
//! here quotes a file's text, and [`PushoverKeys`] prints nothing of them.

use agent_flow_schema::vocab::RefusalKind;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::instance::Instance;
use crate::pairing::replace_private;

/// The two names `pushover.conf` holds.
pub const PUSHOVER_APP_TOKEN: &str = "PUSHOVER_APP_TOKEN";
/// The user key's name in `pushover.conf`.
pub const PUSHOVER_USER_KEY: &str = "PUSHOVER_USER_KEY";

/// Why a push key could not be read or written (RS-5): each one line, and
/// never the key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PushKeysError {
    /// The file could not be read, parsed or written.
    #[error("{path}: {reason}")]
    Io {
        /// The key file.
        path: String,
        /// Why, in one line.
        reason: String,
    },
    /// A key given to be written is not one line of visible characters.
    #[error("{name} must be one line of visible characters")]
    Invalid {
        /// Which key.
        name: &'static str,
    },
}

impl PushKeysError {
    /// The refusal's kind: a key file failing is agent-flow's own fault; a
    /// key given that is not one line is the caller's.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::Io { .. } => RefusalKind::Internal,
            Self::Invalid { .. } => RefusalKind::Invalid,
        }
    }
}

/// The VAPID key file's shape.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VapidFile {
    private_key: String,
}

/// The VAPID public key of `key`: its uncompressed point, base64url with
/// no padding, as a page's `applicationServerKey` takes it.
pub fn vapid_public_key(key: &p256::SecretKey) -> String {
    URL_SAFE_NO_PAD.encode(key.public_key().to_sec1_bytes())
}

/// The Environment's VAPID private key: read, or made and written at 0600
/// when absent.
pub fn vapid_key(instance: &Instance) -> Result<p256::SecretKey, PushKeysError> {
    let path = instance.push_keys();
    let failed = |reason: &str| PushKeysError::Io {
        path: path.display().to_string(),
        reason: reason.to_owned(),
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let file: VapidFile =
                serde_json::from_slice(&bytes).map_err(|_| failed("not a VAPID key file"))?;
            let scalar = URL_SAFE_NO_PAD
                .decode(file.private_key.as_bytes())
                .map_err(|_| failed("its private key is not base64url"))?;
            p256::SecretKey::from_slice(&scalar)
                .map_err(|_| failed("its private key is not a P-256 key"))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let key = new_secret_key().ok_or_else(|| failed("no randomness to make a key"))?;
            let file = VapidFile {
                private_key: URL_SAFE_NO_PAD.encode(key.to_bytes()),
            };
            let mut bytes =
                serde_json::to_vec(&file).map_err(|_| failed("the key was not serialised"))?;
            bytes.push(b'\n');
            replace_private(&path, &bytes).map_err(|reason| failed(&reason))?;
            Ok(key)
        }
        Err(err) => Err(failed(&err.to_string())),
    }
}

/// A fresh P-256 private key from the system's randomness.
fn new_secret_key() -> Option<p256::SecretKey> {
    for _ in 0..8 {
        let mut scalar = [0_u8; 32];
        getrandom::fill(&mut scalar).ok()?;
        if let Ok(key) = p256::SecretKey::from_slice(&scalar) {
            return Some(key);
        }
    }
    None
}

/// Pushover's two keys. Neither prints.
#[derive(Clone, PartialEq, Eq)]
pub struct PushoverKeys {
    /// The app token.
    pub token: String,
    /// The user key.
    pub user: String,
}

impl std::fmt::Debug for PushoverKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PushoverKeys(…)")
    }
}

/// Why `pushover.conf` gave no keys, as `push not sent: <reason>` says it:
/// one line naming the cause, never a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PushoverConfError {
    /// There is none.
    #[error("no pushover.conf in the config directory")]
    Missing,
    /// It could not be read.
    #[error("pushover.conf cannot be read ({kind})")]
    Unreadable {
        /// The error's kind, never its text.
        kind: String,
    },
    /// It lacks a key.
    #[error("pushover.conf has no {name}")]
    NoKey {
        /// Which.
        name: &'static str,
    },
}

/// Pushover's keys from `pushover.conf`, read now.
pub fn read_pushover_conf(instance: &Instance) -> Result<PushoverKeys, PushoverConfError> {
    let text = match std::fs::read_to_string(instance.pushover_conf()) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(PushoverConfError::Missing);
        }
        Err(err) => {
            return Err(PushoverConfError::Unreadable {
                kind: format!("{:?}", err.kind()),
            });
        }
    };
    let mut token = String::new();
    let mut user = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let mut value = value.trim();
        for quote in ['"', '\''] {
            if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
                value = &value[1..value.len() - 1];
            }
        }
        match name.trim() {
            PUSHOVER_APP_TOKEN => value.clone_into(&mut token),
            PUSHOVER_USER_KEY => value.clone_into(&mut user),
            _ => {}
        }
    }
    if user.is_empty() {
        return Err(PushoverConfError::NoKey {
            name: PUSHOVER_USER_KEY,
        });
    }
    if token.is_empty() {
        return Err(PushoverConfError::NoKey {
            name: PUSHOVER_APP_TOKEN,
        });
    }
    Ok(PushoverKeys { token, user })
}

/// Writes `pushover.conf` with `keys`, whole, at 0600. Each key must be one
/// line of visible characters, with no `=` or quote at its ends to mangle.
pub fn write_pushover_conf(instance: &Instance, keys: &PushoverKeys) -> Result<(), PushKeysError> {
    for (name, value) in [
        (PUSHOVER_APP_TOKEN, &keys.token),
        (PUSHOVER_USER_KEY, &keys.user),
    ] {
        let visible = !value.is_empty() && value.chars().all(|c| c.is_ascii_graphic());
        if !visible || value.starts_with(['"', '\'']) {
            return Err(PushKeysError::Invalid { name });
        }
    }
    let text = format!(
        "# Pushover's keys, written by `agent-flow pushover set`.\n{PUSHOVER_APP_TOKEN}={}\n{PUSHOVER_USER_KEY}={}\n",
        keys.token, keys.user
    );
    let path = instance.pushover_conf();
    replace_private(&path, text.as_bytes()).map_err(|reason| PushKeysError::Io {
        path: path.display().to_string(),
        reason,
    })
}
