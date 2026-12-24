// The Release: the only install and upgrade of agent-flow on a machine
// (REL-1 to REL-8, SCR-1 to SCR-5, EXE-4; ADR 0029, 0034, 0037, 0039, 0040).
//
// Usage: bun run release [--prefix <dir>] [--binary <file>] [--dry-run]
//                        [--t3-service] [--rest-ms <n>] [--check-ms <n>]
//        bun run release --rollback [--prefix <dir>] [--dry-run] [--check-ms <n>]
//        bun run release --on mac [--t3-service]
//
// Run in the agent-flow repo on the machine it installs. Before the first
// step, a live Release makes sure it has an Allowed login: a kept
// `allowed-login` holding exactly one, or the one Tailscale gives this machine
// (a tagged machine has none). Without it the daemon would refuse everyone, so
// it stops there, `release: allowed-login: <reason>`, exit 1, with nothing
// changed. A dev Release seeds none and says so. It then runs STEPS in order
// and stops at the first failure with one stderr line,
// `release: <step id>: <reason>`, exit 1:
//   build                git refuses a dirty tree (except under --prefix,
//                        where the version adds `-dirty-<hash of the changes>`);
//                        the version is the workspace version plus the short
//                        commit; `cargo build --release` with it in
//                        AGENT_FLOW_VERSION (or --binary <file>).
//   tree                 the plugin tree in ~/.local/opt/agent-flow/<version>/,
//                        from the files git carries (tracked or untracked,
//                        never ignored), never rewritten once complete; then
//                        the Allowed login (the one Tailscale gives this
//                        machine), written only when absent, before it flips
//                        `current` and `previous`: in a live Release, whenever
//                        `current` names a daemon that reads it, the file is
//                        there.
//   plugins              the plugin in Claude Code (user scope) and in Codex
//                        (`codex plugin add`, its local marketplace moved to
//                        this Release's own directory, since codex pins the
//                        one it resolves), one version in both manifests;
//                        each said installed or updated only once its plugin
//                        list reads that version back.
//   shim-and-service     the `agent-flow` shim; agent-flow.service on Linux
//                        (enabled), the LaunchAgent `agent-flow` on macOS; on
//                        macOS, T3's own background service through
//                        `t3 service install` (then `t3 service restart` on
//                        an update; never `t3 up`, --yes or a route flag),
//                        only under --t3-service and only while the T3
//                        desktop app's own server is not running (T3's
//                        runtime file: a live pid not serviceManaged, or its
//                        origin answering, refuses); set up only once
//                        `t3 status` reads it installed at the app's version
//                        with T3 Connect and the LAN off.
//   re-read-rule         one `@` line in ~/.claude/CLAUDE.md and one marked
//                        block in ~/.codex/AGENTS.md, replaced in place.
//   serve                macOS: `tailscale serve --bg` for the API and the
//                        Prototypes, to the Instance's loopback ports;
//                        Linux: checks svc:agent-flow and prints
//                        the commands when it does not serve them. A dev
//                        Release skips it, in one line.
//   config-seeds         the config and state directories (0700); the
//                        Allowed-device list (which starts with no device)
//                        and the Instance config
//                        (`serve_url`, `t3_address`: on the box its own
//                        Tailscale address, on the Mac the one in T3's
//                        runtime file), each written only when
//                        absent, a seed a kept config lacks named in a warning;
//                        a dev Release seeds `serve_url` with its daemon's
//                        loopback.
//   restart-and-measure  restarts the daemon, waits for `agent-flow check` to
//                        exit 0 and `agent-flow --version` to name the new
//                        version, waits until the daemon is calm (five 2 s
//                        readings in a row under the idle budget's CPU, for
//                        at most 60 s), then measures it once at rest against
//                        the idle budget (the memory it allocates, and CPU),
//                        calm or not, saying how long it waited, and points
//                        `verified` at it. On a failure it rolls back to
//                        `verified`: `current` there, `previous` at the
//                        failed Release, a restart and a
//                        check, then the plugin at that version, each run
//                        whatever the other did (`...; rolled back to
//                        <verified>`); with nothing ever verified, it says so.
//                        Only this step moves `verified`. On Linux a check
//                        that never passes quotes the daemon's own last
//                        journal line since the restart (`the daemon said:`).
//   pairing-link         prints `agent-flow pair`'s Pairing code link.
// A file is written only through putFile (`wrote <path>`, `unchanged <path>`);
// --dry-run writes nothing and prints `would write <path>` and
// `would run <program> <args>` instead. --prefix <dir> stands in for the home
// in every path (tests use a temp dir) and makes a dev Release that changes
// nothing outside it: its daemon is `agent-flow-dev`, a test Instance under
// the prefix on its own ports (instance.rs's test mode), run as a transient
// unit (`systemd-run --user`, never enabled, no unit file). A dev Release
// (and a dev --rollback) runs on Linux only: on macOS, which has no dev T3,
// it is refused before any step. It runs over a dev T3 of its own, the
// transient unit t3-dev.service (`t3 serve` on 127.0.0.1:3793, its HOME and
// T3CODE_HOME under the prefix, never --lan or --tailscale-serve), started
// before it and waited on until its Environment id exists and its port
// answers; the dev config's
// `t3_address` names it, and a restart or rollback stops both units. claude
// and codex get PATH, LANG, LC_* and TERM, with HOME, CLAUDE_CONFIG_DIR,
// CODEX_HOME and XDG_* under the prefix (each made 0700 before they run),
// and nothing else; tailscale serve and the live T3 are left alone
// (--t3-service is refused). A prefix that is or holds the real home is
// refused. --binary takes a
// prebuilt binary in place of the cargo build. --rest-ms and --check-ms set
// how long the daemon rests before it is measured (never under 10 s without
// --prefix) and how long check may take to pass.
// The daemon's units (the service, the dev transient unit, the plist) carry
// the releasing shell's PATH, so the daemon finds t3, claude and codex, less
// its session-only entries: each with a node_modules/.bin segment (the chain
// `bun run` prepends), each under the home's ~/.claude/plugins/cache/, and
// repeats (the first kept); the order is kept otherwise. A kept entry that is
// not absolute or not of letters, digits and ._/@+-, or a kept PATH that no
// longer finds t3 (nor, for a live Release, tailscale), is refused in one
// line before anything is written (not under --on mac, whose Release takes
// the Mac's own PATH).
// --rollback flips `current` and `previous` back, restarts and checks, and
// puts the plugin at the version it rolls back to.
// --on mac runs the Mac's Release over ssh, its output streamed: the Mac's
// clone checks out this tree's commit, detached, and runs `bun run release`
// in it (`cd`, never `bun --cwd`); it refuses a dirty tree or an unpushed
// commit, and once the Mac's Release exits 0 it fails unless the Mac's
// last-release line (releasePaths' `lastRelease`, the last write of a
// Release that passed) is new since the run and names this commit's version.
//
// Reads the repo under the working directory (Cargo.toml, skills/,
// references/, harness/, vendor/mattpocock-skills/, LICENSE, NOTICE) and the
// templates in scripts/release/. Runs git, cargo, uname, id, claude, codex, systemctl,
// systemd-run, launchctl, tailscale, t3, defaults, curl, ps, footprint, ssh
// and agent-flow, each through scripts/lib/exec.ts, and the Mac only through
// its `remote`.

