// Tests for scripts/release.ts (REL-1 to REL-8, SCR-5): the whole Release,
// its body in-process with testIo and a fake clock, over a temp git repo copied from
// scripts/fixtures/release/repo/. Most runs are dev Releases, under
// --prefix <tmp> with --binary <prebuilt>; the live paths run with HOME set
// to a temp dir. Every program but git is EXE-6's fake on a PATH that holds
// nothing else: claude, codex, systemctl, systemd-run, launchctl, tailscale,
// ssh, uname (which machine), id, defaults, t3, curl, ps and footprint. Each
// Release's prebuilt binary is a fake of its own, which knows its version; it,
// claude and codex also record the environment they ran in. On the box the
// measurement reads a real process's RssAnon, VmRSS and CPU (a `sleep` at
// rest, a bun holding 48 MB, or a busy `sh` loop the test starts and stops),
// so the budget is measured for real; on the Mac `footprint` is faked too.
// The clock is a fake one: no wait for a calm daemon, and no rest before the
// measure, really sleeps. A busy process is waited on until it has really used
// the CPU a reading needs.
// Every dev run is checked to touch nothing outside its prefix.
import { afterAll, beforeEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import {
  chmodSync,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { type Answer, FAKES_ENV, readLog, writeFake, writeScript } from "../test/fakes/fake.ts";
import { run, shellQuote } from "./lib/exec.ts";
import { testIo } from "./lib/io.ts";
import {
  API_PORT,
  allocatedKb,
  BLOCK_BEGIN,
  BLOCK_END,
  CALM_LIMIT_MS,
  CALM_READING_MS,
  CALM_READINGS,
  type Clock,
  DEV_API_PORT,
  DEV_PROTOTYPE_PORT,
  DEV_T3_PORT,
  DEV_T3_UNIT,
  IDLE_BUDGET_KB_BOX,
  IDLE_BUDGET_KB_MAC,
  MAC_HOST,
  MODE_VAR,
  main,
  memoryRefusal,
  PROTOTYPE_PORT,
  runRelease,
  TEST_API_PORT_VAR,
  TEST_MODE,
  TEST_PROTOTYPE_PORT_VAR,
} from "./release.ts";

const FIXTURE = join(import.meta.dir, "fixtures/release/repo");
/** This repo's own licence, which the fixture repo carries too. */
const LICENSE = join(import.meta.dir, "../LICENSE");
/** The box's own Tailscale address, made up. */
const BOX_IP = "100.64.0.7";
/** The login Tailscale gives this machine, made up. */
const LOGIN = "someone@example.com";
/** How the Release asks Tailscale for it, before any step. */
const LOGIN_READ = "status --json --peers=false";
/** What `tailscale status` says of a machine a user signed in, and of a tagged one. */
const SIGNED_IN = { Self: { UserID: 7 }, User: { "7": { ID: 7, LoginName: LOGIN } } };
const TAGGED = {
  Self: { UserID: 8, Tags: ["tag:example"] },
  User: { "8": { ID: 8, LoginName: "tagged-devices" } },
};
const FAKE = join(import.meta.dir, "../test/fakes/fake.ts");
const PROGRAMS = [
  "journalctl",
  "systemctl",
  "systemd-run",
  "launchctl",
  "tailscale",
  "ssh",
  "uname",
  "id",
  "defaults",
  "t3",
  "curl",
  "ps",
  "footprint",
];
const PAIR_LINK =
  "https://board.agent-flow.basalticware.com/environments/add#https://agent-flow.tailce967b.ts.net&K7Q2-9XPM";
const RE_READ =
  "After compaction, only in a thread already attached to the personal `agent-flow` tool (identified by its brief or registration), run `agent-flow whoami` first and re-read the role skill and brief it names. This rule does not apply to Basalticware’s `agentflow` or ordinary threads.";
const SERVE_SKIPPED = "skipped serve under --prefix: a dev Release leaves tailscale serve as it is";
const T3_RUNTIME = ".t3/userdata/server-runtime.json";
/** The Mac's Release as ssh is asked for it: in the clone, never `bun --cwd` (bun 1.4.0 prints its usage). */
const RELEASE_RUN = "cd -- 'Projects/personal/agent-flow' && exec 'bun' 'run' 'release'";
/** The Mac's last-release line, read before its Release and after it exits 0. */
const MAC_MARKER = ".local/state/agent-flow/last-release";
const MARKER_READ = `'cat' '${MAC_MARKER}'`;
/** A T3 server's pid that `ps` finds alive; any other pid is dead. */
const APP_PID = 7777;
/** The T3 step's line once `t3 status` reads the service installed with both routes off. */
const T3_SET_UP =
  "set up t3 service 0.1.15 (t3 service install; t3 status reads service installed at t3@0.1.15, T3 Connect off, Local network off)";
/** Every `t3` call of a T3 step that installs the service. */
const T3_INSTALLS = ["--version", "status --json", "service install", "status --json"];
const T3_SKIPPED =
  "skipped t3 service: pass --t3-service to set it up or update it, once the t3 up build probe has passed (ADR 0034)";
/** A release run's wait for check and its rest before the measurement. */
const FAST = ["--check-ms", "0", "--rest-ms", "0"];
/** What the environment of the test's caller holds that a dev Release must not pass on. */
const LEAKS = {
  CLAUDE_CONFIG_DIR: "/real-home/.claude",
  CODEX_HOME: "/real-home/.codex",
  XDG_CONFIG_HOME: "/real-home/.config",
  XDG_DATA_DIRS: "/usr/local/share:/usr/share",
  CLAUDE_CODE_ENTRYPOINT: "cli",
  SOME_TOKEN: "secret",
};
/** What a dev Release passes on to claude, codex and agent-flow. */
const PASSED = { LANG: "C.UTF-8", LC_ALL: "C.UTF-8", TERM: "xterm-256color" };
/** The home-like variables a dev Release sets under its prefix. */
const HOMES = [
  "HOME",
  "CLAUDE_CONFIG_DIR",
  "CODEX_HOME",
  "XDG_CONFIG_HOME",
  "XDG_DATA_HOME",
  "XDG_STATE_HOME",
  "XDG_CACHE_HOME",
];
/** What `sh` adds to the environment a wrapper records, by itself. */
const SHELL_ADDED = ["PWD", "OLDPWD", "SHLVL", "_"];

// Each run spawns a dozen fakes; a busy box makes that slow, never wrong.
setDefaultTimeout(60_000);

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
const pids: number[] = [];
afterAll(() => {
  for (const pid of pids) stop(pid);
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});
function stop(pid: number): void {
  try {
    process.kill(pid);
  } catch {}
}

/** Starts `program args…` through exec and finds its pid in /proc by `marker`, one of its args. */
async function startProcess(program: string, args: string[], marker: string): Promise<number> {
  void run({ program, args, timeoutMs: 3_600_000, env: { PATH: "/usr/bin:/bin" } });
  for (let i = 0; i < 250; i++) {
    for (const entry of readdirSync("/proc")) {
      if (!/^\d+$/.test(entry)) continue;
      let argv: string[];
      try {
        argv = readFileSync(`/proc/${entry}/cmdline`, "utf8").split("\0");
      } catch {
        continue;
      }
      if (basename(argv[0] ?? "") === basename(program) && argv.includes(marker)) {
        pids.push(Number(entry));
        return Number(entry);
      }
    }
    await Bun.sleep(20);
  }
  throw new Error(`${program} never showed in /proc`);
}

/** A real process at rest (`sleep`, its duration its marker), whose memory and CPU the box's measurement reads. */
let restingPid = 0;
async function restingProcess(): Promise<number> {
  if (restingPid === 0) {
    const duration = `${3000 + Math.floor(Math.random() * 1000)}.${Date.now() % 1000}`;
    restingPid = await startProcess("sleep", [duration], duration);
  }
  return restingPid;
}

/**
 * A real process at rest that allocates far above the 20 MB budget: bun holding
 * 48 MB it wrote, its last argument its marker. Returned once the 48 MB are resident.
 */
let hungryPid = 0;
async function hungryProcess(): Promise<number> {
  if (hungryPid === 0) {
    const marker = `release-test-hungry-${process.pid}-${Date.now()}`;
    const code = "globalThis.held = Buffer.alloc(48 << 20, 1); setInterval(() => {}, 1 << 30);";
    const pid = await startProcess(process.execPath, ["-e", code, marker], marker);
    for (let i = 0; statusKb(pid, "RssAnon") < 48 * 1024; i++) {
      if (i === 250) throw new Error(`bun ${pid} never held 48 MB`);
      await Bun.sleep(20);
    }
    hungryPid = pid;
  }
  return hungryPid;
}

/** One field of a live process's /proc/<pid>/status, in kB. */
function statusKb(pid: number, field: string): number {
  const found = new RegExp(`^${field}:\\s+(\\d+) kB$`, "m").exec(
    readFileSync(`/proc/${pid}/status`, "utf8"),
  )?.[1];
  if (found === undefined) throw new Error(`no ${field} for ${pid}`);
  return Number(found);
}

/** A real process busy at rest: a shell loop, its $0 its marker. */
async function busyProcess(): Promise<number> {
  const marker = `release-test-busy-${process.pid}-${Date.now()}`;
  return await startProcess("sh", ["-c", "while :; do :; done", marker], marker);
}

/** The CPU time a live process has used, in clock ticks of 10 ms. */
function cpuTicks(pid: number): number {
  const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
  const fields = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
  return Number(fields[11]) + Number(fields[12]);
}

/** Once a busy process has used 30 ms more CPU: above 1 % of any sleep of the Release's under 3 s. */
async function burn(pid: number): Promise<void> {
  const until = cpuTicks(pid) + 3;
  while (cpuTicks(pid) < until) await Bun.sleep(5);
}

/**
 * The clock every Release here paces its measurement by: a sleep ends at
 * once, its time added to `now`. `during` stands for what the daemon does
 * while the `nth` sleep (from 1), of `ms`, passes.
 */
class FakeClock implements Clock {
  readonly slept: number[] = [];
  during: (nth: number, ms: number) => void | Promise<void> = () => {};
  private at = 0;
  now(): number {
    return this.at;
  }
  async sleep(ms: number): Promise<void> {
    this.slept.push(ms);
    this.at += ms;
    await this.during(this.slept.length, ms);
  }
}
let clock = new FakeClock();
/** The sleeps of a daemon calm at once: five readings. */
const CALM_AT_ONCE = [2_000, 2_000, 2_000, 2_000, 2_000];
/** How a daemon calm at once is said to have come to rest. */
const RESTED = "the daemon came to rest after 10 s of waiting";

interface World {
  repo: string;
  /** The --prefix of a dev Release, and the HOME of a live one. */
  home: string;
  /** HOME in a dev Release's environment: the real home, which it must leave as it found it. */
  realHome: string;
  /** What the test itself put in the real home, relative to it. */
  seeded: string[];
  bin: string;
  /** The PATH the daemon's units should carry: `bin` unless a test dirties the releasing PATH. */
  unitPath: string;
  fakes: string;
  env: Record<string, string>;
}

let w: World;

beforeEach(async () => {
  clock = new FakeClock();
  const root = temp("release-test-");
  const repo = join(root, "repo");
  const bin = join(root, "bin");
  const gitHome = join(root, "git-home");
  mkdirSync(gitHome);
  cpSync(FIXTURE, repo, { recursive: true });
  cpSync(LICENSE, join(repo, "LICENSE"));
  const gitPath = Bun.which("git");
  if (gitPath === null) throw new Error("these tests need git on PATH");
  mkdirSync(bin);
  symlinkSync(gitPath, join(bin, "git"));
  mkdirSync(join(root, "real-home"));
  w = {
    repo,
    home: join(root, "home"),
    realHome: join(root, "real-home"),
    seeded: [],
    bin,
    unitPath: bin,
    fakes: join(root, "fakes"),
    env: {
      PATH: bin,
      HOME: join(root, "real-home"),
      [FAKES_ENV]: join(root, "fakes"),
      GIT_CONFIG_NOSYSTEM: "1",
      GIT_CONFIG_GLOBAL: join(gitHome, "gitconfig"),
      GIT_AUTHOR_NAME: "Fixture",
      GIT_AUTHOR_EMAIL: "fixture@example.invalid",
      GIT_COMMITTER_NAME: "Fixture",
      GIT_COMMITTER_EMAIL: "fixture@example.invalid",
      ...LEAKS,
      ...PASSED,
    },
  };
  for (const name of PROGRAMS) writeFake(bin, name);
  for (const name of ["claude", "codex"]) envFake(name);
  t3StartingSystemdRun();
  t3InstallingService();
  sshReleasing();
  await git("init", "--quiet", "--initial-branch=main");
  await commitAll("fixture");
  boxScripts(await restingProcess());
}, 60_000);

/**
 * EXE-6's fake named `name`, behind a wrapper that first records the
 * environment it was given. The fakes' directory is written into the wrapper,
 * so a Release that passes on no AGENT_FLOW_TEST_FAKES still reaches it. After
 * a `plugin install`, `update` or `add` that exits 0, when the fakes'
 * directory holds `<name>-after.tmpl`, it becomes the fake's script with
 * `@VERSION@` replaced by the Release `current` names: the plugin installed.
 */
function envFake(name: string): string {
  const path = join(w.bin, name);
  const env = Bun.which("env", { PATH: "/usr/bin:/bin" });
  if (env === null) throw new Error("these tests need env in /usr/bin or /bin");
  const fakes = shellQuote(w.fakes);
  writeFileSync(
    path,
    `#!/bin/sh\n${shellQuote(env)} > ${fakes}/${name}.env\nfor d in "$CLAUDE_CONFIG_DIR" "$CODEX_HOME"; do [ -z "$d" ] || [ -d "$d" ] || echo "$d" >> ${fakes}/${name}.missing-home; done\n${FAKES_ENV}=${fakes} ${shellQuote(process.execPath)} ${shellQuote(FAKE)} ${name} "$@"\ncode=$?\nif [ $code -eq 0 ] && [ -e ${fakes}/${name}-after.tmpl ]; then case "$1 $2" in "plugin install"|"plugin update"|"plugin add") v=$(${shellQuote(tool("readlink"))} "$HOME/.local/opt/agent-flow/current") && ${shellQuote(tool("sed"))} "s/@VERSION@/$v/g" ${fakes}/${name}-after.tmpl > ${fakes}/${name}.json ;; esac; fi\nexit $code\n`,
  );
  chmodSync(path, 0o755);
  return path;
}

/** A system tool the wrappers run, from /usr/bin or /bin. */
function tool(name: string): string {
  const path = Bun.which(name, { PATH: "/usr/bin:/bin" });
  if (path === null) throw new Error(`these tests need ${name} in /usr/bin or /bin`);
  return path;
}

/**
 * `systemd-run` that, asked for a unit running `t3 serve --base-dir <dir>`,
 * first writes <dir>/userdata/environment-id as T3 does when it starts,
 * unless the fakes' directory holds `t3-silent`; then EXE-6's fake.
 */
function t3StartingSystemdRun(): void {
  const fakes = shellQuote(w.fakes);
  const fake = `${shellQuote(process.execPath)} ${shellQuote(FAKE)}`;
  const mkdir = Bun.which("mkdir", { PATH: "/usr/bin:/bin" });
  if (mkdir === null) throw new Error("these tests need mkdir in /usr/bin or /bin");
  writeFileSync(
    join(w.bin, "systemd-run"),
    `#!/bin/sh\nnext=\nfor a in "$@"; do\n  if [ -n "$next" ] && [ ! -e ${fakes}/t3-silent ]; then ${shellQuote(mkdir)} -p "$a/userdata" && printf 'env-dev\\n' > "$a/userdata/environment-id"; fi\n  next=\n  [ "$a" = "--base-dir" ] && next=1\ndone\nexec ${fake} systemd-run "$@"\n`,
  );
  chmodSync(join(w.bin, "systemd-run"), 0o755);
}

/**
 * `t3` whose `service install`, once it succeeds, makes every later call
 * answer from the fake `t3-installed`'s script when the fakes' directory
 * holds one, as the real service's status changes; all calls log as `t3`.
 */
function t3InstallingService(): void {
  const fakes = shellQuote(w.fakes);
  const fake = `${shellQuote(process.execPath)} ${shellQuote(FAKE)}`;
  const cp = Bun.which("cp", { PATH: "/usr/bin:/bin" });
  if (cp === null) throw new Error("these tests need cp in /usr/bin or /bin");
  writeFileSync(
    join(w.bin, "t3"),
    `#!/bin/sh\n${FAKES_ENV}=${fakes} ${fake} t3 "$@"\ncode=$?\nif [ $code -eq 0 ] && [ "$1 $2" = "service install" ] && [ -e ${fakes}/t3-installed.json ]; then ${shellQuote(cp)} ${fakes}/t3-installed.json ${fakes}/t3.json; fi\nexit $code\n`,
  );
  chmodSync(join(w.bin, "t3"), 0o755);
}

/**
 * `ssh` whose call running the Mac's Release (its command names `'run' 'release'`),
 * once it succeeds, makes every later call answer from the fake
 * `ssh-after`'s script when the fakes' directory holds one; all log as `ssh`.
 */
function sshReleasing(): void {
  const fakes = shellQuote(w.fakes);
  const fake = `${shellQuote(process.execPath)} ${shellQuote(FAKE)}`;
  const cp = Bun.which("cp", { PATH: "/usr/bin:/bin" });
  if (cp === null) throw new Error("these tests need cp in /usr/bin or /bin");
  writeFileSync(
    join(w.bin, "ssh"),
    `#!/bin/sh\n${FAKES_ENV}=${fakes} ${fake} ssh "$@"\ncode=$?\ncase "$4" in *"'run' 'release'"*) if [ $code -eq 0 ] && [ -e ${fakes}/ssh-after.json ]; then ${shellQuote(cp)} ${fakes}/ssh-after.json ${fakes}/ssh.json; fi ;; esac\nexit $code\n`,
  );
  chmodSync(join(w.bin, "ssh"), 0o755);
}

/** The fake `name`, which first runs the shell line `act` when its first argument is `first`. */
function whenRun(name: string, first: string, act: string): void {
  writeFileSync(
    join(w.bin, name),
    `#!/bin/sh\nif [ "$1" = ${shellQuote(first)} ]; then ${act}; fi\n${FAKES_ENV}=${shellQuote(w.fakes)} exec ${shellQuote(process.execPath)} ${shellQuote(FAKE)} ${name} "$@"\n`,
  );
  chmodSync(join(w.bin, name), 0o755);
}

/** The line of a Release stopped at `step` by the file of the Allowed login. */
function badLogin(step: string, wrong: string): string {
  const path = home(".config/agent-flow/allowed-login");
  return `release: ${step}: ${path} ${wrong}, so the daemon would refuse everyone; write the one Tailscale login to let through, alone on a line, in ${path}, then re-run`;
}

/** The Mac's `ps`: the desktop app's pid, and the daemon's CPU time and resident set. */
function macPs(time: string, rssKb = 20480): void {
  script("ps", [
    { argv: ["-o", "pid=", "-p", String(APP_PID)], stdout: `${APP_PID}\n` },
    { argv: ["-o", "time=", "-p", "4242"], stdout: `${time}\n` },
    { argv: ["-o", "rss=", "-p", "4242"], stdout: `${rssKb}\n` },
  ]);
}

/** The Mac's daemon's physical footprint, `bytes`, as `footprint -f bytes --noCategories` prints it. */
function footprintOf(bytes: number | string): void {
  script("footprint", [
    {
      argv: FOOTPRINT_ARGS,
      stdout: [
        "======================================================================",
        `agent-flow [4242]: 64-bit    Footprint: ${bytes} B (16384 bytes per page)`,
        "======================================================================",
        "",
        "Auxiliary data:",
        `    phys_footprint: ${bytes} B`,
        "    phys_footprint_peak: 57983672 B",
        "",
      ].join("\n"),
    },
  ]);
}

/** The environment the fake named `name` last ran in. */
function envOf(name: string): Record<string, string> {
  const env: Record<string, string> = {};
  for (const line of readFileSync(join(w.fakes, `${name}.env`), "utf8").split("\n")) {
    const eq = line.indexOf("=");
    if (eq > 0) env[line.slice(0, eq)] = line.slice(eq + 1);
  }
  return env;
}

async function git(...args: string[]): Promise<string> {
  const outcome = await run({ program: "git", args, timeoutMs: 30_000, env: w.env, cwd: w.repo });
  if (!outcome.ok) throw new Error(outcome.line);
  return outcome.stdout.trim();
}

async function commitAll(message: string): Promise<string> {
  await git("add", "-A");
  await git("commit", "--quiet", "--allow-empty", "-m", message);
  return await version();
}

/** The version a Release of the clean tree at HEAD takes. */
async function version(): Promise<string> {
  return `0.1.0-${await git("rev-parse", "--short=12", "HEAD")}`;
}

function script(name: string, answers: Answer[]): void {
  writeScript(w.fakes, name, { answers });
}

/**
 * The prebuilt binary of one Release: a fake of its own name, which says
 * `agent-flow <says>` to --version, passes or fails `check`, and prints the
 * pairing link.
 */
function binaryFor(v: string, options: { check?: "pass" | "fail"; says?: string } = {}): string {
  const name = `af-${v}${options.check === "fail" ? "-bad" : ""}`;
  script(name, [
    options.check === "fail"
      ? { argv: ["check"], fail: "agent-flow check: the daemon answers at another version" }
      : { argv: ["check"], stdout: "pass\n" },
    { argv: ["--version"], stdout: `agent-flow ${options.says ?? v}\n` },
    { argv: ["pair"], stdout: `${PAIR_LINK}\n` },
  ]);
  return envFake(name);
}
function binaryCalls(v: string, bad = false): string[] {
  return calls(`af-${v}${bad ? "-bad" : ""}`);
}

/** The fakes' answers on the box, nothing installed yet. */
function boxScripts(pid: number): void {
  script("uname", [{ argv: ["-s"], stdout: "Linux\n" }]);
  servicePid(pid);
  script("systemd-run", [{ argv: ["**"] }]);
  script("curl", [{ argv: ["**"] }]); // the dev T3 answers
  ownTailscale({});
  installedAt(null);
}

/**
 * This machine's Tailscale: its serve config, its own IPv4 address as
 * `tailscale ip -4` prints it, and its status.
 */
function ownTailscale(
  serve: object,
  address: Answer = { argv: [], stdout: `${BOX_IP}\n` },
  status: Answer = { argv: [], stdout: JSON.stringify(SIGNED_IN) },
): void {
  script("tailscale", [
    { ...status, argv: LOGIN_READ.split(" ") },
    { argv: ["serve", "status", "--json"], stdout: JSON.stringify(serve) },
    { ...address, argv: ["ip", "-4"] },
    { argv: ["**"] },
  ]);
}

/** The pid systemd names for the dev and the live unit. */
function servicePid(pid: number): void {
  script("systemctl", [
    {
      argv: ["--user", "show", "-p", "MainPID", "--value", "agent-flow-dev.service"],
      stdout: `${pid}\n`,
    },
    {
      argv: ["--user", "show", "-p", "MainPID", "--value", "agent-flow.service"],
      stdout: `${pid}\n`,
    },
    { argv: ["**"] },
  ]);
}

/**
 * The plugin's marketplaces and installs as claude and codex list them, at
 * `v` (none when null); after an install, update or add that exits 0 they
 * list the Release `current` names, unless `installs` is false.
 */
function installedAt(
  v: string | null,
  failing: Answer[] = [],
  installs = true,
  enabledAfter = true,
): void {
  const answers = (at: string | null, codexRoot: string | null, enabled = true) => {
    const claudeMarkets = at === null ? [] : [{ name: "agent-flow", source: "directory" }];
    const claudePlugins =
      at === null ? [] : [{ id: "agent-flow@agent-flow", scope: "user", version: at, enabled }];
    const codexMarkets = {
      marketplaces:
        codexRoot === null
          ? []
          : [
              {
                name: "agent-flow",
                root: codexRoot,
                marketplaceSource: { sourceType: "local", source: codexRoot },
              },
            ],
    };
    const codexPlugins = {
      installed:
        at === null
          ? []
          : [{ pluginId: "agent-flow@agent-flow", installed: true, enabled, version: at }],
    };
    return {
      claude: [
        {
          argv: ["plugin", "marketplace", "list", "--json"],
          stdout: JSON.stringify(claudeMarkets),
        },
        { argv: ["plugin", "list", "--json"], stdout: JSON.stringify(claudePlugins) },
        ...failing,
        { argv: ["**"] },
      ],
      codex: [
        { argv: ["plugin", "marketplace", "list", "--json"], stdout: JSON.stringify(codexMarkets) },
        { argv: ["plugin", "list", "--json"], stdout: JSON.stringify(codexPlugins) },
        { argv: ["**"] },
      ],
    };
  };
  const now = answers(v, v === null ? null : opt(v));
  script("claude", now.claude);
  script("codex", now.codex);
  for (const name of ["claude", "codex"] as const) {
    rmSync(join(w.fakes, `${name}-after.tmpl`), { force: true });
  }
  if (!installs) return;
  const after = answers("@VERSION@", opt("@VERSION@"), enabledAfter);
  for (const name of ["claude", "codex"] as const) {
    writeFileSync(join(w.fakes, `${name}-after.tmpl`), JSON.stringify({ answers: after[name] }));
  }
}

/** `t3 status --json` as the Mac's t3 0.1.16 printed it, read over `ssh mac` on 2026-12-14. */
interface T3StatusJson {
  service: {
    supported: boolean;
    installed: boolean;
    installedVersion: string | null;
    otherBaseDir: string | null;
  };
  /** Optional: a missing key must read as null does. */
  connect?: { enabled: boolean; revoked: boolean } | null;
  lan: { enabled: boolean; inheritedDefault: boolean; hostOverride?: string | null };
}
const MAC_T3_STATUS: T3StatusJson = {
  service: {
    supported: true,
    installed: true,
    installedVersion: "0.1.16",
    otherBaseDir: null,
  },
  connect: {
    enabled: false,
    revoked: false,
  },
  lan: {
    enabled: false,
    inheritedDefault: false,
    hostOverride: null,
  },
};

/** What a test's `t3 status --json` changes from the Mac's; no installedVersion is not installed. */
interface T3Status {
  installedVersion?: string;
  connect?: boolean | null;
  lan?: boolean;
  hostOverride?: string;
}
function t3Status(status: T3Status): string {
  const real = structuredClone(MAC_T3_STATUS);
  real.service.installed = status.installedVersion !== undefined;
  real.service.installedVersion = status.installedVersion ?? null;
  if (status.connect === null) real.connect = null;
  else real.connect = { enabled: status.connect ?? false, revoked: false };
  real.lan.enabled = status.lan ?? false;
  real.lan.hostOverride = status.hostOverride ?? null;
  return JSON.stringify(real);
}

/**
 * The fakes' answers on the Mac, and T3's runtime file in the real home (a
 * dev Release's) and in the temp home (a live Release's).
 */
function macScripts(options: {
  appServer: boolean;
  /** true: the service is installed at the app's version; a string: at that older one. */
  t3Installed: boolean | string;
  /** What `t3 service install` leaves; "nothing" leaves the status as it was. */
  afterInstall?: T3Status | "nothing";
  rssKb?: number;
  /** The daemon's physical footprint, in bytes, as `footprint` reports it. */
  footprintBytes?: number;
}): void {
  const runtime = JSON.stringify({
    version: 1,
    host: "127.0.0.1",
    port: 3773,
    serverVersion: "0.1.15",
  });
  for (const dir of [w.realHome, w.home]) {
    mkdirSync(join(dir, ".t3/userdata"), { recursive: true });
    writeFileSync(join(dir, ".t3/userdata/server-runtime.json"), runtime);
  }
  if (!w.seeded.includes(T3_RUNTIME)) w.seeded.push(T3_RUNTIME);
  script("uname", [{ argv: ["-s"], stdout: "Darwin\n" }]);
  script("id", [{ argv: ["-u"], stdout: "501\n" }]);
  script("launchctl", [
    { argv: ["print", "gui/501/agent-flow-dev"], stdout: "state = running\n\tpid = 4242\n" },
    { argv: ["print", "gui/501/agent-flow"], stdout: "state = running\n\tpid = 4242\n" },
    { argv: ["**"] },
  ]);
  macPs("0:00.05", options.rssKb);
  footprintOf(options.footprintBytes ?? 16 * 1024 * 1024);
  script("defaults", [{ argv: ["read", "**"], stdout: "0.1.15\n" }]);
  script("t3", [
    { argv: ["--version"], stdout: "t3 v0.1.15\n" },
    {
      argv: ["status", "--json"],
      stdout: t3Status(
        options.t3Installed === true
          ? { installedVersion: "0.1.15" }
          : options.t3Installed === false
            ? {}
            : { installedVersion: options.t3Installed },
      ),
    },
    { argv: ["service", "install"], stdout: "Service installed · t3@0.1.15\n" },
    { argv: ["service", "restart"], stdout: "Restarted the T3 Code service on t3@0.1.15.\n" },
  ]);
  // What `t3 status --json` reads once `t3 service install` has run.
  const after = options.afterInstall ?? { installedVersion: "0.1.15" };
  rmSync(join(w.fakes, "t3-installed.json"), { force: true });
  if (after !== "nothing") {
    writeScript(w.fakes, "t3-installed", {
      answers: [
        { argv: ["--version"], stdout: "t3 v0.1.15\n" },
        { argv: ["status", "--json"], stdout: t3Status(after) },
        { argv: ["service", "restart"], stdout: "Restarted the T3 Code service on t3@0.1.15.\n" },
      ],
    });
  }
  script(
    "curl",
    options.appServer
      ? [{ argv: ["**"] }]
      : [{ argv: ["**"], exit: 7, stderr: "curl: (7) Failed to connect" }],
  );
}

/**
 * One Release, in-process. With --prefix its HOME is the real home, and
 * every such run must touch nothing outside the prefix; without, its HOME is
 * the temp home.
 */
async function release(...argv: string[]) {
  const dev = argv.includes("--prefix");
  const io = testIo({ cwd: w.repo, env: dev ? w.env : { ...w.env, HOME: w.home } });
  const code = await runRelease(argv, io, clock);
  if (dev) expectPrefixOnly();
  return { code, stdout: io.stdout, stderr: io.stderr };
}

/** A dev Release of HEAD, with a binary that passes. */
async function prefixed(...argv: string[]) {
  return await prefixedWith(binaryFor(await version()), ...argv);
}
async function prefixedWith(binary: string, ...argv: string[]) {
  return await release("--prefix", w.home, "--binary", binary, ...FAST, ...argv);
}
/** The same, resting `restMs` before its measure. */
async function prefixedFor(binary: string, restMs: number) {
  return await release(
    ...["--prefix", w.home, "--binary", binary],
    ...["--check-ms", "0", "--rest-ms", String(restMs)],
  );
}

/** A live Release of HEAD: its HOME is the temp home, and it rests the full 10 s (of the fake clock). */
async function live(...argv: string[]) {
  return await release("--binary", binaryFor(await version()), "--check-ms", "0", ...argv);
}

/** The dev daemon's transient unit, as systemd-run is asked for it. */
function devSystemdRun(): string {
  return [
    "--user",
    "--unit=agent-flow-dev.service",
    `--description=agent-flow dev daemon (${w.home})`,
    "--property=MemoryMax=64M",
    "--property=Restart=always",
    "--property=RestartSec=5",
    `--setenv=HOME=${w.home}`,
    "--setenv=AGENT_FLOW_MODE=test",
    `--setenv=AGENT_FLOW_TEST_API_PORT=${DEV_API_PORT}`,
    `--setenv=AGENT_FLOW_TEST_PROTOTYPE_PORT=${DEV_PROTOTYPE_PORT}`,
    `--setenv=PATH=${w.unitPath}`,
    opt("current/bin/agent-flow"),
    "daemon",
  ].join(" ");
}
/** The dev T3's transient unit, as systemd-run is asked for it. */
function devT3SystemdRun(): string {
  return [
    "--user",
    `--unit=${DEV_T3_UNIT}`,
    `--description=T3 for the agent-flow dev daemon (${w.home})`,
    "--property=Restart=always",
    "--property=RestartSec=5",
    `--setenv=HOME=${w.home}`,
    `--setenv=T3CODE_HOME=${home(".t3")}`,
    `--setenv=PATH=${w.unitPath}`,
    join(w.bin, "t3"),
    "serve",
    "--base-dir",
    home(".t3"),
    "--host",
    "127.0.0.1",
    "--port",
    String(DEV_T3_PORT),
    "--no-browser",
  ].join(" ");
}
/** One dev restart's systemd-run calls: T3 first, then the daemon. */
function devRuns(): string[] {
  return [devT3SystemdRun(), devSystemdRun()];
}
const DEV_STOPS = [
  "--user stop agent-flow-dev.service",
  "--user reset-failed agent-flow-dev.service",
  "--user stop t3-dev.service",
  "--user reset-failed t3-dev.service",
];
const DEV_RESTART_DRY =
  "would run systemctl --user stop agent-flow-dev.service t3-dev.service, then systemd-run --user --unit=t3-dev.service … and systemd-run --user --unit=agent-flow-dev.service …";
const DEV_SYSTEMCTL = [...DEV_STOPS, "--user show -p MainPID --value agent-flow-dev.service"];

/**
 * Every call a dev Release made to a service manager, tailscale or t3 is one
 * of the dev forms, naming only agent-flow-dev; every path claude and codex
 * were given lies under the prefix; claude, codex and agent-flow got only
 * PASSED, the home-like variables (under the prefix) and, for agent-flow, the
 * test Instance's; the real home holds only what the test put there.
 */
function expectPrefixOnly(): void {
  expect(underRealHome()).toEqual([...w.seeded].sort());
  for (const file of existsSync(w.fakes) ? readdirSync(w.fakes) : []) {
    if (!file.endsWith(".env")) continue;
    const allowed = [...Object.keys(PASSED), "PATH", ...HOMES, ...SHELL_ADDED];
    if (file.startsWith("af-")) allowed.push(MODE_VAR, TEST_API_PORT_VAR, TEST_PROTOTYPE_PORT_VAR);
    const env = envOf(file.slice(0, -4));
    expect(Object.keys(env).filter((key) => !allowed.includes(key))).toEqual([]);
    for (const key of HOMES) expect(`${key}=${env[key]}`).toStartWith(`${key}=${w.home}`);
  }
  expect(calls("systemctl").filter((c) => !DEV_SYSTEMCTL.includes(c))).toEqual([]);
  expect(calls("systemd-run").filter((c) => !devRuns().includes(c))).toEqual([]);
  expect(calls("launchctl")).toEqual([]);
  expect(calls("tailscale")).toEqual([]);
  expect(calls("t3")).toEqual([]);
  for (const name of ["claude", "codex"]) {
    for (const call of calls(name)) {
      for (const path of call.match(/\/\S+/g) ?? []) expect(path).toStartWith(`${w.home}/`);
    }
  }
}

/**
 * Every file under the real home, relative and sorted. The service-manager
 * fakes run in the Release's own environment, whose HOME is the real home,
 * and bun, which runs them, keeps its transpile cache there
 * (.bun/install/cache): that is the fakes' runtime, not the Release, so it
 * is left out.
 */
function underRealHome(): string[] {
  const found: string[] = [];
  const walk = (rel: string) => {
    for (const name of readdirSync(join(w.realHome, rel))) {
      const child = rel === "" ? name : `${rel}/${name}`;
      if (rel === "" && name === ".bun") continue;
      if (lstatSync(join(w.realHome, child)).isDirectory()) walk(child);
      else found.push(child);
    }
  };
  walk("");
  return found.sort();
}

function home(rel: string): string {
  return join(w.home, rel);
}
function text(rel: string): string {
  return readFileSync(home(rel), "utf8");
}
function mode(rel: string): number {
  return statSync(home(rel)).mode & 0o777;
}
function opt(rel = ""): string {
  return home(join(".local/opt/agent-flow", rel));
}
function calls(name: string): string[] {
  return readLog(w.fakes, name).map((argv) => argv.join(" "));
}
function forget(...names: string[]): void {
  for (const name of names) rmSync(join(w.fakes, `${name}.log`), { force: true });
}
/** What the Release wrote under the home; bun's own cache from a fake is not the Release's. */
function writtenUnderHome(): string[] {
  if (!existsSync(w.home)) return [];
  return readdirSync(w.home).filter((name) => name !== ".bun" && name !== ".cache");
}
function wrote(stdout: string[]): string[] {
  return stdout.filter((line) => line.startsWith("wrote ")).map((line) => line.slice(6));
}
const MEASURED =
  /^measured \d+\.\d MB allocated \(VmRSS \d+\.\d MB\) and \d+\.\d % CPU over [\d.]+ s at rest \(budget 20 MB allocated, under 1 %\); the daemon came to rest after 10 s of waiting$/;
/** How the Mac's measurement asks `footprint` for the daemon's physical footprint. */
const FOOTPRINT_ARGS = ["-f", "bytes", "--noCategories", "-p", "4242"];

describe("a dev Release on the box", () => {
  test("writes the tree, the plugin, the shim, the rule and the seeds; runs a transient dev daemon", async () => {
    const v = await version();
    const { code, stdout, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout.at(-1)).toBe(`released ${v}`);

    // The tree: never a root-level plugin manifest, no hooks, no web build.
    const tree = opt(v);
    const written = wrote(stdout);
    for (const rel of [
      "bin/agent-flow",
      ".claude-plugin/marketplace.json",
      ".agents/plugins/marketplace.json",
      "plugin/.claude-plugin/plugin.json",
      "plugin/.codex-plugin/plugin.json",
      "plugin/re-read.md",
      "plugin/skills/init/SKILL.md",
      "plugin/skills/init/agents/openai.yaml",
      "plugin/skills/build/references/supersede.md",
      "plugin/skills/status/SKILL.md",
      "plugin/references/gates.md",
      "plugin/harness/claude-t3.md",
      "plugin/harness/codex-t3.md",
      "plugin/vendor/mattpocock-skills/tdd/SKILL.md",
      "plugin/vendor/mattpocock-skills/code-review/references/standards.md",
      "plugin/LICENSE",
      "plugin/NOTICE",
      "release.json",
    ]) {
      expect(written).toContain(join(tree, rel));
    }
    expect(existsSync(join(tree, ".claude-plugin/plugin.json"))).toBe(false);
    expect(existsSync(join(tree, "hooks"))).toBe(false);
    expect(statSync(join(tree, "bin/agent-flow")).mode & 0o777).toBe(0o755);
    expect(readFileSync(join(tree, "plugin/skills/room/SKILL.md"), "utf8")).toBe(
      readFileSync(join(FIXTURE, "skills/room/SKILL.md"), "utf8"),
    );
    // One version, stamped in both manifests.
    for (const rel of ["plugin/.claude-plugin/plugin.json", "plugin/.codex-plugin/plugin.json"]) {
      const manifest = JSON.parse(readFileSync(join(tree, rel), "utf8"));
      expect(manifest.name).toBe("agent-flow");
      expect(manifest.version).toBe(v);
      expect(manifest.license).toBe("MIT");
    }
    // This repo's own licence, whole, beside the third parties' NOTICE.
    expect(readFileSync(join(tree, "plugin/LICENSE"), "utf8")).toBe(readFileSync(LICENSE, "utf8"));
    expect(readlinkSync(opt("current"))).toBe(v);
    expect(existsSync(opt("previous"))).toBe(false);
    expect(stdout).toContain(`pointed ${opt("verified")} -> ${v}`);

    // The plugin in Claude Code (user scope) and in Codex, under the prefix.
    // Each install read back: the plugin listed at this version.
    expect(calls("claude")).toEqual([
      "plugin marketplace list --json",
      `plugin marketplace add ${opt("current")} --scope user`,
      "plugin list --json",
      "plugin install agent-flow@agent-flow --scope user",
      "plugin list --json",
    ]);
    // Codex pins a local marketplace to the directory it resolves, so it is
    // given the Release's own directory, never `current`.
    expect(calls("codex")).toEqual([
      "plugin marketplace list --json",
      `plugin marketplace add ${opt(v)}`,
      "plugin list --json",
      "plugin add agent-flow@agent-flow",
      "plugin list --json",
    ]);

    // The shim; the dev daemon is a transient unit: no unit file, no enable.
    expect(text(".local/bin/agent-flow")).toContain(`exec ${opt("current/bin/agent-flow")} "$@"`);
    expect(mode(".local/bin/agent-flow")).toBe(0o755);
    expect(existsSync(home(".config/systemd"))).toBe(false);
    expect(calls("systemctl")).toEqual(DEV_SYSTEMCTL);
    expect(calls("systemd-run")).toEqual(devRuns());
    expect(calls("launchctl")).toEqual([]);

    // The Re-read rule.
    expect(text(".claude/CLAUDE.md")).toBe(`@${opt("current/plugin/re-read.md")}\n`);
    expect(text(".codex/AGENTS.md")).toBe(`${BLOCK_BEGIN}\n${RE_READ}\n${BLOCK_END}\n`);
    expect(readFileSync(join(tree, "plugin/re-read.md"), "utf8")).toBe(`${RE_READ}\n`);

    // Serve is left as it is, and no command for it is suggested.
    expect(calls("tailscale")).toEqual([]);
    expect(stdout).toContain(SERVE_SKIPPED);
    expect(stdout.some((line) => line.includes("tailscale serve --"))).toBe(false);

    // The seeds and the directories; the dev daemon's URL is its loopback.
    expect(JSON.parse(text(".config/agent-flow/config.json"))).toEqual({
      serve_url: `http://127.0.0.1:${DEV_API_PORT}`,
      t3_address: `ws://127.0.0.1:${DEV_T3_PORT}/ws`,
    });

    // The dev homes, made private before claude or codex ran; the dev T3's id.
    for (const rel of [
      ".claude",
      ".codex",
      ".config",
      ".local/share",
      ".local/state",
      ".cache",
      ".t3",
    ]) {
      expect(mode(rel)).toBe(0o700);
    }
    for (const name of ["claude", "codex"]) {
      expect(existsSync(join(w.fakes, `${name}.missing-home`))).toBe(false);
    }
    expect(text(".t3/userdata/environment-id")).toBe("env-dev\n");
    // The Allowed-device list starts with no device, only what to write in it.
    const devices = text(".config/agent-flow/allowed-devices").trimEnd().split("\n");
    expect(devices[0]).toContain("agent-flow Allowed devices");
    expect(devices.filter((line) => !line.startsWith("#"))).toEqual([]);
    // A dev Release asks Tailscale for no login, and says who writes it.
    expect(existsSync(home(".config/agent-flow/allowed-login"))).toBe(false);
    expect(stdout).toContain(
      `skipped ${home(".config/agent-flow/allowed-login")} under --prefix: write the one login the dev daemon lets through there by hand`,
    );
    expect(mode(".config/agent-flow")).toBe(0o700);
    expect(mode(".local/state/agent-flow")).toBe(0o700);

    // The check at the new version asks the dev daemon (a test Instance under the prefix).
    expect(binaryCalls(v)).toEqual(["--version", "check", "--version", "pair"]);
    const agent = envOf(`af-${v}`);
    expect(agent.HOME).toBe(w.home);
    expect(agent.AGENT_FLOW_MODE).toBe("test");
    expect(agent.AGENT_FLOW_TEST_API_PORT).toBe(String(DEV_API_PORT));
    expect(agent.AGENT_FLOW_TEST_PROTOTYPE_PORT).toBe(String(DEV_PROTOTYPE_PORT));
    expect(stdout.some((line) => MEASURED.test(line))).toBe(true);
    expect(stdout).toContain(PAIR_LINK);
  });

  test("the dev shim, run from a shell with the real HOME, reaches the dev Instance", async () => {
    const v = await version();
    expect((await prefixed()).code).toBe(0);
    const shim = await run({
      program: home(".local/bin/agent-flow"),
      args: ["--version"],
      timeoutMs: 10_000,
      env: w.env,
    });
    expect(shim.ok).toBe(true);
    const agent = envOf(`af-${v}`);
    expect(agent.HOME).toBe(w.home);
    expect(agent.AGENT_FLOW_MODE).toBe("test");
    expect(agent.AGENT_FLOW_TEST_API_PORT).toBe(String(DEV_API_PORT));
    expect(agent.AGENT_FLOW_TEST_PROTOTYPE_PORT).toBe(String(DEV_PROTOTYPE_PORT));
  });

  test("claude and codex get only PATH, LANG, LC_*, TERM and homes under the prefix", async () => {
    expect((await prefixed()).code).toBe(0);
    for (const name of ["claude", "codex"]) {
      const env = envOf(name);
      for (const key of SHELL_ADDED) delete env[key];
      expect(env).toEqual({
        PATH: w.bin,
        ...PASSED,
        HOME: w.home,
        CLAUDE_CONFIG_DIR: home(".claude"),
        CODEX_HOME: home(".codex"),
        XDG_CONFIG_HOME: home(".config"),
        XDG_DATA_HOME: home(".local/share"),
        XDG_STATE_HOME: home(".local/state"),
        XDG_CACHE_HOME: home(".cache"),
      });
    }
  });

  test("a second run writes nothing but its last-release line: every other file is unchanged", async () => {
    const v = await version();
    expect((await prefixed()).code).toBe(0);
    installedAt(v);
    forget("claude", "codex");

    const { code, stdout, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    // Only the line --on mac reads, which names each run's time.
    expect(wrote(stdout)).toEqual([home(".local/state/agent-flow/last-release")]);
    for (const rel of [".local/bin/agent-flow", ".claude/CLAUDE.md", ".codex/AGENTS.md"]) {
      expect(stdout).toContain(`unchanged ${home(rel)}`);
    }
    expect(stdout).toContain(
      `unchanged ${opt(v)} (released before; a Release directory is never rewritten)`,
    );
    expect(stdout).toContain(`unchanged ${opt("current")} -> ${v}`);
    expect(stdout).toContain(`unchanged ${opt("verified")} -> ${v}`);
    expect(stdout).toContain(
      `kept ${home(".config/agent-flow/allowed-devices")} (edited by hand from here on)`,
    );
    expect(stdout).toContain(`unchanged claude plugin agent-flow@agent-flow ${v}`);
    expect(stdout).toContain(`unchanged codex plugin agent-flow@agent-flow ${v}`);
    expect(calls("claude")).toEqual([
      "plugin marketplace list --json",
      "plugin marketplace update agent-flow",
      "plugin list --json",
    ]);
    expect(calls("codex")).toEqual(["plugin marketplace list --json", "plugin list --json"]);
    expect(text(".claude/CLAUDE.md").match(/re-read\.md/g)?.length).toBe(1);
    expect(text(".codex/AGENTS.md").split(BLOCK_BEGIN).length).toBe(2);
  });

  test("a new Release moves codex's marketplace to its directory, then adds and reads back the plugin", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    installedAt(first);
    forget("claude", "codex");
    const { code, stdout, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(calls("codex")).toEqual([
      "plugin marketplace list --json",
      "plugin marketplace remove agent-flow",
      `plugin marketplace add ${opt(second)}`,
      "plugin list --json",
      "plugin add agent-flow@agent-flow",
      "plugin list --json",
    ]);
    expect(stdout).toContain(`updated codex plugin agent-flow@agent-flow ${second} (was ${first})`);
    expect(stdout).toContain(
      `updated claude plugin agent-flow@agent-flow ${second} (was ${first})`,
    );
  });

  test.each(["claude", "codex"])(
    "a %s plugin call that exits 0 but leaves the old version fails, never prints updated",
    async (program) => {
      const first = await version();
      expect((await prefixed()).code).toBe(0);
      const second = await commitAll("second");
      installedAt(first);
      // The other harness installs; this one exits 0 and still lists `first`.
      rmSync(join(w.fakes, `${program}-after.tmpl`));
      const { code, stdout, stderr } = await prefixed();
      expect(code).toBe(1);
      const call = program === "claude" ? "plugin update" : "plugin add";
      expect(stderr).toEqual([
        `release: plugins: ${program} ${call} exited 0, but ${program} plugin list --json reads agent-flow@agent-flow at ${first}, not ${second}`,
      ]);
      expect(stdout.filter((line) => line.startsWith(`updated ${program} plugin`))).toEqual([]);
    },
  );

  test.each(["claude", "codex"])(
    "a %s plugin listed at the new version but disabled fails, never prints installed",
    async (program) => {
      installedAt(null, [], true, false);
      // Only this harness lists it disabled; the other installs as usual.
      const other = program === "claude" ? "codex" : "claude";
      writeFileSync(
        join(w.fakes, `${other}-after.tmpl`),
        // The list is a JSON string inside the script: its quotes are escaped.
        readFileSync(join(w.fakes, `${other}-after.tmpl`), "utf8").replaceAll(
          '\\"enabled\\":false',
          '\\"enabled\\":true',
        ),
      );
      const { code, stdout, stderr } = await prefixed();
      expect(code).toBe(1);
      const call = program === "claude" ? "plugin install" : "plugin add";
      expect(stderr).toEqual([
        `release: plugins: ${program} ${call} exited 0, but ${program} plugin list --json reads agent-flow@agent-flow at ${await version()} disabled, not ${await version()} enabled`,
      ]);
      expect(stdout.filter((line) => line.startsWith(`installed ${program} plugin`))).toEqual([]);
    },
  );

  test("a last-release line that cannot be written fails as its own step, in one line", async () => {
    mkdirSync(home(".local/state/agent-flow/last-release"), { recursive: true });
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: last-release: cannot write ${home(".local/state/agent-flow/last-release")} (EISDIR); move it away and re-run`,
    ]);
  });

  test("a codex marketplace removed but not added again says so", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    await commitAll("second");
    installedAt(first);
    const codex = JSON.parse(readFileSync(join(w.fakes, "codex.json"), "utf8"));
    codex.answers.unshift({ argv: ["plugin", "marketplace", "add", "**"], fail: "add failed" });
    writeScript(w.fakes, "codex", codex);
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: plugins: codex: exited 1: add failed (after codex plugin marketplace remove agent-flow: Codex has no agent-flow marketplace now; re-run)",
    ]);
  });

  test("a fresh install that lists nothing after it fails in one line", async () => {
    installedAt(null, [], false);
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: plugins: claude plugin install exited 0, but claude plugin list --json reads agent-flow@agent-flow not installed, not ${await version()}`,
    ]);
  });

  test("the rule replaces its own line and block in place, keeping every other byte", async () => {
    mkdirSync(home(".claude"), { recursive: true });
    mkdirSync(home(".codex"), { recursive: true });
    const ours = `@${opt("current/plugin/re-read.md")}`;
    writeFileSync(
      home(".claude/CLAUDE.md"),
      "# Mine\n\n@/old/home/.local/opt/agent-flow/current/plugin/re-read.md\nkeep me\n@/elsewhere/.local/opt/agent-flow/current/plugin/re-read.md\n  trailing  \n",
    );
    writeFileSync(
      home(".codex/AGENTS.md"),
      `Top\n${BLOCK_BEGIN}\nan old rule\n${BLOCK_END}\nmiddle\n${BLOCK_BEGIN}\nanother\n${BLOCK_END}\nend`,
    );
    expect((await prefixed()).code).toBe(0);
    expect(text(".claude/CLAUDE.md")).toBe(`# Mine\n\n${ours}\nkeep me\n  trailing  \n`);
    expect(text(".codex/AGENTS.md")).toBe(
      `Top\n${BLOCK_BEGIN}\n${RE_READ}\n${BLOCK_END}\nmiddle\nend`,
    );
  });

  test("an instruction file that is a symlink stays one, written through", async () => {
    mkdirSync(home(".claude"), { recursive: true });
    const real = join(w.home, "dotfiles-CLAUDE.md");
    writeFileSync(real, "mine\n");
    symlinkSync(real, home(".claude/CLAUDE.md"));
    expect((await prefixed()).code).toBe(0);
    expect(lstatSync(home(".claude/CLAUDE.md")).isSymbolicLink()).toBe(true);
    expect(readFileSync(real, "utf8")).toBe(`mine\n\n@${opt("current/plugin/re-read.md")}\n`);
  });

  test("a hand-edited seed is kept, byte for byte; a seed it lacks is named", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    writeFileSync(home(".config/agent-flow/allowed-devices"), "abc my-laptop\n");
    const config = `{"serve_url": "http://127.0.0.1:${DEV_API_PORT}", "mac_host": "studio"}`;
    writeFileSync(home(".config/agent-flow/config.json"), config);
    const { code, stdout } = await prefixed();
    expect(code).toBe(0);
    expect(text(".config/agent-flow/allowed-devices")).toBe("abc my-laptop\n");
    expect(text(".config/agent-flow/config.json")).toBe(config);
    for (const rel of [".config/agent-flow/allowed-devices", ".config/agent-flow/config.json"]) {
      expect(stdout).toContain(`kept ${home(rel)} (edited by hand from here on)`);
    }
    expect(stdout).toContain(
      `warning: ${home(".config/agent-flow/config.json")} has no t3_address; add "t3_address": "ws://127.0.0.1:${DEV_T3_PORT}/ws" by hand`,
    );
    expect(stdout.some((line) => line.includes("has no serve_url"))).toBe(false);
  });

  test.each([
    ["t3_address", "ws://100.64.0.7:3773/ws", `ws://127.0.0.1:${DEV_T3_PORT}/ws`],
    ["serve_url", "https://agent-flow.tailce967b.ts.net", `http://127.0.0.1:${DEV_API_PORT}`],
    ["t3_address", "ws://evil\nsecond line", `ws://127.0.0.1:${DEV_T3_PORT}/ws`],
  ])(
    "a kept dev config whose %s is %j is refused before the daemon starts, never rewritten",
    async (key, value, want) => {
      mkdirSync(home(".config/agent-flow"), { recursive: true });
      const seeds: Record<string, string> = {
        serve_url: `http://127.0.0.1:${DEV_API_PORT}`,
        t3_address: `ws://127.0.0.1:${DEV_T3_PORT}/ws`,
        [key]: value,
      };
      const config = JSON.stringify(seeds);
      writeFileSync(home(".config/agent-flow/config.json"), config);
      const { code, stderr } = await prefixed();
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: config-seeds: ${home(".config/agent-flow/config.json")} sets ${key} to ${JSON.stringify(value)}, but a dev Release needs ${JSON.stringify(want)}; edit it by hand, then re-run`,
      ]);
      expect(text(".config/agent-flow/config.json")).toBe(config);
      expect(calls("systemd-run")).toEqual([]);
    },
  );

  test("an unreadable config is refused, never overwritten", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    writeFileSync(home(".config/agent-flow/config.json"), "{ not json");
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: config-seeds: ${home(".config/agent-flow/config.json")} is not a JSON object; fix it by hand`,
    ]);
    expect(text(".config/agent-flow/config.json")).toBe("{ not json");
  });
});

