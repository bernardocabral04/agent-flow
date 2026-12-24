//! The display state (ADR 0007, 0028; spec "The routes", `display`): per
//! paired device, the Sidebar fold, the collapsed Groups and Stages and the
//! folded Banners, at the `Instance`'s `display_state()`. It is not effort
//! data and never a Record. The fold is read from, and written to, the
//! room's own Environment: this one.
//!
//! The file is one JSON object, keyed by device:
//!
//! ```json
//! { "devices": { "<device>": {
//!     "sidebarFolded": true,
//!     "efforts": { "<effort>": {
//!         "collapsed": { "group:alpha": false },
//!         "foldedBanners": ["main-down"] } } } } }
//! ```
//!
//! [`write_display`] is the one writer: a read-modify-write under the
//! efforts' lock (`crate::journal_write`), replacing the file whole (a temp
//! file renamed over it), so the last edit wins and a reader never sees
//! half of it. The readers are tolerant: a missing or unreadable file, or a
//! device with no entry, reads as the defaults. `crate::live` calls
//! [`read_display`] for every model, and the `home` route asks
//! [`sidebar_folded`].

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use agent_flow_compiler::compile::DeviceDisplay;
use agent_flow_schema::model::{BannerKind, CollapseKey};
use agent_flow_schema::routes::{DeviceId, DisplayRequest};
use agent_flow_schema::vocab::{EffortId, RefusalKind};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::instance::Instance;
use crate::journal_write::{AppendRefused, with_lock};

/// The Sidebar inside a room for a device that never chose: folded, as
/// matt-board (outside rooms it is always full).
pub const SIDEBAR_FOLDED_BY_DEFAULT: bool = true;

/// The file's shape.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisplayFile {
    #[serde(default)]
    devices: BTreeMap<DeviceId, DeviceChoices>,
}

/// One device's choices.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceChoices {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sidebar_folded: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    efforts: BTreeMap<EffortId, EffortChoices>,
}

/// One device's choices for one effort.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EffortChoices {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    collapsed: BTreeMap<CollapseKey, bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folded_banners: Vec<BannerKind>,
}

impl EffortChoices {
    fn is_empty(&self) -> bool {
        self.collapsed.is_empty() && self.folded_banners.is_empty()
    }
}

/// The file, read tolerantly: missing or unreadable is empty.
fn read_file(instance: &Instance) -> DisplayFile {
    read_json(&instance.display_state()).unwrap_or_default()
}

/// The JSON file at `path` as `T`; `None` when it is missing or unreadable
/// (the store's state files are read tolerantly).
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// Why a display choice was not recorded (RS-5): one line, nothing written.
#[derive(Debug, thiserror::Error)]
pub enum DisplayRefused {
    /// A choice for an effort this Environment does not have.
    #[error("no effort {effort}")]
    NoEffort {
        /// The effort.
        effort: EffortId,
    },
    /// The display state could not be written.
    #[error("{0}")]
    Write(#[from] AppendRefused),
}

impl DisplayRefused {
    /// The refusal's kind, from which the API picks its status (API-5).
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NoEffort { .. } => RefusalKind::NotFound,
            Self::Write(err) => err.kind(),
        }
    }
}

/// One device's display choices for the effort, read tolerantly. No
/// device (a verb) sees the defaults.
pub fn read_display(
    instance: &Instance,
    device: Option<&DeviceId>,
    effort: &EffortId,
) -> DeviceDisplay {
    let Some(device) = device else {
        return DeviceDisplay::default();
    };
    let mut file = read_file(instance);
    let Some(choices) = file
        .devices
        .get_mut(device)
        .and_then(|d| d.efforts.remove(effort))
    else {
        return DeviceDisplay::default();
    };
    DeviceDisplay {
        collapsed: choices.collapsed,
        folded_banners: choices.folded_banners,
    }
}

/// Whether the device folded the Sidebar inside a room
/// ([`SIDEBAR_FOLDED_BY_DEFAULT`] until it chooses).
pub fn sidebar_folded(instance: &Instance, device: &DeviceId) -> bool {
    read_file(instance)
        .devices
        .get(device)
        .and_then(|d| d.sidebar_folded)
        .unwrap_or(SIDEBAR_FOLDED_BY_DEFAULT)
}

/// Records one of `device`'s display choices; the last edit wins. A
/// collapse of `null` returns its block to the default, and a Banner
/// unfolded leaves the list. A choice for an effort this Environment does
/// not have is refused.
pub fn write_display(
    instance: &Instance,
    device: &DeviceId,
    choice: &DisplayRequest,
) -> Result<(), DisplayRefused> {
    if let DisplayRequest::Collapse { effort, .. } | DisplayRequest::Banner { effort, .. } = choice
        && crate::sources::find(instance, effort).is_none()
    {
        return Err(DisplayRefused::NoEffort {
            effort: effort.clone(),
        });
    }
    Ok(with_lock(instance, || {
        let mut file = read_file(instance);
        let choices = file.devices.entry(device.clone()).or_default();
        match choice {
            DisplayRequest::Sidebar { folded } => choices.sidebar_folded = Some(*folded),
            DisplayRequest::Collapse {
                effort,
                key,
                collapsed,
            } => {
                let of = choices.efforts.entry(effort.clone()).or_default();
                match collapsed {
                    Some(collapsed) => {
                        of.collapsed.insert(key.clone(), *collapsed);
                    }
                    None => {
                        of.collapsed.remove(key);
                    }
                }
            }
            DisplayRequest::Banner {
                effort,
                banner,
                folded,
            } => {
                let of = choices.efforts.entry(effort.clone()).or_default();
                of.folded_banners.retain(|b| b != banner);
                if *folded {
                    of.folded_banners.push(*banner);
                    of.folded_banners.sort();
                }
            }
        }
        choices.efforts.retain(|_, of| !of.is_empty());
        replace_json(&instance.display_state(), &file)
    })?)
}

/// Replaces the file at `path` with `value` as JSON: written to a temp file
/// beside it, synced, then renamed over it, so a reader never sees half of
/// it (the settled fact's writer shares it).
pub(crate) fn replace_json<T: Serialize>(path: &Path, value: &T) -> Result<(), AppendRefused> {
    let failed = |reason: String| AppendRefused::Io {
        path: path.display().to_string(),
        reason,
    };
    let mut bytes = serde_json::to_vec(value).map_err(|err| failed(err.to_string()))?;
    bytes.push(b'\n');
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| failed(err.to_string()))?;
    }
    let temp = path.with_extension(format!("json.{}.tmp", uuid::Uuid::new_v4().simple()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut out| {
            out.write_all(&bytes)?;
            out.sync_all()
        })
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(err) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(failed(err.to_string()));
    }
    Ok(())
}
