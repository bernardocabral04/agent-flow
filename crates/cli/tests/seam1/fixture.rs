//! The Seam 1 fixture (RS-12, EXE-6): a test instance in a temp dir.
//!
//! - `<root>/home` is `HOME`, so every path the `Instance` names lies under it
//!   (`<home>/.local/state/agent-flow`, `<home>/.config/agent-flow`, …).
//! - `<home>/bin` is the whole `PATH`, holding the program fakes
//!   (`support/programs.rs`), whose scripts and logs sit in `<root>/fakes`.
//! - The fake T3 (`fake_t3.rs`) runs on a loopback port, and the Instance
//!   config names it as `t3_address`.
//! - The API and Prototype ports are free loopback ports below the kernel's
//!   ephemeral range ([`free_port`]). When another server takes one before
//!   the daemon binds it, [`Fixture::daemon`] starts it again on fresh ones.
//! - The gate (ticket 42) passes by default: the stub whois socket
//!   (`support/whois.rs`) listens where the test instance's gate asks, the
//!   Allowed-device list holds [`ALLOWED_DEVICE`], the Allowed login is
//!   [`BERNARDO_LOGIN`], [`Fixture::http`] sends
//!   what `tailscale serve` adds for it, and the `tailscale` fake answers the
//!   Funnel check with a serve status that has no Funnel.
//! - The home holds T3's Environment id ([`T3_ENVIRONMENT`]), which the
//!   daemon refuses to start without.
//! - The device session (ticket 43) passes by default: the Instance config
//!   names [`SERVE_URL`], the device of `support/device_key.rs`'s
//!   `DeviceKey::fixture()` is paired (its session seeded through the store,
//!   last used at the instance's clock), and [`Fixture::http`] signs every
//!   request with it, a DPoP proof whose `htu` is that `serve_url` and the
//!   request's path.
//!
//! Nothing is inherited from the test process's environment. Apart from the
//! gate's and the session's defaults above (tickets 42 and 43), a later area adds its
//! own helpers (the push fakes, the test clock) in its `support/` module
//! through [`Builder::with`], never by editing this file:
//!
//! ```ignore
//! let fixture = Fixture::builder().with(whois::stub).build();
//! let stub: &WhoisStub = fixture.get();
//! ```

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use agent_flow_store::instance::{Instance, LIVE_API_PORT, LIVE_PROTOTYPE_PORT, var};
use serde_json::{Map, Value};

use crate::fake_t3::FakeT3;
use crate::support::device_key::{self, DeviceKey, FIXTURE_DEVICE_NAME};
use crate::support::programs::{self, Programs};
use crate::support::whois::{
    ALLOWED_DEVICE, BERNARDO_LOGIN, Device, FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE, WhoisStub,
};

/// The built binary under test.
pub const BINARY: &str = env!("CARGO_BIN_EXE_agent-flow");

/// How long a command may run before the test fails. A verb on a quiet box
/// ends within a second; the rest is room for a box at a load of 40 to 60,
/// which slows the binary and the fakes it runs alike.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

/// How long the daemon may take to answer on its local socket: as long as a
/// command ([`COMMAND_TIMEOUT`]). Its start runs the Funnel check, the
/// `tailscale` fake (a bun script) under its own 5 s timeout, before
/// anything listens.
pub const DAEMON_START_TIMEOUT: Duration = COMMAND_TIMEOUT;

/// How many times [`Fixture::daemon`] starts the daemon, each on fresh ports,
/// while another server takes one of its ports before it binds.
pub const DAEMON_START_ATTEMPTS: u32 = 5;

/// How long a test waits for what the daemon, a fake or a child does on its
/// own (a log line, a frame, an event): as long as a command
/// ([`COMMAND_TIMEOUT`]). On a box at a load of 40 to 60 one such step (a
/// `bun` fake's start, the T3 token's issue, a compile) passed 15 s of wall
/// time. A wait for what never happens still fails the test, after this long.
pub const ARRIVAL: Duration = COMMAND_TIMEOUT;

/// How long a wait sleeps before it looks again: short beside any deadline,
/// long enough that a waiting test barely loads the box.
pub const POLL: Duration = Duration::from_millis(20);