import { createHash } from "node:crypto";
import {
  chmodSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readlinkSync,
  realpathSync,
  renameSync,
  rmSync,
  type Stats,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { isIPv4 } from "node:net";
import { dirname, join, relative, resolve } from "node:path";
import { type Call, type Outcome, remote, run } from "./lib/exec.ts";
import { firstLine, type Io, runMain } from "./lib/io.ts";

// --- Constants -------------------------------------------------------------

/** The seven Role skills the tree carries (ADR 0037). */
export const ROLES: readonly string[] = [
  "init",
  "build",
  "orch",
  "room",
  "lane",
  "review",
  "status",
];
/** The Harness files of Phase 1 (ADR 0027, 0029). */
export const HARNESS_FILES: readonly string[] = ["claude-t3.md", "codex-t3.md"];
/** The plugin, its marketplace, and its id in both harnesses. */
const PLUGIN = "agent-flow";
const MARKETPLACE = "agent-flow";
const PLUGIN_ID = `${PLUGIN}@${MARKETPLACE}`;
/**
 * The service's name: the unit `<name>.service` and the LaunchAgent's label
 * (ADR 0034). A --prefix Release is a dev one, under its own name, so it never
 * restarts or rewrites the live service.
 */
const SERVICE_NAME = "agent-flow";
const DEV_SERVICE_NAME = "agent-flow-dev";
/** A live Instance's loopback ports: LIVE_API_PORT and LIVE_PROTOTYPE_PORT in crates/store/src/instance.rs. */
export const API_PORT = 4480;
export const PROTOTYPE_PORT = 4481;
/** The Mac's ssh host when the Instance config names none: MAC_HOST in crates/store/src/instance.rs (EXE-4). */
export const MAC_HOST = "mac";
/** The service's memory cap (spec, Named defaults: Service memory cap). */
const MEMORY_MAX = "64M";
/**
 * The box's idle budget (Linux): 20 MB of `RssAnon`, the memory the daemon allocates
 * without the binary's file-backed pages (RS-9, REL-6; ADR 0034's amendments of
 * 2026-12-18 and 2026-12-21). `MemoryMax` bounds the whole resident set.
 */
export const IDLE_BUDGET_KB_BOX = 20 * 1024;
/**
 * The Mac's idle budget (macOS): 40 MB of physical footprint, which counts memory
 * Linux's `RssAnon` leaves out (REL-6; ADR 0034's amendment of 2026-12-21).
 */
export const IDLE_BUDGET_KB_MAC = 40 * 1024;
/** The same row's CPU: under 1 % over the rest window (10 s by default). */
export const IDLE_CPU_PERCENT = 1;
/** Linux's USER_HZ, the unit of /proc/<pid>/stat's utime and stime, fixed by the kernel ABI. */
const LINUX_CLOCK_TICKS = 100;
/** The file a complete Release directory ends with; it is written last. */
const MARKER = "release.json";
/** svc:agent-flow, the box's Tailscale Service (ADR 0029, 0034). */
const SERVICE = "svc:agent-flow";
/** The Tailscale serve ports: the API and the Prototypes (ADR 0034). */
const API_SERVE_PORT = 8446;
const PROTOTYPE_SERVE_PORT = 8447;
/** The Service's HTTPS port on the box. */
const SERVICE_API_PORT = 443;
/**
 * The seeds of the Instance config per machine: the Release's constants
 * until an install config replaces them (ADR 0005, 0034; ADR 0039
 * Consequences).
 */
const SERVE_URLS: Record<Machine, string> = {
  box: "https://agent-flow.tailce967b.ts.net",
  mac: "https://bernardos-macbook-pro.tailce967b.ts.net:8446",
};
/** The port of the box's T3, on the machine's own Tailscale address; the Mac's T3 is read from T3's runtime file. */
const BOX_T3_PORT = 3773;
/** The T3 desktop app on the Mac, and where its own server answers (ADR 0034). */
const T3_APP_INFO = "/Applications/T3 Code (Beta).app/Contents/Info";
/** The Mac's clone of agent-flow, relative to the remote home (REL-7). */
const MAC_CLONE = "Projects/personal/agent-flow";
/** The Mac's last-release line, relative to the remote home (ssh starts there), from releasePaths (REL-3). */
const MAC_LAST_RELEASE = relative("/", releasePaths("/").lastRelease);
/** What opens a seeded `allowed-login`, over the login. */
const ALLOWED_LOGIN_HEAD = `# agent-flow Allowed login (ADR 0005): the one Tailscale login the gate lets
# through, alone on a line. Seeded by \`bun run release\` with this machine's own
# login and edited by hand from here on; the Release never rewrites this file.
`;
/** The re-read rule's markers in ~/.codex/AGENTS.md (ADR 0037). */
export const BLOCK_BEGIN =
  "<!-- agent-flow:re-read begin (written by bun run release; edit nothing between the markers) -->";
export const BLOCK_END = "<!-- agent-flow:re-read end -->";

/** Every outside program but the ones below answers within this. */
const CALL_TIMEOUT_MS = 60_000;
/** A plugin call, a list included: the Mac's first `codex plugin list --json` after a marketplace add took ~91 s. */
const PLUGIN_TIMEOUT_MS = 5 * 60_000;
/** `cargo build --release` from cold. */
const BUILD_TIMEOUT_MS = 60 * 60_000;
/** `t3 service install` or `t3 service restart`, which may restart T3. */
const T3_SERVICE_TIMEOUT_MS = 5 * 60_000;
/** One HTTP probe of a T3 server (the desktop app's, or the dev T3). */
const T3_PROBE_TIMEOUT_MS = 5_000;
/** The whole Release on the Mac, its build included. */
const REMOTE_RELEASE_TIMEOUT_MS = 90 * 60_000;
/** One `agent-flow check`. */
const CHECK_CALL_TIMEOUT_MS = 15_000;
/** How often `agent-flow check` is tried while the daemon starts. */
const CHECK_INTERVAL_MS = 1_000;
/** How long `agent-flow check` may take to pass after a restart. */
const DEFAULT_CHECK_MS = 60_000;
/** How long the daemon rests before it is measured (the budget test's 10 s). */
const DEFAULT_REST_MS = 10_000;
/**
 * The wait for a calm daemon before its one measure: an open Board page
 * reconnects after a restart and reads everything, a burst the measure must
 * not catch (REL-6). Calm is CALM_READINGS readings of its CPU in a row, each
 * under IDLE_CPU_PERCENT. A reading is 2 s, since CPU time moves in ticks of
 * 10 ms: over 1 s a single tick is already 1 %. Five make 10 s: a page that
 * lost the daemon tries again about 1, 3, 7 and 15 s after (events.ts and
 * client.ts in web/src/api/), so one back within 15 s hears from it within 8 s,
 * inside the run.
 */
export const CALM_READING_MS = 2_000;
export const CALM_READINGS = 5;
/** The wait's limit: six times the longest start-up burst seen (10 s). Past it, the measure runs all the same. */
export const CALM_LIMIT_MS = 60_000;

/** A home, a prefix or a daemon PATH entry is written unquoted into the shim, the unit and the plist. */
const SAFE_PATH = /^\/[A-Za-z0-9._/@+-]*$/;
/** The one line refusing a dev Release on the Mac, run there or sent there by --on mac. */
const DEV_ON_MAC = "release: a dev Release runs on the box only: the Mac has no dev T3";
const SAFE_VERSION = /^[0-9A-Za-z.+-]+$/;
/** An ssh host name, never an option (EXE-4). */
const SSH_HOST = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
const USAGE =
  "release: usage: bun run release [--prefix <dir>] [--binary <file>] [--dry-run] [--t3-service] [--rest-ms <n>] [--check-ms <n>] | --rollback [--prefix <dir>] [--dry-run] [--check-ms <n>] | --on mac [--t3-service]";

// --- Paths (REL-3) -----------------------------------------------------------

export interface ReleasePaths {
  home: string;
  /** ~/.local/opt/agent-flow: every Release directory, `current` and `previous`. */
  opt: string;
  /** The service's name: `agent-flow`, or `agent-flow-dev` under --prefix. */
  service: string;
  current: string;
  previous: string;
  /** The last Release whose check and measurement passed (REL-6). */
  verified: string;
  /** `released <version> at <ISO time>`, the last write of a Release that passed; --on mac reads it. */
  lastRelease: string;
  /** The binary the shim, the service, check and pair run: the current Release's. */
  currentBinary: string;
  /** The Re-read rule's text in the current Release, which the `@` line imports. */
  reReadRule: string;
  shim: string;
  unit: string;
  launchAgent: string;
  configDir: string;
  stateDir: string;
  configFile: string;
  allowedDevices: string;
  /** The one login the gate lets through: `allowed_login` in crates/store/src/instance.rs. */
  allowedLogin: string;
  claudeInstructions: string;
  codexInstructions: string;
  /**
   * T3's runtime file, where the Mac's T3 names its host and port: under the
   * real home even for a dev Release, which only reads it.
   */
  t3Runtime: string;
  /**
   * The harness homes a dev Release sets under its prefix (CLAUDE_CONFIG_DIR,
   * CODEX_HOME, XDG_*), each made 0700 before claude or codex runs.
   */
  homes: Readonly<Record<string, string>>;
  /**
   * Claude's plugin caches under the Release's homes (the home and the real
   * one): a PATH entry under one is session-only, never the daemon's.
   */
  pluginCaches: readonly string[];
  /** The dev T3's base directory (its T3CODE_HOME), under the prefix. */
  t3Home: string;
  /** Where the dev T3 writes its Environment id, which the dev daemon reads. */
  t3EnvironmentId: string;
  /** The Release directory of one version. */
  release(version: string): string;
}

/**
 * Every path the Release touches, under `home` (the passwd home, or --prefix);
 * `dev` names the service `agent-flow-dev`. `realHome` is where T3's runtime
 * file is read.
 */
export function releasePaths(home: string, dev = false, realHome = home): ReleasePaths {
  const opt = join(home, ".local/opt/agent-flow");
  const configDir = join(home, ".config/agent-flow");
  const stateDir = join(home, ".local/state/agent-flow");
  const t3Home = join(home, ".t3");
  const service = dev ? DEV_SERVICE_NAME : SERVICE_NAME;
  return {
    home,
    service,
    opt,
    current: join(opt, "current"),
    previous: join(opt, "previous"),
    verified: join(opt, "verified"),
    currentBinary: join(opt, "current/bin/agent-flow"),
    reReadRule: join(opt, "current/plugin/re-read.md"),
    shim: join(home, ".local/bin/agent-flow"),
    unit: join(home, ".config/systemd/user", `${service}.service`),
    launchAgent: join(home, "Library/LaunchAgents", `${service}.plist`),
    configDir,
    stateDir,
    lastRelease: join(stateDir, "last-release"),
    configFile: join(configDir, "config.json"),
    allowedDevices: join(configDir, "allowed-devices"),
    allowedLogin: join(configDir, "allowed-login"),
    claudeInstructions: join(home, ".claude/CLAUDE.md"),
    codexInstructions: join(home, ".codex/AGENTS.md"),
    t3Runtime: join(realHome, ".t3/userdata/server-runtime.json"),
    homes: {
      CLAUDE_CONFIG_DIR: join(home, ".claude"),
      CODEX_HOME: join(home, ".codex"),
      XDG_CONFIG_HOME: join(home, ".config"),
      XDG_DATA_HOME: join(home, ".local/share"),
      XDG_STATE_HOME: join(home, ".local/state"),
      XDG_CACHE_HOME: join(home, ".cache"),
    },
    pluginCaches: [...new Set([home, realHome].map((h) => join(h, ".claude/plugins/cache")))],
    t3Home,
    t3EnvironmentId: join(t3Home, "userdata/environment-id"),
    release: (version) => join(opt, version),
  };
}

// --- Files (REL-2) -------------------------------------------------------------

/** Writes `bytes` at `path` with `mode`, atomically and only when they differ; true when it (would have) changed. */
export type PutFile = (path: string, mode: number, bytes: string | Uint8Array) => boolean;

/**
 * The one writer of files (REL-2). A symlink at `path` is written through, so
 * a linked CLAUDE.md stays a link. Under --dry-run it writes nothing.
 */
export function filePutter(io: Io, dryRun: boolean): PutFile {
  return (path, mode, bytes) => {
    const data = typeof bytes === "string" ? new TextEncoder().encode(bytes) : bytes;
    const target = existsSync(path) ? realpathSync(path) : path;
    if (existsSync(target)) {
      const stat = statSync(target);
      if (
        stat.isFile() &&
        (stat.mode & 0o777) === mode &&
        Buffer.compare(readFileSync(target), data) === 0
      ) {
        io.out(`unchanged ${path}`);
        return false;
      }
    }
    if (dryRun) {
      io.out(`would write ${path}`);
      return true;
    }
    mkdirSync(dirname(target), { recursive: true });
    const temp = `${target}.release-${process.pid}`;
    writeFileSync(temp, data, { mode });
    chmodSync(temp, mode);
    renameSync(temp, target);
    io.out(`wrote ${path}`);
    return true;
  };
}

// --- The run's context -----------------------------------------------------------

export type Machine = "box" | "mac";

interface Options {
  prefix?: string;
  binary?: string;
  dryRun: boolean;
  rollback: boolean;
  on?: string;
  t3Service: boolean;
  restMs: number;
  checkMs: number;
}

/** What the wait for a calm daemon and its measure pace themselves by; a test passes its own. */
export interface Clock {
  /** Milliseconds, only ever compared with an earlier `now`. */
  now(): number;
  sleep(ms: number): Promise<void>;
}

const REAL_CLOCK: Clock = { now: () => performance.now(), sleep: (ms) => Bun.sleep(ms) };

interface Ctx {
  io: Io;
  clock: Clock;
  repo: string;
  paths: ReleasePaths;
  options: Options;
  putFile: PutFile;
  /** Each program's environment (see `environments`). */
  envs: Environments;
  /** The daemon's PATH: the releasing shell's less `daemonSearchPath`'s drops, checked by `searchPathRefusal`. */
  searchPath: string;
  /** When the daemon was last (re)started: its journal is read from then. */
  restartedAt?: number;
  /** The login to seed `allowed-login` with; none when the file is there, or under --prefix. */
  login?: string;
  machine?: Machine;
  version?: string;
  /** The binary the tree takes: --binary, or cargo's. */
  binary?: string;
}

type Env = Readonly<Record<string, string | undefined>>;

interface Environments {
  /** The Release's own: git, cargo, uname, id, ps, footprint, curl, defaults, ssh and the service managers. */
  own: Env;
  /** What installs or sets up something under the home: claude, codex, t3, tailscale. */
  install: Env;
  /** agent-flow's, which builds its Instance from it: `check`, `pair`, `--version`, the daemon. */
  agent: Env;
}

/** The harness CLIs: a failure of theirs quotes its `Error:` line, not a WARNING above it. */
const HARNESSES: ReadonlySet<string> = new Set(["claude", "codex"]); // a subset of INSTALLERS
/** The programs whose writes land under the home (REL-5). */
const INSTALLERS: ReadonlySet<string> = new Set(["claude", "codex", "t3", "tailscale"]);
/** A dev daemon's loopback ports: a test Instance's, clear of the live ones. */
export const DEV_API_PORT = 4490;
export const DEV_PROTOTYPE_PORT = 4491;
/** The dev T3's loopback port, clear of the live T3's 3773. */
export const DEV_T3_PORT = 3793;
/** The dev T3's transient unit, started before the dev daemon, which needs its Environment id. */
export const DEV_T3_UNIT = "t3-dev.service";
/** The dev config's T3 address: the dev T3, never the live one. */
const DEV_T3_ADDRESS = `ws://127.0.0.1:${DEV_T3_PORT}/ws`;
/** How often the Release looks for the dev T3's Environment id. */
const ENVIRONMENT_ID_INTERVAL_MS = 250;
/** How many of the daemon's last journal lines are read for its own words. */
const JOURNAL_LINES = 20;
/** A quoted line of the daemon's is cut at this many characters (as exec.ts cuts stderr). */
const QUOTED_LINE_LIMIT = 200;
/** A journal line that names a failure: the one quoted before the daemon's last line. */
const FAILURE_LINE =
  /\b(?:error|failed|fatal|panic(?:ked)?|refused|is missing|cannot|could not)\b/i;

/** What a dev Release passes on from its own environment to claude, codex and agent-flow. */
const PASSED_ON = /^(?:PATH|LANG|LC_[A-Z_]+|TERM)$/;

/**
 * The environments a Release runs programs in. Live, each is io.env. Under
 * --prefix nothing may reach outside the prefix: an installer gets only
 * PASSED_ON from io.env, with HOME, CLAUDE_CONFIG_DIR, CODEX_HOME and the XDG
 * base directories set under the prefix, and agent-flow the same plus a test
 * Instance there (AGENT_FLOW_MODE=test, its own ports), so its daemon and
 * `check` never meet the live ones. The service managers keep the real
 * environment: they must reach the real user session.
 */
export function environments(env: Env, paths: ReleasePaths, dev: boolean): Environments {
  if (!dev) return { own: env, install: env, agent: env };
  const home = paths.home;
  const install: Record<string, string | undefined> = {};
  for (const [key, value] of Object.entries(env)) {
    if (PASSED_ON.test(key)) install[key] = value;
  }
  Object.assign(install, { HOME: home, ...paths.homes });
  return { own: env, install, agent: { ...install, ...devInstance(home) } };
}

/** The Instance's variable names: `var` in crates/store/src/instance.rs. */
export const MODE_VAR = "AGENT_FLOW_MODE";
export const TEST_API_PORT_VAR = "AGENT_FLOW_TEST_API_PORT";
export const TEST_PROTOTYPE_PORT_VAR = "AGENT_FLOW_TEST_PROTOTYPE_PORT";
/** The mode that makes an Instance a test one (`Mode::Test`). */
export const TEST_MODE = "test";

/** The variables that make agent-flow a test Instance under `home` (crates/store/src/instance.rs). */
function devInstance(home: string): Record<string, string> {
  return {
    HOME: home,
    [MODE_VAR]: TEST_MODE,
    [TEST_API_PORT_VAR]: String(DEV_API_PORT),
    [TEST_PROTOTYPE_PORT_VAR]: String(DEV_PROTOTYPE_PORT),
  };
}

/** The environment `program` runs in. */
function envFor(ctx: Ctx, program: string): Env {
  if (INSTALLERS.has(program)) return ctx.envs.install;
  if (program.startsWith(`${ctx.paths.opt}/`)) return ctx.envs.agent;
  return ctx.envs.own;
}

/** A refusal or failure: its message is the line after `release: <step id>: `. */
class Refusal extends Error {}

export interface Step {
  id: string;
  run(ctx: Ctx): Promise<void>;
}

/** The Release, in the spec's order (REL-1). A new step is added here and nowhere else. */
export const STEPS: readonly Step[] = [
  { id: "build", run: buildStep },
  { id: "tree", run: treeStep },
  { id: "plugins", run: (ctx) => installPlugins(ctx, need<string>(ctx, "version")) },
  { id: "shim-and-service", run: shimAndServiceStep },
  { id: "re-read-rule", run: reReadRuleStep },
  { id: "serve", run: serveStep },
  { id: "config-seeds", run: configSeedsStep },
  { id: "restart-and-measure", run: restartAndMeasureStep },
  { id: "pairing-link", run: pairingLinkStep },
];

/**
 * `path` normalised, with its longest existing part's symlinks resolved, so
 * `<home>/.` or a link to the home compares as the home (REL-3).
 */
function resolvedPath(path: string): string {
  const missing: string[] = [];
  let at = resolve(path);
  while (!existsSync(at) && dirname(at) !== at) {
    missing.unshift(at.slice(dirname(at).length).replace(/^\//, ""));
    at = dirname(at);
  }
  return join(realpathSync(at), ...missing);
}

export async function main(argv: string[], io: Io): Promise<number> {
  return await runRelease(argv, io, REAL_CLOCK);
}

/** The whole Release, its measurement paced by `clock`. */
export async function runRelease(argv: string[], io: Io, clock: Clock): Promise<number> {
  if (argv.includes("--on") && argv.includes("--prefix")) {
    io.err(DEV_ON_MAC);
    return 2;
  }
  const options = parseOptions(argv);
  if (options === null) {
    io.err(USAGE);
    return 2;
  }
  if (options.prefix !== undefined && options.t3Service) {
    io.err(
      "release: --t3-service is refused under --prefix: a dev Release never sets up T3's service",
    );
    return 2;
  }
  const home = options.prefix ?? io.env.HOME;
  if (home === undefined || home === "") {
    io.err("release: HOME is not set; pass --prefix <dir>");
    return 1;
  }
  if (!SAFE_PATH.test(home)) {
    const what = options.prefix === undefined ? "HOME" : "--prefix";
    io.err(`release: ${what} must be an absolute path of letters, digits and ._/@+- (got ${home})`);
    return options.prefix === undefined ? 1 : 2;
  }
  const realHome = io.env.HOME?.replace(/(.)\/+$/, "$1");
  const prefix = home.replace(/(.)\/+$/, "$1");
  if (options.prefix !== undefined && realHome !== undefined && realHome !== "") {
    const [real, under] = [resolvedPath(realHome), resolvedPath(prefix)];
    if (real === under || real.startsWith(under === "/" ? "/" : `${under}/`)) {
      io.err(
        `release: --prefix ${prefix} is or holds the real home ${realHome}; pick a directory outside it`,
      );
      return 2;
    }
  }
  if (options.prefix === undefined && options.restMs < DEFAULT_REST_MS) {
    io.err(
      `release: --rest-ms below ${DEFAULT_REST_MS} is refused without --prefix: the idle budget is measured over ${DEFAULT_REST_MS / 1000} s`,
    );
    return 2;
  }
  const paths = releasePaths(
    prefix,
    options.prefix !== undefined,
    options.prefix === undefined ? prefix : realHome || prefix,
  );
  // --on mac never writes this machine's units: the Mac's Release takes the Mac's PATH.
  const releasingPath = io.env.PATH ?? "";
  const searchPath = daemonSearchPath(releasingPath, paths.pluginCaches);
  if (options.on === undefined) {
    const needed = options.prefix === undefined ? ["t3", "tailscale"] : ["t3"];
    const refused =
      releasingPath === ""
        ? "PATH is not set; the daemon's unit carries PATH, so set it and re-run"
        : searchPathRefusal(searchPath, needed);
    if (refused !== null) {
      io.err(`release: ${refused}`);
      return 1;
    }
  }
  const ctx: Ctx = {
    io,
    clock,
    repo: io.cwd,
    paths,
    options,
    putFile: filePutter(io, options.dryRun),
    envs: environments(io.env, paths, options.prefix !== undefined),
    searchPath,
  };

  if (options.prefix !== undefined) {
    // Only the box runs a dev T3, which a dev daemon needs: refuse before any step.
    let machine: Machine;
    try {
      machine = await machineOf(ctx);
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      io.err(`release: ${firstLine(error.message)}`);
      return 1;
    }
    if (machine === "mac") {
      io.err(DEV_ON_MAC);
      return 1;
    }
  }
  if (options.on !== undefined) return await guarded(io, "on-mac", () => onMac(ctx));
  if (options.rollback) return await guarded(io, "rollback", () => rollback(ctx));
  // Before any step: without the login the new daemon would refuse everyone,
  // so a machine that gives none stops with nothing changed.
  const login = await guarded(io, "allowed-login", async () => {
    ctx.login = await loginToSeed(ctx);
  });
  if (login !== 0) return login;
  for (const step of STEPS) {
    const code = await guarded(io, step.id, () => step.run(ctx));
    if (code !== 0) return code;
  }
  if (options.dryRun) {
    io.out("dry run: nothing was changed");
    return 0;
  }
  // The last write, so --on mac can tell a run that passed from one that did nothing.
  const written = await guarded(io, "last-release", async () => {
    const path = ctx.paths.lastRelease;
    try {
      ctx.putFile(path, 0o644, `released ${ctx.version} at ${new Date().toISOString()}\n`);
    } catch (error) {
      throw new Refusal(`cannot write ${path} (${errorCode(error)}); move it away and re-run`);
    }
  });
  if (written !== 0) return written;
  io.out(`released ${ctx.version}`);
  return 0;
}

async function guarded(io: Io, id: string, body: () => Promise<void>): Promise<number> {
  try {
    await body();
    return 0;
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    io.err(`release: ${id}: ${firstLine(error.message)}`);
    return 1;
  }
}

function parseOptions(argv: string[]): Options | null {
  const options: Options = {
    dryRun: false,
    rollback: false,
    t3Service: false,
    restMs: DEFAULT_REST_MS,
    checkMs: DEFAULT_CHECK_MS,
  };
  const given = new Set<string>();
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i] as string;
    if (given.has(arg)) return null;
    given.add(arg);
    const value = (): string | null => {
      const next = argv[i + 1];
      if (next === undefined || next.startsWith("--")) return null;
      i++;
      return next;
    };
    switch (arg) {
      case "--dry-run":
        options.dryRun = true;
        break;
      case "--rollback":
        options.rollback = true;
        break;
      case "--t3-service":
        options.t3Service = true;
        break;
      case "--prefix":
      case "--binary":
      case "--on": {
        const v = value();
        if (v === null) return null;
        if (arg === "--prefix") options.prefix = v;
        else if (arg === "--binary") options.binary = v;
        else options.on = v;
        break;
      }
      case "--rest-ms":
      case "--check-ms": {
        const v = value();
        if (v === null || !/^\d+$/.test(v)) return null;
        if (arg === "--rest-ms") options.restMs = Number(v);
        else options.checkMs = Number(v);
        break;
      }
      default:
        return null;
    }
  }
  if (options.on !== undefined) {
    const others = [...given].filter((a) => a !== "--on" && a !== "--t3-service");
    if (options.on !== "mac" || others.length > 0) return null;
  }
  if (options.rollback && (given.has("--binary") || given.has("--t3-service"))) return null;
  if (options.rollback && given.has("--rest-ms")) return null;
  return options;
}

// --- Programs ------------------------------------------------------------------

/** Runs a program that only reads; its stdout, or a refusal with its line. */
async function read(
  ctx: Ctx,
  program: string,
  args: readonly string[],
  timeoutMs = CALL_TIMEOUT_MS,
): Promise<string> {
  const outcome = await run(callFor(ctx, program, args, timeoutMs));
  if (!outcome.ok) throw new Refusal(outcome.line);
  return outcome.stdout;
}

/** Runs a program that changes something; under --dry-run only says it would. */
async function change(
  ctx: Ctx,
  program: string,
  args: readonly string[],
  timeoutMs = CALL_TIMEOUT_MS,
): Promise<string> {
  if (ctx.options.dryRun) {
    ctx.io.out(`would run ${[program, ...args].join(" ")}`);
    return "";
  }
  return await read(ctx, program, args, timeoutMs);
}

/** Runs a program whose failure is an answer, not a refusal. */
async function attempt(
  ctx: Ctx,
  program: string,
  args: readonly string[],
  timeoutMs = CALL_TIMEOUT_MS,
): Promise<Outcome> {
  return await run(callFor(ctx, program, args, timeoutMs));
}

/** How the Release runs `program`: its environment, the repo, and for a harness its error line. */
function callFor(ctx: Ctx, program: string, args: readonly string[], timeoutMs: number): Call {
  const call: Call = { program, args, timeoutMs, env: envFor(ctx, program), cwd: ctx.repo };
  if (HARNESSES.has(program)) call.quote = "error-line";
  return call;
}

function parseJson(text: string, what: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    throw new Refusal(`${what}: unreadable output (not JSON)`);
  }
}

