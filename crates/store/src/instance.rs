//! The `Instance`: which agent-flow this process is, and every path, socket
//! and port it uses (RS-10; ADR 0034). No code joins a path under the state or
//! config directory itself: it asks the `Instance`.
//!
//! A **live** instance is built from the XDG defaults of ADR 0034 under the
//! home (`~/.local/state/agent-flow`, `~/.config/agent-flow`), its loopback
//! ports and the Instance config, `~/.config/agent-flow/config.json` (the
//! Release seeds `serve_url` and `t3_address`; `mac_host` defaults to `mac`).
//! It takes none of the test-only variables.
//!
//! A **test** instance is `AGENT_FLOW_MODE=test` with `HOME` set to a temp
//! directory: every path moves under it, and the test-only variables below
//! name its ports, clock, stub whois socket, push endpoints, dev origins and
//! knobs. It refuses the live home, the live directories and the live ports.
//!
//! The ports matt-board's live Board holds (4470, 4471) stay clear of agent-flow's
//! (4480, 4481), so both run on one machine until the Cutover.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_flow_schema::model::IconHash;
use agent_flow_schema::vocab::EnvironmentId;
use serde::Deserialize;

/// The environment variables an instance reads. Frozen names.
pub mod var {
    /// `live` (the default) or `test`.
    pub const MODE: &str = "AGENT_FLOW_MODE";
    /// The home every path derives from; the passwd home when unset.
    pub const HOME: &str = "HOME";
    /// Test only: the API's loopback port.
    pub const TEST_API_PORT: &str = "AGENT_FLOW_TEST_API_PORT";
    /// Test only: the Prototype listener's loopback port.
    pub const TEST_PROTOTYPE_PORT: &str = "AGENT_FLOW_TEST_PROTOTYPE_PORT";
    /// Test only: a file holding the time, epoch milliseconds, read at each `now`.
    pub const TEST_CLOCK: &str = "AGENT_FLOW_TEST_CLOCK";
    /// Test only: the stub whois socket the gate asks.
    pub const TEST_WHOIS_SOCKET: &str = "AGENT_FLOW_TEST_WHOIS_SOCKET";
    /// Test only: where every Web Push goes, a loopback URL, or `subscription`.
    pub const TEST_WEB_PUSH_ENDPOINT: &str = "AGENT_FLOW_TEST_WEB_PUSH_ENDPOINT";
    /// Test only: where every Pushover push goes, a loopback URL.
    pub const TEST_PUSHOVER_ENDPOINT: &str = "AGENT_FLOW_TEST_PUSHOVER_ENDPOINT";
    /// Test only: origins CORS also answers, comma-separated.
    pub const TEST_DEV_ORIGINS: &str = "AGENT_FLOW_TEST_DEV_ORIGINS";
    /// Test only: every compile of an effort takes at least this many milliseconds.
    pub const TEST_SLOW_COMPILE: &str = "AGENT_FLOW_TEST_SLOW_COMPILE";
    /// Test only: the Board answer wait, in milliseconds (VRB-6).
    pub const TEST_ANSWER_WAIT: &str = "AGENT_FLOW_TEST_ANSWER_WAIT";
    /// Read by Seam 1's program fakes, not by the instance (EXE-6).
    pub const TEST_FAKES: &str = "AGENT_FLOW_TEST_FAKES";

    /// Every variable only a test instance takes.
    pub const TEST_ONLY: [&str; 9] = [
        TEST_API_PORT,
        TEST_PROTOTYPE_PORT,
        TEST_CLOCK,
        TEST_WHOIS_SOCKET,
        TEST_WEB_PUSH_ENDPOINT,
        TEST_PUSHOVER_ENDPOINT,
        TEST_DEV_ORIGINS,
        TEST_SLOW_COMPILE,
        TEST_ANSWER_WAIT,
    ];
}

/// The Board's one origin: the page every daemon answers (ADR 0034, API-3).
pub const PAGE_ORIGIN: &str = "https://board.agent-flow.basalticware.com";
/// A live instance's API listener, on loopback, behind `tailscale serve`.
pub const LIVE_API_PORT: u16 = 4480;
/// A live instance's Prototype listener, on loopback, behind `tailscale serve`.
pub const LIVE_PROTOTYPE_PORT: u16 = 4481;
/// The port `tailscale serve` answers the Prototype listener on, on the
/// API's own host (ADR 0034: the box's Service and the Mac alike).
pub const PROTOTYPE_SERVE_PORT: u16 = 8447;
/// Where a live instance sends an Emergency push (ADR 0035).
pub const PUSHOVER_ENDPOINT: &str = "https://api.pushover.net/1/messages.json";
/// tailscaled's LocalAPI socket, which the gate asks for whois (ADR 0005).
#[cfg(target_os = "macos")]
pub const LIVE_WHOIS_SOCKET: &str = "/var/run/tailscaled.socket";
/// tailscaled's LocalAPI socket, which the gate asks for whois (ADR 0005).
#[cfg(not(target_os = "macos"))]
pub const LIVE_WHOIS_SOCKET: &str = "/run/tailscale/tailscaled.sock";
/// The ssh host of the Mac, unless the Instance config names another (EXE-4).
pub const MAC_HOST: &str = "mac";
/// The matt-board repo's checkout under the home, unless the Instance
/// config names another.
pub const MATT_BOARD_REPO_UNDER_HOME: &str = "Projects/personal/matt-board";
/// The Board answer wait: how long a verb waits for the daemon's T3 facts (VRB-6).
pub const BOARD_ANSWER_WAIT: Duration = Duration::from_secs(1);
/// The longest answer wait a test instance may set: under the drill's 10 s bound.
pub const MAX_TEST_ANSWER_WAIT: Duration = Duration::from_secs(9);
/// The longest slow compile a test instance may set.
pub const MAX_TEST_SLOW_COMPILE: Duration = Duration::from_secs(60);
/// The longest unix socket path both Linux (107) and macOS (103) take.
pub const MAX_SOCKET_PATH_BYTES: usize = 103;

