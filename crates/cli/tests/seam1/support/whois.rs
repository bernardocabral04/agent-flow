//! The stub whois socket (ADR 0005; ownership decision O7): tailscaled's
//! LocalAPI whois, on the unix socket the test instance's gate asks
//! (`Instance::whois_socket`). Ported from matt-board's
//! `test/fixture/whois-stub.ts`.
//!
//! It answers `GET /localapi/v0/whois?addr=<ip>` with the real answer's shape
//! (`Node.StableID`, `Node.ComputedName`, `Node.Name`,
//! `UserProfile.LoginName`) for a mapped IP, and 404 `no match for IP:port`
//! otherwise, as tailscaled does. Every `addr` asked is kept, in order.
//!
//! Where tailscaled has no LocalAPI socket (the Mac's GUI Tailscale), the
//! gate asks `tailscale whois --json <ip>` instead (ticket 96): a test
//! [`WhoisStub::withdraw`]s the socket and scripts the `tailscale` fake with
//! [`cli_answer`] and [`cli_unknown`], the same JSON and the same `peer not
//! found` the real CLI prints.
//!
//! The fixture starts one by default, mapping [`ALLOWED_DEVICE`] (on the
//! instance's Allowed-device list) and [`UNLISTED_DEVICE`] (not on it), and
//! `Fixture::http()` sends what `tailscale serve` adds for [`ALLOWED_DEVICE`].

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::support::programs::Answer;

/// Bernardo's tailnet login here, made up: what `tailscale serve` stamps on
/// his requests, and what the fixture's `allowed-login` holds.
pub const BERNARDO_LOGIN: &str = "Bernardo@example.com";

/// The login header `tailscale serve` adds.
pub const LOGIN_HEADER: &str = "tailscale-user-login";

/// The device address `tailscale serve` forwards.
pub const FORWARDED_FOR: &str = "x-forwarded-for";

/// The header `tailscale serve` adds to a request Funnel relayed.
pub const FUNNEL_HEADER: &str = "tailscale-funnel-request";

/// One tailnet device, as whois names it and serve forwards it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    /// The forwarded IP serve sets (`X-Forwarded-For`).
    pub ip: &'static str,
    /// Its StableID.
    pub stable_id: &'static str,
    /// Its short name (`ComputedName`).
    pub name: &'static str,
}

impl Device {
    /// The Allowed-device list's line for it, as the 403 names it.
    pub fn line(&self) -> String {
        format!("{} {}", self.stable_id, self.name)
    }
}

/// The Mac: mapped by the stub and on the fixture's Allowed-device list.
pub const ALLOWED_DEVICE: Device = Device {
    ip: "100.100.100.1",
    stable_id: "nTESTMAC0CNTRL",
    name: "test-mac",
};

/// A device with the Allowed login, mapped by the stub, but not on the
/// Allowed-device list.
pub const UNLISTED_DEVICE: Device = Device {
    ip: "100.100.100.2",
    stable_id: "nTESTBOX0CNTRL",
    name: "test-box",
};

/// How long the stub waits for a request's head.
const READ_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
struct Shared {
    devices: BTreeMap<String, Device>,
    asked: Vec<String>,
    delay: Option<Duration>,
}

/// A running stub, stopped and its socket removed when dropped.
#[derive(Debug)]
pub struct WhoisStub {
    path: PathBuf,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WhoisStub {
    /// Listens on `path` (its folder created, a stale socket replaced).
    pub fn start(path: &Path) -> WhoisStub {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("the whois socket's folder");
        }
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path).expect("the stub whois socket binds");
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let shared = Arc::clone(&shared);
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let shared = Arc::clone(&shared);
                    std::thread::spawn(move || answer(stream, &shared));
                }
            })
        };
        WhoisStub {
            path: path.to_path_buf(),
            shared,
            stop,
            thread: Some(thread),
        }
    }

    /// Maps `device`'s IP to it, replacing any earlier mapping.
    pub fn set(&self, device: Device) -> &WhoisStub {
        self.lock().devices.insert(device.ip.to_owned(), device);
        self
    }

    /// Holds every answer this long first, so requests overlap.
    pub fn delay(&self, delay: Duration) -> &WhoisStub {
        self.lock().delay = Some(delay);
        self
    }

    /// Every `addr` asked so far, in order.
    pub fn asked(&self) -> Vec<String> {
        self.lock().asked.clone()
    }

    /// How many times whois was asked about `ip`.
    pub fn times_asked(&self, ip: &str) -> usize {
        self.lock().asked.iter().filter(|addr| *addr == ip).count()
    }

    /// Stops listening and removes the socket, as on a Mac whose GUI
    /// Tailscale has no LocalAPI socket: the gate's connect finds nothing.
    pub fn withdraw(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the stop and ends.
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().expect("the stub's state")
    }
}