function field(value: unknown, key: string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)[key]
    : undefined;
}

function need<T>(ctx: Ctx, key: "machine" | "version" | "binary"): T {
  const value = ctx[key];
  if (value === undefined) throw new Error(`${key} read before the build step`);
  return value as T;
}

async function machineOf(ctx: Ctx): Promise<Machine> {
  if (ctx.machine) return ctx.machine;
  const system = (await read(ctx, "uname", ["-s"])).trim();
  if (system === "Linux") ctx.machine = "box";
  else if (system === "Darwin") ctx.machine = "mac";
  else throw new Refusal(`unsupported system ${system} (Linux and macOS only)`);
  return ctx.machine;
}

/** `systemctl` asked for the daemon unit's main pid (0 when it is not running). */
function mainPidArgs(ctx: Ctx): string[] {
  return ["--user", "show", "-p", "MainPID", "--value", unitName(ctx)];
}

function unitName(ctx: Ctx): string {
  return `${ctx.paths.service}.service`;
}

async function guiDomain(ctx: Ctx): Promise<string> {
  const uid = (await read(ctx, "id", ["-u"])).trim();
  if (!/^\d+$/.test(uid)) throw new Refusal("id: unreadable output (not a uid)");
  return `gui/${uid}`;
}

// --- build -----------------------------------------------------------------------

async function buildStep(ctx: Ctx): Promise<void> {
  await machineOf(ctx);
  const porcelain = await read(ctx, "git", ["status", "--porcelain"]);
  const dirty = porcelain.trim() !== "";
  if (dirty && ctx.options.prefix === undefined) {
    throw new Refusal(
      "the working tree has uncommitted changes; commit them (only --prefix takes a dirty tree)",
    );
  }
  // A dirty tree's version names its changes, so a changed tree is a new version.
  const changes = dirty ? `-dirty-${await changesHash(ctx, porcelain)}` : "";
  ctx.version = `${await commitVersion(ctx)}${changes}`;
  if (!SAFE_VERSION.test(ctx.version)) throw new Refusal(`unusable version ${ctx.version}`);

  const built = join(ctx.repo, "target/release/agent-flow");
  if (ctx.options.binary !== undefined) {
    ctx.binary = resolve(ctx.repo, ctx.options.binary);
  } else if (ctx.options.dryRun) {
    ctx.io.out("would run cargo build --release --locked --bin agent-flow");
    ctx.binary = built;
  } else {
    const outcome = await run({
      program: "cargo",
      args: ["build", "--release", "--locked", "--bin", "agent-flow"],
      timeoutMs: BUILD_TIMEOUT_MS,
      env: { ...ctx.envs.own, AGENT_FLOW_VERSION: ctx.version },
      cwd: ctx.repo,
      inherit: true,
    });
    if (!outcome.ok) throw new Refusal(outcome.line);
    ctx.binary = built;
  }
  if (!existsSync(ctx.binary) || !statSync(ctx.binary).isFile()) {
    throw new Refusal(
      ctx.options.dryRun && ctx.options.binary === undefined
        ? "--dry-run builds nothing: pass --binary <file>, or run cargo build --release first"
        : `no binary at ${ctx.binary}`,
    );
  }
  ctx.io.out(`version ${ctx.version}`);
}

/**
 * The first 8 hex of a hash over every change in the working tree: the
 * status, then each changed tracked file and each untracked one (never an
 * ignored one) by name, mode and bytes, read from disk so no diff on stdout
 * caps its size.
 */
async function changesHash(ctx: Ctx, porcelain: string): Promise<string> {
  const hash = createHash("sha256").update(porcelain);
  const changed = await read(ctx, "git", ["diff", "HEAD", "--name-only", "--no-renames", "-z"]);
  const untracked = await read(ctx, "git", ["ls-files", "--others", "--exclude-standard", "-z"]);
  for (const rel of [...new Set([...nulSeparated(changed), ...nulSeparated(untracked)])].sort()) {
    const path = join(ctx.repo, rel);
    hash.update(`\0${rel}\0`);
    let stat: ReturnType<typeof lstatSync>;
    try {
      stat = lstatSync(path);
    } catch {
      hash.update("absent");
      continue;
    }
    if (stat.isSymbolicLink()) hash.update(`link ${readlinkSync(path)}`);
    else if (stat.isFile()) hash.update(`file ${stat.mode & 0o777}\0`).update(readFileSync(path));
    else hash.update("other");
  }
  return hash.digest("hex").slice(0, 8);
}

/** The names in git's `-z` output. */
function nulSeparated(text: string): string[] {
  return text.split("\0").filter((name) => name !== "");
}

/** `version` under `[workspace.package]` in Cargo.toml. */
/** The version of HEAD's clean tree: the workspace version and HEAD's 12-character short hash. */
async function commitVersion(ctx: Ctx): Promise<string> {
  const commit = (await read(ctx, "git", ["rev-parse", "--short=12", "HEAD"])).trim();
  return `${workspaceVersion(ctx.repo)}-${commit}`;
}

function workspaceVersion(repo: string): string {
  const path = join(repo, "Cargo.toml");
  if (!existsSync(path)) throw new Refusal("no Cargo.toml in the working directory");
  let section = "";
  for (const line of readFileSync(path, "utf8").split("\n")) {
    const header = /^\s*\[([^\]]+)\]\s*$/.exec(line);
    if (header) {
      section = header[1] as string;
      continue;
    }
    const version = /^\s*version\s*=\s*"([^"]+)"\s*$/.exec(line);
    if (section === "workspace.package" && version) return version[1] as string;
  }
  throw new Refusal("Cargo.toml has no version under [workspace.package]");
}

// --- tree ------------------------------------------------------------------------

interface TreeFile {
  /** Path under the Release directory. */
  rel: string;
  mode: number;
  bytes: () => string | Uint8Array;
}