/// The state directory under the home (ADR 0034).
const STATE_UNDER_HOME: &str = ".local/state/agent-flow";
/// The config directory under the home (ADR 0034).
const CONFIG_UNDER_HOME: &str = ".config/agent-flow";
/// The Instance config's name in the config directory.
const CONFIG_FILE: &str = "config.json";

/// Which agent-flow this process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Test,
}

/// Where a Web Push goes (PSH-7).
#[derive(Debug, Clone, PartialEq, Eq)]
enum WebPush {
    /// Nowhere: a test instance that names no endpoint sends nothing.
    Nowhere,
    /// To the push service each subscription names (live).
    Subscription,
    /// Every push to this one loopback endpoint (a test's fake).
    To(String),
}

/// A configuration the process must refuse. Each variant is one line, which
/// names the variable or field and never echoes its value: a URL can carry a
/// token, and the line reaches a terminal and a log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstanceConfigError {
    #[error("{name} {reason}")]
    Invalid { name: String, reason: String },
    #[error("{name} is honoured only on a test instance (AGENT_FLOW_MODE=test)")]
    TestOnly { name: String },
    #[error("{name} is not a variable agent-flow reads")]
    Unknown { name: String },
    #[error("a test instance refuses {what}; set HOME to a temp directory")]
    Live { what: String },
    #[error("a test instance needs {name}")]
    Needs { name: String },
    #[error("no home directory: set HOME")]
    NoHome,
    #[error("a test instance needs the account's home from the passwd database, to refuse it")]
    NoLiveHome,
    #[error("{path}: {reason}")]
    Config { path: String, reason: String },
    #[error("no {field} in {path}")]
    Missing { field: String, path: String },
    #[error("{what} is not one path segment")]
    Segment { what: String },
    #[error("test clock {path}: {reason}")]
    Clock { path: String, reason: String },
    #[error("T3's Environment id {path}: {reason}; start T3 once in this Environment")]
    EnvironmentId { path: String, reason: String },
}

/// The Instance config file, `config.json` in the config directory.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    /// The address a Pairing code link carries (ADR 0034), seeded by the Release.
    serve_url: Option<String>,
    /// Where this Environment's T3 answers, `ws://host:port/ws`.
    t3_address: Option<String>,
    /// The ssh host of the Mac.
    mac_host: Option<String>,
    /// The matt-board repo's checkout, for the Cutover; under the home by
    /// default ([`MATT_BOARD_REPO_UNDER_HOME`]).
    matt_board_repo: Option<String>,
}

/// Which agent-flow this process is, and every path, socket and port it uses.
#[derive(Debug, Clone)]
pub struct Instance {
    mode: Mode,
    home: PathBuf,
    state_dir: PathBuf,
    config_dir: PathBuf,
    api_port: u16,
    prototype_port: u16,
    whois_socket: PathBuf,
    serve_url: Option<String>,
    t3_address: Option<String>,
    mac_host: String,
    matt_board_repo: PathBuf,
    test_clock: Option<PathBuf>,
    web_push: WebPush,
    pushover_endpoint: Option<String>,
    dev_origins: Vec<String>,
    slow_compile: Option<Duration>,
    answer_wait: Duration,
}

type Env = BTreeMap<String, String>;