/// How long past its deadline a wait that fails may still be failing: it
/// fails at its deadline, not after another one. A helper's own case
/// asserts it.
pub const SLACK: Duration = Duration::from_secs(10);

/// T3's Environment id the fixture home holds (ADR 0031).
pub const T3_ENVIRONMENT: &str = "env-af-seam1";

/// What the `tailscale` fake answers the Funnel check by default: serve
/// status with nothing on Funnel.
pub const SERVE_STATUS: &str = "{}";

/// The Instance config's `serve_url` by default: the address a Pairing code
/// link carries and every proof's `htu` starts with.
pub const SERVE_URL: &str = "https://agent-flow-seam1.tailnet.test";

/// The header that carries the device session's proof.
pub const DPOP: &str = "dpop";

/// What a helper sees while the fixture is built: its folders, and the
/// environment and Instance config it may add to.
pub struct Setup<'a> {
    root: &'a Path,
    home: &'a Path,
    env: &'a mut BTreeMap<String, String>,
    config: &'a mut Map<String, Value>,
}

impl Setup<'_> {
    /// The fixture's temp dir.
    pub fn root(&self) -> &Path {
        self.root
    }

    /// The fixture home, `HOME`.
    pub fn home(&self) -> &Path {
        self.home
    }

    /// A folder of the helper's own, `<root>/<name>`, created.
    pub fn dir(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).expect("a helper's folder");
        dir
    }

    /// Sets a variable for every command and the daemon.
    pub fn env(&mut self, key: &str, value: impl Into<String>) {
        self.env.insert(key.to_owned(), value.into());
    }

    /// Sets one field of the Instance config, `config.json`.
    pub fn config(&mut self, key: &str, value: impl Into<Value>) {
        self.config.insert(key.to_owned(), value.into());
    }

    /// A free loopback port.
    pub fn port(&self) -> u16 {
        free_port()
    }
}