async function treeStep(ctx: Ctx): Promise<void> {
  const version = need<string>(ctx, "version");
  const dir = ctx.paths.release(version);
  const files = await treeFiles(ctx, version);

  if (existsSync(join(dir, MARKER))) {
    // A Release directory is never rewritten: it may be the one running now.
    const missing = files.find((file) => !existsSync(join(dir, file.rel)));
    if (missing !== undefined) {
      throw new Refusal(`${dir} is incomplete (no ${missing.rel}); move it away and re-run`);
    }
    ctx.io.out(`unchanged ${dir} (released before; a Release directory is never rewritten)`);
  } else {
    // A Release directory is never rewritten, so a wrong binary is refused before it lands there.
    if (!ctx.options.dryRun) {
      makeDevHomes(ctx);
      await candidateSays(ctx, version);
    }
    for (const file of files) ctx.putFile(join(dir, file.rel), file.mode, file.bytes());
    const marker = { version, files: files.map((file) => file.rel) };
    ctx.putFile(join(dir, MARKER), 0o644, `${JSON.stringify(marker, null, 2)}\n`);
  }
  // From the flip on, any restart runs the new gate: its login is there first.
  seedLogin(ctx);
  flip(ctx, version);
}

/**
 * Writes `allowed-login` when it is absent, with the login `loginToSeed` found
 * before the first step; one already there is kept, and refused when it does
 * not hold exactly one login. A later step that fails then never leaves `current` at
 * a daemon that refuses everyone.
 */
function seedLogin(ctx: Ctx): void {
  const { allowedLogin, configDir } = ctx.paths;
  // First, since a directory this user cannot enter hides a login already there.
  if (ctx.options.prefix === undefined) makeDir(ctx, configDir);
  if (lstatOr(allowedLogin) !== null) {
    // Read again: the directory's mode may have hidden it, or the build given it time to change.
    if (ctx.options.prefix === undefined) refuseLoginFault(allowedLogin);
    ctx.io.out(`kept ${allowedLogin} (edited by hand from here on)`);
  } else if (ctx.options.prefix !== undefined) {
    ctx.io.out(
      `skipped ${allowedLogin} under --prefix: write the one login the dev daemon lets through there by hand`,
    );
  } else if (ctx.login !== undefined) {
    ctx.putFile(allowedLogin, 0o644, `${ALLOWED_LOGIN_HEAD}${ctx.login}\n`);
  } else {
    throw new Refusal(`${allowedLogin} was removed while the Release ran; re-run`);
  }
}

/** Refuses unless the candidate binary's `--version` names `version`. */
async function candidateSays(ctx: Ctx, version: string): Promise<void> {
  const binary = need<string>(ctx, "binary");
  // agent-flow's own environment: under --prefix nothing reaches outside the prefix.
  const call = callFor(ctx, binary, ["--version"], CALL_TIMEOUT_MS);
  const shown = await run({ ...call, env: ctx.envs.agent });
  if (!shown.ok) throw new Refusal(shown.line);
  const said = firstLine(shown.stdout);
  if (said !== `agent-flow ${version}`) {
    throw new Refusal(
      `the binary's --version says ${JSON.stringify(said)}, not agent-flow ${version}; pass the binary built at this commit`,
    );
  }
}

/** The roots the plugin tree copies from the repo. */
const TREE_ROOTS: readonly string[] = [
  "skills",
  "references",
  "harness",
  "vendor/mattpocock-skills",
  "LICENSE",
  "NOTICE",
];

/**
 * Every file of the plugin tree, from the repo, the templates and the binary.
 * From the repo it takes only what git carries (tracked or untracked, never
 * ignored), so the tree holds exactly what the version names (REL-4).
 */
async function treeFiles(ctx: Ctx, version: string): Promise<TreeFile[]> {
  const repo = ctx.repo;
  const listed = await carried(ctx, TREE_ROOTS);
  const files: TreeFile[] = [];
  const copy = (source: string, rel: string) => {
    const mode = statSync(source).mode & 0o111 ? 0o755 : 0o644;
    files.push({ rel, mode, bytes: () => readFileSync(source) });
  };
  const copyTree = (sourceRel: string, relDir: string) => {
    for (const rel of listed) {
      if (rel.startsWith(`${sourceRel}/`)) {
        copy(join(repo, rel), join(relDir, rel.slice(sourceRel.length + 1)));
      }
    }
  };
  const required = (rel: string): string => {
    if (!listed.includes(rel)) throw new Refusal(`no ${rel} in the working directory`);
    return join(repo, rel);
  };
  const template = (name: string, rel: string) => {
    files.push({ rel, mode: 0o644, bytes: () => render(name, { VERSION: version }) });
  };

  files.push({
    rel: "bin/agent-flow",
    mode: 0o755,
    bytes: () => readFileSync(need(ctx, "binary")),
  });
  template("claude-marketplace.json", ".claude-plugin/marketplace.json");
  template("codex-marketplace.json", ".agents/plugins/marketplace.json");
  template("claude-plugin.json", "plugin/.claude-plugin/plugin.json");
  template("codex-plugin.json", "plugin/.codex-plugin/plugin.json");
  template("re-read.md", "plugin/re-read.md");
  for (const role of ROLES) {
    required(`skills/${role}/SKILL.md`);
    copyTree(`skills/${role}`, `plugin/skills/${role}`);
  }
  copy(required("references/gates.md"), "plugin/references/gates.md");
  for (const name of HARNESS_FILES) copy(required(`harness/${name}`), `plugin/harness/${name}`);
  if (!listed.some((rel) => rel.startsWith("vendor/mattpocock-skills/"))) {
    throw new Refusal("no vendor/mattpocock-skills in the working directory");
  }
  copyTree("vendor/mattpocock-skills", "plugin/vendor/mattpocock-skills");
  copy(required("LICENSE"), "plugin/LICENSE");
  copy(required("NOTICE"), "plugin/NOTICE");
  return files;
}

/**
 * The files git carries under `roots` (`ls-files --cached --others
 * --exclude-standard`), relative to the repo and sorted; a tracked file
 * deleted from the working tree is left out, anything but a regular file is
 * refused.
 */
async function carried(ctx: Ctx, roots: readonly string[]): Promise<string[]> {
  const listing = await read(ctx, "git", [
    "ls-files",
    "--cached",
    "--others",
    "--exclude-standard",
    "-z",
    "--",
    ...roots,
  ]);
  const found: string[] = [];
  for (const rel of [...new Set(nulSeparated(listing))].sort()) {
    let stat: ReturnType<typeof lstatSync>;
    try {
      stat = lstatSync(join(ctx.repo, rel));
    } catch {
      continue;
    }
    if (!stat.isFile()) throw new Refusal(`${rel} is not a regular file`);
    found.push(rel);
  }
  return found;
}

/** A template from scripts/release/ with each `@NAME@` filled in. */
function render(name: string, values: Record<string, string>): string {
  const text = readFileSync(join(import.meta.dir, "release", name), "utf8");
  // A mark the values lack is checked in the template, never in what fills it:
  // a home or PATH entry may itself read like `@NAME@`.
  const left = [...text.matchAll(/@([A-Z_]+)@/g)].find(
    (mark) => values[mark[1] ?? ""] === undefined,
  );
  if (left) throw new Error(`template ${name} leaves ${left[0]} unfilled`);
  return text.replace(/@([A-Z_]+)@/g, (_whole, key: string) => values[key] as string);
}

/** Points `current` at `version`, and `previous` at what `current` named. */
function flip(ctx: Ctx, version: string): void {
  const { current, previous } = ctx.paths;
  const was = linkTarget(current);
  linkTarget(previous);
  if (was !== null && was !== version) point(ctx, previous, was);
  pointOnce(ctx, current, version);
}

/** `point`, or `unchanged <link> -> <target>` when it already names it. */
function pointOnce(ctx: Ctx, link: string, target: string): void {
  if (linkTarget(link) === target) ctx.io.out(`unchanged ${link} -> ${target}`);
  else point(ctx, link, target);
}

/** What the symlink at `link` names, null when there is none; refuses anything else there. */
function linkTarget(link: string): string | null {
  let stat: ReturnType<typeof lstatSync>;
  try {
    stat = lstatSync(link);
  } catch {
    return null;
  }
  if (!stat.isSymbolicLink()) {
    throw new Refusal(`${link} exists and is not a symlink; move it away and re-run`);
  }
  return readlinkSync(link);
}

/** Atomically makes `link` a relative symlink to `target` (REL-4). */
function point(ctx: Ctx, link: string, target: string): void {
  if (ctx.options.dryRun) {
    ctx.io.out(`would point ${link} -> ${target}`);
    return;
  }
  mkdirSync(dirname(link), { recursive: true });
  const temp = `${link}.release-${process.pid}`;
  rmSync(temp, { force: true });
  symlinkSync(target, temp);
  renameSync(temp, link);
  ctx.io.out(`pointed ${link} -> ${target}`);
}

// --- plugins -----------------------------------------------------------------------

/** The plugin at `version` (the current Release's) in Claude Code and in Codex. */
async function installPlugins(ctx: Ctx, version: string): Promise<void> {
  const source = ctx.paths.current;
  makeDevHomes(ctx);

  // Claude Code, user scope.
  const claudeMarkets = parseJson(
    await read(ctx, "claude", ["plugin", "marketplace", "list", "--json"], PLUGIN_TIMEOUT_MS),
    "claude plugin marketplace list --json",
  );
  const claudeHas =
    Array.isArray(claudeMarkets) && claudeMarkets.some((m) => field(m, "name") === MARKETPLACE);
  if (claudeHas) {
    await change(
      ctx,
      "claude",
      ["plugin", "marketplace", "update", MARKETPLACE],
      PLUGIN_TIMEOUT_MS,
    );
  } else {
    await change(
      ctx,
      "claude",
      ["plugin", "marketplace", "add", source, "--scope", "user"],
      PLUGIN_TIMEOUT_MS,
    );
  }
  await installPlugin(ctx, "claude", version, {
    install: ["plugin", "install", PLUGIN_ID, "--scope", "user"],
    update: ["plugin", "update", PLUGIN_ID, "--scope", "user"],
  });

  // Codex. A local marketplace is pinned to the directory codex resolves when
  // it is added, so it is given this Release's own directory, and moved there
  // when it names another: `current` would pin the first Release forever.
  const markets = field(
    parseJson(
      await read(ctx, "codex", ["plugin", "marketplace", "list", "--json"], PLUGIN_TIMEOUT_MS),
      "codex plugin marketplace list --json",
    ),
    "marketplaces",
  );
  const market = Array.isArray(markets)
    ? markets.find((m) => field(m, "name") === MARKETPLACE)
    : undefined;
  const root = ctx.paths.release(version);
  // Codex records the directory as it resolved it (a symlinked home, /private on macOS).
  const roots = [root, ...(existsSync(root) ? [realpathSync(root)] : [])];
  const pinned = [field(field(market, "marketplaceSource"), "source"), field(market, "root")];
  if (!pinned.some((path) => typeof path === "string" && roots.includes(path))) {
    if (market !== undefined) {
      await change(
        ctx,
        "codex",
        ["plugin", "marketplace", "remove", MARKETPLACE],
        PLUGIN_TIMEOUT_MS,
      );
    }
    try {
      await change(ctx, "codex", ["plugin", "marketplace", "add", root], PLUGIN_TIMEOUT_MS);
    } catch (error) {
      if (!(error instanceof Refusal) || market === undefined) throw error;
      throw new Refusal(
        `${error.message} (after codex plugin marketplace remove ${MARKETPLACE}: Codex has no ${MARKETPLACE} marketplace now; re-run)`,
      );
    }
  }
  await installPlugin(ctx, "codex", version, {
    install: ["plugin", "add", PLUGIN_ID],
    update: ["plugin", "add", PLUGIN_ID],
  });
}

/** agent-flow in `program`'s plugin list: its version and whether it is enabled; undefined when not installed. */
async function pluginListed(
  ctx: Ctx,
  program: "claude" | "codex",
): Promise<{ version: unknown; enabled: unknown } | undefined> {
  const listed = parseJson(
    await read(ctx, program, ["plugin", "list", "--json"], PLUGIN_TIMEOUT_MS),
    `${program} plugin list --json`,
  );
  const plugin =
    program === "claude"
      ? Array.isArray(listed)
        ? listed.find((p) => field(p, "id") === PLUGIN_ID && field(p, "scope") === "user")
        : undefined
      : (() => {
          const installed = field(listed, "installed");
          return Array.isArray(installed)
            ? installed.find(
                (p) => field(p, "pluginId") === PLUGIN_ID && field(p, "installed") === true,
              )
            : undefined;
        })();
  return plugin === undefined
    ? undefined
    : { version: field(plugin, "version"), enabled: field(plugin, "enabled") };
}

/** A version a harness reported, as a line may show it: plain, else quoted. */
function shownVersion(value: unknown): string {
  return typeof value === "string" && SAFE_VERSION.test(value) ? value : JSON.stringify(value);
}

/**
 * Installs or updates the plugin at `version`, and says so only once the
 * plugin list reads it back at `version` and enabled: an exit 0 alone is no
 * install. One listed at `version` but disabled is updated too.
 */