impl Instance {
    /// Builds the instance from the process's environment and the Instance
    /// config, or refuses with one line.
    pub fn from_env(env: &Env) -> Result<Instance, InstanceConfigError> {
        let mode = mode(env)?;
        for name in env
            .keys()
            .filter(|name| name.starts_with("AGENT_FLOW_TEST_"))
        {
            if !var::TEST_ONLY.contains(&name.as_str()) && name != var::TEST_FAKES {
                return Err(InstanceConfigError::Unknown { name: name.clone() });
            }
            if mode == Mode::Live && read(env, name).is_some() && name != var::TEST_FAKES {
                return Err(InstanceConfigError::TestOnly { name: name.clone() });
            }
        }

        let passwd_home = passwd_home();
        let home = match read(env, var::HOME) {
            Some(raw) => absolute(var::HOME, raw)?,
            None => passwd_home.clone().ok_or(InstanceConfigError::NoHome)?,
        };
        let state_dir = home.join(STATE_UNDER_HOME);
        let config_dir = home.join(CONFIG_UNDER_HOME);

        if mode == Mode::Test {
            // Fail closed: a test instance that cannot name the live home
            // cannot refuse it.
            let live = passwd_home
                .as_ref()
                .ok_or(InstanceConfigError::NoLiveHome)?;
            if canonical(&home) == canonical(live) {
                return Err(InstanceConfigError::Live {
                    what: format!("the live home {}", home.display()),
                });
            }
            for (dir, live_dir) in [
                (&state_dir, live.join(STATE_UNDER_HOME)),
                (&config_dir, live.join(CONFIG_UNDER_HOME)),
            ] {
                if is_at_or_inside(dir, &live_dir) {
                    return Err(InstanceConfigError::Live {
                        what: format!("the live directory {}", live_dir.display()),
                    });
                }
            }
        }

        let (api_port, prototype_port) = match mode {
            Mode::Live => (LIVE_API_PORT, LIVE_PROTOTYPE_PORT),
            Mode::Test => (
                test_port(env, var::TEST_API_PORT)?,
                test_port(env, var::TEST_PROTOTYPE_PORT)?,
            ),
        };
        if api_port == prototype_port {
            return Err(InstanceConfigError::Invalid {
                name: var::TEST_PROTOTYPE_PORT.into(),
                reason: format!(
                    "must differ from {}, both are {api_port}",
                    var::TEST_API_PORT
                ),
            });
        }

        let whois_socket = match (mode, read(env, var::TEST_WHOIS_SOCKET)) {
            (Mode::Test, Some(raw)) => absolute(var::TEST_WHOIS_SOCKET, raw)?,
            // A test instance with no stub asks a socket that does not exist,
            // so its gate refuses rather than reach the real tailscaled.
            (Mode::Test, None) => state_dir.join("whois-stub.sock"),
            (Mode::Live, _) => PathBuf::from(LIVE_WHOIS_SOCKET),
        };
        let test_clock = read(env, var::TEST_CLOCK)
            .map(|raw| absolute(var::TEST_CLOCK, raw))
            .transpose()?;
        let web_push = match (mode, read(env, var::TEST_WEB_PUSH_ENDPOINT)) {
            (Mode::Live, _) => WebPush::Subscription,
            (Mode::Test, None) => WebPush::Nowhere,
            (Mode::Test, Some("subscription")) => WebPush::Subscription,
            (Mode::Test, Some(raw)) => WebPush::To(loopback_url(var::TEST_WEB_PUSH_ENDPOINT, raw)?),
        };
        let pushover_endpoint = match (mode, read(env, var::TEST_PUSHOVER_ENDPOINT)) {
            (Mode::Live, _) => Some(PUSHOVER_ENDPOINT.to_owned()),
            (Mode::Test, None) => None,
            (Mode::Test, Some(raw)) => Some(loopback_url(var::TEST_PUSHOVER_ENDPOINT, raw)?),
        };
        let dev_origins = match read(env, var::TEST_DEV_ORIGINS) {
            None => Vec::new(),
            Some(raw) => raw
                .split(',')
                .map(str::trim)
                .filter(|origin| !origin.is_empty())
                .map(|origin| web_origin(var::TEST_DEV_ORIGINS, origin))
                .collect::<Result<_, _>>()?,
        };
        let slow_compile = read(env, var::TEST_SLOW_COMPILE)
            .map(|raw| millis(var::TEST_SLOW_COMPILE, raw, MAX_TEST_SLOW_COMPILE))
            .transpose()?;
        let answer_wait = read(env, var::TEST_ANSWER_WAIT)
            .map(|raw| millis(var::TEST_ANSWER_WAIT, raw, MAX_TEST_ANSWER_WAIT))
            .transpose()?
            .unwrap_or(BOARD_ANSWER_WAIT);

        let config_path = config_dir.join(CONFIG_FILE);
        let config = read_config(&config_path)?;
        let config_name = |field: &str| format!("{field} in {}", config_path.display());
        let serve_url = config
            .serve_url
            .map(|raw| web_origin(&config_name("serve_url"), &raw))
            .transpose()?;
        let t3_address = config
            .t3_address
            .map(|raw| t3_url(&config_name("t3_address"), &raw))
            .transpose()?;
        let mac_host = match config.mac_host {
            None => MAC_HOST.to_owned(),
            Some(host) => ssh_host(&config_name("mac_host"), host)?,
        };
        let matt_board_repo = match config.matt_board_repo {
            None => home.join(MATT_BOARD_REPO_UNDER_HOME),
            Some(raw) => {
                let name = config_name("matt_board_repo");
                let repo = absolute(&name, &raw)?;
                // A test instance never reads a checkout outside its home.
                if mode == Mode::Test && !is_at_or_inside(&repo, &home) {
                    return Err(InstanceConfigError::Invalid {
                        name,
                        reason: "must be inside the test home".into(),
                    });
                }
                repo
            }
        };

        let instance = Instance {
            mode,
            home,
            state_dir,
            config_dir,
            api_port,
            prototype_port,
            whois_socket,
            serve_url,
            t3_address,
            mac_host,
            matt_board_repo,
            test_clock,
            web_push,
            pushover_endpoint,
            dev_origins,
            slow_compile,
            answer_wait,
        };
        let socket = instance.local_socket();
        let bytes = socket.as_os_str().len();
        if bytes > MAX_SOCKET_PATH_BYTES {
            return Err(InstanceConfigError::Invalid {
                name: var::HOME.into(),
                reason: format!(
                    "is too long for the local socket {} ({bytes} bytes; a unix socket path takes at most {MAX_SOCKET_PATH_BYTES})",
                    socket.display()
                ),
            });
        }
        Ok(instance)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn is_test(&self) -> bool {
        self.mode == Mode::Test
    }

    // --- Directories ------------------------------------------------------

    /// The home every path derives from.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// `~/.local/state/agent-flow`: the efforts, logs and the daemon's own state.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// `~/.config/agent-flow`: the Instance config, keys and the Allowed devices.
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// `~/.local/opt/agent-flow`: the Release's versioned trees and `current`.
    pub fn install_dir(&self) -> PathBuf {
        self.home.join(".local/opt/agent-flow")
    }

    // --- An effort's files, under the state directory ----------------------

    /// Every effort of this Environment, one folder each.
    pub fn efforts_dir(&self) -> PathBuf {
        self.state_dir.join("efforts")
    }

    pub fn effort_dir(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.efforts_dir().join(segment("effort id", effort)?))
    }