type Maker = Box<dyn FnOnce(&mut Setup<'_>) -> Box<dyn Any>>;

/// Builds a [`Fixture`]: extra environment, Instance config, the fake T3's
/// scenes and helpers, applied in the order given.
#[derive(Default)]
pub struct Builder {
    env: Vec<(String, String)>,
    config: Map<String, Value>,
    scenes: Vec<String>,
    makers: Vec<Maker>,
    no_t3_environment: bool,
}

impl Builder {
    /// Sets a variable for every command and the daemon.
    pub fn env(mut self, key: &str, value: impl Into<String>) -> Builder {
        self.env.push((key.to_owned(), value.into()));
        self
    }

    /// Sets one field of the Instance config, `config.json`.
    pub fn config(mut self, key: &str, value: impl Into<Value>) -> Builder {
        self.config.insert(key.to_owned(), value.into());
        self
    }

    /// The fake T3's tape: these recorded scenes, in order.
    pub fn t3_scenes(mut self, scenes: &[&str]) -> Builder {
        self.scenes = scenes.iter().map(|s| (*s).to_owned()).collect();
        self
    }

    /// Leaves T3's Environment id out of the fixture home.
    pub fn without_t3_environment(mut self) -> Builder {
        self.no_t3_environment = true;
        self
    }

    /// Adds a helper: `make` runs once while the fixture is built, may set
    /// environment and config through its [`Setup`], and returns a value the
    /// fixture keeps (and drops with itself), reached by [`Fixture::get`].
    pub fn with<T: Any>(mut self, make: impl FnOnce(&mut Setup<'_>) -> T + 'static) -> Builder {
        self.makers
            .push(Box::new(move |setup| Box::new(make(setup)) as Box<dyn Any>));
        self
    }

    pub fn build(self) -> Fixture {
        let root = tempfile::Builder::new()
            .prefix("af-seam1-")
            .tempdir()
            .expect("a temp dir");
        let home = root.path().join("home");
        let bin = home.join("bin");
        let fakes = root.path().join("fakes");
        let logs = root.path().join("logs");
        let tmp = root.path().join("tmp");
        for dir in [&bin, &fakes, &logs, &tmp] {
            std::fs::create_dir_all(dir).expect("a fixture folder");
        }
        programs::install(&bin, &fakes);

        let api_port = free_port();
        let prototype_port = free_port();
        let mut env = BTreeMap::new();
        for (key, value) in [
            (var::HOME, home.display().to_string()),
            ("PATH", bin.display().to_string()),
            ("TMPDIR", tmp.display().to_string()),
            (var::MODE, "test".to_owned()),
            (var::TEST_API_PORT, api_port.to_string()),
            (var::TEST_PROTOTYPE_PORT, prototype_port.to_string()),
            (var::TEST_FAKES, fakes.display().to_string()),
        ] {
            env.insert(key.to_owned(), value);
        }
        env.extend(self.env);

        let scenes: Vec<&str> = self.scenes.iter().map(String::as_str).collect();
        let t3 = FakeT3::start(&scenes);
        let mut config = Map::new();
        config.insert("t3_address".into(), Value::String(t3.url()));
        config.insert("serve_url".into(), Value::String(SERVE_URL.to_owned()));
        config.extend(self.config);

        let mut helpers = Vec::new();
        for make in self.makers {
            let mut setup = Setup {
                root: root.path(),
                home: &home,
                env: &mut env,
                config: &mut config,
            };
            helpers.push(make(&mut setup));
        }

        let instance =
            Instance::from_env(&env).expect("the fixture's environment makes a test instance");
        let config_file = instance.config_file();
        std::fs::create_dir_all(config_file.parent().expect("the config directory"))
            .expect("the config directory");
        std::fs::write(&config_file, Value::Object(config).to_string())
            .expect("the Instance config");
        std::fs::write(
            instance.allowed_devices(),
            format!("{}\n", ALLOWED_DEVICE.line()),
        )
        .expect("the Allowed-device list");
        std::fs::write(instance.allowed_login(), format!("{BERNARDO_LOGIN}\n"))
            .expect("the Allowed login");
        if !self.no_t3_environment {
            let file = instance.t3_environment_id_file();
            std::fs::create_dir_all(file.parent().expect("T3's userdata")).expect("T3's userdata");
            std::fs::write(&file, format!("{T3_ENVIRONMENT}\n")).expect("T3's Environment id");
        }
        let now = agent_flow_schema::vocab::EpochMs(device_key::now_ms(&instance));
        DeviceKey::fixture().seed(&instance, FIXTURE_DEVICE_NAME, now);
        let whois = WhoisStub::start(instance.whois_socket());
        whois.set(ALLOWED_DEVICE).set(UNLISTED_DEVICE);
        Programs::new(&fakes)
            .tailscale()
            .answers(&["serve", "status", "--json"], SERVE_STATUS);

        Fixture {
            helpers,
            t3,
            whois,
            home,
            bin,
            fakes,
            logs,
            env: RefCell::new(env),
            config_file,
            root,
        }
    }
}

/// A test instance in a temp dir, removed when dropped.
pub struct Fixture {
    // Fields drop in this order: the helpers and the fake T3 stop before the
    // temp dir they use is removed.
    helpers: Vec<Box<dyn Any>>,
    t3: FakeT3,
    whois: WhoisStub,
    home: PathBuf,
    bin: PathBuf,
    fakes: PathBuf,
    logs: PathBuf,
    /// Its ports change when [`Fixture::daemon`] has to pick fresh ones.
    env: RefCell<BTreeMap<String, String>>,
    config_file: PathBuf,
    root: tempfile::TempDir,
}

impl Fixture {
    /// The default fixture: no extra config, no helpers, an empty T3 tape.
    pub fn new() -> Fixture {
        Fixture::builder().build()
    }

    pub fn builder() -> Builder {
        Builder::default()
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    /// `HOME`, and the working directory of every command.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The whole `PATH`.
    pub fn bin(&self) -> &Path {
        &self.bin
    }

    /// The program fakes' scripts and logs.
    pub fn fakes(&self) -> &Path {
        &self.fakes
    }

    /// The environment of every command and the daemon, as it is now: the
    /// ports in it are fresh ones once [`Fixture::daemon`] had to pick them.
    pub fn env(&self) -> BTreeMap<String, String> {
        self.env.borrow().clone()
    }

    /// The Instance config the fixture wrote, `config.json`.
    pub fn config_file(&self) -> &Path {
        &self.config_file
    }

    /// The test instance, as the binary builds it from the same environment.
    pub fn instance(&self) -> Instance {
        Instance::from_env(&self.env.borrow()).expect("the fixture's test instance")
    }

    /// The program fakes on `PATH`.
    pub fn programs(&self) -> Programs {
        Programs::new(&self.fakes)
    }

    /// The fake T3 the Instance config names.
    pub fn t3(&self) -> &FakeT3 {
        &self.t3
    }

    /// The stub whois socket the gate asks.
    pub fn whois(&self) -> &WhoisStub {
        &self.whois
    }

    /// The value a helper returned to [`Builder::with`].
    pub fn get<T: Any>(&self) -> &T {
        self.helpers
            .iter()
            .find_map(|helper| helper.downcast_ref::<T>())
            .unwrap_or_else(|| {
                panic!(
                    "no helper of type {} in this fixture",
                    std::any::type_name::<T>()
                )
            })
    }

    /// The binary with these arguments, the fixture's environment and nothing
    /// else, run from the fixture home.
    pub fn command(&self, args: &[&str]) -> assert_cmd::Command {
        let mut command = assert_cmd::Command::new(BINARY);
        command
            .args(args)
            .env_clear()
            .envs(self.env.borrow().iter())
            .current_dir(&self.home)
            .timeout(COMMAND_TIMEOUT);
        command
    }

    /// The processes still running with this fixture's `HOME`: whatever a
    /// command started and nothing ended. Zombies, already dead, are left out.
    #[cfg(target_os = "linux")]
    pub fn running(&self) -> Vec<u32> {
        let home = format!("{}={}", var::HOME, self.home.display()).into_bytes();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| {
                let alive = std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .ok()
                    .and_then(|stat| Some(!stat.rsplit_once(") ")?.1.starts_with('Z')))
                    .unwrap_or(false);
                let environ = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
                alive && environ.split(|byte| *byte == 0).any(|entry| entry == home)
            })
            .collect()
    }

    /// Waits until no process runs with this fixture's `HOME`, or fails the
    /// test naming the ones left. A killed process is gone within moments.
    #[cfg(target_os = "linux")]
    pub fn assert_nothing_runs(&self, within: Duration) {
        let deadline = Instant::now() + within;
        loop {
            let left = self.running();
            if left.is_empty() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "still running after {within:?}: {left:?}"
            );
            std::thread::sleep(POLL);
        }
    }

    /// Raw HTTP to this fixture's daemon, on its API port, carrying what
    /// `tailscale serve` adds for [`ALLOWED_DEVICE`], so it passes the gate,
    /// and signed by the fixture's paired device, so it passes the session.
    pub fn http(&self) -> Http {
        let instance = self.instance();
        Http::new(instance.api_port())
            .through_serve(ALLOWED_DEVICE)
            .signed_by(DeviceKey::fixture(), instance)
    }

    /// Runs the binary to its end: its exit code and its lines.
    pub fn run(&self, args: &[&str]) -> Outcome {
        Outcome::of(&self.command(args).output().expect("the binary runs"))
    }

    /// Starts the binary as a child process, its output kept in `<root>/logs`.
    pub fn spawn(&self, args: &[&str]) -> Spawned {
        let name = args.join("-").replace(['/', ' '], "_");
        let stdout = self.logs.join(format!("{name}.{}.out", std::process::id()));
        let stderr = self.logs.join(format!("{name}.{}.err", std::process::id()));
        let child = std::process::Command::new(BINARY)
            .args(args)
            .env_clear()
            .envs(self.env.borrow().iter())
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&stdout).expect("a log file"))
            .stderr(std::fs::File::create(&stderr).expect("a log file"))
            .spawn()
            .expect("the binary starts");
        Spawned {
            child,
            stdout,
            stderr,
        }
    }

    /// Starts `agent-flow daemon` and waits until its local socket answers.
    /// When another server took its API or Prototype port before it bound,
    /// the daemon exits with that one line: the fixture picks fresh ports and
    /// starts it again, up to [`DAEMON_START_ATTEMPTS`] times.
    pub fn daemon(&self) -> Spawned {
        let mut attempt = 1;
        loop {
            match self.start_daemon() {
                Ok(daemon) => return daemon,
                Err(_) if attempt < DAEMON_START_ATTEMPTS => {
                    attempt += 1;
                    self.fresh_ports();
                    eprintln!(
                        "fixture: a port of the daemon's was taken; start {attempt} of \
                         {DAEMON_START_ATTEMPTS} on fresh ports"
                    );
                }
                Err(taken) => {
                    panic!("the daemon found a port taken {DAEMON_START_ATTEMPTS} times: {taken}")
                }
            }
        }
    }

    /// One start of the daemon: it, answering on its local socket, or the
    /// line it exited with when one of its ports was taken.
    fn start_daemon(&self) -> Result<Spawned, String> {
        let mut daemon = self.spawn(&["daemon"]);
        let socket = self.instance().local_socket();
        let started = Instant::now();
        loop {
            if UnixStream::connect(&socket).is_ok() {
                return Ok(daemon);
            }
            if let Ok(Some(status)) = daemon.child.try_wait() {
                let stderr = daemon.stderr();
                if let Some(line) = self.port_taken(&stderr) {
                    return Err(line.to_owned());
                }
                panic!("the daemon exited {status} before it answered: {stderr}");
            }
            assert!(
                started.elapsed() < DAEMON_START_TIMEOUT,
                "the daemon's socket {} did not answer within {DAEMON_START_TIMEOUT:?}: {}",
                socket.display(),
                daemon.stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The line in the daemon's `stderr` saying another server holds this
    /// fixture's API or Prototype port.
    fn port_taken<'a>(&self, stderr: &'a str) -> Option<&'a str> {
        let instance = self.instance();
        let taken = [instance.api_port(), instance.prototype_port()]
            .map(|port| format!("127.0.0.1:{port}: Address already in use"));
        stderr
            .lines()
            .find(|line| taken.iter().any(|taken| line.contains(taken.as_str())))
    }

    /// Fresh API and Prototype ports for every later command and the daemon.
    fn fresh_ports(&self) {
        let (api, prototype) = (free_port(), free_port());
        let mut env = self.env.borrow_mut();
        env.insert(var::TEST_API_PORT.to_owned(), api.to_string());
        env.insert(var::TEST_PROTOTYPE_PORT.to_owned(), prototype.to_string());
    }
}