describe("the dev T3 and the dev daemon's own words", () => {
  test("a dev T3 that writes no Environment id stops the restart in one line", async () => {
    writeFileSync(join(w.fakes, "t3-silent"), "");
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: the dev T3 (t3-dev.service) wrote no Environment id at ${home(".t3/userdata/environment-id")} within 0 s; no Release ever passed, so none to roll back to`,
    ]);
    expect(calls("systemd-run")).toEqual([devT3SystemdRun()]);
    // The dev T3 that never answered is stopped, not left restarting.
    expect(calls("systemctl").at(-1)).toBe("--user stop t3-dev.service");
  });

  test("a stale Environment id with a dev T3 that answers is ready", async () => {
    mkdirSync(home(".t3/userdata"), { recursive: true });
    writeFileSync(home(".t3/userdata/environment-id"), "env-old\n");
    writeFileSync(join(w.fakes, "t3-silent"), "");
    const { code, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(calls("curl")).toEqual([`-s -o /dev/null -m 5 http://127.0.0.1:${DEV_T3_PORT}/`]);
    expect(calls("systemd-run")).toEqual(devRuns());
  });

  test("a stale Environment id is not enough: the dev T3 must answer on its port", async () => {
    mkdirSync(home(".t3/userdata"), { recursive: true });
    writeFileSync(home(".t3/userdata/environment-id"), "env-old\n");
    writeFileSync(join(w.fakes, "t3-silent"), "");
    script("curl", [{ argv: ["**"], exit: 7, stderr: "curl: (7) Failed to connect" }]);
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: the dev T3 (t3-dev.service) does not answer at http://127.0.0.1:${DEV_T3_PORT}/ within 0 s; no Release ever passed, so none to roll back to`,
    ]);
    expect(calls("curl")).toEqual([`-s -o /dev/null -m 5 http://127.0.0.1:${DEV_T3_PORT}/`]);
    expect(calls("systemd-run")).toEqual([devT3SystemdRun()]);
    expect(calls("systemctl").at(-1)).toBe("--user stop t3-dev.service");
  });

  test("a daemon that exits before answering is reported with its own error line", async () => {
    const v = await version();
    script(`af-${v}`, [
      { argv: ["check"], fail: "agent-flow check: no answer from the daemon" },
      { argv: ["--version"], stdout: `agent-flow ${v}\n` },
    ]);
    servicePid(0); // exited: systemd names no main pid
    script("journalctl", [
      {
        argv: ["--user", "_SYSTEMD_USER_UNIT=agent-flow-dev.service", "**"],
        stdout:
          "agent-flow daemon starting\nidentity: T3's Environment id /x/.t3/userdata/environment-id: is missing\nagent-flow daemon stopped\n",
      },
    ]);
    const { code, stderr } = await prefixedWith(envFake(`af-${v}`));
    expect(code).toBe(1);
    expect(stderr).toEqual([
      'release: restart-and-measure: agent-flow check did not pass within 0 s: agent-flow check: exited 1: agent-flow check: no answer from the daemon; the daemon said: "identity: T3\'s Environment id /x/.t3/userdata/environment-id: is missing"; no Release ever passed, so none to roll back to',
    ]);
    const asked = calls("journalctl");
    expect(asked).toHaveLength(1);
    expect(asked[0]).toMatch(
      /^--user _SYSTEMD_USER_UNIT=agent-flow-dev\.service --since=@\d+ --lines=20 --output=cat --no-pager$/,
    );
  });

  test.each([
    ["holds no line", [{ argv: ["**"], stdout: "" }]],
    ["holds only blank lines", [{ argv: ["**"], stdout: " \n\n" }]],
    ["cannot be read", [{ argv: ["**"], fail: "No journal files were found." }]],
  ])(
    "a daemon whose journal %s is reported with the foreground command that shows its error",
    async (_what, answers) => {
      const v = await version();
      script(`af-${v}`, [
        { argv: ["check"], fail: "agent-flow check: no answer from the daemon" },
        { argv: ["--version"], stdout: `agent-flow ${v}\n` },
      ]);
      servicePid(0); // exited: systemd names no main pid
      script("journalctl", answers);
      const { stderr } = await prefixedWith(envFake(`af-${v}`));
      const foreground = [
        "env",
        `HOME=${w.home}`,
        "AGENT_FLOW_MODE=test",
        `AGENT_FLOW_TEST_API_PORT=${DEV_API_PORT}`,
        `AGENT_FLOW_TEST_PROTOTYPE_PORT=${DEV_PROTOTYPE_PORT}`,
        `PATH=${w.bin}`,
        opt("current/bin/agent-flow"),
        "daemon",
      ].join(" ");
      expect(stderr).toEqual([
        `release: restart-and-measure: agent-flow check did not pass within 0 s: agent-flow check: exited 1: agent-flow check: no answer from the daemon; the daemon's journal holds no line since its restart: run \`${foreground}\` in the foreground to see its error; no Release ever passed, so none to roll back to`,
      ]);
    },
  );

  test("a plugin read past the 60 s call timeout still answers: plugin reads wait PLUGIN_TIMEOUT", async () => {
    // The Mac's first `codex plugin list --json` after a marketplace add took ~91 s.
    script("codex", [
      { argv: ["plugin", "marketplace", "list", "--json"], stdout: '{"marketplaces":[]}' },
      { argv: ["plugin", "list", "--json"], stdout: '{"installed":[]}', hang: 61_000 },
      { argv: ["**"] },
    ]);
    const { code, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
  }, 120_000);

  test("a failing harness call quotes its Error: line, not a WARNING above it", async () => {
    script("codex", [
      {
        argv: ["plugin", "marketplace", "list", "--json"],
        stderr:
          "WARNING: proceeding, even though we could not update PATH\nhint: x\nError: failed to resolve CODEX_HOME\n",
        exit: 1,
      },
    ]);
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: plugins: codex: exited 1: Error: failed to resolve CODEX_HOME",
    ]);
  });

  test("a failing harness call with no Error: line quotes stderr's last line", async () => {
    script("claude", [
      {
        argv: ["plugin", "marketplace", "list", "--json"],
        stderr: "WARNING: slow start\nthe real cause\n",
        exit: 1,
      },
    ]);
    const { stderr } = await prefixed();
    expect(stderr).toEqual(["release: plugins: claude: exited 1: the real cause"]);
  });
});