    /// The effort's Status Record journal.
    pub fn status_journal(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("status.jsonl"))
    }

    /// The folder of every Orch's Status Record (ADR 0004: one Group per
    /// Orch's Status Record).
    pub fn orchs_dir(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("orchs"))
    }

    /// One Orch's Status Record journal.
    pub fn orch_status_journal(
        &self,
        effort: &str,
        orch: &str,
    ) -> Result<PathBuf, InstanceConfigError> {
        let orch = segment("orch name", orch)?;
        Ok(self.orchs_dir(effort)?.join(format!("{orch}.jsonl")))
    }

    /// The folder of every room of the effort.
    pub fn rooms_dir(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("rooms"))
    }

    /// The folder of one room.
    pub fn room_dir(&self, effort: &str, room: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.rooms_dir(effort)?.join(segment("room id", room)?))
    }

    /// The room Record's journal.
    pub fn room_journal(&self, effort: &str, room: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.room_dir(effort, room)?.join("record.jsonl"))
    }

    /// The room's Send log (ADR 0009).
    pub fn send_log(&self, effort: &str, room: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.room_dir(effort, room)?.join("sends.jsonl"))
    }

    /// The effort's ask log (ADR 0030).
    pub fn ask_log(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("asks.jsonl"))
    }

    /// The copies of the effort's Documents, images and Prototypes.
    pub fn copies_dir(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("copies"))
    }

    /// The effort's merged-PR fact and its last failed check.
    pub fn pr_fact(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("pr.json"))
    }

    /// The effort's settled fact: settled, and abandoned (ADR 0031, 0044: a
    /// fact of the effort, kept with it in its Environment).
    pub fn settled_fact(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("settled.json"))
    }

    /// The settled fact's former file, `archive.json`, as an instance wrote
    /// it before the Settled rename (ADR 0044): read while the settled fact
    /// is absent, never written.
    pub fn former_settled_fact(&self, effort: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self.effort_dir(effort)?.join("archive.json"))
    }

    /// The secrets folder (0700), one folder per effort.
    pub fn secrets_dir(&self) -> PathBuf {
        self.state_dir.join("secrets")
    }

    /// One Secret Card's value (0600), per effort and ask (ADR 0030).
    pub fn secret_file(&self, effort: &str, ask: &str) -> Result<PathBuf, InstanceConfigError> {
        Ok(self
            .secrets_dir()
            .join(segment("effort id", effort)?)
            .join(segment("ask id", ask)?))
    }

    // --- The daemon's own state -------------------------------------------

    /// The display state: Sidebar, collapsed Groups and Stages, folded Banners.
    pub fn display_state(&self) -> PathBuf {
        self.state_dir.join("display.json")
    }

    /// The folder of every room's staged items, beside the display state:
    /// staged items are the Board's own display state, never the effort's
    /// (ADR 0003).
    pub fn staged_dir(&self) -> PathBuf {
        self.state_dir.join("staged")
    }

    /// One room's staged items.
    pub fn staged_items(&self, effort: &str, room: &str) -> Result<PathBuf, InstanceConfigError> {
        let room = segment("room id", room)?;
        Ok(self
            .staged_dir()
            .join(segment("effort id", effort)?)
            .join(format!("{room}.json")))
    }

    /// What the watchdog rang, raised and pushed, beside the display state.
    pub fn watchdog_state(&self) -> PathBuf {
        self.state_dir.join("watchdog.json")
    }

    /// The daemon's project cache (ADR 0043): what it last saw of each T3
    /// Project, beside the display state. Never a Record.
    pub fn project_cache_dir(&self) -> PathBuf {
        self.state_dir.join("projects")
    }

    /// The project cache's index: each Project's last title and icon.
    pub fn project_cache_index(&self) -> PathBuf {
        self.project_cache_dir().join("index.json")
    }

    /// The folder of the project cache's icon bytes (ticket 25).
    pub fn project_icons_dir(&self) -> PathBuf {
        self.project_cache_dir().join("icons")
    }

    /// The bytes of a Project's icon in the project cache, by T3's content
    /// hash (ticket 25).
    pub fn project_icon(&self, hash: &IconHash) -> PathBuf {
        self.project_icons_dir().join(hash.as_str())
    }

    /// The operate log: every thread an operate request created (RCH-9).
    pub fn operate_log(&self) -> PathBuf {
        self.state_dir.join("operate.jsonl")
    }

    /// The last Harness verification result.
    pub fn harness_result(&self) -> PathBuf {
        self.state_dir.join("harness.json")
    }

    /// Pairing codes and device sessions (ADR 0034).
    pub fn pairing_sessions(&self) -> PathBuf {
        self.state_dir.join("pairing.json")
    }

    /// Each device's push settings: subscription, opt-in, quiet hours.
    pub fn push_settings(&self) -> PathBuf {
        self.state_dir.join("push-settings.json")
    }

    /// The daemon's local socket, which the verbs ask (RS-7, RCH-9).
    pub fn local_socket(&self) -> PathBuf {
        self.state_dir.join("daemon.sock")
    }

    // --- The config directory ---------------------------------------------

    /// The Instance config: `serve_url`, `t3_address`, `mac_host`, `matt_board_repo`.
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join(CONFIG_FILE)
    }

    /// The Allowed-device list the gate reads (ADR 0005), seeded by the Release.
    pub fn allowed_devices(&self) -> PathBuf {
        self.config_dir.join("allowed-devices")
    }

    /// The Allowed login the gate reads (ADR 0005), seeded by the Release.
    pub fn allowed_login(&self) -> PathBuf {
        self.config_dir.join("allowed-login")
    }

    /// Pushover's app token and user key (0600, PSH-4).
    pub fn pushover_conf(&self) -> PathBuf {
        self.config_dir.join("pushover.conf")
    }

    /// The Environment's VAPID key pair (0600, PSH-4).
    pub fn push_keys(&self) -> PathBuf {
        self.config_dir.join("vapid.json")
    }

    /// The daemon's T3 session token (0600, RCH-5).
    pub fn t3_token(&self) -> PathBuf {
        self.config_dir.join("t3-token")
    }

    // --- Outside agent-flow's own directories -----------------------------

    /// Claude Code's config directory, where the Release installs the plugin.
    pub fn claude_config_dir(&self) -> PathBuf {
        self.home.join(".claude")
    }

    /// Codex's config directory, where the Release installs the plugin.
    pub fn codex_config_dir(&self) -> PathBuf {
        self.home.join(".codex")
    }

    /// The folders macOS keeps app bundles in, where the daemon looks for the
    /// T3 Code desktop app (ticket 62). A test instance has only its own
    /// home's: it never reads the machine's apps.
    pub fn app_bundle_dirs(&self) -> Vec<PathBuf> {
        self.with_system_dirs("Applications", &["/Applications"])
    }

    /// The folders Linux keeps desktop entries in, where the daemon looks for
    /// the T3 Code desktop app (ticket 62); a test instance has only its own
    /// home's.
    pub fn desktop_entry_dirs(&self) -> Vec<PathBuf> {
        self.with_system_dirs(
            ".local/share/applications",
            &["/usr/local/share/applications", "/usr/share/applications"],
        )
    }

    /// A folder under the home, then the machine's own on a live instance.
    fn with_system_dirs(&self, under_home: &str, system: &[&str]) -> Vec<PathBuf> {
        let system = if self.is_test() { &[] } else { system };
        std::iter::once(self.home.join(under_home))
            .chain(system.iter().map(PathBuf::from))
            .collect()
    }

    /// T3's Environment id file: this Environment's id, in T3's sense (ADR 0031).
    pub fn t3_environment_id_file(&self) -> PathBuf {
        self.home.join(".t3/userdata/environment-id")
    }

    /// This Environment's id, T3's own, read from
    /// [`Instance::t3_environment_id_file`] at each call: what `hello`
    /// reports and `open` stamps. Refused with one line when the file is
    /// missing or does not hold one.
    pub fn environment_id(&self) -> Result<EnvironmentId, InstanceConfigError> {
        let path = self.t3_environment_id_file();
        let refused = |reason: String| InstanceConfigError::EnvironmentId {
            path: path.display().to_string(),
            reason,
        };
        let text = std::fs::read_to_string(&path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => refused("is missing".into()),
            _ => refused(format!("is unreadable ({err})")),
        })?;
        EnvironmentId::try_from(text.trim()).map_err(|err| refused(err.to_string()))
    }

    /// The Release's `verified` link in the install directory: it names the
    /// last install measured at rest (only the Release's last step moves it).
    pub fn install_verified(&self) -> PathBuf {
        self.install_dir().join("verified")
    }

    /// Claude Code's `settings.json`, whose `env.CLAUDE_CODE_PLUGIN_DIRS`
    /// named matt-board's Mod folder until the Cutover.
    pub fn claude_settings(&self) -> PathBuf {
        self.claude_config_dir().join("settings.json")
    }

    /// Claude Code's skills folder, where the `matt-*` skills sat.
    pub fn claude_skills_dir(&self) -> PathBuf {
        self.claude_config_dir().join("skills")
    }

    /// Codex's skills folder, where a `matt-*` skill may sit.
    pub fn codex_skills_dir(&self) -> PathBuf {
        self.codex_config_dir().join("skills")
    }

    /// The matt-board repo's checkout, whose `INDEX*.md` notebooks the
    /// Cutover checks before it archives the repo: the Instance config's
    /// `matt_board_repo`, or [`MATT_BOARD_REPO_UNDER_HOME`] under the home.
    pub fn matt_board_repo(&self) -> &Path {
        &self.matt_board_repo
    }

    /// matt-board's install directory, for the Cutover.
    pub fn matt_board_install_dir(&self) -> PathBuf {
        self.home.join(".local/opt/matt-board")
    }

    /// matt-board's Mod folder (ADR 0010), inside its install directory.
    pub fn matt_board_mod_dir(&self) -> PathBuf {
        self.matt_board_install_dir().join("mod")
    }

    /// matt-board's user unit file.
    pub fn matt_board_unit_file(&self) -> PathBuf {
        self.home.join(".config/systemd/user/matt-board.service")
    }

    /// The `matt-board` shim on PATH.
    pub fn matt_board_shim(&self) -> PathBuf {
        self.home.join(".local/bin/matt-board")
    }

    /// matt-board's state directory, the Legacy efforts' home: where the
    /// Cutover moved it ([`Instance::matt_board_moved_state_dir`]) once that
    /// exists, else where matt-board kept it.
    pub fn matt_board_state_dir(&self) -> PathBuf {
        moved_or_original(
            self.matt_board_moved_state_dir(),
            self.matt_board_original_state_dir(),
        )
    }

    /// matt-board's config directory: where the Cutover moved it once that
    /// exists, else where matt-board kept it.
    pub fn matt_board_config_dir(&self) -> PathBuf {
        moved_or_original(
            self.matt_board_moved_config_dir(),
            self.matt_board_original_config_dir(),
        )
    }

    /// Where matt-board kept its state, `~/.local/state/matt-board`.
    pub fn matt_board_original_state_dir(&self) -> PathBuf {
        self.home.join(".local/state/matt-board")
    }

    /// Where matt-board kept its config, `~/.config/matt-board`.
    pub fn matt_board_original_config_dir(&self) -> PathBuf {
        self.home.join(".config/matt-board")
    }

    /// Where the Cutover moves matt-board's state: into Agent Flow's state
    /// directory, `~/.local/state/agent-flow/matt-board`.
    pub fn matt_board_moved_state_dir(&self) -> PathBuf {
        self.state_dir.join("matt-board")
    }

    /// Where the Cutover moves matt-board's config: into Agent Flow's config
    /// directory, `~/.config/agent-flow/matt-board`.
    pub fn matt_board_moved_config_dir(&self) -> PathBuf {
        self.config_dir.join("matt-board")
    }

    // --- Sockets, ports and addresses -------------------------------------

    /// The API's loopback port.
    pub fn api_port(&self) -> u16 {
        self.api_port
    }

    /// The Prototype listener's loopback port.
    pub fn prototype_port(&self) -> u16 {
        self.prototype_port
    }

    /// The whois socket the gate asks: tailscaled's, or a test's stub.
    pub fn whois_socket(&self) -> &Path {
        &self.whois_socket
    }

    /// The address a Pairing code link carries (ADR 0034), from the Instance config.
    pub fn serve_url(&self) -> Result<&str, InstanceConfigError> {
        self.serve_url
            .as_deref()
            .ok_or_else(|| self.missing("serve_url"))
    }

    /// The Prototype listener's served origin: `serve_url`'s scheme and
    /// host on [`PROTOTYPE_SERVE_PORT`] (ADR 0034).
    pub fn prototype_url(&self) -> Result<String, InstanceConfigError> {
        let invalid = || InstanceConfigError::Invalid {
            name: format!("serve_url in {}", self.config_file().display()),
            reason: "names no host the Prototype listener can be served on".into(),
        };
        let mut url = url::Url::parse(self.serve_url()?).map_err(|_| invalid())?;
        url.set_port(Some(PROTOTYPE_SERVE_PORT))
            .map_err(|()| invalid())?;
        Ok(url.origin().ascii_serialization())
    }

    /// Where this Environment's T3 answers, from the Instance config.
    pub fn t3_address(&self) -> Result<&str, InstanceConfigError> {
        self.t3_address
            .as_deref()
            .ok_or_else(|| self.missing("t3_address"))
    }

    /// The ssh host of the Mac (EXE-4).
    pub fn mac_host(&self) -> &str {
        &self.mac_host
    }

    /// The page's origin, which CORS and every write's `Origin` must match.
    pub fn page_origin(&self) -> &'static str {
        PAGE_ORIGIN
    }

    /// The test instance's dev origins, which CORS also answers.
    pub fn dev_origins(&self) -> &[String] {
        &self.dev_origins
    }

    // --- Pushes -----------------------------------------------------------

    /// Where a Web Push to this subscription goes, or `None` to send nothing.
    pub fn web_push_endpoint(&self, subscription_endpoint: &str) -> Option<String> {
        match &self.web_push {
            WebPush::Nowhere => None,
            WebPush::Subscription => Some(subscription_endpoint.to_owned()),
            WebPush::To(endpoint) => Some(endpoint.clone()),
        }
    }

    /// Where an Emergency push goes, or `None` to send nothing.
    pub fn pushover_endpoint(&self) -> Option<&str> {
        self.pushover_endpoint.as_deref()
    }

    // --- Time and test knobs ----------------------------------------------

    /// The time: the test clock when one is named, read at every call so a
    /// test advances it without a restart; else the system's.
    pub fn now(&self) -> Result<SystemTime, InstanceConfigError> {
        let Some(path) = &self.test_clock else {
            return Ok(SystemTime::now());
        };
        let clock = |reason: String| InstanceConfigError::Clock {
            path: path.display().to_string(),
            reason,
        };
        let text =
            std::fs::read_to_string(path).map_err(|err| clock(format!("unreadable ({err})")))?;
        let millis: u64 = text
            .trim()
            .parse()
            .map_err(|_| clock("must hold epoch milliseconds".into()))?;
        Ok(UNIX_EPOCH + Duration::from_millis(millis))
    }

    /// The test clock's file, when a test instance names one.
    pub fn test_clock(&self) -> Option<&Path> {
        self.test_clock.as_deref()
    }

    /// The least time a compile takes, on a test instance that slows it.
    pub fn slow_compile(&self) -> Option<Duration> {
        self.slow_compile
    }

    /// The Board answer wait (VRB-6): one second, unless a test instance sets it.
    pub fn answer_wait(&self) -> Duration {
        self.answer_wait
    }

    /// Every path, socket, port and value the instance names, by name, in a
    /// fixed order: what `check` and Seam 1 print.
    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let path = |p: &Path| p.display().to_string();
        let or_none = |v: Option<&str>| v.unwrap_or("none").to_owned();
        let mode = match self.mode {
            Mode::Live => "live",
            Mode::Test => "test",
        };
        let web_push = match &self.web_push {
            WebPush::Nowhere => "none".to_owned(),
            WebPush::Subscription => "subscription".to_owned(),
            WebPush::To(endpoint) => endpoint.clone(),
        };
        vec![
            ("mode", mode.to_owned()),
            ("home", path(&self.home)),
            ("state_dir", path(&self.state_dir)),
            ("config_dir", path(&self.config_dir)),
            ("install_dir", path(&self.install_dir())),
            ("efforts_dir", path(&self.efforts_dir())),
            ("secrets_dir", path(&self.secrets_dir())),
            ("display_state", path(&self.display_state())),
            ("watchdog_state", path(&self.watchdog_state())),
            ("operate_log", path(&self.operate_log())),
            ("harness_result", path(&self.harness_result())),
            ("pairing_sessions", path(&self.pairing_sessions())),
            ("push_settings", path(&self.push_settings())),
            ("local_socket", path(&self.local_socket())),
            ("config_file", path(&self.config_file())),
            ("allowed_devices", path(&self.allowed_devices())),
            ("allowed_login", path(&self.allowed_login())),
            ("pushover_conf", path(&self.pushover_conf())),
            ("push_keys", path(&self.push_keys())),
            ("t3_token", path(&self.t3_token())),
            ("claude_config_dir", path(&self.claude_config_dir())),
            ("codex_config_dir", path(&self.codex_config_dir())),
            (
                "matt_board_install_dir",
                path(&self.matt_board_install_dir()),
            ),
            ("matt_board_state_dir", path(&self.matt_board_state_dir())),
            ("matt_board_config_dir", path(&self.matt_board_config_dir())),
            ("whois_socket", path(&self.whois_socket)),
            ("api_port", self.api_port.to_string()),
            ("prototype_port", self.prototype_port.to_string()),
            ("serve_url", or_none(self.serve_url.as_deref())),
            ("t3_address", or_none(self.t3_address.as_deref())),
            ("mac_host", self.mac_host.clone()),
            ("page_origin", PAGE_ORIGIN.to_owned()),
            ("dev_origins", self.dev_origins.join(",")),
            ("web_push_endpoint", web_push),
            (
                "pushover_endpoint",
                or_none(self.pushover_endpoint.as_deref()),
            ),
            (
                "test_clock",
                self.test_clock
                    .as_deref()
                    .map(path)
                    .unwrap_or_else(|| "none".into()),
            ),
            (
                "slow_compile_ms",
                self.slow_compile
                    .map(|d| d.as_millis().to_string())
                    .unwrap_or_else(|| "none".into()),
            ),
            ("answer_wait_ms", self.answer_wait.as_millis().to_string()),
        ]
    }

    fn missing(&self, field: &str) -> InstanceConfigError {
        InstanceConfigError::Missing {
            field: field.into(),
            path: self.config_file().display().to_string(),
        }
    }
}