/// A finished command: its exit code (-1 when a signal ended it) and lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub code: i32,
    pub out: Vec<String>,
    pub err: Vec<String>,
}

impl Outcome {
    pub fn of(output: &std::process::Output) -> Outcome {
        let lines = |bytes: &[u8]| {
            String::from_utf8_lossy(bytes)
                .lines()
                .map(str::to_owned)
                .collect()
        };
        Outcome {
            code: output.status.code().unwrap_or(-1),
            out: lines(&output.stdout),
            err: lines(&output.stderr),
        }
    }
}

/// A child process of the binary: killed and reaped when dropped.
pub struct Spawned {
    child: Child,
    stdout: PathBuf,
    stderr: PathBuf,
}

impl Spawned {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Everything it printed to stdout so far.
    pub fn stdout(&self) -> String {
        std::fs::read_to_string(&self.stdout).unwrap_or_default()
    }

    /// Everything it printed to stderr so far.
    pub fn stderr(&self) -> String {
        std::fs::read_to_string(&self.stderr).unwrap_or_default()
    }

    /// Waits until `done` holds, or fails the test naming `what`. It waits
    /// `timeout`, never less than [`ARRIVAL`]: a shorter deadline is one
    /// sized for a quiet box, which a loaded one outruns.
    pub fn wait_for(&self, what: &str, timeout: Duration, done: impl Fn(&Spawned) -> bool) {
        let timeout = timeout.max(ARRIVAL);
        let started = Instant::now();
        while !done(self) {
            assert!(
                started.elapsed() < timeout,
                "{what} did not happen within {timeout:?}: {}",
                self.stderr()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Sends SIGTERM and waits for the exit; SIGKILL after `grace`.
    pub fn stop(mut self, grace: Duration) -> std::process::ExitStatus {
        let pid = nix::unistd::Pid::from_raw(i32::try_from(self.child.id()).expect("a pid"));
        let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM);
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return status;
            }
            if started.elapsed() > grace {
                let _ = self.child.kill();
                return self.child.wait().expect("the child is reaped");
            }
            std::thread::sleep(POLL);
        }
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// How many ports, just below the kernel's ephemeral range, [`free_port`]
/// draws from.
const PORT_BAND: u16 = 12_768;

/// The lowest port [`free_port`] draws: below it lie the well-known ports.
const LOWEST_PORT: u16 = 1_024;

/// Where the kernel's ephemeral range starts when it cannot be read.
const EPHEMERAL_FLOOR: u16 = 32_768;

/// Every port [`free_port`] handed out in this test process.
static HANDED_OUT: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());

/// A loopback port free at the moment of asking, never a live instance's and
/// never one already handed out in this test process. It is drawn at random
/// below the kernel's ephemeral range, so no listener bound to port 0 (the
/// fake T3, another test's fakes) and no outgoing connection is given it
/// before the daemon binds it. With no room below that range it is one the
/// kernel picks, and [`Fixture::daemon`]'s fresh start covers a clash.
pub fn free_port() -> u16 {
    let ceiling = ephemeral_floor();
    let floor = ceiling.saturating_sub(PORT_BAND).max(LOWEST_PORT);
    let mut handed_out = HANDED_OUT.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        let port = if ceiling > floor {
            floor + random_u16() % (ceiling - floor)
        } else {
            TcpListener::bind("127.0.0.1:0")
                .and_then(|listener| listener.local_addr())
                .expect("a free loopback port")
                .port()
        };
        if port == LIVE_API_PORT || port == LIVE_PROTOTYPE_PORT || handed_out.contains(&port) {
            continue;
        }
        if TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok() {
            handed_out.insert(port);
            return port;
        }
    }
}

