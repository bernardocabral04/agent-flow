//! The Allowed-device list (ADR 0005, 0007): the StableIDs of the tailnet
//! devices the gate lets through, at the `Instance`'s `allowed_devices()` in
//! the config directory. The Release seeds it, and a 403 names the one line
//! to add. The gate reads it on every request, so an edit counts from the
//! next request, with no restart.
//!
//! One device per line, `<StableID> <name…>`: the first word is the
//! StableID, the rest a note for whoever reads the file. Blank lines and
//! lines starting `#` are ignored. Ported from matt-board's
//! `server/src/gate/allowlist.ts`.
//!
//! And the Allowed login (ADR 0005): the one
//! Tailscale login the gate lets through, in a file of its own beside the
//! list, `allowed_login()`, read on every request too. One login alone on a
//! line, blank lines and lines starting `#` ignored. A file that does not
//! hold exactly one login lets nobody through.

use std::collections::BTreeSet;
use std::io::ErrorKind;

use crate::instance::Instance;

/// The StableIDs of the Allowed devices, read tolerantly: a missing or
/// unreadable list allows none.
pub fn read_allowed_devices(instance: &Instance) -> BTreeSet<String> {
    let Ok(text) = std::fs::read_to_string(instance.allowed_devices()) else {
        return BTreeSet::new();
    };
    written_lines(&text)
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// Why the file of the Allowed login names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AllowedLoginError {
    /// No such file.
    #[error("it is missing")]
    Missing,
    /// A directory, a file this user may not read, or one that is not text.
    #[error("it cannot be read")]
    Unreadable,
    /// Only blank lines and comments.
    #[error("it holds no login")]
    Empty,
    /// Two words or more, on one line or on several: a login holds no space.
    #[error("it holds more than one login")]
    Several,
}

/// The one login the gate lets through; an `Err` lets nobody through.
pub fn read_allowed_login(instance: &Instance) -> Result<String, AllowedLoginError> {
    let text =
        std::fs::read_to_string(instance.allowed_login()).map_err(|err| match err.kind() {
            ErrorKind::NotFound => AllowedLoginError::Missing,
            _ => AllowedLoginError::Unreadable,
        })?;
    let mut logins = written_lines(&text).flat_map(str::split_whitespace);
    match (logins.next(), logins.next()) {
        (Some(login), None) => Ok(login.to_owned()),
        (None, _) => Err(AllowedLoginError::Empty),
        (Some(_), Some(_)) => Err(AllowedLoginError::Several),
    }
}

/// The lines of `text` but the blank ones and the comments, trimmed.
fn written_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}