/// A variable's value, with an empty one read as unset.
fn read<'a>(env: &'a Env, name: &str) -> Option<&'a str> {
    env.get(name)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

fn mode(env: &Env) -> Result<Mode, InstanceConfigError> {
    match read(env, var::MODE) {
        None | Some("live") => Ok(Mode::Live),
        Some("test") => Ok(Mode::Test),
        Some(_) => Err(InstanceConfigError::Invalid {
            name: var::MODE.into(),
            reason: "must be live or test".into(),
        }),
    }
}

/// The account's home from the passwd database, never `$HOME`: a test that
/// points `HOME` at a temp dir is still refused the real live directories.
fn passwd_home() -> Option<PathBuf> {
    nix::unistd::User::from_uid(nix::unistd::Uid::current())
        .ok()
        .flatten()
        .map(|user| user.dir)
}

/// An absolute path with no `..`: `/home/me/missing/..` would pass the
/// live-home refusal as text and still lead into the live home.
fn absolute(name: &str, raw: &str) -> Result<PathBuf, InstanceConfigError> {
    let path = Path::new(raw);
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: "must be an absolute path with no `..`".into(),
        });
    }
    Ok(path.components().collect())
}

fn test_port(env: &Env, name: &str) -> Result<u16, InstanceConfigError> {
    let raw = read(env, name).ok_or_else(|| InstanceConfigError::Needs { name: name.into() })?;
    let port: u16 =
        raw.parse()
            .ok()
            .filter(|port| *port > 0)
            .ok_or_else(|| InstanceConfigError::Invalid {
                name: name.into(),
                reason: "must be a port number".into(),
            })?;
    if port == LIVE_API_PORT || port == LIVE_PROTOTYPE_PORT {
        return Err(InstanceConfigError::Live {
            what: format!("the live port {port} ({name})"),
        });
    }
    Ok(port)
}

