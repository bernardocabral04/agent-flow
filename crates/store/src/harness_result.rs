//! The Environment's last Harness verification, per Harness (spec "Harness
//! files and Harness verification"; ADR 0027, 0038; HRN-3): what
//! `agent-flow harness verify` found, at the `Instance`'s
//! `harness_result()`. The missing-capability Banner and Harness unverified
//! read it.
//!
//! - **One file, every Harness.** The Instance names one file; it holds a
//!   JSON object keyed by Harness (`claude-t3`, `codex-t3`), each value the
//!   last verification of that Harness: when, the harness's and T3's
//!   versions, whether every required capability passed, and the optional
//!   ones it found missing.
//! - [`read_harness_results`] reads it tolerantly, in the Harness's order: a
//!   missing or unreadable file is none, and an unreadable entry is left
//!   out. Its signature is frozen: `crate::sources` calls it for every
//!   effort (ownership decision C15).
//! - [`write_harness_result`] replaces one Harness's entry under the
//!   efforts' lock, the file replaced whole (`crate::display::replace_json`),
//!   so a reader never sees half of it.

use std::collections::BTreeMap;

use agent_flow_compiler::compile::HarnessResult;
use agent_flow_schema::model::MissingCapability;
use agent_flow_schema::vocab::{EpochMs, Harness, Line};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::display::replace_json;
use crate::instance::Instance;
use crate::journal_write::{AppendRefused, with_lock};

/// One Harness's last verification, as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Stored {
    at: EpochMs,
    harness_version: Line,
    t3_version: Line,
    passed: bool,
    missing: Vec<MissingCapability>,
}

/// The last verification of each Harness, read tolerantly: a missing or
/// unreadable file is none.
pub fn read_harness_results(instance: &Instance) -> Vec<HarnessResult> {
    let mut results: Vec<HarnessResult> = read_file(instance)
        .into_iter()
        .filter_map(|(key, value)| {
            let harness = serde_json::from_value::<Harness>(Value::String(key)).ok()?;
            let stored = serde_json::from_value::<Stored>(value).ok()?;
            Some(HarnessResult {
                harness,
                at: stored.at,
                harness_version: stored.harness_version,
                t3_version: stored.t3_version,
                passed: stored.passed,
                missing: stored.missing,
            })
        })
        .collect();
    results.sort_by_key(|result| result.harness);
    results
}

/// Records `result` as its Harness's last verification, keeping the other
/// Harness's.
pub fn write_harness_result(
    instance: &Instance,
    result: &HarnessResult,
) -> Result<(), AppendRefused> {
    let path = instance.harness_result();
    with_lock(instance, || {
        let mut file = read_file(instance);
        let key = serde_json::to_value(result.harness)
            .ok()
            .and_then(|key| key.as_str().map(str::to_owned))
            .ok_or_else(|| AppendRefused::Io {
                path: path.display().to_string(),
                reason: "the Harness has no name".to_owned(),
            })?;
        let stored = Stored {
            at: result.at,
            harness_version: result.harness_version.clone(),
            t3_version: result.t3_version.clone(),
            passed: result.passed,
            missing: result.missing.clone(),
        };
        let value = serde_json::to_value(stored).map_err(|err| AppendRefused::Io {
            path: path.display().to_string(),
            reason: err.to_string(),
        })?;
        file.insert(key, value);
        replace_json(&path, &file)
    })
}

/// The file's entries by key; none when it is missing or not an object.
fn read_file(instance: &Instance) -> BTreeMap<String, Value> {
    std::fs::read(instance.harness_result())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