/// The first port of the kernel's ephemeral range.
fn ephemeral_floor() -> u16 {
    std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
        .ok()
        .and_then(|range| range.split_whitespace().next()?.parse().ok())
        .unwrap_or(EPHEMERAL_FLOOR)
}

fn random_u16() -> u16 {
    let mut bytes = [0; 2];
    getrandom::fill(&mut bytes).expect("the system's randomness");
    u16::from_ne_bytes(bytes)
}

/// How long one [`Http`] request may take: as long as a command
/// ([`COMMAND_TIMEOUT`]). A read made on the side stays open while the test
/// releases several slowed compiles, one clock step each, and on a box at a
/// load of 40 to 60 that span passes 10 s of wall time. A daemon that never
/// answers still fails the request, after this wait.
pub const HTTP_TIMEOUT: Duration = COMMAND_TIMEOUT;

/// Raw HTTP to the daemon's loopback listener: no proxy, and a status is an
/// answer, never an error. Each request takes its headers as name, value
/// pairs, which replace a default header of the same name. A signed `Http`
/// adds a fresh DPoP proof to each request that names no `dpop` header.
#[derive(Debug, Clone)]
pub struct Http {
    port: u16,
    agent: ureq::Agent,
    defaults: Vec<(String, String)>,
    signer: Option<(DeviceKey, Instance)>,
}