describe("a live Release on the box", () => {
  test("writes and enables agent-flow.service, checks svc:agent-flow against the live ports", async () => {
    const v = await version();
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    // Its last write, which --on mac reads: this run's version and time.
    expect(text(".local/state/agent-flow/last-release")).toMatch(
      new RegExp(`^released ${v.replaceAll(".", "\\.")} at \\d{4}-\\d\\d-\\d\\dT[\\d:.]+Z\\n$`),
    );
    const unit = text(".config/systemd/user/agent-flow.service");
    expect(unit).toContain(`ExecStart=${opt("current/bin/agent-flow")} daemon`);
    expect(unit).toContain(`Environment=HOME=${w.home}`);
    expect(unit).toContain(`Environment=PATH=${w.bin}`);
    expect(unit).toContain("MemoryMax=64M");
    expect(unit).not.toContain("@");
    expect(unit).not.toContain("AGENT_FLOW_MODE");
    expect(calls("systemctl")).toEqual([
      "--user daemon-reload",
      "--user enable agent-flow.service",
      "--user restart agent-flow.service",
      "--user show -p MainPID --value agent-flow.service",
    ]);
    expect(calls("systemd-run")).toEqual([]);
    expect(calls("tailscale")).toEqual([LOGIN_READ, "serve status --json", "ip -4"]);
    expect(stdout).toContain(
      `  tailscale serve --service=svc:agent-flow --bg --https=443 http://127.0.0.1:${API_PORT}`,
    );
    expect(stdout).toContain(
      `  tailscale serve --service=svc:agent-flow --bg --https=8447 http://127.0.0.1:${PROTOTYPE_PORT}`,
    );
    expect(envOf(`af-${v}`).AGENT_FLOW_MODE).toBeUndefined();
  });

  test("svc:agent-flow serving the live ports prints no commands", async () => {
    const web = {
      "agent-flow.tailce967b.ts.net:443": { Handlers: { "/": { Proxy: "http://127.0.0.1:4480" } } },
      "agent-flow.tailce967b.ts.net:8447": {
        Handlers: { "/": { Proxy: "http://127.0.0.1:4481" } },
      },
    };
    ownTailscale({ Services: { "svc:agent-flow": { Web: web } } });
    const { code, stdout } = await live();
    expect(code).toBe(0);
    expect(stdout).toContain(
      "unchanged svc:agent-flow serves http://127.0.0.1:4480 and http://127.0.0.1:4481",
    );
    expect(stdout.some((line) => line.includes("tailscale serve --service"))).toBe(false);
  });

  test("the T3 address is seeded from the box's own Tailscale address, once", async () => {
    const first = await live();
    expect(first.stderr).toEqual([]);
    expect(first.code).toBe(0);
    const config = text(".config/agent-flow/config.json");
    expect(JSON.parse(config)).toEqual({
      serve_url: "https://agent-flow.tailce967b.ts.net",
      t3_address: "ws://100.64.0.7:3773/ws",
    });

    // A kept config is never rewritten, and Tailscale is not asked for an address again.
    ownTailscale({}, { argv: [], stdout: "100.64.0.8\n" });
    forget("tailscale");
    const again = await live();
    expect(again.code).toBe(0);
    expect(text(".config/agent-flow/config.json")).toBe(config);
    expect(calls("tailscale")).toEqual(["serve status --json"]);
  });

  test("a kept live config without a T3 address is named the box's own, never written", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    const config = '{"serve_url": "https://agent-flow.tailce967b.ts.net"}';
    writeFileSync(home(".config/agent-flow/config.json"), config);
    const { code, stdout } = await live();
    expect(code).toBe(0);
    expect(stdout).toContain(
      `warning: ${home(".config/agent-flow/config.json")} has no t3_address; add "t3_address": "ws://100.64.0.7:3773/ws" by hand`,
    );
    expect(text(".config/agent-flow/config.json")).toBe(config);

    // With no address to name it still only warns.
    ownTailscale({}, { argv: [], fail: "no current Tailscale IPs" });
    const again = await live();
    expect(again.code).toBe(0);
    expect(again.stdout).toContain(
      `warning: ${home(".config/agent-flow/config.json")} has no t3_address; add "t3_address": "ws://<this machine's Tailscale address>:3773/ws" by hand`,
    );
    expect(text(".config/agent-flow/config.json")).toBe(config);
  });

  test.each([
    [
      "Tailscale does not answer",
      { argv: [], fail: "failed to connect to local tailscaled" },
      "tailscale: exited 1: failed to connect to local tailscaled",
    ],
    [
      "Tailscale has no IPv4 address",
      { argv: [], stdout: "\n" },
      "tailscale ip -4 names no IPv4 address, so no T3 address to seed; bring Tailscale up, then re-run",
    ],
    [
      "Tailscale prints something else",
      { argv: [], stdout: "no current Tailscale IPs; state: Stopped\n" },
      "tailscale ip -4 names no IPv4 address, so no T3 address to seed; bring Tailscale up, then re-run",
    ],
  ] as [string, Answer, string][])(
    "no T3 address to seed when %s: one line, no config written",
    async (_what, answer, why) => {
      ownTailscale({}, answer);
      const { code, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual([`release: config-seeds: ${why}`]);
      expect(existsSync(home(".config/agent-flow/config.json"))).toBe(false);
    },
  );

  test("the Allowed login is seeded from the login Tailscale gives this machine, once", async () => {
    const first = await live();
    expect(first.stderr).toEqual([]);
    expect(first.code).toBe(0);
    const path = home(".config/agent-flow/allowed-login");
    expect(first.stdout).toContain(`wrote ${path}`);
    const seeded = text(".config/agent-flow/allowed-login");
    expect(seeded.split("\n").filter((line) => line !== "" && !line.startsWith("#"))).toEqual([
      LOGIN,
    ]);

    // An existing file is kept byte for byte, on a tagged machine too, Tailscale not asked.
    const mine = "# mine\n\n  other@example.com \n";
    writeFileSync(path, mine);
    ownTailscale({}, undefined, { argv: [], stdout: JSON.stringify(TAGGED) });
    forget("tailscale");
    const again = await live();
    expect(again.stderr).toEqual([]);
    expect(again.code).toBe(0);
    expect(again.stdout).toContain(`kept ${path} (edited by hand from here on)`);
    expect(text(".config/agent-flow/allowed-login")).toBe(mine);
    expect(calls("tailscale")).toEqual(["serve status --json"]);
  });

  test("an Allowed login in a config directory this user cannot enter is kept", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    const path = home(".config/agent-flow/allowed-login");
    writeFileSync(path, "other@example.com\n");
    chmodSync(home(".config/agent-flow"), 0o600);
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(mode(".config/agent-flow")).toBe(0o700);
    expect(text(".config/agent-flow/allowed-login")).toBe("other@example.com\n");
    expect(stdout).toContain(`kept ${path} (edited by hand from here on)`);
  });

  test.each([
    ["no login", "# nobody yet\n", "holds no login"],
    ["two logins", `${LOGIN}\nother@example.com\n`, "holds more than one login"],
  ])(
    "an Allowed login holding %s, hidden by its directory's mode, stops the Release with `current` unmoved",
    async (_what, bytes, wrong) => {
      mkdirSync(home(".config/agent-flow"), { recursive: true });
      const path = home(".config/agent-flow/allowed-login");
      writeFileSync(path, bytes);
      chmodSync(home(".config/agent-flow"), 0o600);
      const { code, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual([badLogin("tree", wrong)]);
      expect(existsSync(opt("current"))).toBe(false);
      expect(readFileSync(path, "utf8")).toBe(bytes);
    },
  );

  test("an Allowed login broken while the Release builds stops it with `current` unmoved", async () => {
    expect((await live()).code).toBe(0);
    const first = readlinkSync(opt("current"));
    writeFileSync(join(w.repo, "NOTICE"), "a newer NOTICE\n");
    await commitAll("second");
    const path = home(".config/agent-flow/allowed-login");
    // `uname` first runs in the build step, after the check before the steps.
    whenRun("uname", "-s", `echo other@example.com >> ${shellQuote(path)}`);
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([badLogin("tree", "holds more than one login")]);
    expect(readlinkSync(opt("current"))).toBe(first);
  });

  test("a dangling symlink at the Allowed login is a fault, never written through", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    const path = home(".config/agent-flow/allowed-login");
    const target = join(w.home, "gone");
    symlinkSync(target, path);
    const early = await live();
    expect(early.code).toBe(1);
    expect(early.stderr).toEqual([badLogin("allowed-login", "cannot be read")]);

    // Hidden from the first check by the directory's mode, it is met before `current` moves.
    chmodSync(home(".config/agent-flow"), 0o600);
    const late = await live();
    expect(late.code).toBe(1);
    expect(late.stderr).toEqual([badLogin("tree", "cannot be read")]);
    expect(existsSync(opt("current"))).toBe(false);
    expect(readlinkSync(path)).toBe(target);
    expect(existsSync(target)).toBe(false);
  });

  test("an Allowed-device list that is a broken link is kept, never replaced", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    const path = home(".config/agent-flow/allowed-devices");
    const target = join(w.home, "gone");
    symlinkSync(target, path);
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout).toContain(
      `kept ${path} (a broken symlink: no device is allowed until it is fixed)`,
    );
    expect(readlinkSync(path)).toBe(target);
    expect(existsSync(target)).toBe(false);
  });

  test("an Instance config that is a broken link is refused, never replaced", async () => {
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    const path = home(".config/agent-flow/config.json");
    const target = join(w.home, "gone");
    symlinkSync(target, path);
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: config-seeds: ${path} is a broken symlink; fix it by hand, then re-run`,
    ]);
    expect(readlinkSync(path)).toBe(target);
    expect(existsSync(target)).toBe(false);
  });

  test("a config written while the Release asks for its T3 address is kept byte for byte", async () => {
    const path = home(".config/agent-flow/config.json");
    const mine = '{"serve_url": "https://mine.example.com", "t3_address": "ws://127.0.0.1:1/ws"}';
    whenRun("tailscale", "ip", `printf %s ${shellQuote(mine)} > ${shellQuote(path)}`);
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(readFileSync(path, "utf8")).toBe(mine);
    expect(stdout).toContain(`kept ${path} (edited by hand from here on)`);
  });

  test.each([
    ["on a first install", false],
    ["on an install from before the Allowed login", true],
  ])(
    "a Release that fails at plugins %s leaves the login the new daemon needs",
    async (_what, installed) => {
      const path = home(".config/agent-flow/allowed-login");
      if (installed) {
        expect((await live()).code).toBe(0);
        rmSync(path);
        writeFileSync(join(w.repo, "NOTICE"), "a newer NOTICE\n");
        await commitAll("second");
      }
      const v = await version();
      script("claude", [{ argv: ["**"], fail: "add failed" }]);
      const { code, stdout, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual(["release: plugins: claude: exited 1: add failed"]);
      // `current` names the new daemon, which any restart now runs: its login came first.
      expect(readlinkSync(opt("current"))).toBe(v);
      expect(text(".config/agent-flow/allowed-login").trimEnd().split("\n").at(-1)).toBe(LOGIN);
      expect(mode(".config/agent-flow")).toBe(0o700);
      const wroteAt = stdout.indexOf(`wrote ${path}`);
      expect(wroteAt).toBeGreaterThan(-1);
      expect(wroteAt).toBeLessThan(stdout.indexOf(`pointed ${opt("current")} -> ${v}`));
    },
  );

  test.each([
    [
      "a tagged machine",
      { argv: [], stdout: JSON.stringify(TAGGED) },
      "this machine is tagged in Tailscale, which gives it no login",
    ],
    [
      "a status naming no login",
      { argv: [], stdout: JSON.stringify({ Self: { UserID: 7 }, User: null }) },
      "Tailscale names no login for this machine",
    ],
    [
      "a Tailscale that does not answer",
      { argv: [], fail: "failed to connect to local tailscaled" },
      "tailscale: exited 1: failed to connect to local tailscaled",
    ],
  ] as [string, Answer, string][])(
    "%s stops the Release before it changes anything, naming the file and the line",
    async (_what, status, why) => {
      ownTailscale({}, undefined, status);
      const { code, stdout, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: allowed-login: no Allowed login to seed: ${why}; write the one Tailscale login to let through, alone on a line, in ${home(".config/agent-flow/allowed-login")}, then re-run`,
      ]);
      expect(stdout).toEqual([]);
      expect(writtenUnderHome()).toEqual([]);
      expect(calls("systemctl")).toEqual([]);
      expect(calls("claude")).toEqual([]);
    },
  );

  test.each([
    ["no login", "# nobody yet\n\n", "holds no login"],
    ["two logins", `${LOGIN}\nother@example.com\n`, "holds more than one login"],
    ["two on a line", `${LOGIN} other@example.com\n`, "holds more than one login"],
    ["bytes that are not text", new Uint8Array([0xff, 0xfe, 0x0a]), "cannot be read"],
  ])(
    "a kept Allowed login holding %s stops the Release before it changes anything",
    async (_what, bytes, wrong) => {
      mkdirSync(home(".config/agent-flow"), { recursive: true });
      const path = home(".config/agent-flow/allowed-login");
      writeFileSync(path, bytes);
      const { code, stdout, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual([badLogin("allowed-login", wrong)]);
      expect(stdout).toEqual([]);
      expect(new Uint8Array(readFileSync(path))).toEqual(
        typeof bytes === "string" ? new TextEncoder().encode(bytes) : bytes,
      );
      expect(existsSync(opt("current"))).toBe(false);
      expect(calls("tailscale")).toEqual([]);
    },
  );

  test("without --prefix --dry-run names the live service and writes nothing", async () => {
    const { code, stdout, stderr } = await release(
      "--dry-run",
      "--binary",
      binaryFor(await version()),
      "--check-ms",
      "0",
    );
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout).toContain(`would write ${home(".config/systemd/user/agent-flow.service")}`);
    expect(stdout).toContain("would run systemctl --user enable agent-flow.service");
    expect(stdout).toContain("would run systemctl --user restart agent-flow.service");
    expect(writtenUnderHome()).toEqual([]);
  });
});