fn millis(name: &str, raw: &str, max: Duration) -> Result<Duration, InstanceConfigError> {
    let max_ms = max.as_millis();
    match raw.parse::<u64>() {
        Ok(ms) if ms >= 1 && u128::from(ms) <= max_ms => Ok(Duration::from_millis(ms)),
        _ => Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: format!("must be whole milliseconds from 1 to {max_ms}"),
        }),
    }
}

fn parse_url(name: &str, raw: &str) -> Result<url::Url, InstanceConfigError> {
    url::Url::parse(raw).map_err(|err| InstanceConfigError::Invalid {
        name: name.into(),
        reason: format!("must be a URL ({err})"),
    })
}

/// An `http(s)` origin with no path, normalised (`https://host[:port]`).
fn web_origin(name: &str, raw: &str) -> Result<String, InstanceConfigError> {
    let url = parse_url(name, raw)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.path() != "/"
        || carries_secret(&url)
    {
        return Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: "must be an origin like https://host:port, with no user, path or query".into(),
        });
    }
    Ok(url.origin().ascii_serialization())
}

/// A user, a password, a query or a fragment: where a URL carries a token.
/// The Instance refuses each, so nothing it prints can hold one.
fn carries_secret(url: &url::Url) -> bool {
    !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
}

/// An `http(s)` URL on a loopback host: a test's fake endpoint, never a real service.
fn loopback_url(name: &str, raw: &str) -> Result<String, InstanceConfigError> {
    let url = parse_url(name, raw)?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(domain)) => domain == "localhost",
        None => false,
    };
    if !matches!(url.scheme(), "http" | "https") || !loopback || carries_secret(&url) {
        return Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: "must be a loopback http(s) URL (a test's fake), with no user or query".into(),
        });
    }
    Ok(url.to_string())
}

