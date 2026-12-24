//! Whether "Open in T3" opens the T3 Code desktop app for the device that
//! asks (ticket 62): a page cannot ask its browser which apps are installed,
//! but the daemon sees its own machine's. `hello` serves [`opens_here`].
//!
//! It is true only when both hold:
//!
//! 1. the asking device is this machine: the one address the gate let
//!    through (`X-Forwarded-For`, as `tailscale serve` sets it) is held by
//!    one of this machine's interfaces. A page on this machine reaches serve
//!    from its own tailnet address, so serve forwards that one;
//! 2. an app here declares T3 Code's scheme: on macOS a bundle whose
//!    `Info.plist` does, whatever its name, and on Linux a desktop entry that
//!    handles it. The folders are the Instance's (RS-10).
//!
//! A read that fails means not installed, never an error: a file that is
//! there but cannot be read is logged at warn (as EXE-5's adapters are).
//! Nothing found is kept, so an app installed or removed shows at the next
//! `hello`.
//!
//! **The look is bounded.** Only a regular file of at most [`MAX_FILE_BYTES`]
//! is read. A folder on a disk that stopped answering may still never return,
//! so `hello` waits for a look no longer than [`LOOK_TIMEOUT`] from its start
//! and then answers "no app". One look runs at a time, shared by every `hello`
//! that asks meanwhile ([`Look`]): one that is stuck holds one blocking
//! thread (RS-7), however often a page asks.

use std::ffi::OsStr;
use std::io::{ErrorKind, Read};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use agent_flow_store::instance::Instance;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use http::HeaderMap;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use crate::Daemon;
use crate::gate::FORWARDED_FOR;

/// The port [`is_own`] names: a connect needs one, and nothing is sent to it.
const ANY_PORT: u16 = 9;

/// How long after a look starts `hello` still waits for it. A look over the
/// Mac's sixty apps takes milliseconds; the page gives `hello` 10 s.
pub const LOOK_TIMEOUT: Duration = Duration::from_secs(1);

/// The largest `Info.plist` or desktop entry read: a real one is a few KiB.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// The last look started, which may still run.
#[derive(Debug, Default)]
pub struct Look(Mutex<Option<Started>>);

/// One look, as every `hello` that waits for it shares it.
#[derive(Debug, Clone)]
struct Started {
    /// The blocking read, only asked whether it has ended.
    task: AbortHandle,
    /// What it found.
    found: Shared<BoxFuture<'static, bool>>,
    /// When `hello` stops waiting for it.
    until: Instant,
}

impl Look {
    /// The look still running, else a new one.
    fn join(&self, instance: &Instance) -> Started {
        // A panic while held leaves the slot as it was: still usable.
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(look) = slot.as_ref().filter(|look| !look.task.is_finished()) {
            return look.clone();
        }
        let instance = instance.clone();
        // The reads block (RS-7). A panic there is main's hook's line, and no app.
        let task = tokio::task::spawn_blocking(move || installed(&instance));
        let look = Started {
            task: task.abort_handle(),
            found: async { task.await.unwrap_or(false) }.boxed().shared(),
            until: Instant::now() + LOOK_TIMEOUT,
        };
        *slot = Some(look.clone());
        look
    }
}

/// Whether the device behind `headers` is this machine, with the app installed.
pub async fn opens_here(daemon: &Daemon, headers: &HeaderMap) -> bool {
    if !forwarded(headers).is_some_and(is_own) {
        return false;
    }
    let look = daemon.t3_app.join(&daemon.instance);
    tokio::time::timeout_at(look.until, look.found)
        .await
        .unwrap_or_else(|_| {
            tracing::warn!("the T3 app: the look for it has not returned; answering no app");
            false
        })
}

/// The address serve forwards; the gate refused a request with no single one.
fn forwarded(headers: &HeaderMap) -> Option<IpAddr> {
    let value = headers.get(FORWARDED_FOR)?.to_str().ok()?;
    value.trim().parse().ok()
}

/// Whether one of this machine's interfaces holds `ip`: only then does the
/// system reach `ip` from `ip` itself. Connecting a UDP socket picks its
/// source address and sends nothing.
fn is_own(ip: IpAddr) -> bool {
    let any: IpAddr = match ip {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let source = || {
        let socket = UdpSocket::bind((any, 0))?;
        socket.connect((ip, ANY_PORT))?;
        socket.local_addr()
    };
    source().is_ok_and(|address| address.ip() == ip)
}

/// Whether an app in the Instance's folders declares the scheme `t3code`.
fn installed(instance: &Instance) -> bool {
    let bundle = |app: PathBuf| {
        read(&app.join("Contents/Info.plist")).is_some_and(|plist| plist_declares(&plist))
    };
    let entry = |file: PathBuf| read(&file).is_some_and(|entry| entry_declares(&entry));
    instance
        .app_bundle_dirs()
        .iter()
        .flat_map(|dir| files_in(dir, "app"))
        .any(bundle)
        || instance
            .desktop_entry_dirs()
            .iter()
            .flat_map(|dir| files_in(dir, "desktop"))
            .any(entry)
}

/// Whether an `Info.plist` lists `t3code` among its URL schemes. T3 Code's is
/// XML. A binary one is only searched, not parsed: it counts when it holds
/// the key and, anywhere, the string `t3code` (`V` marks six characters).
fn plist_declares(plist: &[u8]) -> bool {
    if plist.starts_with(b"bplist") {
        let holds = |text: &[u8]| plist.windows(text.len()).any(|bytes| bytes == text);
        return holds(b"CFBundleURLSchemes") && holds(b"Vt3code");
    }
    String::from_utf8_lossy(plist)
        .split("<key>CFBundleURLSchemes</key>")
        .skip(1)
        .filter_map(|rest| rest.split("</array>").next())
        .any(|schemes| schemes.contains("<string>t3code</string>"))
}

/// Whether a desktop entry handles the scheme (`x-scheme-handler/t3code`).
/// `Hidden=true` is an entry its user deleted.
fn entry_declares(entry: &[u8]) -> bool {
    let entry = String::from_utf8_lossy(entry);
    let has = |key: &str, value: &str| {
        entry
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(name, _)| name.trim() == key)
            .flat_map(|(_, values)| values.split(';'))
            .any(|found| found.trim() == value)
    };
    has("MimeType", "x-scheme-handler/t3code") && !has("Hidden", "true")
}

/// Everything in `dir` with this extension; nothing when it cannot be listed.
fn files_in(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            unread(dir, &err);
            return Vec::new();
        }
    };
    entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension() == Some(OsStr::new(extension)))
        .collect()
}

/// A regular file's bytes; `None` when it is anything else (a FIFO would
/// never return), holds more than [`MAX_FILE_BYTES`] or cannot be read.
fn read(path: &Path) -> Option<Vec<u8>> {
    let bytes = || {
        if !std::fs::metadata(path)?.is_file() {
            return Err(std::io::Error::other("not a regular file"));
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            return Err(ErrorKind::FileTooLarge.into());
        }
        Ok(bytes)
    };
    bytes().map_err(|err| unread(path, &err)).ok()
}

/// Logs a read that failed on something that is there.
fn unread(path: &Path, err: &std::io::Error) {
    if !matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
        tracing::warn!("the T3 app: {}: {err}", path.display());
    }
}