async function installPlugin(
  ctx: Ctx,
  program: "claude" | "codex",
  version: string,
  args: { install: string[]; update: string[] },
): Promise<void> {
  const listed = await pluginListed(ctx, program);
  const installed = listed?.version;
  if (installed === version && listed?.enabled === true) {
    ctx.io.out(`unchanged ${program} plugin ${PLUGIN_ID} ${version}`);
    return;
  }
  const fresh = installed === undefined;
  const call = fresh ? args.install : args.update;
  await change(ctx, program, call, PLUGIN_TIMEOUT_MS);
  if (ctx.options.dryRun) return;
  const now = await pluginListed(ctx, program);
  if (now?.version !== version || now.enabled !== true) {
    const reads =
      now === undefined
        ? "not installed"
        : `at ${shownVersion(now.version)}${now.enabled === true ? "" : " disabled"}`;
    const want = now?.version === version ? `${version} enabled` : version;
    throw new Refusal(
      `${program} ${call.slice(0, 2).join(" ")} exited 0, but ${program} plugin list --json reads ${PLUGIN_ID} ${reads}, not ${want}`,
    );
  }
  const was = fresh ? "" : ` (was ${shownVersion(installed)})`;
  ctx.io.out(`${fresh ? "installed" : "updated"} ${program} plugin ${PLUGIN_ID} ${version}${was}`);
}

// --- shim and service ----------------------------------------------------------------

async function shimAndServiceStep(ctx: Ctx): Promise<void> {
  const { paths } = ctx;
  const dev = ctx.options.prefix !== undefined;
  // A dev shim runs the test Instance under the prefix from any shell, never the live one.
  const instance = dev
    ? Object.entries(devInstance(paths.home))
        .map(([key, value]) => `export ${key}=${value}\n`)
        .join("")
    : "";
  ctx.putFile(
    paths.shim,
    0o755,
    `#!/bin/sh\n# agent-flow's command, written by bun run release (ADR 0029): it runs the current Release.\n${instance}exec ${ctx.paths.currentBinary} "$@"\n`,
  );
  if ((await machineOf(ctx)) === "box") {
    if (dev) {
      // A dev daemon is a transient unit, started by the restart step: no
      // file and no link in the real ~/.config/systemd/user, never started
      // at login, gone at the next reboot.
      ctx.io.out(
        `dev Release: ${unitName(ctx)} runs as a transient unit (systemd-run), never enabled`,
      );
      return;
    }
    const environment = Object.entries(daemonEnvironment(ctx))
      .map(([key, value]) => `Environment=${key}=${value}`)
      .join("\n");
    const values = { CURRENT: paths.current, ENVIRONMENT: environment, MEMORY_MAX };
    const wrote = ctx.putFile(paths.unit, 0o644, render("agent-flow.service", values));
    if (wrote) await change(ctx, "systemctl", ["--user", "daemon-reload"]);
    await change(ctx, "systemctl", ["--user", "enable", unitName(ctx)]);
    return;
  }
  // The LaunchAgent (a dev Release never gets here: it is refused on the Mac).
  const environment = Object.entries(daemonEnvironment(ctx))
    .map(([key, value]) => `    <key>${key}</key>\n    <string>${value}</string>`)
    .join("\n");
  const values = { CURRENT: paths.current, LABEL: paths.service, ENVIRONMENT: environment };
  const domain = await guiDomain(ctx);
  const wrote = ctx.putFile(paths.launchAgent, 0o644, render("agent-flow.plist", values));
  const loaded = (await attempt(ctx, "launchctl", ["print", `${domain}/${paths.service}`])).ok;
  if (wrote && loaded) await change(ctx, "launchctl", ["bootout", `${domain}/${paths.service}`]);
  if (wrote || !loaded) await change(ctx, "launchctl", ["bootstrap", domain, paths.launchAgent]);
  await t3Service(ctx);
}

/**
 * The daemon's environment: its home, under --prefix a test Instance there,
 * and the releasing shell's PATH less its session-only entries, so it finds
 * t3, claude and codex.
 */
function daemonEnvironment(ctx: Ctx): Record<string, string> {
  const own =
    ctx.options.prefix === undefined ? { HOME: ctx.paths.home } : devInstance(ctx.paths.home);
  return { ...own, PATH: ctx.searchPath };
}

/** An entry `bun run` prepends: one with a node_modules/.bin segment. */
const NODE_MODULES_BIN = /(?:^|\/)node_modules\/\.bin(?:\/|$)/;

/** An entry as compared: its slashes collapsed and a trailing one dropped. */
function samePlace(entry: string): string {
  return entry.replace(/\/+/g, "/").replace(/(.)\/$/, "$1");
}

/**
 * The releasing shell's PATH less its session-only entries, which an
 * always-on service must not keep: each with a node_modules/.bin segment,
 * each under one of `caches` (ReleasePaths' pluginCaches), and repeats, the
 * first kept. The order is kept otherwise, and each kept entry as written.
 */
function daemonSearchPath(path: string, caches: readonly string[]): string {
  const seen = new Set<string>();
  const kept: string[] = [];
  for (const entry of path.split(":")) {
    const place = samePlace(entry);
    if (NODE_MODULES_BIN.test(place)) continue;
    if (caches.some((cache) => `${place}/`.startsWith(`${cache}/`))) continue;
    if (seen.has(place)) continue;
    seen.add(place);
    kept.push(entry);
  }
  return kept.join(":");
}

/**
 * Why the daemon's PATH (`kept`, the releasing shell's less its session-only
 * entries) cannot be its units', or null when it can. It is written unquoted
 * into the unit, the systemd-run call and the plist, so every entry must be
 * absolute and match SAFE_PATH; and it must still find each of `needed`.
 */
function searchPathRefusal(kept: string, needed: string[]): string | null {
  const entries = kept === "" ? [] : kept.split(":");
  const bad = entries.find((entry) => !SAFE_PATH.test(entry));
  if (bad !== undefined)
    return `PATH entry ${JSON.stringify(bad)} is not an absolute path of letters, digits and ._/@+-; the daemon's unit carries PATH, so fix it and re-run`;
  const missing = needed.find(
    (name) => entries.length === 0 || Bun.which(name, { PATH: kept }) === null,
  );
  if (missing === undefined) return null;
  return `${missing} is not on PATH once its node_modules/.bin, ~/.claude/plugins/cache and repeated entries are dropped; the daemon's unit carries PATH, so put ${missing} on it and re-run`;
}

/**
 * The Mac's T3 as its own background service (ADR 0034): `t3 service install`
 * sets it up over the same data folder, and `t3 service restart` follows an
 * update. Never `t3 up`, which with both routes off installs nothing, and
 * never --yes or a route flag, so T3 Connect and the LAN stay off. Only under
 * --t3-service (the build probe passed) and only while the desktop app's own
 * server does not answer, so two T3 servers never run over one data folder.
 * It claims the service only once `t3 status` reads it so.
 */
async function t3Service(ctx: Ctx): Promise<void> {
  if (!ctx.options.t3Service) {
    ctx.io.out(
      "skipped t3 service: pass --t3-service to set it up or update it, once the t3 up build probe has passed (ADR 0034)",
    );
    return;
  }
  const app = (
    await read(ctx, "defaults", ["read", T3_APP_INFO, "CFBundleShortVersionString"])
  ).trim();
  const cli = /(?:^|\s)v?(\d+\.\d[^\s]*)/.exec(await read(ctx, "t3", ["--version"]))?.[1];
  if (cli !== app) {
    throw new Refusal(
      `the t3 CLI is ${cli ?? "unreadable"} but the T3 Code app is ${app}; install t3 ${app}, then re-run`,
    );
  }
  const before = await t3Status(ctx);
  const installed = field(field(before, "service"), "installed") === true;
  const installedVersion = t3Version(before);
  if (installed && installedVersion === app) {
    if (!t3ServiceSetUp(before, app)) {
      throw new Refusal(
        `the t3 service ${app} has a route on: t3 status reads ${t3StatusLine(before)}; turn T3 Connect and the LAN off on the Mac, then re-run`,
      );
    }
    ctx.io.out(`unchanged t3 service ${app}`);
    return;
  }
  await refuseAppServer(ctx);
  // `t3 service install` is also t3's update of an installed service
  // (t3 0.1.16's `cli.service.reconcile`); the restart switches to it.
  const calls = installed ? [T3_INSTALL, T3_RESTART] : [T3_INSTALL];
  for (const args of calls) await change(ctx, "t3", args, T3_SERVICE_TIMEOUT_MS);
  if (ctx.options.dryRun) return;
  const after = await t3Status(ctx);
  const line = t3StatusLine(after);
  if (!t3ServiceSetUp(after, app)) {
    throw new Refusal(
      `t3 service install did not set up the service: t3 status reads ${line}; run t3 status on the Mac, then re-run`,
    );
  }
  const what = installed
    ? `updated t3 service ${installedVersion} to ${app}`
    : `set up t3 service ${app}`;
  const ran = calls.map((args) => ["t3", ...args].join(" ")).join(", ");
  ctx.io.out(`${what} (${ran}; t3 status reads ${line})`);
}

const T3_INSTALL = ["service", "install"];
const T3_RESTART = ["service", "restart"];

/** `t3 status --json`: the service, T3 Connect and the LAN (t3 0.1.16's `setupJson`). */
async function t3Status(ctx: Ctx): Promise<unknown> {
  return parseJson(await read(ctx, "t3", ["status", "--json"]), "t3 status --json");
}

/** The installed service's version as `t3 status` reads it, `unreadable` when it is not a plain version. */
function t3Version(status: unknown): string {
  const version = field(field(status, "service"), "installedVersion");
  return typeof version === "string" && /^[\w.+-]+$/.test(version) ? version : "unreadable";
}

/** Installed at the app's version, T3 Connect off or unavailable, the LAN off and its host not overridden. */
function t3ServiceSetUp(status: unknown, app: string): boolean {
  const service = field(status, "service");
  const connect = field(status, "connect");
  const lan = field(status, "lan");
  return (
    field(service, "installed") === true &&
    field(service, "installedVersion") === app &&
    // A missing key reads as null does: T3 Connect unavailable, no host override.
    (connect == null || field(connect, "enabled") === false) &&
    field(lan, "enabled") === false &&
    field(lan, "hostOverride") == null
  );
}

/** One line of what `t3 status` reads, in its own words; a field it cannot read reads `unreadable`. */
function t3StatusLine(status: unknown): string {
  const installed = field(field(status, "service"), "installed");
  const service =
    installed === true
      ? `service installed at t3@${t3Version(status)}`
      : installed === false
        ? "service not installed"
        : "service unreadable";
  const connect = field(status, "connect");
  const lan = field(status, "lan");
  const host = field(lan, "hostOverride");
  const lanText =
    typeof host === "string"
      ? `overridden (T3CODE_HOST ${JSON.stringify(host)})`
      : onOff(field(lan, "enabled"));
  const connectText = connect == null ? "unavailable" : onOff(field(connect, "enabled"));
  return `${service}, T3 Connect ${connectText}, Local network ${lanText}`;
}

function onOff(value: unknown): "on" | "off" | "unreadable" {
  return value === true ? "on" : value === false ? "off" : "unreadable";
}

/**
 * Refuses while the T3 Code app's own server runs, on whatever port: T3's
 * runtime file names the server over ~/.t3 (host, port, origin, pid,
 * serviceManaged). A live pid not serviceManaged is the app's; so is an
 * origin that answers. serviceManaged true is the t3 service itself, and no
 * file is no server.
 */
async function refuseAppServer(ctx: Ctx): Promise<void> {
  const path = ctx.paths.t3Runtime;
  if (!existsSync(path)) return;
  const runtime = parseJsonOr(readFileSync(path, "utf8"));
  if (field(runtime, "serviceManaged") === true) return;
  const origin = runtimeOrigin(runtime);
  const quit = "quit the T3 Code app, then re-run";
  const pid = field(runtime, "pid");
  if (Number.isInteger(pid) && (pid as number) > 0) {
    const alive = await attempt(ctx, "ps", ["-o", "pid=", "-p", String(pid)]);
    if (alive.ok && alive.stdout.trim() === String(pid)) {
      throw new Refusal(
        `the T3 Code app's own server runs at ${JSON.stringify(origin ?? path)} (pid ${JSON.stringify(pid)}); ${quit}`,
      );
    }
  }
  if (origin === undefined) {
    // Unreadable or half-written: the guard never passes without looking.
    throw new Refusal(
      `${path} names no T3 server (no origin, host or port); quit the T3 Code app or fix the file, then re-run`,
    );
  }
  // A server bound to every address answers on the loopback.
  const url = `${origin.replace(/^(https?:\/\/)(?:0\.0\.0\.0|\[::\])(?=[:/]|$)/, "$1127.0.0.1")}/`;
  if (await probe(ctx, url)) {
    throw new Refusal(`the T3 Code app's own server answers at ${JSON.stringify(origin)}; ${quit}`);
  }
}

/** The runtime file's origin (less one trailing slash), or `http://<host>:<port>` from its host and port; none when unreadable. */
function runtimeOrigin(runtime: unknown): string | undefined {
  const raw = field(runtime, "origin");
  // One trailing slash is the same origin.
  const origin = typeof raw === "string" ? raw.replace(/\/$/, "") : undefined;
  if (origin !== undefined && /^https?:\/\/[A-Za-z0-9.:[\]-]+$/.test(origin)) return origin;
  const address = runtimeHostPort(runtime);
  return address === undefined ? undefined : `http://${address}`;
}

// --- re-read rule ------------------------------------------------------------------------