fn t3_url(name: &str, raw: &str) -> Result<String, InstanceConfigError> {
    let url = parse_url(name, raw)?;
    if !matches!(url.scheme(), "ws" | "wss") || url.host().is_none() || carries_secret(&url) {
        return Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: "must be a ws:// or wss:// URL, with no user or query".into(),
        });
    }
    Ok(url.to_string())
}

/// `moved` once anything is there (the Cutover's move), else `original`.
fn moved_or_original(moved: PathBuf, original: PathBuf) -> PathBuf {
    if std::fs::symlink_metadata(&moved).is_ok() {
        moved
    } else {
        original
    }
}

fn ssh_host(name: &str, host: String) -> Result<String, InstanceConfigError> {
    let fine = !host.is_empty()
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'));
    if !fine {
        return Err(InstanceConfigError::Invalid {
            name: name.into(),
            reason: "must be an ssh host name".into(),
        });
    }
    Ok(host)
}

fn read_config(path: &Path) -> Result<ConfigFile, InstanceConfigError> {
    let config = |reason: String| InstanceConfigError::Config {
        path: path.display().to_string(),
        reason,
    };
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|err| config(json_reason(&err))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(ConfigFile::default()),
        Err(err) => Err(config(format!("unreadable ({err})"))),
    }
}