/// One HTTP answer: its status, its headers and its body as JSON (`Null`
/// when it is not JSON).
#[derive(Debug, Clone)]
pub struct HttpAnswer {
    pub status: u16,
    pub headers: ureq::http::HeaderMap,
    pub body: Value,
}

impl HttpAnswer {
    /// The header `name`, when it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// A refusal's `code`, when the body is an `ErrorResponse`.
    pub fn code(&self) -> Option<&str> {
        self.body.get("code").and_then(Value::as_str)
    }

    /// A refusal's `error` line, when the body is an `ErrorResponse`.
    pub fn error(&self) -> Option<&str> {
        self.body.get("error").and_then(Value::as_str)
    }
}

impl Http {
    /// HTTP to the loopback `port`.
    pub fn new(port: u16) -> Http {
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .proxy(None)
                .timeout_global(Some(HTTP_TIMEOUT))
                .build(),
        );
        Http {
            port,
            agent,
            defaults: Vec::new(),
            signer: None,
        }
    }

    /// Signs every request with `key`: `htu` is the instance's `serve_url`
    /// and the path, `iat` the instance's clock, `jti` fresh.
    pub fn signed_by(mut self, key: DeviceKey, instance: Instance) -> Http {
        self.signer = Some((key, instance));
        self
    }

    /// Signs nothing.
    pub fn unsigned(mut self) -> Http {
        self.signer = None;
        self
    }

    /// The proof the signer adds to `method` on `path`, unless `headers`
    /// carry their own.
    fn proof(&self, method: &str, path: &str, headers: &[(&str, &str)]) -> Option<String> {
        let (key, instance) = self.signer.as_ref()?;
        if self
            .headers(headers)
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(DPOP))
        {
            return None;
        }
        let serve_url = instance
            .serve_url()
            .expect("a signed request needs serve_url");
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let iat = i64::try_from(device_key::now_ms(instance) / 1000).expect("seconds");
        Some(key.proof(
            method,
            &format!("{serve_url}{path}"),
            iat,
            &device_key::new_jti(),
        ))
    }

    /// The same, on another loopback port (the Prototype listener's).
    pub fn at_port(mut self, port: u16) -> Http {
        self.port = port;
        self
    }

    /// Sends what `tailscale serve` adds for a request from `device`:
    /// Bernardo's login and the device's IP as the one forwarded address.
    pub fn through_serve(self, device: Device) -> Http {
        self.with_header(LOGIN_HEADER, BERNARDO_LOGIN)
            .with_header(FORWARDED_FOR, device.ip)
    }

    /// Sends this header on every request, replacing a default of its name.
    pub fn with_header(mut self, name: &str, value: &str) -> Http {
        self = self.without_header(name);
        self.defaults
            .push((name.to_ascii_lowercase(), value.to_owned()));
        self
    }

    /// Drops the default header `name`.
    pub fn without_header(mut self, name: &str) -> Http {
        self.defaults
            .retain(|(default, _)| !default.eq_ignore_ascii_case(name));
        self
    }

    /// The defaults not named in `headers`, then `headers`.
    fn headers<'a>(&'a self, headers: &'a [(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        self.defaults
            .iter()
            .filter(|(name, _)| {
                !headers
                    .iter()
                    .any(|(given, _)| given.eq_ignore_ascii_case(name))
            })
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .chain(headers.iter().copied())
            .collect()
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn get(&self, path: &str, headers: &[(&str, &str)]) -> HttpAnswer {
        let mut request = self.agent.get(self.url(path));
        for (name, value) in self.headers(headers) {
            request = request.header(name, value);
        }
        if let Some(proof) = self.proof("GET", path, headers) {
            request = request.header(DPOP, proof);
        }
        Self::answer(request.call())
    }

    pub fn post(&self, path: &str, headers: &[(&str, &str)], body: &str) -> HttpAnswer {
        let mut request = self.agent.post(self.url(path));
        for (name, value) in self.headers(headers) {
            request = request.header(name, value);
        }
        if let Some(proof) = self.proof("POST", path, headers) {
            request = request.header(DPOP, proof);
        }
        Self::answer(request.send(body))
    }

    pub fn options(&self, path: &str, headers: &[(&str, &str)]) -> HttpAnswer {
        let mut request = self.agent.options(self.url(path));
        for (name, value) in self.headers(headers) {
            request = request.header(name, value);
        }
        if let Some(proof) = self.proof("OPTIONS", path, headers) {
            request = request.header(DPOP, proof);
        }
        Self::answer(request.call())
    }

    fn answer(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> HttpAnswer {
        let mut response = response.expect("the daemon answers");
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        HttpAnswer {
            status,
            headers,
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
        }
    }
}

