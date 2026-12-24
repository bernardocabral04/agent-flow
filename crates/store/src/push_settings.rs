//! Each paired device's push settings (ADR 0035; spec "Pushes"; PSH-6), at
//! the `Instance`'s `push_settings()`, 0600: whether it takes pushes, its
//! Web Push subscription for this Environment's key pair, its quiet hours,
//! as the `push-settings` route last set them, and whether its subscription
//! expired (a Web Push answered 404 or 410, which drops it).
//!
//! The file is one JSON object:
//!
//! ```json
//! { "devices": { "<device>": { "settings": <PushSettingsRequest>, "expired": false } } }
//! ```
//!
//! It is read tolerantly (a missing or unreadable file is none, a device's
//! entry that does not read is dropped), and written whole by the daemon
//! alone ([`write_push_settings`], [`expire_subscription`]), one writer at a
//! time. A subscription's endpoint and keys never reach a log or a response
//! (PSH-4): no error here quotes them.

use std::collections::BTreeMap;
use std::sync::Mutex;

use agent_flow_schema::routes::{DeviceId, DevicePushes, PushSettingsRequest};
use agent_flow_schema::vocab::RefusalKind;
use serde::{Deserialize, Serialize};

use crate::instance::Instance;
use crate::pairing::replace_private;

/// One device's push settings, and whether its subscription expired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePushSettings {
    /// As the `push-settings` route last set them, less a dropped
    /// subscription.
    pub settings: PushSettingsRequest,
    /// A Web Push to its subscription was answered 404 or 410, and no new
    /// subscription came since.
    #[serde(default)]
    pub expired: bool,
}

/// Why the push settings could not be written (RS-5): one line, never a
/// subscription.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PushSettingsError {
    /// The file could not be written.
    #[error("{path}: {reason}")]
    Io {
        /// The push settings file.
        path: String,
        /// Why, in one line.
        reason: String,
    },
}

impl PushSettingsError {
    /// The refusal's kind: the file failing is agent-flow's own fault.
    pub fn kind(&self) -> RefusalKind {
        RefusalKind::Internal
    }
}

/// One writer at a time: each write reads the file, changes one entry and
/// replaces it whole.
static WRITER: Mutex<()> = Mutex::new(());

impl DevicePushSettings {
    /// The device's pushes as `devices` lists them: `expired` once a Web
    /// Push answered 404 or 410 (PSH-6), until a new subscription; else as
    /// it opted.
    pub fn pushes(&self) -> DevicePushes {
        if self.expired {
            DevicePushes::Expired
        } else if self.settings.opt_in {
            DevicePushes::On
        } else {
            DevicePushes::Off
        }
    }
}

/// Every device's push settings, by device, read tolerantly: a missing or
/// unreadable file is none.
pub fn read_push_settings(instance: &Instance) -> BTreeMap<DeviceId, PushSettingsRequest> {
    read_device_push_settings(instance)
        .into_iter()
        .map(|(device, entry)| (device, entry.settings))
        .collect()
}

/// Every device's push settings with its expiry, read tolerantly.
pub fn read_device_push_settings(instance: &Instance) -> BTreeMap<DeviceId, DevicePushSettings> {
    let Some(serde_json::Value::Object(file)) = std::fs::read(instance.push_settings())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    else {
        return BTreeMap::new();
    };
    file.get("devices")
        .and_then(serde_json::Value::as_object)
        .map(|devices| {
            devices
                .iter()
                .filter_map(|(device, entry)| {
                    let device = DeviceId::try_from(device.as_str()).ok()?;
                    let entry = serde_json::from_value(entry.clone()).ok()?;
                    Some((device, entry))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Sets `device`'s push settings as `settings` says; a subscription given
/// clears an expiry.
pub fn write_push_settings(
    instance: &Instance,
    device: &DeviceId,
    settings: PushSettingsRequest,
) -> Result<(), PushSettingsError> {
    let _one = WRITER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut devices = read_device_push_settings(instance);
    let expired =
        settings.subscription.is_none() && devices.get(device).is_some_and(|entry| entry.expired);
    devices.insert(device.clone(), DevicePushSettings { settings, expired });
    write(instance, &devices)
}

/// Drops every subscription to `endpoint` and marks it expired (PSH-6);
/// the devices whose it was.
pub fn expire_subscription(
    instance: &Instance,
    endpoint: &str,
) -> Result<Vec<DeviceId>, PushSettingsError> {
    let _one = WRITER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut devices = read_device_push_settings(instance);
    let mut dropped = Vec::new();
    for (device, entry) in &mut devices {
        if entry
            .settings
            .subscription
            .as_ref()
            .is_some_and(|s| s.endpoint.as_str() == endpoint)
        {
            entry.settings.subscription = None;
            entry.expired = true;
            dropped.push(device.clone());
        }
    }
    if !dropped.is_empty() {
        write(instance, &devices)?;
    }
    Ok(dropped)
}

/// Replaces the file with `devices`, at 0600.
fn write(
    instance: &Instance,
    devices: &BTreeMap<DeviceId, DevicePushSettings>,
) -> Result<(), PushSettingsError> {
    let path = instance.push_settings();
    let failed = |reason: String| PushSettingsError::Io {
        path: path.display().to_string(),
        reason,
    };
    let mut bytes = serde_json::to_vec(&serde_json::json!({ "devices": devices }))
        .map_err(|err| failed(err.to_string()))?;
    bytes.push(b'\n');
    replace_private(&path, &bytes).map_err(failed)
}