/// Why the config is not an Instance config, without its values: serde_json
/// quotes a value of the wrong type, and a value can be a token. An unknown or
/// repeated field's message names only the field.
fn json_reason(err: &serde_json::Error) -> String {
    let message = err.to_string();
    let at = format!("line {}, column {}", err.line(), err.column());
    match err.classify() {
        serde_json::error::Category::Data
            if message.starts_with("unknown field") || message.starts_with("duplicate field") =>
        {
            message
        }
        serde_json::error::Category::Data => format!("a field holds the wrong type at {at}"),
        serde_json::error::Category::Syntax | serde_json::error::Category::Eof => {
            format!("not JSON at {at}")
        }
        serde_json::error::Category::Io => format!("unreadable at {at}"),
    }
}

/// One path segment named by an id: never empty, `.`, `..`, a separator or a control character.
fn segment<'a>(what: &str, value: &'a str) -> Result<&'a str, InstanceConfigError> {
    let mut components = Path::new(value).components();
    let one_normal =
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
    let clean = one_normal
        && value.len() <= 255
        && !value.contains(['/', '\\'])
        && !value.chars().any(char::is_control);
    if clean {
        Ok(value)
    } else {
        Err(InstanceConfigError::Segment { what: what.into() })
    }
}

/// The path with every existing ancestor's symlinks resolved, so two
/// spellings of one directory compare equal whether or not it exists yet.
fn canonical(path: &Path) -> PathBuf {
    let mut head = path.to_path_buf();
    let mut tail = Vec::new();
    while !head.exists() {
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_owned());
                head = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut real = std::fs::canonicalize(&head).unwrap_or(head);
    real.extend(tail.iter().rev());
    real
}

fn is_at_or_inside(dir: &Path, root: &Path) -> bool {
    canonical(dir).starts_with(canonical(root))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use super::*;

    /// A test instance under `/h`, built without reading the environment.
    fn instance() -> Instance {
        Instance {
            mode: Mode::Test,
            home: PathBuf::from("/h"),
            state_dir: PathBuf::from("/h/.local/state/agent-flow"),
            config_dir: PathBuf::from("/h/.config/agent-flow"),
            api_port: 1,
            prototype_port: 2,
            whois_socket: PathBuf::from("/h/w.sock"),
            serve_url: None,
            t3_address: None,
            mac_host: MAC_HOST.to_owned(),
            matt_board_repo: PathBuf::from("/h").join(MATT_BOARD_REPO_UNDER_HOME),
            test_clock: None,
            web_push: WebPush::Nowhere,
            pushover_endpoint: None,
            dev_origins: Vec::new(),
            slow_compile: None,
            answer_wait: BOARD_ANSWER_WAIT,
        }
    }

    /// The Prototype listener's served origin: `serve_url`'s scheme and host
    /// on 8447, for the box's Service (443), the Mac's node (8446) and a
    /// test's serve_url; refused, naming the field, with no serve_url.
    #[test]
    fn the_prototype_url_is_serve_urls_host_on_8447() {
        let table = [
            (
                "https://agent-flow.tailce967b.ts.net",
                "https://agent-flow.tailce967b.ts.net:8447",
            ),
            (
                "https://bernardos-macbook-pro.tailce967b.ts.net:8446",
                "https://bernardos-macbook-pro.tailce967b.ts.net:8447",
            ),
            ("http://127.0.0.1:4480", "http://127.0.0.1:8447"),
        ];
        for (serve_url, want) in table {
            let i = Instance {
                serve_url: Some(serve_url.to_owned()),
                ..instance()
            };
            assert_eq!(i.prototype_url().unwrap(), want, "{serve_url}");
        }
        let missing = instance().prototype_url().unwrap_err();
        assert!(
            matches!(&missing, InstanceConfigError::Missing { field, .. } if field == "serve_url"),
            "{missing}"
        );
    }

    /// The paths ticket 39 added: each under its folder, and each segment
    /// refused when it is not one path segment.
    #[test]
    fn the_effort_paths_ticket_39_added() {
        let i = instance();
        let state = "/h/.local/state/agent-flow";
        let table: [(Result<PathBuf, InstanceConfigError>, &str); 9] = [
            (i.orchs_dir("e-1"), "efforts/e-1/orchs"),
            (
                i.orch_status_journal("e-1", "alpha"),
                "efforts/e-1/orchs/alpha.jsonl",
            ),
            (i.rooms_dir("e-1"), "efforts/e-1/rooms"),
            (i.room_dir("e-1", "04"), "efforts/e-1/rooms/04"),
            (
                i.room_journal("e-1", "04"),
                "efforts/e-1/rooms/04/record.jsonl",
            ),
            (i.settled_fact("e-1"), "efforts/e-1/settled.json"),
            (i.former_settled_fact("e-1"), "efforts/e-1/archive.json"),
            (i.staged_items("e-1", "04"), "staged/e-1/04.json"),
            (Ok(i.staged_dir()), "staged"),
        ];
        for (got, want) in table {
            assert_eq!(got.unwrap(), Path::new(state).join(want));
        }
        let refused = [
            i.orch_status_journal("e-1", "../x"),
            i.orch_status_journal("e-1", ""),
            i.orchs_dir("a/b"),
            i.rooms_dir(".."),
            i.settled_fact("a/b"),
            i.former_settled_fact("a/b"),
            i.staged_items("e-1", "../04"),
            i.staged_items("..", "04"),
        ];
        for got in refused {
            let err = got.unwrap_err().to_string();
            assert!(err.ends_with("is not one path segment"), "{err}");
        }
    }
}