/// The fixture's own cases: a port another server took first (ticket 85).
mod port_race {
    use std::net::TcpListener;

    use agent_flow_store::instance::var;

    use super::Fixture;

    /// `GET /api/hello`, which answers a signed request from the box.
    const HELLO: &str = "/api/hello";

    /// Holds the port the variable `name` names, starts the daemon, and
    /// checks it answers on fresh ports that every command and request uses.
    fn starts_past_a_held_port(name: &str) {
        let fixture = Fixture::new();
        let chosen = fixture.env()[name].clone();
        let _held = TcpListener::bind(format!("127.0.0.1:{chosen}")).expect("the port it chose");
        let _daemon = fixture.daemon();
        let fresh = fixture.env()[name].clone();
        assert_ne!(fresh, chosen, "the fixture picks a fresh {name}");
        let instance = fixture.instance();
        let port = if name == var::TEST_API_PORT {
            instance.api_port()
        } else {
            instance.prototype_port()
        };
        assert_eq!(
            port.to_string(),
            fresh,
            "the instance takes the fresh {name}"
        );
        assert_eq!(fixture.http().get(HELLO, &[]).status, 200);
        // The Prototype listener answers too, whatever its status.
        let _ = fixture
            .http()
            .at_port(instance.prototype_port())
            .get(HELLO, &[]);
    }