describe("rollback", () => {
  test("a failed check rolls back to the verified Release, the plugin with it", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    writeFileSync(join(w.repo, "NOTICE"), "a newer NOTICE\n");
    const second = await commitAll("second");
    forget("systemd-run");

    const { code, stdout, stderr } = await prefixedWith(binaryFor(second, { check: "fail" }));
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: agent-flow check did not pass within 0 s: agent-flow check: exited 1: agent-flow check: the daemon answers at another version; rolled back to ${first}`,
    ]);
    expect(readlinkSync(opt("current"))).toBe(first);
    expect(readlinkSync(opt("previous"))).toBe(second);
    expect(readlinkSync(opt("verified"))).toBe(first);
    // Restarted on the new Release, then on the old one, which passes its check.
    expect(calls("systemd-run")).toEqual([...devRuns(), ...devRuns()]);
    expect(binaryCalls(second, true)).toEqual(["--version", "check"]);
    expect(binaryCalls(first)).toEqual([
      "--version",
      "check",
      "--version",
      "pair",
      "check",
      "--version",
    ]);
    // The plugin, updated to `second`, goes back to `first`, read back in both harnesses.
    for (const program of ["claude", "codex"]) {
      expect(stdout.filter((line) => line.includes(`${program} plugin`)).at(-1)).toBe(
        `updated ${program} plugin agent-flow@agent-flow ${first} (was ${second})`,
      );
    }
    expect(stdout).not.toContain(PAIR_LINK);
  });

  test("a binary that says another version is refused before its tree is written; the right one then releases", async () => {
    const v = await version();
    const { code, stderr } = await prefixedWith(binaryFor(v, { says: "0.0.9-other" }));
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: tree: the binary's --version says "agent-flow 0.0.9-other", not agent-flow ${v}; pass the binary built at this commit`,
    ]);
    expect(existsSync(opt(v))).toBe(false);

    const again = await prefixed();
    expect(again.stderr).toEqual([]);
    expect(again.code).toBe(0);
    expect(again.stdout.at(-1)).toBe(`released ${v}`);
  });

  test("a daemon above the memory budget rolls back", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    await commitAll("second");
    servicePid(await hungryProcess());
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr[0]).toMatch(
      new RegExp(
        `^release: restart-and-measure: the daemon allocates \\d+\\.\\d MB at rest, above its 20 MB budget; ${RESTED}; rolled back to ${first}$`,
      ),
    );
    expect(readlinkSync(opt("current"))).toBe(first);
  });

  test("a daemon busy at rest rolls back", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    await commitAll("second");
    const busy = await busyProcess();
    clock.during = () => burn(busy);
    try {
      servicePid(busy);
      const v = await version();
      const { code, stderr } = await release(
        "--prefix",
        w.home,
        "--binary",
        binaryFor(v),
        "--check-ms",
        "0",
        "--rest-ms",
        "500",
      );
      expect(code).toBe(1);
      expect(stderr[0]).toMatch(
        new RegExp(
          `^release: restart-and-measure: the daemon uses \\d+\\.\\d % CPU at rest over 0\\.5 s, at or above its 1 % budget; the daemon never came to rest in 60 s of waiting; rolled back to ${first}$`,
        ),
      );
    } finally {
      stop(busy);
    }
  });

  test("a failed restart rolls back too, puts the plugin back, and names the rollback's own failure", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    installedAt(second);
    forget("claude", "codex");
    script("systemd-run", [{ argv: ["**"], fail: "Job failed" }]);
    const { code, stdout, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: systemd-run: exited 1: Job failed; rolled back to ${first} (and then: systemd-run: exited 1: Job failed)`,
    ]);
    expect(readlinkSync(opt("current"))).toBe(first);
    expect(readlinkSync(opt("verified"))).toBe(first);
    // The plugin goes back to the verified Release even though its restart failed.
    expect(calls("claude").slice(-4)).toEqual([
      "plugin marketplace update agent-flow",
      "plugin list --json",
      "plugin update agent-flow@agent-flow --scope user",
      "plugin list --json",
    ]);
    // Codex's marketplace moves back to the verified Release's directory.
    expect(calls("codex").slice(-6)).toEqual([
      "plugin marketplace list --json",
      "plugin marketplace remove agent-flow",
      `plugin marketplace add ${opt(first)}`,
      "plugin list --json",
      "plugin add agent-flow@agent-flow",
      "plugin list --json",
    ]);
    expect(stdout).toContain(
      `updated claude plugin agent-flow@agent-flow ${first} (was ${second})`,
    );
    expect(stdout).toContain(`updated codex plugin agent-flow@agent-flow ${first} (was ${second})`);
  });

  test("a rollback restarts even when putting the plugin back fails", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    installedAt(second, [{ argv: ["plugin", "update", "**"], fail: "update failed" }]);
    forget("systemd-run");
    const { code, stderr } = await prefixedWith(binaryFor(second, { check: "fail" }));
    expect(code).toBe(1);
    expect(stderr[0]).toEndWith(
      `; rolled back to ${first} (and then: claude: exited 1: update failed)`,
    );
    expect(calls("systemd-run")).toEqual([...devRuns(), ...devRuns()]);
    expect(readlinkSync(opt("verified"))).toBe(first);
  });

  test("rolls back to the verified Release, never to an unverified previous one", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    installedAt(null, [{ argv: ["plugin", "install", "**"], fail: "install failed" }]);
    const stopped = await prefixed();
    expect(stopped.stderr).toEqual(["release: plugins: claude: exited 1: install failed"]);
    expect(readlinkSync(opt("current"))).toBe(second);
    expect(readlinkSync(opt("previous"))).toBe(first);

    installedAt(null);
    const third = await commitAll("third");
    const { code, stderr } = await prefixedWith(binaryFor(third, { check: "fail" }));
    expect(code).toBe(1);
    expect(stderr[0]).toEndWith(`; rolled back to ${first}`);
    expect(readlinkSync(opt("current"))).toBe(first);
    expect(readlinkSync(opt("previous"))).toBe(third);
  });

  test("a first Release that fails its check has nothing to roll back to", async () => {
    const v = await version();
    const { code, stderr } = await prefixedWith(binaryFor(v, { check: "fail" }));
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: restart-and-measure: agent-flow check did not pass within 0 s: agent-flow check: exited 1: agent-flow check: the daemon answers at another version; no Release ever passed, so none to roll back to",
    ]);
  });

  test("--rollback flips current and previous back and restarts", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    writeFileSync(join(w.repo, "NOTICE"), "a newer NOTICE\n");
    const second = await commitAll("second");
    expect((await prefixed()).code).toBe(0);
    expect(readlinkSync(opt("previous"))).toBe(first);
    forget("systemctl", "systemd-run");

    const { code, stdout, stderr } = await release(
      "--prefix",
      w.home,
      "--rollback",
      "--check-ms",
      "0",
    );
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout.at(-1)).toBe(`rolled back: current -> ${first} (was ${second})`);
    expect(readlinkSync(opt("current"))).toBe(first);
    expect(readlinkSync(opt("previous"))).toBe(second);
    // A manual rollback passes a check, never a measurement: `verified` stays.
    expect(readlinkSync(opt("verified"))).toBe(second);
    expect(calls("systemctl")).toEqual(DEV_STOPS);
    expect(calls("systemd-run")).toEqual(devRuns());

    // A second --rollback rolls forward again.
    expect((await release("--prefix", w.home, "--rollback", "--check-ms", "0")).code).toBe(0);
    expect(readlinkSync(opt("current"))).toBe(second);
    expect(readlinkSync(opt("verified"))).toBe(second);
  });

  test("only a passed measurement moves verified: a manual rollback forward to a failed Release does not", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    servicePid(await hungryProcess()); // far above the memory budget
    const failed = await prefixed();
    expect(failed.stderr[0]).toEndWith(`; rolled back to ${first}`);
    expect(readlinkSync(opt("previous"))).toBe(second);

    // Its check passes, so a --rollback forward to it succeeds; it is still not verified.
    const { code, stderr } = await release("--prefix", w.home, "--rollback", "--check-ms", "0");
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(readlinkSync(opt("current"))).toBe(second);
    expect(readlinkSync(opt("verified"))).toBe(first);
  });

  test("--rollback --dry-run changes nothing", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    const second = await commitAll("second");
    expect((await prefixed()).code).toBe(0);
    forget("systemctl", "systemd-run");
    installedAt(second);
    const { code, stdout } = await release("--prefix", w.home, "--rollback", "--dry-run");
    expect(code).toBe(0);
    expect(stdout).toEqual([
      `would point ${opt("current")} -> ${first}`,
      `would point ${opt("previous")} -> ${second}`,
      DEV_RESTART_DRY,
      "would run claude plugin marketplace update agent-flow",
      "would run claude plugin update agent-flow@agent-flow --scope user",
      "would run codex plugin marketplace remove agent-flow",
      `would run codex plugin marketplace add ${opt(first)}`,
      "would run codex plugin add agent-flow@agent-flow",
      "dry run: nothing was changed",
    ]);
    expect(readlinkSync(opt("current"))).toBe(second);
    expect(calls("systemctl")).toEqual([]);
    expect(calls("systemd-run")).toEqual([]);
  });

  test("--rollback with no previous Release is refused", async () => {
    expect((await prefixed()).code).toBe(0);
    const { code, stderr } = await release("--prefix", w.home, "--rollback");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: rollback: no previous Release to roll back to (${opt("previous")} does not exist)`,
    ]);
  });
});

