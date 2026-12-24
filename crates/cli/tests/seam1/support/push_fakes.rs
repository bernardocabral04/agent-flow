//! The fake Web Push and fake Pushover endpoints (PSH-7; spec "Seam 1"):
//! two plain HTTP servers on loopback that record every request they
//! receive and answer as the services do (Web Push `201`, Pushover `200
//! {"status":1}`), or, told to refuse, with a status of the test's choosing.
//! [`install`] names both in the test instance (`AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT`,
//! `AGENT_FLOW_TEST_PUSHOVER_ENDPOINT`); [`unnamed`] starts them and names
//! neither, so a test proves nothing reaches them. Neither is ever a real
//! service, and every key here is a fixture's. A fake told to [`Fake::hold`]
//! keeps each request it receives unanswered until [`Fake::release`]: a
//! service that does not answer, for as long as the test needs.
//!
//! [`Subscriber`] is a fixture push subscription: a P-256 key and an auth
//! secret, the JSON the page would send to `push-settings`, and the
//! decryption of a Web Push body with its keys, as the service worker's
//! browser would.
//!
//! Ported from matt-board's `test/fixture/pushover-stub.ts`; the Web Push
//! fake is new.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use agent_flow_store::instance::var;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::fixture::{ARRIVAL, POLL, Setup};

/// The fixture Pushover app token, written to `pushover.conf` by the tests.
pub const APP_TOKEN: &str = "fixture-app-token-af64";
/// The fixture Pushover user key.
pub const USER_KEY: &str = "fixture-user-key-af64";

/// The fixture subscription's own endpoint: never contacted, since the test
/// instance sends every Web Push to the fake.
pub const SUBSCRIPTION_ENDPOINT: &str = "https://push.seam1.test/fixture-subscription-af64";

/// One request a fake received.
#[derive(Debug, Clone)]
pub struct Received {
    /// `POST`.
    pub method: String,
    /// Its path.
    pub path: String,
    /// Its headers, names lower-cased.
    pub headers: Vec<(String, String)>,
    /// Its body.
    pub body: Vec<u8>,
}

impl Received {
    /// The header `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// A Pushover request's fields, each as text.
    pub fn fields(&self) -> Value {
        let body: Value = serde_json::from_slice(&self.body).expect("a JSON body");
        let fields = body
            .as_object()
            .expect("an object")
            .iter()
            .map(|(k, v)| {
                let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                (k.clone(), Value::String(text))
            })
            .collect();
        Value::Object(fields)
    }
}

#[derive(Debug, Default)]
struct State {
    received: Vec<Received>,
    /// The status to answer with; `None` is the service's own success.
    refuse: Option<u16>,
    /// Requests wait unanswered while set.
    held: bool,
}

/// One fake endpoint.
#[derive(Debug, Clone)]
pub struct Fake {
    url: String,
    state: Arc<Mutex<State>>,
    released: Arc<Condvar>,
}

impl Fake {
    /// Starts a fake on a free loopback port, answering `ok` with `ok_body`.
    fn start(path: &str, ok: u16, ok_body: &'static str) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("its address").port();
        let state = Arc::new(Mutex::new(State::default()));
        let released = Arc::new(Condvar::new());
        let fake = Fake {
            url: format!("http://127.0.0.1:{port}{path}"),
            state: Arc::clone(&state),
            released: Arc::clone(&released),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let state = Arc::clone(&state);
                let released = Arc::clone(&released);
                std::thread::spawn(move || serve(stream, &state, &released, ok, ok_body));
            }
        });
        fake
    }

    /// Its URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Every request received, in order.
    pub fn received(&self) -> Vec<Received> {
        self.lock().received.clone()
    }

    /// Answers every request from now on with `status` (`None`: the
    /// service's own success).
    pub fn refuse(&self, status: Option<u16>) {
        self.lock().refuse = status;
    }

    /// Keeps every request from now on unanswered, until [`Fake::release`].
    pub fn hold(&self) {
        self.lock().held = true;
    }

    /// Answers every request held, and those to come.
    pub fn release(&self) {
        self.lock().held = false;
        self.released.notify_all();
    }

    /// The requests once there are `n`.
    pub fn until(&self, n: usize) -> Vec<Received> {
        let started = Instant::now();
        loop {
            let received = self.received();
            if received.len() >= n {
                return received;
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "{} requests at {}, not {n}",
                received.len(),
                self.url
            );
            std::thread::sleep(POLL);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Reads one request, records it, answers (once released, when held) and
/// closes.
fn serve(stream: TcpStream, state: &Mutex<State>, released: &Condvar, ok: u16, ok_body: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    let length = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0_u8; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let refuse = {
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        state.received.push(Received {
            method,
            path,
            headers,
            body,
        });
        while state.held {
            state = released.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        state.refuse
    };
    let (status, answer) = match refuse {
        None => (ok, ok_body.to_owned()),
        Some(status) => (
            status,
            json!({ "status": 0, "errors": ["refused by the fake"] }).to_string(),
        ),
    };
    let response = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
        answer.len()
    );
    let mut stream = reader.into_inner();
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Both fakes.
#[derive(Debug, Clone)]
pub struct PushFakes {
    /// The fake Web Push endpoint.
    pub web_push: Fake,
    /// The fake Pushover endpoint.
    pub pushover: Fake,
}

impl PushFakes {
    fn start() -> PushFakes {
        PushFakes {
            web_push: Fake::start("/push", 201, ""),
            pushover: Fake::start("/1/messages.json", 200, r#"{"status":1,"request":"r"}"#),
        }
    }
}

/// The fixture helper: both fakes, named by the test instance.
pub fn install(setup: &mut Setup<'_>) -> PushFakes {
    let fakes = PushFakes::start();
    setup.env(var::TEST_WEB_PUSH_ENDPOINT, fakes.web_push.url());
    setup.env(var::TEST_PUSHOVER_ENDPOINT, fakes.pushover.url());
    fakes
}

/// The fixture helper: both fakes, named by nothing.
pub fn unnamed(setup: &mut Setup<'_>) -> PushFakes {
    let _ = setup;
    PushFakes::start()
}

/// A fixture push subscription.
pub struct Subscriber {
    key: p256::SecretKey,
    auth: [u8; 16],
}

impl Subscriber {
    /// The fixture's subscriber.
    pub fn fixture() -> Subscriber {
        Subscriber {
            key: p256::SecretKey::from_slice(&[0x42; 32]).expect("the fixture's scalar"),
            auth: [0x17; 16],
        }
    }

    /// Its public key, base64url of the uncompressed point.
    pub fn p256dh(&self) -> String {
        let point = self.key.public_key().to_sec1_bytes();
        assert_eq!(point.len(), 65, "an uncompressed P-256 point");
        URL_SAFE_NO_PAD.encode(&point)
    }

    /// Its auth secret, base64url.
    pub fn auth(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.auth)
    }

    /// The subscription the page sends.
    pub fn subscription(&self) -> Value {
        json!({
            "endpoint": SUBSCRIPTION_ENDPOINT,
            "keys": { "p256dh": self.p256dh(), "auth": self.auth() }
        })
    }

    /// A Web Push body decrypted with its keys, as JSON.
    pub fn decrypt(&self, body: &[u8]) -> Value {
        let plain = web_push_native::decrypt(body.to_vec(), &self.key, &self.auth)
            .expect("a Web Push the fixture's keys decrypt");
        serde_json::from_slice(&plain).expect("a JSON payload")
    }
}