    #[test]
    fn a_daemon_whose_api_port_was_taken_starts_on_fresh_ports() {
        starts_past_a_held_port(var::TEST_API_PORT);
    }

    #[test]
    fn a_daemon_whose_prototype_port_was_taken_starts_on_fresh_ports() {
        starts_past_a_held_port(var::TEST_PROTOTYPE_PORT);
    }
}

/// The HTTP helper's own case: a daemon that never answers (ticket 87).
mod http_wait {
    use std::net::TcpListener;
    use std::time::Instant;

    use super::{COMMAND_TIMEOUT, HTTP_TIMEOUT, Http, SLACK};

    #[test]
    fn a_daemon_that_never_answers_fails_the_request_within_the_wait() {
        // Bound and never accepted: the kernel takes the connection and the
        // request, and nothing ever answers.
        let silent = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let http = Http::new(silent.local_addr().expect("its address").port()).unsigned();
        let started = Instant::now();
        let failed = std::thread::spawn(move || http.get("/api/hello", &[]))
            .join()
            .expect_err("a request nothing answers fails");
        let waited = started.elapsed();
        let why = failed
            .downcast_ref::<String>()
            .map(String::as_str)
            .unwrap_or_default();
        assert!(why.contains("the daemon answers"), "it failed with {why}");
        assert!(
            waited >= COMMAND_TIMEOUT,
            "it gave up after {waited:?}, before {COMMAND_TIMEOUT:?}"
        );
        assert!(
            waited < HTTP_TIMEOUT + SLACK,
            "it waited {waited:?}, past {HTTP_TIMEOUT:?}"
        );
    }
}

/// A wait's own case: what never happens fails the test, after [`ARRIVAL`]
/// and not before it, even under a shorter deadline (ticket 88).
mod arrival_wait {
    use std::time::{Duration, Instant};

    use super::{ARRIVAL, Fixture, SLACK};

    /// A caller's deadline below [`ARRIVAL`], as one sized for a quiet box.
    const SHORT_DEADLINE: Duration = Duration::from_secs(1);

    #[test]
    fn a_line_that_never_comes_fails_the_wait_after_arrival() {
        let fixture = Fixture::new();
        let spawned = fixture.spawn(&["--version"]);
        let started = Instant::now();
        let failed = std::thread::spawn(move || {
            spawned.wait_for("a line never printed", SHORT_DEADLINE, |_| false);
        })
        .join()
        .expect_err("a wait for what never happens fails");
        let waited = started.elapsed();
        let why = failed
            .downcast_ref::<String>()
            .map(String::as_str)
            .unwrap_or_default();
        assert!(
            why.contains("a line never printed did not happen"),
            "it failed with {why}"
        );
        assert!(
            waited >= ARRIVAL,
            "it gave up after {waited:?}, before {ARRIVAL:?}"
        );
        assert!(
            waited < ARRIVAL + SLACK,
            "it waited {waited:?}, past {ARRIVAL:?}"
        );
    }
}