describe("the tree", () => {
  test("a dirty tree is refused without --prefix, and nothing is written", async () => {
    writeFileSync(join(w.repo, "NOTICE"), "uncommitted\n");
    const { code, stdout, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: build: the working tree has uncommitted changes; commit them (only --prefix takes a dirty tree)",
    ]);
    expect(stdout).toEqual([]);
    expect(writtenUnderHome()).toEqual([]);
  });

  /** The version a dev Release of the dirty tree takes, as --dry-run prints it. */
  async function dirtyVersion(): Promise<string> {
    const { stdout } = await release(
      "--prefix",
      w.home,
      "--binary",
      binaryFor("placeholder"),
      "--dry-run",
    );
    const line = stdout.find((l) => l.startsWith("version "));
    if (line === undefined) throw new Error("--dry-run printed no version");
    return line.slice("version ".length);
  }

  test("under --prefix a dirty tree is a -dirty-<hash> version, new for every change", async () => {
    const commit = await git("rev-parse", "--short=12", "HEAD");
    writeFileSync(join(w.repo, "NOTICE"), "uncommitted\n");
    const tracked = await dirtyVersion();
    expect(tracked).toMatch(new RegExp(`^0\\.1\\.0-${commit}-dirty-[0-9a-f]{8}$`));
    expect((await prefixedWith(binaryFor(tracked))).code).toBe(0);
    expect(readFileSync(opt(`${tracked}/plugin/NOTICE`), "utf8")).toBe("uncommitted\n");

    // An untracked file's bytes count too.
    writeFileSync(join(w.repo, "skills/lane/extra.md"), "one\n");
    const untracked = await dirtyVersion();
    writeFileSync(join(w.repo, "skills/lane/extra.md"), "two\n");
    const changed = await dirtyVersion();
    expect(new Set([tracked, untracked, changed]).size).toBe(3);
    expect((await prefixedWith(binaryFor(changed))).code).toBe(0);
    expect(readFileSync(opt(`${changed}/plugin/skills/lane/extra.md`), "utf8")).toBe("two\n");
  });

  test("a tracked change above 1 MB is hashed from disk, not from one diff on stdout", async () => {
    const commit = await git("rev-parse", "--short=12", "HEAD");
    writeFileSync(join(w.repo, "NOTICE"), `${"0123456789abcdef".repeat(128 * 1024)}\n`);
    const big = await dirtyVersion();
    expect(big).toMatch(new RegExp(`^0\\.1\\.0-${commit}-dirty-[0-9a-f]{8}$`));
    writeFileSync(join(w.repo, "NOTICE"), `${"0123456789abcdef".repeat(128 * 1024)}x\n`);
    expect(await dirtyVersion()).not.toBe(big);
  });

  test("a file git ignores never reaches the tree, and leaves the version clean", async () => {
    writeFileSync(join(w.repo, ".gitignore"), ".DS_Store\n__pycache__/\n");
    const v = await commitAll("ignore");
    writeFileSync(join(w.repo, "skills/lane/.DS_Store"), "finder\n");
    mkdirSync(join(w.repo, "vendor/mattpocock-skills/tdd/__pycache__"));
    writeFileSync(join(w.repo, "vendor/mattpocock-skills/tdd/__pycache__/x.pyc"), "bytes\n");
    // Ignored files leave the tree clean: the Release takes the committed version.
    expect((await prefixedWith(binaryFor(v))).code).toBe(0);
    expect(existsSync(opt(`${v}/plugin/skills/lane/SKILL.md`))).toBe(true);
    expect(existsSync(opt(`${v}/plugin/skills/lane/.DS_Store`))).toBe(false);
    expect(existsSync(opt(`${v}/plugin/vendor/mattpocock-skills/tdd/__pycache__`))).toBe(false);
    const marker = JSON.parse(readFileSync(opt(`${v}/release.json`), "utf8"));
    expect(marker.files.filter((rel: string) => /DS_Store|__pycache__/.test(rel))).toEqual([]);
  });

  test("a missing source is one line naming it", async () => {
    rmSync(join(w.repo, "skills/review"), { recursive: true });
    await commitAll("no review skill");
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual(["release: tree: no skills/review/SKILL.md in the working directory"]);
  });

  test("an incomplete Release directory is refused, never rewritten", async () => {
    const v = await version();
    expect((await prefixed()).code).toBe(0);
    rmSync(opt(`${v}/plugin/harness/codex-t3.md`));
    const { code, stderr } = await prefixed();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: tree: ${opt(v)} is incomplete (no plugin/harness/codex-t3.md); move it away and re-run`,
    ]);
  });

  test("--dry-run writes nothing and runs nothing that changes", async () => {
    const v = await version();
    const { code, stdout, stderr } = await prefixed("--dry-run");
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(writtenUnderHome()).toEqual([]);
    expect(stdout.at(-1)).toBe("dry run: nothing was changed");
    expect(stdout).toContain(`would write ${home(".local/bin/agent-flow")}`);
    expect(stdout).toContain(`would point ${opt("current")} -> ${v}`);
    expect(stdout).toContain(DEV_RESTART_DRY);
    expect(stdout).toContain("would run claude plugin install agent-flow@agent-flow --scope user");
    expect(calls("systemctl")).toEqual([]);
    expect(calls("systemd-run")).toEqual([]);
    expect(calls("claude")).toEqual(["plugin marketplace list --json", "plugin list --json"]);
    expect(binaryCalls(v)).toEqual([]);
  });
});

describe("a dev Release on the Mac", () => {
  test("--prefix with --on mac is refused in one line before any step", async () => {
    script("ssh", [{ argv: ["**"] }]);
    const { code, stdout, stderr } = await release("--on", "mac", "--prefix", w.home);
    expect(code).toBe(2);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual(["release: a dev Release runs on the box only: the Mac has no dev T3"]);
    expect(calls("ssh")).toEqual([]);
    expect(writtenUnderHome()).toEqual([]);
  });

  test.each([
    ["a Release", async () => ["--binary", binaryFor(await version()), ...FAST]],
    ["a rollback", async () => ["--rollback", "--check-ms", "0"]],
  ])(
    "%s under --prefix is refused in one line before any step: the Mac has no dev T3",
    async (_what, argv) => {
      macScripts({ appServer: false, t3Installed: true });
      const { code, stdout, stderr } = await release("--prefix", w.home, ...(await argv()));
      expect(code).toBe(1);
      expect(stdout).toEqual([]);
      expect(stderr).toEqual([
        "release: a dev Release runs on the box only: the Mac has no dev T3",
      ]);
      expect(existsSync(opt())).toBe(false);
      expect(calls("launchctl")).toEqual([]);
      expect(calls("claude")).toEqual([]);
    },
  );

  test("--t3-service is refused under --prefix", async () => {
    macScripts({ appServer: false, t3Installed: false });
    const { code, stdout, stderr } = await prefixed("--t3-service");
    expect(code).toBe(2);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual([
      "release: --t3-service is refused under --prefix: a dev Release never sets up T3's service",
    ]);
  });
});

describe("the Mac's CPU at rest", () => {
  test.each([
    ["59:59.90", "1:00:00.40", "fail"],
    ["23:59:59.99", "1-00:00:00.01", "pass"],
  ])("ps -o time= %s then %s over the 10 s rest", async (before, after, outcome) => {
    macScripts({ appServer: false, t3Installed: true });
    macPs(before);
    clock.during = (_nth, ms) => {
      if (ms === 10_000) macPs(after);
    };
    const { code, stdout, stderr } = await live();
    if (outcome === "fail") {
      expect(code).toBe(1);
      expect(stderr).toEqual([
        "release: restart-and-measure: the daemon uses 5.0 % CPU at rest over 10 s, at or above its 1 % budget; the daemon came to rest after 10 s of waiting; no Release ever passed, so none to roll back to",
      ]);
    } else {
      expect(stderr).toEqual([]);
      expect(code).toBe(0);
      expect(stdout).toContain(
        "measured 16.0 MB allocated (RSS 20.0 MB) and 0.2 % CPU over 10 s at rest (budget 40 MB allocated, under 1 %); the daemon came to rest after 10 s of waiting",
      );
    }
    // Six readings to call it calm (the first starts the run), the measure's own two, then the resident set.
    expect(calls("ps")).toEqual([
      ...Array.from({ length: 8 }, () => "-o time= -p 4242"),
      "-o rss= -p 4242",
    ]);
  });
});

describe("the memory the daemon allocates at rest (REL-6)", () => {
  const mb = (kb: number) => (kb / 1024).toFixed(1);

  test("on the box it reads RssAnon, and reports VmRSS beside it", async () => {
    const pid = await restingProcess();
    const { code, stdout, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout).toContain(
      `measured ${mb(statusKb(pid, "RssAnon"))} MB allocated (VmRSS ${mb(statusKb(pid, "VmRSS"))} MB) and 0.0 % CPU over 0 s at rest (budget 20 MB allocated, under 1 %); ${RESTED}`,
    );
  });

  test.each([
    [
      "box",
      "Name:\tagent-flow\nVmRSS:\t   27308 kB\nRssAnon:\t   19900 kB\nRssFile:\t    7408 kB\n",
      19900,
    ],
    ["box", "Name:\tagent-flow\nVmRSS:\t   27308 kB\nRssFile:\t    7408 kB\n", undefined],
    [
      "mac",
      "agent-flow [1]: 64-bit    Footprint: 34308768 B (16384 bytes per page)\n\nAuxiliary data:\n    phys_footprint: 34308768 B\n",
      33504.65625,
    ],
    ["mac", "agent-flow [1]: 64-bit    Footprint: 33 MB (16384 bytes per page)\n", undefined],
  ] as const)("the %s's parse of %j", (machine, output, kb) => {
    expect(allocatedKb(machine, output)).toBe(kb);
  });

  test.each([
    ["RssAnon:\t   20480 kB\n", null],
    ["RssAnon:\t   20481 kB\n", "the daemon allocates 20.0 MB at rest, above its 20 MB budget"],
    ["RssAnon:\t   20583 kB\n", "the daemon allocates 20.1 MB at rest, above its 20 MB budget"],
    ["RssAnon:\t   23962 kB\n", "the daemon allocates 23.4 MB at rest, above its 20 MB budget"],
  ])("on the box a status of %j, at the 20 MB boundary", (status, refused) => {
    const kb = allocatedKb("box", status);
    expect(kb).toBeDefined();
    expect(memoryRefusal("box", kb ?? 0)).toBe(refused);
  });

  test("each machine has its own budget: 20 MB of RssAnon on the box, 40 MB of footprint on the Mac", () => {
    expect(IDLE_BUDGET_KB_BOX).toBe(20 * 1024);
    expect(IDLE_BUDGET_KB_MAC).toBe(40 * 1024);
    // 32.2 MB, the Mac's reading of 84e063d: within the Mac's budget, above the box's.
    const kb = 32.2 * 1024;
    expect(memoryRefusal("mac", kb)).toBeNull();
    expect(memoryRefusal("box", kb)).toBe(
      "the daemon allocates 32.2 MB at rest, above its 20 MB budget",
    );
    expect(memoryRefusal("mac", 40.1 * 1024)).toBe(
      "the daemon allocates 40.1 MB at rest, above its 40 MB budget",
    );
  });

  test.each([
    [Math.round(32.2 * 1024 * 1024), null],
    [40 * 1024 * 1024, null],
    [40 * 1024 * 1024 + 1, "the daemon allocates 40.0 MB at rest, above its 40 MB budget"],
    [
      Math.round(40.1 * 1024 * 1024),
      "the daemon allocates 40.1 MB at rest, above its 40 MB budget",
    ],
    [Math.round(41 * 1024 * 1024), "the daemon allocates 41.0 MB at rest, above its 40 MB budget"],
  ])("on the Mac a footprint of %d B, at the 40 MB boundary", async (bytes, refused) => {
    macScripts({ appServer: false, t3Installed: true, footprintBytes: bytes });
    const { code, stdout, stderr } = await live();
    expect(calls("footprint")).toEqual([FOOTPRINT_ARGS.join(" ")]);
    if (refused === null) {
      expect(stderr).toEqual([]);
      expect(code).toBe(0);
      expect(stdout).toContain(
        `measured ${(bytes / 1024 / 1024).toFixed(1)} MB allocated (RSS 20.0 MB) and 0.0 % CPU over 10 s at rest (budget 40 MB allocated, under 1 %); ${RESTED}`,
      );
    } else {
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: restart-and-measure: ${refused}; ${RESTED}; no Release ever passed, so none to roll back to`,
      ]);
    }
  });

  test("a measure of the Mac from a box host picks the Mac's budget, by uname and never by the host's platform", async () => {
    const platform = Object.getOwnPropertyDescriptor(process, "platform");
    Object.defineProperty(process, "platform", { value: "linux" });
    try {
      macScripts({
        appServer: false,
        t3Installed: true,
        footprintBytes: Math.round(32.2 * 1024 * 1024),
      });
      const { code, stdout, stderr } = await live();
      expect(stderr).toEqual([]);
      expect(code).toBe(0);
      expect(stdout).toContain(
        "measured 32.2 MB allocated (RSS 20.0 MB) and 0.0 % CPU over 10 s at rest (budget 40 MB allocated, under 1 %); the daemon came to rest after 10 s of waiting",
      );
    } finally {
      if (platform) Object.defineProperty(process, "platform", platform);
    }
  });

  test("on the Mac a footprint it cannot read is refused", async () => {
    macScripts({ appServer: false, t3Installed: true });
    footprintOf("many");
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: restart-and-measure: cannot read the daemon's memory and CPU (pid 4242); the daemon came to rest after 10 s of waiting; no Release ever passed, so none to roll back to",
    ]);
  });
});

