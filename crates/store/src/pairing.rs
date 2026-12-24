//! The device sessions (ADR 0034; spec "The device session", "Pairing"), at
//! the `Instance`'s `pairing_sessions()`, 0600: each device paired with this
//! Environment, by the public key that signs its requests. The daemon alone
//! writes it, replacing it whole (a temp file renamed over it), so a reader
//! never sees half of it. Pairing codes and the proofs' replay memory live
//! only in the daemon's memory (`crates/daemon/src/session.rs`): no Pairing
//! code ever reaches the disk, and none, nor a device key, reaches a log.
//!
//! [`read_paired_devices`]'s signature is frozen. A device's push
//! subscription, and whether it expired, are the push settings'
//! (`push_settings.rs`): the daemon keeps this file's devices in memory and
//! writes it whole, so a mark here from the push sender would be lost.
//! [`replace_private`] is the 0600 writer the push files share.

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use agent_flow_schema::routes::{DeviceId, DeviceJwk};
use agent_flow_schema::vocab::{EpochMs, Line, RefusalKind};
use serde::{Deserialize, Serialize};

use crate::instance::Instance;

/// One device paired with this Environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairedDevice {
    /// Its id.
    pub device: DeviceId,
    /// The name Bernardo gave it.
    pub name: Line,
    /// The public key that signs its requests; its thumbprint names the
    /// session.
    pub key: DeviceJwk,
    /// When it paired.
    pub paired_at: EpochMs,
    /// When its session was last used; it lapses 30 days after.
    pub last_used: EpochMs,
    /// Whether it takes pushes, as it said when it paired.
    pub pushes: bool,
}

/// The file's shape.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairingFile {
    devices: Vec<PairedDevice>,
}

/// Why the sessions could not be written (RS-5): one line, never a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PairingError {
    /// The file could not be written.
    #[error("{path}: {reason}")]
    Io {
        /// The sessions file.
        path: String,
        /// Why, in one line.
        reason: String,
    },
}

impl PairingError {
    /// The refusal's kind: the sessions file failing is agent-flow's own fault.
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Internal
    }
}

/// Every device paired with this Environment, read tolerantly: a missing or
/// unreadable file pairs none.
pub fn read_paired_devices(instance: &Instance) -> Vec<PairedDevice> {
    std::fs::read(instance.pairing_sessions())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PairingFile>(&bytes).ok())
        .map(|file| file.devices)
        .unwrap_or_default()
}

/// Replaces the sessions file with `devices`, at 0600: written to a temp
/// file beside it, synced, then renamed over it.
pub fn write_paired_devices(
    instance: &Instance,
    devices: &[PairedDevice],
) -> Result<(), PairingError> {
    let path = instance.pairing_sessions();
    let failed = |reason: String| PairingError::Io {
        path: path.display().to_string(),
        reason,
    };
    let file = PairingFile {
        devices: devices.to_vec(),
    };
    let mut bytes = serde_json::to_vec(&file).map_err(|err| failed(err.to_string()))?;
    bytes.push(b'\n');
    replace_private(&path, &bytes).map_err(failed)
}

/// Replaces the file at `path` with `bytes`, at 0600 (a file that holds a
/// key, a token or a subscription): written to a temp file beside it,
/// synced, then renamed over it, so a reader never sees half of it. The
/// error is one line, never the bytes.
pub(crate) fn replace_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let temp = std::path::PathBuf::from(temp);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .and_then(|mut out| {
            out.write_all(bytes)?;
            out.sync_all()
        })
        .and_then(|()| std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)))
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(err) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(err.to_string());
    }
    Ok(())
}