impl Drop for WhoisStub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the stop.
        let _ = UnixStream::connect(&self.path);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Answers one connection: one request, then the connection closes.
fn answer(stream: UnixStream, shared: &Mutex<Shared>) {
    let _ = stream.set_read_timeout(Some(READ_WAIT));
    let mut reader = BufReader::new(&stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    // The rest of the head, up to its blank line.
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line.trim().is_empty() => break,
            Ok(_) => {}
        }
    }
    let target = request_line.split_whitespace().nth(1).unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (status, body) = if path == "/localapi/v0/whois" {
        let addr = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("addr="))
            .map(decode)
            .unwrap_or_default();
        let (found, delay) = {
            let mut state = shared.lock().expect("the stub's state");
            state.asked.push(addr.clone());
            (state.devices.get(ip_of(&addr)).cloned(), state.delay)
        };
        if let Some(delay) = delay {
            std::thread::sleep(delay);
        }
        match found {
            Some(device) => ("200 OK", whois_body(ip_of(&addr), &device)),
            None => ("404 Not Found", "no match for IP:port\n".to_owned()),
        }
    } else {
        ("404 Not Found", "not found\n".to_owned())
    };
    let content_type = if status.starts_with("200") {
        "application/json"
    } else {
        "text/plain; charset=utf-8"
    };
    let mut stream = &stream;
    let _ = write!(
        stream,
        "HTTP/1.0 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

/// The `tailscale` fake's answer to `tailscale whois --json <device's ip>`:
/// the JSON the socket answers, indented as the CLI prints it.
pub fn cli_answer(device: Device) -> Answer {
    let body: serde_json::Value =
        serde_json::from_str(&whois_body(device.ip, &device)).expect("the whois body");
    let pretty = serde_json::to_string_pretty(&body).expect("the whois body");
    Answer::new(&["whois", "--json", device.ip]).stdout(&format!("{pretty}\n"))
}

/// The `tailscale` fake's answer to `tailscale whois --json <ip>` for an IP
/// no device holds, as the real CLI answers: `peer not found`, exit 1.
pub fn cli_unknown(ip: &str) -> Answer {
    Answer::new(&["whois", "--json", ip])
        .stderr("peer not found")
        .exit(1)
}

/// tailscaled's whois answer for one device, as Bernardo's.
fn whois_body(ip: &str, device: &Device) -> String {
    let Device {
        stable_id, name, ..
    } = device;
    let bits = if ip.contains(':') { 128 } else { 32 };
    serde_json::json!({
        "Node": {
            "ID": 1,
            "StableID": stable_id,
            "Name": format!("{name}.tail-test.ts.net."),
            "ComputedName": name,
            "Addresses": [format!("{ip}/{bits}")],
        },
        "UserProfile": {
            "ID": 1,
            "LoginName": BERNARDO_LOGIN,
            "DisplayName": "Bernardo Cabral",
        },
        "CapMap": {},
    })
    .to_string()
}

/// The IP of a whois `addr`: `1.2.3.4`, `1.2.3.4:1`, `[fd7a::1]:1` or `fd7a::1`.
fn ip_of(addr: &str) -> &str {
    if let Some(rest) = addr.strip_prefix('[') {
        return rest.split(']').next().unwrap_or_default();
    }
    if addr.matches(':').count() == 1 {
        return addr.split(':').next().unwrap_or_default();
    }
    addr
}

/// A query value, `%XX` decoded.
fn decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