describe("the wait for a calm daemon (REL-6)", () => {
  const NONE = "no Release ever passed, so none to roll back to";
  const MAC_MEASURED =
    "measured 16.0 MB allocated (RSS 20.0 MB) and 0.0 % CPU over 10 s at rest (budget 40 MB allocated, under 1 %)";
  /** `n` hundredths of a second, as `ps -o time=` prints them. */
  const cpuTime = (n: number) => `0:${(n / 100).toFixed(2).padStart(5, "0")}`;

  /** A box Release measured over the full 10 s window. */
  async function rested() {
    return await prefixedFor(binaryFor(await version()), 10_000);
  }

  test("calm is five readings of 2 s under 1 %, waited for at most 60 s", () => {
    expect([CALM_READINGS, CALM_READING_MS, CALM_LIMIT_MS]).toEqual([5, 2_000, 60_000]);
  });

  test("on the box, calm at once: 10 s of readings, then the one 10 s measure", async () => {
    const { code, stdout, stderr } = await rested();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(clock.slept).toEqual([...CALM_AT_ONCE, 10_000]);
    expect(stdout.filter((line) => line.startsWith("measured "))).toEqual([
      expect.stringMatching(
        / over 10 s at rest \(.*\); the daemon came to rest after 10 s of waiting$/,
      ),
    ]);
  });

  test("on the box, calm later: a daemon busy for 8 s is measured once it rests", async () => {
    const busy = await busyProcess();
    servicePid(busy);
    clock.during = async (nth) => {
      if (nth <= 4) await burn(busy);
      if (nth === 4) process.kill(busy, "SIGSTOP");
    };
    try {
      const { code, stdout, stderr } = await rested();
      expect(stderr).toEqual([]);
      expect(code).toBe(0);
      expect(stdout.find((line) => line.startsWith("measured "))).toEndWith(
        "; the daemon came to rest after 18 s of waiting",
      );
      expect(clock.slept).toEqual([2_000, 2_000, 2_000, 2_000, ...CALM_AT_ONCE, 10_000]);
    } finally {
      process.kill(busy, "SIGKILL");
    }
  });

  test("on the Mac, a burst between calm readings starts the run again", async () => {
    macScripts({ appServer: false, t3Installed: true });
    // The fifth reading holds a page's reads, 2 s of CPU: the four calm ones before it do not count.
    clock.during = (nth) => {
      if (nth === 5) macPs(cpuTime(205));
    };
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout).toContain(`${MAC_MEASURED}; the daemon came to rest after 20 s of waiting`);
    expect(clock.slept).toEqual([...CALM_AT_ONCE, ...CALM_AT_ONCE, 10_000]);
  });

  test.each([
    [1, 10, "one tick in 2 s is 0.5 %: calm"],
    [2, 60, "two ticks in 2 s is 1 %, at the budget: never calm"],
  ])("on the Mac, %d hundredths of CPU in each reading", async (step, waited, _why) => {
    macScripts({ appServer: false, t3Installed: true });
    // From 20.23 s used, where 20.27 - 20.25 is a hair under 0.02 in floating point.
    macPs(cpuTime(2_023));
    clock.during = (nth, ms) => {
      if (ms === 2_000) macPs(cpuTime(2_023 + nth * step));
    };
    const { stdout } = await live();
    expect(clock.slept).toEqual([...Array.from({ length: waited / 2 }, () => 2_000), 10_000]);
    expect(stdout).toContain(
      `${MAC_MEASURED}; the daemon ${waited === 10 ? "came to rest after 10 s of waiting" : "never came to rest in 60 s of waiting"}`,
    );
  });

  test("on the Mac, never calm: measured once all the same, and refused as it is", async () => {
    macScripts({ appServer: false, t3Installed: true });
    macPs(cpuTime(0));
    clock.during = (nth, ms) => macPs(cpuTime(ms === 10_000 ? 30 * 10 + 50 : nth * 10));
    const { code, stdout, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: the daemon uses 5.0 % CPU at rest over 10 s, at or above its 1 % budget; the daemon never came to rest in 60 s of waiting; ${NONE}`,
    ]);
    expect(clock.slept).toEqual([...Array.from({ length: 30 }, () => 2_000), 10_000]);
    expect(stdout.filter((line) => line.startsWith("measured "))).toEqual([]);
  });

  test("on the box, a daemon gone during the wait is a failure, never measured, and rolls back", async () => {
    const first = await version();
    expect((await prefixed()).code).toBe(0);
    await commitAll("second");
    const busy = await busyProcess();
    servicePid(busy);
    clock = new FakeClock();
    clock.during = async (nth) => {
      if (nth === 1) return await burn(busy);
      stop(busy);
      while (existsSync(`/proc/${busy}`)) await Bun.sleep(5);
      // systemd starts it again: another process, never the one being read.
      servicePid(await restingProcess());
    };
    const { code, stderr } = await rested();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: lost the daemon (pid ${busy}) 4 s into the wait for it to come to rest: it died or restarted, or cannot be read; rolled back to ${first}`,
    ]);
    expect(clock.slept).toEqual([2_000, 2_000]);
    expect(readlinkSync(opt("verified"))).toBe(first);
  });

  test("on the Mac, a daemon gone during the wait is a failure, never measured", async () => {
    macScripts({ appServer: false, t3Installed: true });
    clock.during = (nth) => {
      if (nth === 2) script("ps", [{ argv: ["**"], exit: 1 }]);
    };
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: restart-and-measure: lost the daemon (pid 4242) 4 s into the wait for it to come to rest: it died or restarted, or cannot be read (ps: exited 1); ${NONE}`,
    ]);
    expect(clock.slept).toEqual([2_000, 2_000]);
    expect(calls("footprint")).toEqual([]);
  });

  test("on the Mac, a daemon gone during the measure still says how long the wait was", async () => {
    macScripts({ appServer: false, t3Installed: true });
    clock.during = (_nth, ms) => {
      if (ms === 10_000) script("ps", [{ argv: ["**"], exit: 1 }]);
    };
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([`release: restart-and-measure: ps: exited 1; ${RESTED}; ${NONE}`]);
  });
});

describe("the units' PATH", () => {
  /**
   * A releasing PATH as `bun run release` hands it over from a worktree:
   * the node_modules/.bin chain (the worktree's twice, then each parent's up
   * to /node_modules/.bin), the shell's own entries with a repeat, and a
   * Claude plugin cache dir under `cacheHome`. It cleans to `${w.bin}:/opt/tools`.
   */
  function sessionPath(cacheHome: string): string {
    const worktree = join(dirname(w.repo), "checkout/.worktrees/lane");
    return [
      join(worktree, "node_modules/.bin"),
      join(worktree, "node_modules/.bin"),
      join(dirname(worktree), "node_modules/.bin"),
      join(dirname(w.repo), "checkout/node_modules/.bin"),
      join(dirname(w.repo), "node_modules/.bin"),
      "/node_modules/.bin",
      w.bin,
      "/opt/tools",
      `${w.bin}/`,
      w.bin.replace(/\//g, "//"),
      join(cacheHome, ".claude/plugins/cache/mac-computer-use/mac-computer-use/0.6.0/bin"),
    ].join(":");
  }
  /** The one line a Release whose cleaned PATH lost `name` is refused with. */
  function notOnPath(name: string): string {
    return `release: ${name} is not on PATH once its node_modules/.bin, ~/.claude/plugins/cache and repeated entries are dropped; the daemon's unit carries PATH, so put ${name} on it and re-run`;
  }
  /** Moves the fake `name` out of `bin` into `dir`, a session-only directory. */
  function moveFake(name: string, dir: string): void {
    rmSync(join(w.bin, name));
    writeFake(dir, name);
  }

  test("the dev systemd-run calls carry the releasing PATH without its session-only entries", async () => {
    w.env.PATH = sessionPath(w.realHome);
    w.unitPath = `${w.bin}:/opt/tools`;
    const { code, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(calls("systemd-run")).toEqual(devRuns());
  });

  test("the box's service carries the releasing PATH without its session-only entries", async () => {
    w.env.PATH = sessionPath(w.home);
    const { code, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    const unit = text(".config/systemd/user/agent-flow.service");
    expect(unit).toContain(`Environment=PATH=${w.bin}:/opt/tools\n`);
  });

  test("the Mac's plist carries the releasing PATH without its session-only entries", async () => {
    macScripts({ appServer: false, t3Installed: true });
    w.env.PATH = sessionPath(w.home);
    const { code, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(text("Library/LaunchAgents/agent-flow.plist")).toContain(
      `<key>PATH</key>\n    <string>${w.bin}:/opt/tools</string>`,
    );
  });

  test("a cleaned PATH that no longer finds t3 is refused in one line, before anything is written", async () => {
    const binary = binaryFor(await version());
    const worktreeBin = join(temp("release-worktree-"), "node_modules/.bin");
    moveFake("t3", worktreeBin);
    w.env.PATH = `${worktreeBin}:${w.bin}`;
    for (const argv of [["--prefix", w.home, "--rest-ms", "0"], []]) {
      const { code, stdout, stderr } = await release(
        "--binary",
        binary,
        "--check-ms",
        "0",
        ...argv,
      );
      expect(code).toBe(1);
      expect(stdout).toEqual([]);
      expect(stderr).toEqual([notOnPath("t3")]);
      expect(writtenUnderHome()).toEqual([]);
    }
    expect(calls("systemctl")).toEqual([]);
    expect(calls("systemd-run")).toEqual([]);
    expect(calls("launchctl")).toEqual([]);
  });

  test("a live Release whose cleaned PATH no longer finds tailscale is refused in one line", async () => {
    const binary = binaryFor(await version());
    const cache = join(w.home, ".claude/plugins/cache/tools/tools/1.0.0/bin");
    moveFake("tailscale", cache);
    w.env.PATH = `${w.bin}:${cache}`;
    const { code, stdout, stderr } = await release("--binary", binary, "--check-ms", "0");
    expect(code).toBe(1);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual([notOnPath("tailscale")]);
    // The home holds only the plugin cache the test put there.
    expect(writtenUnderHome()).toEqual([".claude"]);
    expect(readdirSync(home(".claude"))).toEqual(["plugins"]);
    expect(readdirSync(home(".claude/plugins"))).toEqual(["cache"]);
    expect(calls("systemctl")).toEqual([]);
  });

  test("a dev Release needs no tailscale on its cleaned PATH", async () => {
    rmSync(join(w.bin, "tailscale"));
    const { code, stderr } = await prefixed();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
  });
});

describe("refusals", () => {
  test.each([
    ["the real home", () => w.realHome, () => w.realHome],
    ["the real home, with a trailing slash", () => `${w.realHome}/`, () => w.realHome],
    ["its parent", () => dirname(w.realHome), () => dirname(w.realHome)],
    ["/", () => "/", () => "/"],
    ["the real home, spelled with a /.", () => `${w.realHome}/.`, () => `${w.realHome}/.`],
    [
      "the real home, through a symlink",
      () => {
        symlinkSync(w.realHome, join(dirname(w.realHome), "linked-home"));
        return join(dirname(w.realHome), "linked-home");
      },
      () => join(dirname(w.realHome), "linked-home"),
    ],
  ])("a --prefix that is %s is refused in one line", async (_what, prefix, shown) => {
    const { code, stdout, stderr } = await release(
      "--prefix",
      prefix(),
      "--binary",
      binaryFor(await version()),
      ...FAST,
    );
    expect(code).toBe(2);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual([
      `release: --prefix ${shown()} is or holds the real home ${w.realHome}; pick a directory outside it`,
    ]);
  });

  test.each([
    ["a relative entry", () => `${w.bin}:tools/bin`, '"tools/bin"'],
    ["an empty entry", () => `${w.bin}::/usr/bin`, '""'],
    ["an entry with a space", () => `/opt/my tools:${w.bin}`, '"/opt/my tools"'],
    ["an entry with a quote", () => `${w.bin}:/opt/it's`, `"/opt/it's"`],
    ["an entry with a newline", () => `${w.bin}:/opt/a\nb`, '"/opt/a\\nb"'],
  ])(
    "a PATH with %s is refused in one line, before anything is written",
    async (_what, path, shown) => {
      const binary = binaryFor(await version());
      w.env.PATH = path();
      for (const argv of [["--prefix", w.home, "--rest-ms", "0"], []]) {
        const { code, stdout, stderr } = await release(
          "--binary",
          binary,
          "--check-ms",
          "0",
          ...argv,
        );
        expect(code).toBe(1);
        expect(stdout).toEqual([]);
        expect(stderr).toEqual([
          `release: PATH entry ${shown} is not an absolute path of letters, digits and ._/@+-; the daemon's unit carries PATH, so fix it and re-run`,
        ]);
        expect(writtenUnderHome()).toEqual([]);
      }
      expect(calls("systemctl")).toEqual([]);
      expect(calls("systemd-run")).toEqual([]);
      expect(calls("launchctl")).toEqual([]);
    },
  );

  test.each([
    ["unset", undefined],
    ["empty", ""],
  ])("a PATH that is %s is refused in one line", async (_what, path) => {
    const binary = binaryFor(await version());
    if (path === undefined) delete w.env.PATH;
    else w.env.PATH = path;
    const { code, stdout, stderr } = await release("--binary", binary, "--check-ms", "0");
    expect(code).toBe(1);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual([
      "release: PATH is not set; the daemon's unit carries PATH, so set it and re-run",
    ]);
    expect(writtenUnderHome()).toEqual([]);
  });

  test("--rest-ms below 10000 is refused without --prefix", async () => {
    const { code, stdout, stderr } = await release(
      "--binary",
      binaryFor(await version()),
      "--rest-ms",
      "9999",
    );
    expect(code).toBe(2);
    expect(stdout).toEqual([]);
    expect(stderr).toEqual([
      "release: --rest-ms below 10000 is refused without --prefix: the idle budget is measured over 10 s",
    ]);
    expect(writtenUnderHome()).toEqual([]);
  });
});

describe("a live Release on the Mac", () => {
  test("loads the LaunchAgent agent-flow and serves 8446 and 8447 to the live ports", async () => {
    macScripts({ appServer: false, t3Installed: true });
    script("launchctl", [
      { argv: ["print", "gui/501/agent-flow"], fail: "Could not find service" },
      { argv: ["**"] },
    ]);
    // Not loaded until bootstrapped: the measurement then finds no pid.
    const { code, stdout, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: restart-and-measure: launchctl: exited 1: Could not find service; no Release ever passed, so none to roll back to",
    ]);
    const plist = text("Library/LaunchAgents/agent-flow.plist");
    expect(plist).toContain("<string>agent-flow</string>");
    expect(plist).toContain(`<key>HOME</key>\n    <string>${w.home}</string>`);
    expect(plist).toContain(`<key>PATH</key>\n    <string>${w.bin}</string>`);
    expect(plist).not.toContain("AGENT_FLOW_MODE");
    expect(calls("launchctl")).toEqual([
      "print gui/501/agent-flow",
      `bootstrap gui/501 ${home("Library/LaunchAgents/agent-flow.plist")}`,
      "kickstart -k gui/501/agent-flow",
      "print gui/501/agent-flow",
    ]);
    expect(calls("tailscale")).toEqual([
      LOGIN_READ,
      "serve status --json",
      `serve --bg --https=8446 http://127.0.0.1:${API_PORT}`,
      `serve --bg --https=8447 http://127.0.0.1:${PROTOTYPE_PORT}`,
    ]);
    expect(stdout).toContain(`served 8446 -> http://127.0.0.1:${API_PORT}`);
  });

  test("serve refuses a port Funnel exposes", async () => {
    macScripts({ appServer: false, t3Installed: true });
    ownTailscale({ AllowFunnel: { "bernardos-macbook-pro.tailce967b.ts.net:8446": true } });
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: serve: Funnel is on for port 8446; turn it off, then re-run",
    ]);
  });

  test("the T3 service is set up only under --t3-service, with t3 service install and never --yes", async () => {
    macScripts({ appServer: false, t3Installed: false });
    const skipped = await live();
    expect(skipped.code).toBe(0);
    expect(skipped.stdout).toContain(T3_SKIPPED);
    expect(calls("t3")).toEqual([]);
    expect(calls("defaults")).toEqual([]);
    expect(calls("curl")).toEqual([]);

    const { code, stdout } = await live("--t3-service");
    expect(code).toBe(0);
    expect(stdout).toContain(T3_SET_UP);
    // Connect and LAN stay off: no `t3 up`, no --yes, no route flag.
    expect(calls("t3")).toEqual(T3_INSTALLS);
    expect(calls("curl")).toEqual(["-s -o /dev/null -m 5 http://127.0.0.1:3773/"]);

    // Once installed at the app's version, a later Release leaves it alone.
    macScripts({ appServer: false, t3Installed: true });
    forget("t3");
    const again = await live("--t3-service");
    expect(again.code).toBe(0);
    expect(again.stdout).toContain("unchanged t3 service 0.1.15");
    expect(calls("t3")).toEqual(["--version", "status --json"]);
  });

  test("a t3 service install that installs nothing fails the step with the status t3 reads", async () => {
    macScripts({ appServer: false, t3Installed: false, afterInstall: "nothing" });
    const { code, stdout, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: shim-and-service: t3 service install did not set up the service: t3 status reads service not installed, T3 Connect off, Local network off; run t3 status on the Mac, then re-run",
    ]);
    expect(stdout.filter((line) => line.startsWith("set up t3 service"))).toEqual([]);
    expect(calls("t3")).toEqual(T3_INSTALLS);
  });

  test.each([
    [
      "T3 Connect on",
      { installedVersion: "0.1.15", connect: true },
      "service installed at t3@0.1.15, T3 Connect on, Local network off",
    ],
    [
      "the LAN on",
      { installedVersion: "0.1.15", lan: true },
      "service installed at t3@0.1.15, T3 Connect off, Local network on",
    ],
    [
      "the host overridden",
      { installedVersion: "0.1.15", hostOverride: "0.0.0.0" },
      'service installed at t3@0.1.15, T3 Connect off, Local network overridden (T3CODE_HOST "0.0.0.0")',
    ],
    [
      "an older version",
      { installedVersion: "0.1.14" },
      "service installed at t3@0.1.14, T3 Connect off, Local network off",
    ],
  ])("a service t3 status reads with %s fails the step", async (_what, after, line) => {
    macScripts({ appServer: false, t3Installed: false, afterInstall: after });
    const { code, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: shim-and-service: t3 service install did not set up the service: t3 status reads ${line}; run t3 status on the Mac, then re-run`,
    ]);
  });

  test.each([
    ["T3 Connect on", { connect: true }, "T3 Connect on, Local network off"],
    ["the LAN on", { lan: true }, "T3 Connect off, Local network on"],
  ])(
    "a service at the app's version with %s is refused, not unchanged",
    async (_what, routes, line) => {
      macScripts({ appServer: false, t3Installed: true });
      writeScript(w.fakes, "t3", {
        answers: [
          { argv: ["--version"], stdout: "t3 v0.1.15\n" },
          {
            argv: ["status", "--json"],
            stdout: t3Status({ installedVersion: "0.1.15", ...routes }),
          },
        ],
      });
      const { code, stdout, stderr } = await live("--t3-service");
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: shim-and-service: the t3 service 0.1.15 has a route on: t3 status reads service installed at t3@0.1.15, ${line}; turn T3 Connect and the LAN off on the Mac, then re-run`,
      ]);
      expect(stdout).not.toContain("unchanged t3 service 0.1.15");
      expect(calls("t3")).toEqual(["--version", "status --json"]);
    },
  );

  test("the Mac's own t3 status, and one with no connect or hostOverride key, read as set up", async () => {
    macScripts({ appServer: false, t3Installed: false });
    const mac = structuredClone(MAC_T3_STATUS);
    mac.service.installedVersion = "0.1.15";
    writeScript(w.fakes, "t3-installed", {
      answers: [{ argv: ["status", "--json"], stdout: JSON.stringify(mac) }],
    });
    expect((await live("--t3-service")).stdout).toContain(T3_SET_UP);

    macScripts({ appServer: false, t3Installed: false });
    delete mac.connect;
    delete mac.lan.hostOverride;
    writeScript(w.fakes, "t3-installed", {
      answers: [{ argv: ["status", "--json"], stdout: JSON.stringify(mac) }],
    });
    const { code, stdout } = await live("--t3-service");
    expect(code).toBe(0);
    expect(stdout).toContain(
      "set up t3 service 0.1.15 (t3 service install; t3 status reads service installed at t3@0.1.15, T3 Connect unavailable, Local network off)",
    );
  });

  test("T3 Connect unavailable in the build reads as off", async () => {
    macScripts({
      appServer: false,
      t3Installed: false,
      afterInstall: { installedVersion: "0.1.15", connect: null },
    });
    const { code, stdout } = await live("--t3-service");
    expect(code).toBe(0);
    expect(stdout).toContain(
      "set up t3 service 0.1.15 (t3 service install; t3 status reads service installed at t3@0.1.15, T3 Connect unavailable, Local network off)",
    );
  });

  test("an older service is updated: t3 service install, then t3 service restart", async () => {
    macScripts({ appServer: false, t3Installed: "0.1.14" });
    const { code, stdout } = await live("--t3-service");
    expect(code).toBe(0);
    expect(stdout).toContain(
      "updated t3 service 0.1.14 to 0.1.15 (t3 service install, t3 service restart; t3 status reads service installed at t3@0.1.15, T3 Connect off, Local network off)",
    );
    expect(calls("t3")).toEqual([
      "--version",
      "status --json",
      "service install",
      "service restart",
      "status --json",
    ]);
  });

  test("--dry-run names t3 service install and reads no status after it", async () => {
    macScripts({ appServer: false, t3Installed: false });
    const { code, stdout } = await live("--t3-service", "--dry-run");
    expect(code).toBe(0);
    expect(stdout).toContain("would run t3 service install");
    expect(stdout.filter((line) => line.startsWith("set up t3 service"))).toEqual([]);
    expect(calls("t3")).toEqual(["--version", "status --json"]);
  });

  test("the T3 step refuses while the desktop app's server answers", async () => {
    macScripts({ appServer: true, t3Installed: false });
    const { code, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      'release: shim-and-service: the T3 Code app\'s own server answers at "http://127.0.0.1:3773"; quit the T3 Code app, then re-run',
    ]);
    expect(calls("t3")).toEqual(["--version", "status --json"]);
  });

  /** T3's runtime file as the Mac's app or service writes it, in the live home. */
  function runtime(fields: Record<string, unknown>): void {
    const file = {
      host: "0.0.0.0",
      port: 3773,
      origin: "http://0.0.0.0:3773",
      serverVersion: "0.1.15",
      startedAt: "2026-12-13T09:00:00.000Z",
      ...fields,
    };
    writeFileSync(home(T3_RUNTIME), JSON.stringify(file));
  }

  test.each([
    ["false", { pid: APP_PID, serviceManaged: false }],
    ["missing", { pid: APP_PID }],
  ])(
    "the app's own server, alive with serviceManaged %s, refuses t3 service install whatever port it is on",
    async (_what, fields) => {
      macScripts({ appServer: false, t3Installed: false });
      runtime(fields);
      const { code, stderr } = await live("--t3-service");
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: shim-and-service: the T3 Code app's own server runs at "http://0.0.0.0:3773" (pid ${APP_PID}); quit the T3 Code app, then re-run`,
      ]);
      expect(calls("t3")).toEqual(["--version", "status --json"]);
    },
  );

  test("a dead pid is no server: t3 service install runs after a probe of its origin", async () => {
    macScripts({ appServer: false, t3Installed: false });
    runtime({ pid: 8888, serviceManaged: false });
    const { stdout } = await live("--t3-service");
    expect(stdout).toContain(T3_SET_UP);
    expect(calls("curl")).toEqual(["-s -o /dev/null -m 5 http://127.0.0.1:3773/"]);
  });

  test("an origin that answers is refused even without a pid", async () => {
    macScripts({ appServer: true, t3Installed: false });
    runtime({ serviceManaged: false });
    const { code, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      'release: shim-and-service: the T3 Code app\'s own server answers at "http://0.0.0.0:3773"; quit the T3 Code app, then re-run',
    ]);
  });

  test("a server T3's service manages is the service itself: t3 service install runs", async () => {
    macScripts({ appServer: true, t3Installed: false });
    runtime({ pid: APP_PID, serviceManaged: true });
    const { stdout } = await live("--t3-service");
    expect(stdout).toContain(T3_SET_UP);
    expect(calls("curl")).toEqual([]);
  });

  test("an unreadable runtime file is refused: the guard never passes blind", async () => {
    macScripts({ appServer: false, t3Installed: false });
    writeFileSync(home(T3_RUNTIME), "{ half-written");
    const { code, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: shim-and-service: ${home(T3_RUNTIME)} names no T3 server (no origin, host or port); quit the T3 Code app or fix the file, then re-run`,
    ]);
    expect(calls("t3")).toEqual(["--version", "status --json"]);
  });

  test("no runtime file is no server: t3 service install runs", async () => {
    macScripts({ appServer: true, t3Installed: false });
    rmSync(home(T3_RUNTIME));
    const { stdout, stderr } = await live("--t3-service");
    expect(stdout).toContain(T3_SET_UP);
    expect(calls("curl")).toEqual([]);
    // Without the file the config seed has no T3 address: a later step's line, not the guard's.
    expect(stderr[0]).toStartWith("release: config-seeds: ");
  });

  test("a PATH entry that reads like a template mark is written as it is", async () => {
    macScripts({ appServer: false, t3Installed: true });
    w.env.PATH = `${w.bin}:/opt/@HOME@`;
    const { code, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(text("Library/LaunchAgents/agent-flow.plist")).toContain(
      `<key>PATH</key>\n    <string>${w.bin}:/opt/@HOME@</string>`,
    );
    // Loaded and rewritten: booted out, booted in again, kickstarted, measured.
    expect(calls("launchctl")).toEqual([
      "print gui/501/agent-flow",
      "bootout gui/501/agent-flow",
      `bootstrap gui/501 ${home("Library/LaunchAgents/agent-flow.plist")}`,
      "kickstart -k gui/501/agent-flow",
      "print gui/501/agent-flow",
    ]);
    // The T3 address is seeded from T3's runtime file.
    expect(JSON.parse(text(".config/agent-flow/config.json")).t3_address).toBe(
      "ws://127.0.0.1:3773/ws",
    );
  });

  test.each([
    ["its origin", { host: null, port: 3773, origin: "http://127.0.0.1:3773" }, "127.0.0.1:3773"],
    ["its origin's host", { host: null, port: 3773, origin: "http://[::1]:3773" }, "[::1]:3773"],
    ["127.0.0.1 without an origin", { host: null, port: 3773 }, "127.0.0.1:3773"],
    [
      "its origin, with no host key",
      { port: 3773, origin: "http://127.0.0.1:3773" },
      "127.0.0.1:3773",
    ],
    [
      "an origin ending in a slash",
      { host: null, port: 3773, origin: "http://100.64.1.2:3773/" },
      "100.64.1.2:3773",
    ],
  ])(
    "a T3 service's runtime file with host null seeds the T3 address from %s",
    async (_what, fields, address) => {
      macScripts({ appServer: false, t3Installed: true });
      writeFileSync(home(T3_RUNTIME), JSON.stringify({ serviceManaged: true, ...fields }));
      const { code, stderr } = await live();
      expect(stderr).toEqual([]);
      expect(code).toBe(0);
      expect(JSON.parse(text(".config/agent-flow/config.json")).t3_address).toBe(
        `ws://${address}/ws`,
      );
    },
  );

  test("config and state directories a daemon made 0755 are made 0700, even when kept", async () => {
    macScripts({ appServer: false, t3Installed: true });
    for (const rel of [".config/agent-flow", ".local/state/agent-flow"]) {
      mkdirSync(home(rel), { recursive: true });
      chmodSync(home(rel), 0o755);
    }
    const { code, stdout, stderr } = await live();
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    for (const rel of [".config/agent-flow", ".local/state/agent-flow"]) {
      expect(mode(rel)).toBe(0o700);
      expect(stdout).toContain(`made ${home(rel)} 0700 (was 0755)`);
    }
  });

  test.each([
    ["a symlink to a directory", "link", "is a symlink, not a directory"],
    ["a file", "file", "is not a directory"],
  ])(
    "a config directory that is %s is refused, never chmodded through",
    async (_what, kind, why) => {
      macScripts({ appServer: false, t3Installed: true });
      mkdirSync(home(".config"), { recursive: true });
      const elsewhere = temp("release-elsewhere-");
      chmodSync(elsewhere, 0o755);
      if (kind === "link") symlinkSync(elsewhere, home(".config/agent-flow"));
      else writeFileSync(home(".config/agent-flow"), "not a directory\n", { mode: 0o644 });
      const { code, stderr } = await live();
      expect(code).toBe(1);
      expect(stderr).toEqual([
        `release: tree: ${home(".config/agent-flow")} ${why}; move it away and re-run`,
      ]);
      expect(existsSync(opt("current"))).toBe(false);
      expect(statSync(elsewhere).mode & 0o777).toBe(0o755);
      if (kind === "file") expect(statSync(home(".config/agent-flow")).mode & 0o777).toBe(0o644);
    },
  );

  test("no T3 runtime file, no T3 address: one line", async () => {
    macScripts({ appServer: false, t3Installed: true });
    rmSync(home(".t3"), { recursive: true });
    const { code, stderr } = await live();
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: config-seeds: no ${home(T3_RUNTIME)}, so no T3 address to seed; start T3, then re-run`,
    ]);
  });

  test("a t3 CLI at another version than the app is refused", async () => {
    macScripts({ appServer: false, t3Installed: false });
    script("t3", [{ argv: ["--version"], stdout: "t3 v0.1.14\n" }]);
    const { code, stderr } = await live("--t3-service");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: shim-and-service: the t3 CLI is 0.1.14 but the T3 Code app is 0.1.15; install t3 0.1.15, then re-run",
    ]);
  });
});

describe("--on mac", () => {
  async function pushed(): Promise<string> {
    const origin = join(temp("release-origin-"), "origin.git");
    await git("init", "--quiet", "--bare", origin);
    await git("remote", "add", "origin", origin);
    await git("push", "--quiet", "origin", "main");
    return await git("rev-parse", "HEAD");
  }

  /** The Mac's last-release line from an earlier Release. */
  const EARLIER = "released 0.1.0-0123456789ab at 2026-12-13T09:00:00.000Z";
  /**
   * ssh on the Mac: its last-release line reads `before` (nothing when null)
   * until the Release runs, and `after` from then on (unchanged when null);
   * the Release's own call answers with `release`.
   */
  async function macSsh(
    options: { before?: string | null; after?: string | null; release?: Partial<Answer> } = {},
  ): Promise<void> {
    const markerRead = (line: string | null): Answer => ({
      argv: ["-o", "BatchMode=yes", "*", MARKER_READ],
      ...(line === null
        ? { exit: 1, stderr: `cat: ${MAC_MARKER}: No such file or directory\n` }
        : { stdout: `${line}\n` }),
    });
    const runs = (answers: Answer[]): Answer[] => [
      ...answers,
      { argv: ["-o", "BatchMode=yes", "*", RELEASE_RUN], ...options.release },
      { argv: ["-o", "BatchMode=yes", "*", `${RELEASE_RUN} '--t3-service'`], ...options.release },
      { argv: ["**"] },
    ];
    const before = options.before === undefined ? EARLIER : options.before;
    script("ssh", runs([markerRead(before)]));
    const after =
      options.after === undefined
        ? `released ${await version()} at 2026-12-14T07:00:00.000Z`
        : options.after;
    rmSync(join(w.fakes, "ssh-after.json"), { force: true });
    if (after !== null) writeScript(w.fakes, "ssh-after", { answers: runs([markerRead(after)]) });
  }

  test("the box's own PATH is not checked: the Mac's Release writes the Mac's units", async () => {
    await pushed();
    await macSsh();
    w.env.PATH = `${w.bin}:node_modules/.bin`;
    const { code, stderr } = await release("--on", "mac");
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
  });

  test("runs the Mac's Release over ssh at this commit, detached, in its clone; then reads its last-release line", async () => {
    const commit = await pushed();
    await macSsh();
    const { code, stdout, stderr } = await release("--on", "mac", "--t3-service");
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
    expect(stdout.at(-1)).toBe(`on mac: released ${await version()}`);
    expect(readLog(w.fakes, "ssh")).toEqual([
      [
        "-o",
        "BatchMode=yes",
        "mac",
        "'git' '-C' 'Projects/personal/agent-flow' 'fetch' '--quiet' 'origin'",
      ],
      [
        "-o",
        "BatchMode=yes",
        "mac",
        `'git' '-C' 'Projects/personal/agent-flow' 'checkout' '--quiet' '--detach' '${commit}'`,
      ],
      ["-o", "BatchMode=yes", "mac", MARKER_READ],
      ["-o", "BatchMode=yes", "mac", `${RELEASE_RUN} '--t3-service'`],
      ["-o", "BatchMode=yes", "mac", MARKER_READ],
    ]);
  });

  test("a first Mac Release, with no last-release line before it, passes", async () => {
    await pushed();
    await macSsh({ before: null });
    const { code, stderr } = await release("--on", "mac");
    expect(stderr).toEqual([]);
    expect(code).toBe(0);
  });

  test("a rerun the Mac did not run (bun's usage, exit 0) fails though its version was released", async () => {
    const v = await version();
    await pushed();
    const line = `released ${v} at 2026-12-13T09:00:00.000Z`;
    // bun 1.4.0's `bun --cwd <dir> run` printed its usage and exited 0.
    await macSsh({
      before: line,
      after: null,
      release: { stdout: "Usage: bun <command> [...flags]\n" },
    });
    const { code, stderr } = await release("--on", "mac");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: on-mac: the Mac's Release exited 0, but its .local/state/agent-flow/last-release still reads ${JSON.stringify(line)}, not a new "released ${v} at …" line; read its output above`,
    ]);
  });

  test("a Mac Release that exits 0 having released another version fails with what it read", async () => {
    await pushed();
    const line = "released 0.1.0-fedcba987654 at 2026-12-14T07:00:00.000Z";
    await macSsh({ after: line });
    const { code, stderr } = await release("--on", "mac");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: on-mac: the Mac's Release exited 0, but its .local/state/agent-flow/last-release reads ${JSON.stringify(line)}, not a new "released ${await version()} at …" line; read its output above`,
    ]);
  });

  test("a Mac with no last-release line after it exits 0 fails in one line", async () => {
    await pushed();
    await macSsh({ before: null, after: null });
    const { code, stderr } = await release("--on", "mac");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      `release: on-mac: the Mac's Release exited 0, but its .local/state/agent-flow/last-release reads nothing (ssh: exited 1: cat: .local/state/agent-flow/last-release: No such file or directory), not a new "released ${await version()} at …" line; read its output above`,
    ]);
  });

  test("a last-release read that fails for any reason but a missing file refuses before the Mac's Release runs", async () => {
    await pushed();
    script("ssh", [
      {
        argv: ["-o", "BatchMode=yes", "*", MARKER_READ],
        exit: 255,
        stderr: "ssh: connect to host mac port 22: Operation timed out\n",
      },
      { argv: ["**"] },
    ]);
    const { code, stderr } = await release("--on", "mac");
    expect(code).toBe(1);
    expect(stderr).toEqual([
      "release: on-mac: cannot read the Mac's .local/state/agent-flow/last-release before its Release (ssh: exited 255: ssh: connect to host mac port 22: Operation timed out), so its outcome could not be told; re-run",
    ]);
    expect(calls("ssh").some((call) => call.includes("'run' 'release'"))).toBe(false);
  });

  test("the ssh host is the Instance config's mac_host", async () => {
    await pushed();
    mkdirSync(home(".config/agent-flow"), { recursive: true });
    writeFileSync(home(".config/agent-flow/config.json"), JSON.stringify({ mac_host: "studio" }));
    await macSsh();
    expect((await release("--on", "mac")).code).toBe(0);
    expect(readLog(w.fakes, "ssh").map((argv) => argv[2])).toEqual(Array(5).fill("studio"));
  });

  test("refuses a dirty tree and an unpushed commit", async () => {
    await pushed();
    writeFileSync(join(w.repo, "NOTICE"), "uncommitted\n");
    const dirty = await release("--on", "mac");
    expect(dirty.code).toBe(1);
    expect(dirty.stderr).toEqual([
      "release: on-mac: the working tree has uncommitted changes; commit and push them first",
    ]);
    await commitAll("not pushed");
    const unpushed = await release("--on", "mac");
    expect(unpushed.code).toBe(1);
    expect(unpushed.stderr).toEqual([
      `release: on-mac: commit ${(await git("rev-parse", "HEAD")).slice(0, 12)} is not pushed to origin; push it first`,
    ]);
    expect(calls("ssh")).toEqual([]);
  });

  test("a failing Mac Release is one line", async () => {
    await pushed();
    script("ssh", [{ argv: ["**"], exit: 1 }]);
    const { code, stderr } = await release("--on", "mac");
    expect(code).toBe(1);
    expect(stderr).toEqual(["release: on-mac: ssh: exited 1"]);
  });
});