async function reReadRuleStep(ctx: Ctx): Promise<void> {
  const { paths } = ctx;
  const rule = paths.reReadRule;

  // One `@` import line in Claude's global instructions.
  const claude = readOr(paths.claudeInstructions, "");
  const ours = `@${rule}`;
  const isOurs = (line: string) => /^@\S*\/agent-flow\/current\/plugin\/re-read\.md\s*$/.test(line);
  ctx.putFile(
    paths.claudeInstructions,
    modeOr(paths.claudeInstructions),
    replaceLine(claude, isOurs, ours),
  );

  // One marked block in Codex's.
  const codex = readOr(paths.codexInstructions, "");
  const text = render("re-read.md", {}).trimEnd();
  const block = [BLOCK_BEGIN, text, BLOCK_END];
  ctx.putFile(
    paths.codexInstructions,
    modeOr(paths.codexInstructions),
    replaceBlock(codex, block, paths.codexInstructions),
  );
}

/**
 * `text` with the first line `isOurs` picks replaced by `ours` and every other
 * one removed, or `ours` appended on its own line when there is none. Every
 * other byte stays as it was.
 */
function replaceLine(text: string, isOurs: (line: string) => boolean, ours: string): string {
  const lines = text.split("\n");
  if (!lines.some(isOurs)) return append(text, [ours]);
  let placed = false;
  return lines
    .flatMap((line) => {
      if (!isOurs(line)) return [line];
      if (placed) return [];
      placed = true;
      return [ours];
    })
    .join("\n");
}

/** `text` with the marked block replaced in place (extra blocks dropped), or appended. */
function replaceBlock(text: string, block: string[], path: string): string {
  const lines = text.split("\n");
  const out: string[] = [];
  let placed = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] as string;
    if (line.trim() === BLOCK_END)
      throw new Refusal(`${path} has an agent-flow end marker without its begin; fix it by hand`);
    if (!line.startsWith("<!-- agent-flow:re-read begin")) {
      out.push(line);
      continue;
    }
    const end = lines.findIndex((l, j) => j > i && l.trim() === BLOCK_END);
    if (end === -1)
      throw new Refusal(`${path} has an agent-flow begin marker without its end; fix it by hand`);
    if (!placed) out.push(...block);
    placed = true;
    i = end;
  }
  return placed ? out.join("\n") : append(text, block);
}

/** `lines` appended to `text` on lines of their own, after a blank line when text has some. */
function append(text: string, lines: string[]): string {
  if (text === "") return `${lines.join("\n")}\n`;
  const sep = text.endsWith("\n\n") ? "" : text.endsWith("\n") ? "\n" : "\n\n";
  return `${text}${sep}${lines.join("\n")}\n`;
}

function readOr(path: string, fallback: string): string {
  return existsSync(path) ? readFileSync(path, "utf8") : fallback;
}

function modeOr(path: string): number {
  return existsSync(path) ? statSync(path).mode & 0o777 : 0o644;
}

// --- serve -----------------------------------------------------------------------------

async function serveStep(ctx: Ctx): Promise<void> {
  const machine = await machineOf(ctx);
  if (ctx.options.prefix !== undefined) {
    // The serve ports belong to the live daemon: a dev Release neither changes nor suggests them.
    ctx.io.out("skipped serve under --prefix: a dev Release leaves tailscale serve as it is");
    return;
  }
  const api = `http://127.0.0.1:${API_PORT}`;
  const prototypes = `http://127.0.0.1:${PROTOTYPE_PORT}`;
  const status = parseJson(
    await read(ctx, "tailscale", ["serve", "status", "--json"]),
    "tailscale serve status --json",
  );

  if (machine === "box") {
    // The box only checks its Service: creating it is Bernardo's step (ADR 0005, 0034).
    const web = field(field(field(status, "Services"), SERVICE), "Web");
    const missing = [
      [SERVICE_API_PORT, api],
      [PROTOTYPE_SERVE_PORT, prototypes],
    ].filter(([port, target]) => proxyOf(web, port as number) !== target);
    if (missing.length === 0) {
      ctx.io.out(`unchanged ${SERVICE} serves ${api} and ${prototypes}`);
      return;
    }
    ctx.io.out(
      `warning: ${SERVICE} does not serve agent-flow here. Once the Service is defined in the Tailscale admin console and this host is tagged, run:`,
    );
    for (const [port, target] of missing) {
      ctx.io.out(`  tailscale serve --service=${SERVICE} --bg --https=${port} ${target}`);
    }
    return;
  }

  for (const [port, target] of [
    [API_SERVE_PORT, api],
    [PROTOTYPE_SERVE_PORT, prototypes],
  ] as const) {
    if (funnelOn(status, port))
      throw new Refusal(`Funnel is on for port ${port}; turn it off, then re-run`);
    const served = proxyOf(field(status, "Web"), port);
    if (served === target && field(field(field(status, "TCP"), String(port)), "HTTPS") === true) {
      ctx.io.out(`unchanged serve ${port} -> ${target}`);
      continue;
    }
    if (served !== undefined || field(field(status, "TCP"), String(port)) !== undefined) {
      throw new Refusal(
        `port ${port} is already served as something other than ${target}; free it, then re-run`,
      );
    }
    await change(ctx, "tailscale", ["serve", "--bg", `--https=${port}`, target]);
    if (!ctx.options.dryRun) ctx.io.out(`served ${port} -> ${target}`);
  }
}

/** The proxy target of `/` on `port` in a serve config's Web map. */
function proxyOf(web: unknown, port: number): unknown {
  if (web === null || typeof web !== "object") return undefined;
  for (const [key, conf] of Object.entries(web as Record<string, unknown>)) {
    if (key.endsWith(`:${port}`)) return field(field(field(conf, "Handlers"), "/"), "Proxy");
  }
  return undefined;
}

function funnelOn(status: unknown, port: number): boolean {
  const funnel = field(status, "AllowFunnel");
  if (funnel === null || typeof funnel !== "object") return false;
  return Object.entries(funnel as Record<string, unknown>).some(
    ([key, on]) => on === true && key.endsWith(`:${port}`),
  );
}

// --- config seeds ------------------------------------------------------------------------

async function configSeedsStep(ctx: Ctx): Promise<void> {
  const { paths } = ctx;
  for (const dir of [paths.configDir, paths.stateDir]) makeDir(ctx, dir);

  // `lstatOr`, here and below: a broken symlink is somebody's file, never an absent one.
  if (lstatOr(paths.allowedDevices) !== null) {
    const why = existsSync(paths.allowedDevices)
      ? "edited by hand from here on"
      : "a broken symlink: no device is allowed until it is fixed";
    ctx.io.out(`kept ${paths.allowedDevices} (${why})`);
  } else {
    ctx.putFile(paths.allowedDevices, 0o644, render("allowed-devices", {}));
  }

  // The Instance config, written only when absent: a hand-edited file is
  // never overwritten, and a seed it lacks is named for a hand edit (REL-5).
  const machine = await machineOf(ctx);
  // A dev daemon is reached on its own loopback port, never through the live serve URL.
  const serveUrl =
    ctx.options.prefix === undefined ? SERVE_URLS[machine] : `http://127.0.0.1:${DEV_API_PORT}`;
  const dev = ctx.options.prefix !== undefined;
  const t3Address = async () => {
    if (machine === "mac") return macT3Address(ctx);
    return dev ? DEV_T3_ADDRESS : await boxT3Address(ctx);
  };
  if (lstatOr(paths.configFile) === null) {
    const seeds = { serve_url: serveUrl, t3_address: await t3Address() };
    // Looked at again after the wait: a config written meanwhile is kept, not replaced.
    if (lstatOr(paths.configFile) === null) {
      ctx.putFile(paths.configFile, 0o644, `${JSON.stringify(seeds, null, 2)}\n`);
      return;
    }
  }
  const config = configObject(paths.configFile);
  ctx.io.out(`kept ${paths.configFile} (edited by hand from here on)`);
  const missing: [string, () => Promise<string>][] = [
    ["serve_url", async () => serveUrl],
    ["t3_address", t3Address],
  ];
  // A kept dev config is never rewritten (REL-5), but one naming anything
  // but the dev daemon's own values (a prefix from before the dev T3, say)
  // would point the dev daemon at the live ones: refused before it starts.
  if (dev) {
    for (const [key, value] of missing) {
      const want = await value();
      if (config[key] === undefined || config[key] === want) continue;
      throw new Refusal(
        `${paths.configFile} sets ${key} to ${JSON.stringify(config[key])}, but a dev Release needs ${JSON.stringify(want)}; edit it by hand, then re-run`,
      );
    }
  }
  for (const [key, value] of missing) {
    if (config[key] !== undefined) continue;
    let want: string;
    try {
      want = await value();
    } catch (error) {
      // On the box a kept config only ever warns, whatever Tailscale answers.
      if (!(error instanceof Refusal) || machine === "mac") throw error;
      want = `ws://<this machine's Tailscale address>:${BOX_T3_PORT}/ws`;
    }
    ctx.io.out(`warning: ${paths.configFile} has no ${key}; add "${key}": "${want}" by hand`);
  }
}

/**
 * The login a live Release seeds `allowed-login` with, the one Tailscale
 * gives this machine; none when the file is there, or under --prefix (a dev
 * Release asks Tailscale nothing). Refused when there is none to seed (a
 * tagged machine has no login), and when the file there does not hold
 * exactly one: either way the daemon would refuse everyone.
 */
async function loginToSeed(ctx: Ctx): Promise<string | undefined> {
  if (ctx.options.prefix !== undefined) return undefined;
  const path = ctx.paths.allowedLogin;
  if (lstatOr(path) !== null) {
    refuseLoginFault(path);
    return undefined;
  }
  const none = (why: string) =>
    new Refusal(`no Allowed login to seed: ${why}; ${loginRemedy(path)}`);
  const asked = await attempt(ctx, "tailscale", ["status", "--json", "--peers=false"]);
  if (!asked.ok) throw none(asked.line);
  const status = parseJsonOr(asked.stdout);
  const self = field(status, "Self");
  const tags = field(self, "Tags");
  if (Array.isArray(tags) && tags.length > 0) {
    throw none("this machine is tagged in Tailscale, which gives it no login");
  }
  const user = field(field(status, "User"), String(field(self, "UserID")));
  const login = field(user, "LoginName");
  if (typeof login !== "string" || login.startsWith("#") || words(login).length !== 1) {
    throw none("Tailscale names no login for this machine");
  }
  return login;
}

/** What to do about an `allowed-login` that names no one login. */
function loginRemedy(path: string): string {
  return `write the one Tailscale login to let through, alone on a line, in ${path}, then re-run`;
}

/** Refuses an `allowed-login` that does not hold exactly one login (a dangling symlink reads as none). */
function refuseLoginFault(path: string): void {
  const wrong = allowedLoginFault(path);
  if (wrong === null) return;
  throw new Refusal(`${path} ${wrong}, so the daemon would refuse everyone; ${loginRemedy(path)}`);
}

/**
 * What keeps the file at `path` from naming one login, as `read_allowed_login`
 * in crates/store/src/allowed.rs reads it; null when it names one.
 */
function allowedLoginFault(path: string): string | null {
  let text: string;
  try {
    text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(readFileSync(path));
  } catch {
    return "cannot be read";
  }
  const logins = text
    .split("\n")
    .map(words)
    .filter((line) => line[0]?.startsWith("#") !== true)
    .flat();
  if (logins.length === 1) return null;
  return logins.length === 0 ? "holds no login" : "holds more than one login";
}

/** The words of `text`, split where Rust's `split_whitespace` splits. */
function words(text: string): string[] {
  return text.split(/\p{White_Space}+/u).filter((word) => word !== "");
}

/** The box's T3 address, `ws://<this machine's own Tailscale IPv4 address>:3773/ws`. */
async function boxT3Address(ctx: Ctx): Promise<string> {
  const address = firstLine(await read(ctx, "tailscale", ["ip", "-4"]));
  if (!isIPv4(address)) {
    throw new Refusal(
      "tailscale ip -4 names no IPv4 address, so no T3 address to seed; bring Tailscale up, then re-run",
    );
  }
  return `ws://${address}:${BOX_T3_PORT}/ws`;
}

/** The Mac's T3 address, `ws://<host>:<port>/ws` from T3's runtime file, read after the T3 step. */
function macT3Address(ctx: Ctx): string {
  const path = ctx.paths.t3Runtime;
  if (!existsSync(path)) {
    throw new Refusal(`no ${path}, so no T3 address to seed; start T3, then re-run`);
  }
  const runtime = parseJsonOr(readFileSync(path, "utf8"));
  const address = runtimeHostPort(runtime) ?? serviceHostPort(runtime);
  if (address === undefined) throw new Refusal(`${path} names no T3 host and port`);
  return `ws://${address}/ws`;
}

/**
 * The T3 service's runtime file writes `host: null` (t3 0.1.16), or may drop
 * it: its origin's host and port then, else 127.0.0.1 at its port; none when
 * unreadable.
 */
function serviceHostPort(runtime: unknown): string | undefined {
  if (field(runtime, "host") != null) return undefined;
  const origin = runtimeOrigin(runtime);
  const url = origin === undefined ? null : urlOr(origin);
  if (url !== null && url.port !== "") return `${url.hostname}:${url.port}`;
  const port = field(runtime, "port");
  return Number.isInteger(port) ? `127.0.0.1:${port}` : undefined;
}

/** `<host>:<port>` from T3's runtime file (an IPv6 host bracketed); none when unreadable. */
function runtimeHostPort(runtime: unknown): string | undefined {
  const host = field(runtime, "host");
  const port = field(runtime, "port");
  if (typeof host !== "string" || !/^[A-Za-z0-9.:-]+$/.test(host) || !Number.isInteger(port)) {
    return undefined;
  }
  return `${host.includes(":") ? `[${host}]` : host}:${port}`;
}