describe("drift", () => {
  test("the ports and the Mac's host match the Instance's", () => {
    const instance = readFileSync(join(import.meta.dir, "../crates/store/src/instance.rs"), "utf8");
    const value = (pattern: RegExp) => pattern.exec(instance)?.[1];
    expect(value(/pub const LIVE_API_PORT: u16 = (\d+);/)).toBe(String(API_PORT));
    expect(value(/pub const LIVE_PROTOTYPE_PORT: u16 = (\d+);/)).toBe(String(PROTOTYPE_PORT));
    expect(value(/pub const MAC_HOST: &str = "([^"]*)";/)).toBe(MAC_HOST);
  });

  test("the dev daemon's test-Instance variables and ports match the Instance's rules", () => {
    const instance = readFileSync(join(import.meta.dir, "../crates/store/src/instance.rs"), "utf8");
    const value = (pattern: RegExp) => pattern.exec(instance)?.[1];
    expect(value(/pub const MODE: &str = "([^"]*)";/)).toBe(MODE_VAR);
    expect(value(/pub const TEST_API_PORT: &str = "([^"]*)";/)).toBe(TEST_API_PORT_VAR);
    expect(value(/pub const TEST_PROTOTYPE_PORT: &str = "([^"]*)";/)).toBe(TEST_PROTOTYPE_PORT_VAR);
    expect(value(/Some\("([a-z]+)"\) => Ok\(Mode::Test\)/)).toBe(TEST_MODE);
    // test_port refuses a live port, and the two ports must differ.
    const live = [
      Number(value(/pub const LIVE_API_PORT: u16 = (\d+);/)),
      Number(value(/pub const LIVE_PROTOTYPE_PORT: u16 = (\d+);/)),
    ];
    for (const port of [DEV_API_PORT, DEV_PROTOTYPE_PORT]) {
      expect(live).not.toContain(port);
      expect(port).toBeGreaterThan(0);
      expect(port).toBeLessThan(65536);
    }
    expect(DEV_API_PORT).not.toBe(DEV_PROTOTYPE_PORT);
    expect(instance).toContain("if port == LIVE_API_PORT || port == LIVE_PROTOTYPE_PORT {");
  });
});

describe("usage", () => {
  test("main is the Release itself", async () => {
    const io = testIo({ cwd: w.repo, env: w.env });
    expect(await main(["--frobnicate"], io)).toBe(2);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([expect.stringMatching(/^release: usage: bun run release /)]);
  });

  test.each([
    [["--frobnicate"]],
    [["--prefix"]],
    [["--prefix", "relative/dir"]],
    [["--on", "box"]],
    [["--on", "mac", "--prefix", "/tmp/x"]],
    [["--rollback", "--binary", "/bin/true"]],
    [["--check-ms", "soon"]],
    [["--dry-run", "--dry-run"]],
  ])("%p is a usage error", async (argv) => {
    const { code, stdout, stderr } = await release(...argv);
    expect(code).toBe(2);
    expect(stdout).toEqual([]);
    expect(stderr).toHaveLength(1);
    expect(stderr[0]).toStartWith("release: ");
  });
});