/** The Instance config's JSON object; anything else, a broken symlink too, is refused, never rewritten. */
function configObject(path: string): Record<string, unknown> {
  if (!existsSync(path)) {
    throw new Refusal(`${path} is a broken symlink; fix it by hand, then re-run`);
  }
  const parsed = parseJsonOr(readFileSync(path, "utf8"));
  if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Refusal(`${path} is not a JSON object; fix it by hand`);
  }
  return parsed as Record<string, unknown>;
}

function urlOr(text: string): URL | null {
  try {
    return new URL(text);
  } catch {
    return null;
  }
}

function parseJsonOr(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/**
 * A dev Release's homes under the prefix, made 0700 when missing, before
 * claude or codex runs: codex refuses a CODEX_HOME that does not exist.
 */
function makeDevHomes(ctx: Ctx): void {
  if (ctx.options.prefix === undefined) return;
  const dirs = Object.values(ctx.paths.homes);
  // A dev Release runs on the box only, over its dev T3 (startDevT3).
  dirs.push(ctx.paths.t3Home);
  // Silent for a home already there, so a rollback's lines stay its own.
  for (const dir of dirs) if (!existsSync(dir)) makeDir(ctx, dir);
}

/**
 * Makes `dir` at 0700 when it is missing, and makes it 0700 when it is not:
 * the Mac's LaunchAgent daemon can make the config and state directories
 * 0755 before config-seeds runs. Only a real directory this user owns is
 * changed: a symlink, a file or another user's directory is refused, never
 * followed or chmodded.
 */
function makeDir(ctx: Ctx, dir: string): void {
  const stat = lstatOr(dir);
  if (stat !== null) {
    const move = "move it away and re-run";
    if (stat.isSymbolicLink()) throw new Refusal(`${dir} is a symlink, not a directory; ${move}`);
    if (!stat.isDirectory()) throw new Refusal(`${dir} is not a directory; ${move}`);
    const mode = stat.mode & 0o777;
    const octal = mode.toString(8).padStart(4, "0");
    if (mode === 0o700) {
      ctx.io.out(`unchanged ${dir}`);
    } else if (ctx.options.dryRun) {
      ctx.io.out(`would make ${dir} 0700 (is ${octal})`);
    } else {
      if (stat.uid !== process.getuid?.()) {
        throw new Refusal(`${dir} is owned by uid ${stat.uid}, not this user; ${move}`);
      }
      try {
        chmodSync(dir, 0o700);
      } catch (error) {
        throw new Refusal(`${dir} cannot be made 0700 (${errorCode(error)}); ${move}`);
      }
      ctx.io.out(`made ${dir} 0700 (was ${octal})`);
    }
    return;
  }
  if (ctx.options.dryRun) {
    ctx.io.out(`would make ${dir}`);
    return;
  }
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  chmodSync(dir, 0o700);
  ctx.io.out(`made ${dir}`);
}

/** `path`'s own lstat, null when nothing is there. */
function lstatOr(path: string): Stats | null {
  try {
    return lstatSync(path);
  } catch {
    return null;
  }
}

/** A filesystem error's code (EPERM, EACCES, …), or its message. */
function errorCode(error: unknown): string {
  const code = field(error, "code");
  return typeof code === "string" ? code : firstLine(String(error));
}

// --- restart and measure --------------------------------------------------------------------

async function restartAndMeasureStep(ctx: Ctx): Promise<void> {
  const version = need<string>(ctx, "version");
  if (ctx.options.dryRun) {
    await restart(ctx);
    ctx.io.out("would wait for agent-flow check and for a calm daemon, then measure it at rest");
    return;
  }
  const failure = await failureOf(async () => {
    await restart(ctx);
    return (await waitForCheck(ctx, version)) ?? (await measure(ctx));
  });
  if (failure === null) {
    pointOnce(ctx, ctx.paths.verified, version);
    return;
  }
  // Back to the last Release that passed, whenever `current` never did:
  // flipped by this run, or by an earlier one that stopped after its flip (REL-6).
  const verified = linkTarget(ctx.paths.verified);
  if (verified === version) throw new Refusal(failure);
  if (verified === null)
    throw new Refusal(`${failure}; no Release ever passed, so none to roll back to`);
  const after = await goBack(ctx, verified, version);
  throw new Refusal(
    `${failure}; rolled back to ${verified}${after.length === 0 ? "" : ` (and then: ${after.join("; ")})`}`,
  );
}

/**
 * Points `current` at `to` and `previous` at `from` (so a second rollback
 * rolls forward), restarts and checks `to`, then puts the plugin at `to`.
 * Every part runs whatever an earlier one did; the failures, in order. It
 * never moves `verified`: only a passed restart-and-measure does.
 */
async function goBack(ctx: Ctx, to: string, from: string): Promise<string[]> {
  point(ctx, ctx.paths.current, to);
  point(ctx, ctx.paths.previous, from);
  const failures: string[] = [];
  const restarted = await failureOf(async () => {
    await restart(ctx);
    return ctx.options.dryRun ? null : await waitForCheck(ctx, to);
  });
  if (restarted !== null) failures.push(restarted);
  const plugins = await failureOf(async () => {
    await installPlugins(ctx, to);
    return null;
  });
  if (plugins !== null) failures.push(plugins);
  return failures;
}

/** Null when `body` passes, else its failure line: a refusal or the line it returns. */
async function failureOf(body: () => Promise<string | null>): Promise<string | null> {
  try {
    return await body();
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    return error.message;
  }
}

async function restart(ctx: Ctx): Promise<void> {
  const machine = await machineOf(ctx);
  if (machine === "mac") {
    const target = `${await guiDomain(ctx)}/${ctx.paths.service}`;
    await change(ctx, "launchctl", ["kickstart", "-k", target]);
    return;
  }
  if (ctx.options.prefix === undefined) {
    ctx.restartedAt = Date.now();
    await change(ctx, "systemctl", ["--user", "restart", unitName(ctx)]);
    return;
  }
  // The dev daemon: a transient unit with the live unit's limits, in a test
  // Instance under the prefix, over a dev T3 of its own (also transient).
  const unit = unitName(ctx);
  if (ctx.options.dryRun) {
    ctx.io.out(
      `would run systemctl --user stop ${unit} ${DEV_T3_UNIT}, then systemd-run --user --unit=${DEV_T3_UNIT} … and systemd-run --user --unit=${unit} …`,
    );
    return;
  }
  for (const stopped of [unit, DEV_T3_UNIT]) {
    await attempt(ctx, "systemctl", ["--user", "stop", stopped]);
    await attempt(ctx, "systemctl", ["--user", "reset-failed", stopped]);
  }
  await startDevT3(ctx);
  ctx.restartedAt = Date.now();
  await read(ctx, "systemd-run", [
    "--user",
    `--unit=${unit}`,
    `--description=agent-flow dev daemon (${ctx.paths.home})`,
    `--property=MemoryMax=${MEMORY_MAX}`,
    "--property=Restart=always",
    "--property=RestartSec=5",
    ...Object.entries(daemonEnvironment(ctx)).map(([key, value]) => `--setenv=${key}=${value}`),
    ctx.paths.currentBinary,
    "daemon",
  ]);
}

/**
 * The dev T3: `t3 serve` on its own loopback port, its HOME and T3CODE_HOME
 * under the prefix, never --lan or --tailscale-serve; then a wait, up to
 * --check-ms, for the Environment id the dev daemon reads.
 */
async function startDevT3(ctx: Ctx): Promise<void> {
  const { home, t3Home, t3EnvironmentId } = ctx.paths;
  // systemd-run looks a bare name up on the user manager's PATH, which lacks ~/.local/bin.
  // main refused a PATH without t3; this only narrows, should t3 go between the two.
  const t3 = Bun.which("t3", { PATH: ctx.searchPath });
  if (t3 === null) throw new Refusal("t3: not found on PATH");
  await read(ctx, "systemd-run", [
    "--user",
    `--unit=${DEV_T3_UNIT}`,
    `--description=T3 for the agent-flow dev daemon (${home})`,
    "--property=Restart=always",
    "--property=RestartSec=5",
    `--setenv=HOME=${home}`,
    `--setenv=T3CODE_HOME=${t3Home}`,
    `--setenv=PATH=${ctx.searchPath}`,
    t3,
    "serve",
    "--base-dir",
    t3Home,
    "--host",
    "127.0.0.1",
    "--port",
    String(DEV_T3_PORT),
    "--no-browser",
  ]);
  // Ready is the Environment id AND an answer on its port: an id left by an
  // earlier run says nothing about this one.
  const url = `http://127.0.0.1:${DEV_T3_PORT}/`;
  const deadline = Date.now() + ctx.options.checkMs;
  for (;;) {
    const hasId = existsSync(t3EnvironmentId);
    if (hasId && (await probe(ctx, url))) return;
    if (Date.now() >= deadline) {
      // Never left restarting behind a refusal.
      await attempt(ctx, "systemctl", ["--user", "stop", DEV_T3_UNIT]);
      const within = `within ${ctx.options.checkMs / 1000} s`;
      throw new Refusal(
        hasId
          ? `the dev T3 (${DEV_T3_UNIT}) does not answer at ${url} ${within}`
          : `the dev T3 (${DEV_T3_UNIT}) wrote no Environment id at ${t3EnvironmentId} ${within}`,
      );
    }
    await Bun.sleep(ENVIRONMENT_ID_INTERVAL_MS);
  }
}

/** Whether `url` answers over HTTP (curl, any status), within T3_PROBE_TIMEOUT_MS. */
async function probe(ctx: Ctx, url: string): Promise<boolean> {
  const outcome = await attempt(
    ctx,
    "curl",
    ["-s", "-o", "/dev/null", "-m", String(T3_PROBE_TIMEOUT_MS / 1000), url],
    T3_PROBE_TIMEOUT_MS * 2,
  );
  return outcome.ok;
}

/**
 * The words of a daemon that exited since its restart, on the box: `the daemon said:`
 * and the last journal line naming a failure, else its last line; with no
 * line (or no journal), the foreground command that shows its error. Null
 * on the Mac, and while the unit has a main pid (it answered, or is
 * answering). The live unit is read the same way.
 */
async function daemonExitHint(ctx: Ctx): Promise<string | null> {
  if (ctx.restartedAt === undefined || (await machineOf(ctx)) !== "box") return null;
  // A daemon still running answered `check` itself; only one that exited is asked for its words.
  const main = await attempt(ctx, "systemctl", mainPidArgs(ctx));
  if (main.ok && /^[1-9]\d*$/.test(main.stdout.trim())) return null;
  const outcome = await attempt(ctx, "journalctl", [
    "--user",
    `_SYSTEMD_USER_UNIT=${unitName(ctx)}`,
    `--since=@${Math.floor(ctx.restartedAt / 1000)}`,
    `--lines=${JOURNAL_LINES}`,
    "--output=cat",
    "--no-pager",
  ]);
  const lines = outcome.ok
    ? outcome.stdout
        .split("\n")
        .map((line) => line.trim())
        .filter((line) => line !== "")
    : [];
  const said = lines.findLast((line) => FAILURE_LINE.test(line)) ?? lines.at(-1);
  if (said !== undefined)
    return `the daemon said: ${JSON.stringify(said.slice(0, QUOTED_LINE_LIMIT))}`;
  // The user journal may keep nothing of a unit (82 measured it empty): name
  // the command that shows the daemon's error, never an empty quote. Every
  // value in it passed SAFE_PATH or is a constant, so it pastes unquoted.
  const foreground = [
    "env",
    ...Object.entries(daemonEnvironment(ctx)).map(([key, value]) => `${key}=${value}`),
    ctx.paths.currentBinary,
    "daemon",
  ].join(" ");
  return `the daemon's journal holds no line since its restart: run \`${foreground}\` in the foreground to see its error`;
}

/**
 * Null once `agent-flow check` exits 0 and `agent-flow --version` names
 * `version`, else the last failure, at the deadline.
 */
async function waitForCheck(ctx: Ctx, version: string): Promise<string | null> {
  const binary = ctx.paths.currentBinary;
  const deadline = Date.now() + ctx.options.checkMs;
  for (;;) {
    const outcome = await attempt(ctx, binary, ["check"], CHECK_CALL_TIMEOUT_MS);
    if (outcome.ok) {
      ctx.io.out("agent-flow check passed");
      const shown = await attempt(ctx, binary, ["--version"]);
      if (!shown.ok) return shown.line.replace(binary, "agent-flow --version");
      const said = firstLine(shown.stdout);
      if (said !== `agent-flow ${version}`) {
        return `agent-flow --version says ${JSON.stringify(said)}, not agent-flow ${version}`;
      }
      return null;
    }
    if (Date.now() >= deadline) {
      const line = outcome.line.replace(binary, "agent-flow check");
      const said = await daemonExitHint(ctx);
      return `agent-flow check did not pass within ${ctx.options.checkMs / 1000} s: ${line}${said === null ? "" : `; ${said}`}`;
    }
    await Bun.sleep(CHECK_INTERVAL_MS);
  }
}

/**
 * Null when the daemon, measured once after the wait for it to be calm, is
 * within the idle budget, else why not. One pid throughout: a daemon that
 * died or restarted on the way cannot be read, and is refused.
 */
async function measure(ctx: Ctx): Promise<string | null> {
  const machine = await machineOf(ctx);
  const pid =
    machine === "box"
      ? (await read(ctx, "systemctl", mainPidArgs(ctx))).trim()
      : /\bpid = (\d+)/.exec(
          await read(ctx, "launchctl", ["print", `${await guiDomain(ctx)}/${ctx.paths.service}`]),
        )?.[1];
  if (pid === undefined || !/^[1-9]\d*$/.test(pid)) {
    return "the daemon is not running after the restart";
  }
  const { calm, seconds } = await waitForCalm(ctx, machine, pid);
  const waited = `the daemon ${calm ? "came to rest after" : "never came to rest in"} ${seconds} s of waiting`;
  const failure = await failureOf(() => measureAtRest(ctx, machine, pid, waited));
  return failure === null ? null : `${failure}; ${waited}`;
}

/**
 * Waits until the daemon is calm, CALM_READINGS readings in a row under
 * IDLE_CPU_PERCENT, or until CALM_LIMIT_MS has passed; says which, and the
 * whole seconds it took. A daemon whose CPU cannot be read is refused.
 */
async function waitForCalm(
  ctx: Ctx,
  machine: Machine,
  pid: string,
): Promise<{ calm: boolean; seconds: number }> {
  const started = ctx.clock.now();
  const waitedMs = () => ctx.clock.now() - started;
  const seconds = () => Math.round(waitedMs() / 1000);
  const reading = async (): Promise<number> => {
    let used: number | undefined;
    const failure = await failureOf(async () => {
      used = await cpuSeconds(ctx, machine, pid);
      return null;
    });
    if (used !== undefined) return used;
    throw new Refusal(
      `lost the daemon (pid ${pid}) ${seconds()} s into the wait for it to come to rest: it died or restarted, or cannot be read${failure === null ? "" : ` (${failure})`}`,
    );
  };
  let before = await reading();
  let calmReadings = 0;
  while (calmReadings < CALM_READINGS) {
    if (waitedMs() >= CALM_LIMIT_MS) return { calm: false, seconds: seconds() };
    await ctx.clock.sleep(CALM_READING_MS);
    const after = await reading();
    // To a thousandth: two ticks are 1 %, whatever floating point makes of their difference.
    const cpu = Number(cpuPercent(before, after, CALM_READING_MS).toFixed(3));
    calmReadings = cpu < IDLE_CPU_PERCENT ? calmReadings + 1 : 0;
    before = after;
  }
  return { calm: true, seconds: seconds() };
}

/** The measure itself: null when the daemon is within the idle budget, else why not. */
async function measureAtRest(
  ctx: Ctx,
  machine: Machine,
  pid: string,
  waited: string,
): Promise<string | null> {
  // CPU over the rest window, then memory at its end: what the daemon allocates, which
  // the budget holds, and its resident set beside it, for information.
  const before = await cpuSeconds(ctx, machine, pid);
  await ctx.clock.sleep(ctx.options.restMs);
  const after = await cpuSeconds(ctx, machine, pid);
  let kb: number | undefined;
  let resident: number | undefined;
  if (machine === "box") {
    const status = readOr(`/proc/${pid}/status`, "");
    kb = allocatedKb(machine, status);
    resident = statusKb(status, "VmRSS");
  } else {
    kb = allocatedKb(machine, await read(ctx, "footprint", footprintArgs(pid)));
    const rss = (await read(ctx, "ps", ["-o", "rss=", "-p", pid])).trim();
    resident = /^\d+$/.test(rss) ? Number(rss) : undefined;
  }
  if (kb === undefined || before === undefined || after === undefined) {
    return `cannot read the daemon's memory and CPU (pid ${pid})`;
  }

  const refused = memoryRefusal(machine, kb);
  if (refused !== null) return refused;
  const seconds = ctx.options.restMs / 1000;
  const cpu = cpuPercent(before, after, ctx.options.restMs);
  if (cpu >= IDLE_CPU_PERCENT) {
    return `the daemon uses ${cpu.toFixed(1)} % CPU at rest over ${seconds} s, at or above its ${IDLE_CPU_PERCENT} % budget`;
  }
  // The resident set is information only: unreadable, it is said so, never refused.
  const residentName = machine === "box" ? "VmRSS" : "RSS";
  const beside =
    resident === undefined
      ? `${residentName} unreadable`
      : `${residentName} ${(resident / 1024).toFixed(1)} MB`;
  ctx.io.out(
    `measured ${(kb / 1024).toFixed(1)} MB allocated (${beside}) and ${cpu.toFixed(1)} % CPU over ${seconds} s at rest (budget ${idleBudgetKb(machine) / 1024} MB allocated, under ${IDLE_CPU_PERCENT} %); ${waited}`,
  );
  return null;
}

/**
 * The machine's own idle budget, in kB. The machine is the one `machineOf` reads,
 * never the host's `process.platform`: a Release run from the box measures the Mac.
 */
function idleBudgetKb(machine: Machine): number {
  return machine === "box" ? IDLE_BUDGET_KB_BOX : IDLE_BUDGET_KB_MAC;
}

/** Null when `kb` the daemon allocates at rest is within `machine`'s idle budget, else why not. */
export function memoryRefusal(machine: Machine, kb: number): string | null {
  const budget = idleBudgetKb(machine);
  if (kb <= budget) return null;
  return `the daemon allocates ${(kb / 1024).toFixed(1)} MB at rest, above its ${budget / 1024} MB budget`;
}

/**
 * The memory a daemon allocates, in kB, from what the machine reports of it:
 * on the box its `/proc/<pid>/status` (`RssAnon`, its resident pages that are
 * no file's), on the Mac `footprint`'s output (`phys_footprint`, in bytes:
 * the kernel's physical footprint, the figure Activity Monitor's Memory
 * shows). Undefined when the output holds no such line.
 */
export function allocatedKb(machine: Machine, output: string): number | undefined {
  if (machine === "box") return statusKb(output, "RssAnon");
  const bytes = /^\s*phys_footprint:\s+(\d+) B$/m.exec(output)?.[1];
  return bytes === undefined ? undefined : Number(bytes) / 1024;
}

/** One `<field>: <n> kB` line of a /proc/<pid>/status, in kB. */
function statusKb(status: string, field: string): number | undefined {
  const found = new RegExp(`^${field}:\\s+(\\d+)\\s+kB$`, "m").exec(status)?.[1];
  return found === undefined ? undefined : Number(found);
}

/**
 * How the Mac's measurement asks `footprint` (in /usr/bin, no root for the
 * user's own process) for a pid's physical footprint: in bytes, its total
 * alone.
 */
function footprintArgs(pid: string): string[] {
  return ["-f", "bytes", "--noCategories", "-p", pid];
}

/** The CPU a process used between two `cpuSeconds` readings `ms` apart, in percent of one core. */
function cpuPercent(before: number, after: number, ms: number): number {
  return ms === 0 ? 0 : ((after - before) / (ms / 1000)) * 100;
}

/** The CPU time `pid` has used, in seconds: utime + stime on Linux, `ps -o time=` on macOS. */
async function cpuSeconds(ctx: Ctx, machine: Machine, pid: string): Promise<number | undefined> {
  if (machine === "box") {
    const stat = readOr(`/proc/${pid}/stat`, "");
    // Fields after the parenthesised command name; utime and stime are fields 14 and 15.
    const fields = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
    const utime = Number(fields[11]);
    const stime = Number(fields[12]);
    if (!Number.isFinite(utime) || !Number.isFinite(stime) || stat === "") return undefined;
    return (utime + stime) / LINUX_CLOCK_TICKS;
  }
  const time = (await read(ctx, "ps", ["-o", "time=", "-p", pid])).trim();
  // [[dd-]hh:]mm:ss[.ff]
  const parts = /^(?:(?:(\d+)-)?(\d+):)?(\d+):(\d+(?:\.\d+)?)$/.exec(time);
  if (!parts) return undefined;
  const [, days, hours, minutes, secs] = parts;
  return (
    Number(days ?? 0) * 86_400 + Number(hours ?? 0) * 3_600 + Number(minutes) * 60 + Number(secs)
  );
}

// --- pairing link ------------------------------------------------------------------------------

async function pairingLinkStep(ctx: Ctx): Promise<void> {
  if (ctx.options.dryRun) {
    ctx.io.out("would run agent-flow pair");
    return;
  }
  const outcome = await attempt(ctx, ctx.paths.currentBinary, ["pair"]);
  if (!outcome.ok)
    throw new Refusal(outcome.line.replace(ctx.paths.currentBinary, "agent-flow pair"));
  for (const line of outcome.stdout.split("\n")) if (line !== "") ctx.io.out(line);
}

// --- --rollback ------------------------------------------------------------------------------------

async function rollback(ctx: Ctx): Promise<void> {
  const { current, previous, opt } = ctx.paths;
  const from = linkTarget(current);
  const to = linkTarget(previous);
  if (from === null) throw new Refusal(`nothing is released at ${opt}`);
  if (to === null) {
    throw new Refusal(`no previous Release to roll back to (${previous} does not exist)`);
  }
  if (!existsSync(join(ctx.paths.release(to), MARKER))) {
    throw new Refusal(`the previous Release ${to} is missing from ${opt}`);
  }
  const failures = await goBack(ctx, to, from);
  if (failures.length > 0) throw new Refusal(failures.join("; "));
  ctx.io.out(
    ctx.options.dryRun
      ? "dry run: nothing was changed"
      : `rolled back: current -> ${to} (was ${from})`,
  );
}

// --- --on mac ------------------------------------------------------------------------------------------

/** The Mac's Release, over ssh, at this tree's commit (REL-7, EXE-4). */
async function onMac(ctx: Ctx): Promise<void> {
  if ((await read(ctx, "git", ["status", "--porcelain"])).trim() !== "") {
    throw new Refusal("the working tree has uncommitted changes; commit and push them first");
  }
  const commit = (await read(ctx, "git", ["rev-parse", "HEAD"])).trim();
  await read(ctx, "git", ["fetch", "--quiet", "origin"], CALL_TIMEOUT_MS * 5);
  const pushed = await read(ctx, "git", [
    "branch",
    "-r",
    "--contains",
    commit,
    "--list",
    "origin/*",
  ]);
  if (pushed.trim() === "") {
    throw new Refusal(`commit ${commit.slice(0, 12)} is not pushed to origin; push it first`);
  }
  const host = macHost(ctx);
  const onHost = async (args: string[], timeoutMs: number, remoteCwd?: string) => {
    ctx.io.out(
      `on ${host}: ${remoteCwd === undefined ? "" : `cd ${remoteCwd} && `}${args.join(" ")}`,
    );
    const outcome = await remote(host, args, {
      ...(remoteCwd === undefined ? {} : { remoteCwd }),
      timeoutMs,
      env: ctx.envs.own,
      cwd: ctx.repo,
      inherit: true,
    });
    if (!outcome.ok) throw new Refusal(outcome.line);
  };
  await onHost(["git", "-C", MAC_CLONE, "fetch", "--quiet", "origin"], CALL_TIMEOUT_MS * 5);
  await onHost(
    ["git", "-C", MAC_CLONE, "checkout", "--quiet", "--detach", commit],
    CALL_TIMEOUT_MS,
  );
  // Read just before the Release runs. Only a missing file is no line: any
  // other failure would let an old line pass for this run's.
  const before = await lastReleaseOnMac(ctx, host);
  if (!before.ok && !NO_SUCH_FILE.test(before.line)) {
    throw new Refusal(
      `cannot read the Mac's ${MAC_LAST_RELEASE} before its Release (${before.line}), so its outcome could not be told; re-run`,
    );
  }
  // In the clone: bun 1.4.0's `bun --cwd <dir> run` prints its usage and exits 0.
  await onHost(
    ["bun", "run", "release", ...(ctx.options.t3Service ? ["--t3-service"] : [])],
    REMOTE_RELEASE_TIMEOUT_MS,
    MAC_CLONE,
  );
  const version = await commitVersion(ctx);
  const after = await lastReleaseOnMac(ctx, host);
  // A new line naming this version, written by this run: its output streamed
  // (REL-7), so an exit 0 alone proves nothing (bun's usage exits 0).
  const unchanged = before.ok && after.ok && after.line === before.line;
  if (!after.ok || unchanged || !after.line.startsWith(`released ${version} at `)) {
    const read = !after.ok
      ? `reads nothing (${after.line})`
      : unchanged
        ? `still reads ${JSON.stringify(after.line.slice(0, 120))}`
        : `reads ${JSON.stringify(after.line.slice(0, 120))}`;
    throw new Refusal(
      `the Mac's Release exited 0, but its ${MAC_LAST_RELEASE} ${read}, not a new "released ${version} at …" line; read its output above`,
    );
  }
  ctx.io.out(`on ${host}: released ${version}`);
}

/** How `cat` on the Mac says the last-release line was never written. */
const NO_SUCH_FILE = /: No such file or directory$/;

/** A line read on the Mac, or the line its failed read printed. */
type MacLine = { ok: boolean; line: string };

/** The Mac's last-release line; a failed read (no file yet) is not a refusal. */
async function lastReleaseOnMac(ctx: Ctx, host: string): Promise<MacLine> {
  const outcome = await remote(host, ["cat", MAC_LAST_RELEASE], {
    timeoutMs: CALL_TIMEOUT_MS,
    env: ctx.envs.own,
    cwd: ctx.repo,
  });
  return outcome.ok ? { ok: true, line: outcome.stdout.trim() } : { ok: false, line: outcome.line };
}

/** The Mac's ssh host: the Instance config's `mac_host`, or `mac` (EXE-4). */
function macHost(ctx: Ctx): string {
  const path = ctx.paths.configFile;
  if (!existsSync(path)) return MAC_HOST;
  const host = configObject(path).mac_host;
  if (host === undefined) return MAC_HOST;
  if (typeof host !== "string" || !SSH_HOST.test(host)) {
    throw new Refusal(`mac_host in ${path} is not an ssh host name`);
  }
  return host;
}

if (import.meta.main) await runMain("release", main);
