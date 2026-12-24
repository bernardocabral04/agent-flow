// The Seam 2 fixture (ownership decision O13; spec "Seam 2"): the built page,
// served on loopback, and two test-instance daemons standing for two
// Environments, the box and the Mac, either of which a test can stop to stand
// for an Offline environment.
//
// Each Environment is one `agent-flow daemon` (the binary `global-setup.ts`
// built) over a temp home of its own:
// - its state is a copy of `fixtures/common/<box|mac>/` (or the folder a test
//   names in `state`), its Environment id `env-seam2-box` or `env-seam2-mac`;
// - its gate passes through the stub whois socket (`whois.ts`) and a stand-in
//   for `tailscale serve` (`Serve` below): a loopback proxy that adds what
//   serve adds for ALLOWED_DEVICE, whose origin is the Environment's API
//   address and the Instance config's `serve_url`;
// - its T3 is a fake (`fake-t3.ts`) playing the `shell-subscribe` scene, then
//   `synthetic-projects` (the shell's five projects, one per Project mark), and
//   its PATH holds the program fakes it runs (`test/fakes/fake.ts`): `t3`
//   issuing the token, `tailscale` answering the Funnel check;
// - this browser's device key for it is paired in its sessions file.
//
// `openPaired(page, path)` injects the catalog rows and the device keys into
// the page's IndexedDB before the page under test loads: it opens the page at
// `/settings` (which dials no Environment) so the page itself creates the
// database at its DB_VERSION, writes the rows, then goes to `path`. Each key
// is imported in the browser with `extractable: false`, as the page makes its
// own (BST-5). The rows mirror `web/src/store/environments.ts`'s
// EnvironmentRow and KeyRow, `snapshots.ts`'s SnapshotRow and `prepared.ts`'s
// PreparedRow.
//
// With `boxIsDefault`, the box's proxy listens on SEAM2_BOX_PORT, the address
// the page was built to call the box (`web/src/config.ts`), so `/e/<effort>`
// reaches it; a test that sets it waits while another holds that port.

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { webcrypto } from "node:crypto";
import {
  chmodSync,
  cpSync,
  createReadStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import {
  createServer,
  request as httpRequest,
  type IncomingHttpHeaders,
  type Server,
} from "node:http";
import { type AddressInfo, connect } from "node:net";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { test as base, type Page } from "@playwright/test";
import type { Script } from "../fakes/fake.ts";
import { type FakeT3, startFakeT3 } from "./fake-t3.ts";
import { freePort, REPO } from "./global-setup.ts";
import {
  ALLOWED_DEVICE,
  allowedLine,
  BERNARDO_LOGIN,
  serveHeaders,
  startWhois,
  type WhoisStub,
} from "./whois.ts";

/** The built page. */
export const DIST = join(REPO, "web", "dist");
/** The common fixture states. */
export const COMMON = join(REPO, "test", "seam2", "fixtures", "common");
/** The box's Environment id. */
export const BOX = "env-seam2-box";
/** The Mac's Environment id. */
export const MAC = "env-seam2-mac";
/** The box's effort in the common fixtures. */
export const ALPHA = "alpha-2026-12-12";
/** The Mac's effort in the common fixtures. */
export const BETA = "beta-2026-12-12";
/** The token the `t3` fake issues. */
export const T3_TOKEN = "fake-t3-token-0d6c2b";
/**
 * The fake T3's scenes when a test names none: the recorded shell, then the
 * five projects of `synthetic-projects` (ticket 15), as Seam 1 serves them.
 */
export const DEFAULT_T3_SCENES = ["shell-subscribe", "synthetic-projects"];
/** The name this browser is paired under. */
export const DEVICE_NAME = "seam2-browser";
/** How long a daemon may take to answer on its local socket. */
const DAEMON_START_MS = 15_000;
/**
 * How long a test waits for a pair-redeem to land the page home: the redeem
 * fsyncs the paired-devices file before it answers (`crates/store/src/
 * pairing.rs`), and under another job's disk load that alone outlasted the
 * 15 s expect (ticket 102). The page itself waits as long (`PAIRING_TIMEOUT_MS`
 * in `web/src/api/client.ts`).
 */
export const REDEEM_MS = 30_000;
/** How many times a daemon is started, on fresh ports, while one is taken. */
const DAEMON_START_ATTEMPTS = 5;
/** How long a `boxIsDefault` test waits for the box's port. */
const BOX_PORT_WAIT_MS = 120_000;

// --- The device key ------------------------------------------------------

/** A device key pair, as the fixture holds it to inject and to pair. */
export interface DeviceKey {
  /** The private JWK: imported non-extractable into the page. */
  privateJwk: webcrypto.JsonWebKey;
  /** The public JWK (`kty`, `crv`, `x`, `y`). */
  publicJwk: { kty: "EC"; crv: "P-256"; x: string; y: string };
  /** Its RFC 7638 thumbprint: the device id. */
  id: string;
}

/** A new P-256 key pair. */
export async function newDeviceKey(): Promise<DeviceKey> {
  const pair = await webcrypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, [
    "sign",
    "verify",
  ]);
  const privateJwk = await webcrypto.subtle.exportKey("jwk", pair.privateKey);
  const { x = "", y = "" } = await webcrypto.subtle.exportKey("jwk", pair.publicKey);
  const canonical = `{"crv":"P-256","kty":"EC","x":"${x}","y":"${y}"}`;
  const digest = await webcrypto.subtle.digest("SHA-256", new TextEncoder().encode(canonical));
  return {
    privateJwk,
    publicJwk: { kty: "EC", crv: "P-256", x, y },
    id: Buffer.from(digest).toString("base64url"),
  };
}

/** A VAPID private key as `vapid.json` holds it: the P-256 scalar, base64url. */
async function newVapidKey(): Promise<string> {
  const { d } = (await newDeviceKey()).privateJwk;
  if (d === undefined) throw new Error("the VAPID key was made without its private scalar");
  return d;
}

// --- The stand-in for `tailscale serve` ------------------------------------

/** One request that passed through serve, as the daemon got it. */
export interface Passed {
  method: string;
  /** The path and query. */
  url: string;
  headers: IncomingHttpHeaders;
  /** The request's body (a write's JSON). */
  body: string;
  /** The daemon's status; 502 when it did not answer, 0 when serve kept it silent. */
  status: number;
}

/** A loopback proxy adding what serve adds for ALLOWED_DEVICE. */
class Serve {
  readonly passed: Passed[] = [];
  private server: Server | undefined;
  upstream = 0;
  /** Takes every request and answers none, as a peer gone silent would. */
  silent = false;

  /** `port` 0 takes any free one, kept for every later `listen`. */
  constructor(public port: number) {}

  get origin(): string {
    return `http://127.0.0.1:${this.port}`;
  }

  async listen(waitMs = 0): Promise<void> {
    const deadline = Date.now() + waitMs;
    for (;;) {
      const server = createServer((incoming, outgoing) => {
        const chunks: Buffer[] = [];
        incoming.on("data", (chunk: Buffer) => chunks.push(chunk));
        incoming.on("end", () => {
          const body = Buffer.concat(chunks);
          const entry: Passed = {
            method: incoming.method ?? "GET",
            url: incoming.url ?? "/",
            headers: incoming.headers,
            body: body.toString("utf8"),
            status: 502,
          };
          this.passed.push(entry);
          if (this.silent) {
            entry.status = 0;
            return;
          }
          const headers: Record<string, string | string[] | undefined> = { ...incoming.headers };
          for (const name of Object.keys(headers)) {
            if (name.startsWith("tailscale-") || name === "x-forwarded-for") delete headers[name];
          }
          Object.assign(headers, serveHeaders(ALLOWED_DEVICE));
          const upstream = httpRequest(
            {
              host: "127.0.0.1",
              port: this.upstream,
              method: entry.method,
              path: entry.url,
              headers,
            },
            (answer) => {
              entry.status = answer.statusCode ?? 502;
              outgoing.writeHead(entry.status, answer.headers);
              answer.pipe(outgoing);
            },
          );
          upstream.on("error", () => {
            if (!outgoing.headersSent) outgoing.writeHead(502, { "content-type": "text/plain" });
            outgoing.end("Bad Gateway\n");
          });
          upstream.end(body);
        });
      });
      try {
        await new Promise<void>((resolve, reject) => {
          server.once("error", reject);
          server.listen(this.port, "127.0.0.1", () => resolve());
        });
        this.server = server;
        this.port = (server.address() as AddressInfo).port;
        return;
      } catch (error) {
        const taken = (error as NodeJS.ErrnoException).code === "EADDRINUSE";
        if (!taken || Date.now() > deadline) throw error;
        await new Promise((resolve) => setTimeout(resolve, 250));
      }
    }
  }

  /** Stops answering: every connection dropped, the port closed. */
  close(): Promise<void> {
    const server = this.server;
    this.server = undefined;
    if (server === undefined) return Promise.resolve();
    return new Promise((resolve) => {
      server.closeAllConnections();
      server.close(() => resolve());
    });
  }
}

// --- One Environment --------------------------------------------------------

/** How a test wants one Environment. */
export interface EnvironmentOptions {
  /** The state folder copied into its state directory (default `fixtures/common/<role>`). */
  state?: string;
  /** Pair this browser's key with it (default true); false leaves its sessions file empty. */
  paired?: boolean;
  /** The fake T3's scenes (default DEFAULT_T3_SCENES). */
  t3Scenes?: string[];
}

/** One test-instance Environment. */
export class TestEnvironment {
  readonly name: string;
  readonly root: string;
  readonly home: string;
  readonly fakes: string;
  readonly device: DeviceKey;
  readonly serve: Serve;
  readonly whois: WhoisStub;
  readonly t3: FakeT3;
  private daemon: ChildProcess | undefined;
  private logs = "";

  private constructor(
    readonly id: string,
    parts: {
      name: string;
      root: string;
      device: DeviceKey;
      serve: Serve;
      whois: WhoisStub;
      t3: FakeT3;
    },
  ) {
    this.name = parts.name;
    this.root = parts.root;
    this.home = join(parts.root, "home");
    this.fakes = join(parts.root, "fakes");
    this.device = parts.device;
    this.serve = parts.serve;
    this.whois = parts.whois;
    this.t3 = parts.t3;
  }

  /** Its API address: serve's origin, the Instance config's `serve_url`. */
  get address(): string {
    return this.serve.origin;
  }

  /** The state directory. */
  get stateDir(): string {
    return join(this.home, ".local", "state", "agent-flow");
  }

  /** The config directory. */
  get configDir(): string {
    return join(this.home, ".config", "agent-flow");
  }

  /** Every request that passed serve so far. */
  passed(): Passed[] {
    return [...this.serve.passed];
  }

  /** Builds it and starts its daemon. */
  static async start(
    role: "box" | "mac",
    site: string,
    options: EnvironmentOptions & { port?: number },
  ): Promise<TestEnvironment> {
    const id = role === "box" ? BOX : MAC;
    const root = mkdtempSync(join(tmpdir(), `af-seam2-${role}-`));
    const started: { close(): Promise<void> }[] = [];
    try {
      const serve = new Serve(options.port ?? 0);
      await serve.listen(options.port === undefined ? 0 : BOX_PORT_WAIT_MS);
      started.push(serve);
      const home = join(root, "home");
      const whois = await startWhois(
        join(home, ".local", "state", "agent-flow", "whois-stub.sock"),
      );
      started.push(whois);
      whois.set(ALLOWED_DEVICE);
      const t3 = await startFakeT3(options.t3Scenes ?? DEFAULT_T3_SCENES);
      started.push(t3);
      const device = await newDeviceKey();
      const vapid = await newVapidKey();
      const environment = new TestEnvironment(id, {
        name: role === "box" ? "The box" : "The Mac",
        root,
        device,
        serve,
        whois,
        t3,
      });
      environment.prepare(role, site, options, vapid);
      await environment.startDaemon();
      return environment;
    } catch (error) {
      // Nothing it started outlives it: the box's port above all.
      for (const part of started.reverse()) await part.close();
      rmSync(root, { recursive: true, force: true });
      throw error;
    }
  }

  /** Writes its home: state, config, Allowed devices and login, its VAPID key, T3's id, the fakes, the session. */
  private prepare(
    role: "box" | "mac",
    site: string,
    options: EnvironmentOptions,
    vapidKey: string,
  ): void {
    const bin = join(this.home, "bin");
    for (const dir of [this.stateDir, this.configDir, bin, this.fakes, join(this.root, "tmp")]) {
      mkdirSync(dir, { recursive: true });
    }
    cpSync(options.state ?? join(COMMON, role), this.stateDir, { recursive: true });
    writeFileSync(
      join(this.configDir, "config.json"),
      JSON.stringify({ t3_address: this.t3.url, serve_url: this.address }),
    );
    writeFileSync(join(this.configDir, "allowed-devices"), `${allowedLine(ALLOWED_DEVICE)}\n`);
    writeFileSync(join(this.configDir, "allowed-login"), `${BERNARDO_LOGIN}\n`);
    // Its VAPID key, as a first start writes it (`crates/store/src/push_keys.rs`):
    // with none, the start makes one and fsyncs it before the local socket
    // binds, and under another job's disk load that fsync alone outlasted
    // DAEMON_START_MS (ticket 102). Seam 1 covers the key's making.
    writeFileSync(
      join(this.configDir, "vapid.json"),
      `${JSON.stringify({ privateKey: vapidKey })}\n`,
      { mode: 0o600 },
    );
    const t3Id = join(this.home, ".t3", "userdata", "environment-id");
    mkdirSync(join(this.home, ".t3", "userdata"), { recursive: true });
    writeFileSync(t3Id, `${this.id}\n`);
    this.writeFakes(bin);
    const now = Date.now();
    const devices =
      options.paired === false
        ? []
        : [
            {
              device: this.device.id,
              name: DEVICE_NAME,
              key: this.device.publicJwk,
              pairedAt: now,
              lastUsed: now,
              pushes: false,
            },
          ];
    writeFileSync(join(this.stateDir, "pairing.json"), `${JSON.stringify({ devices })}\n`, {
      mode: 0o600,
    });
    this.env = {
      HOME: this.home,
      PATH: bin,
      TMPDIR: join(this.root, "tmp"),
      AGENT_FLOW_MODE: "test",
      AGENT_FLOW_TEST_FAKES: this.fakes,
      AGENT_FLOW_TEST_DEV_ORIGINS: site,
    };
  }

  private env: Record<string, string> = {};
  private ports = { api: 0, prototype: 0 };

  /** The `t3` and `tailscale` fakes on its PATH, and their scripts. */
  private writeFakes(bin: string): void {
    const bun = process.env.SEAM2_BUN ?? "bun";
    const fake = join(REPO, "test", "fakes", "fake.ts");
    for (const name of ["t3", "tailscale"]) {
      const path = join(bin, name);
      writeFileSync(path, `#!/bin/sh\nexec '${bun}' '${fake}' ${name} "$@"\n`);
      chmodSync(path, 0o755);
    }
    const issuedAt = new Date();
    const expiresAt = new Date(issuedAt.getTime() + 30 * 24 * 3_600_000);
    const t3: Script = {
      answers: [
        {
          argv: ["auth", "session", "issue", "**"],
          stdout: JSON.stringify({
            sessionId: "5b1f6a1e-0000-4000-8000-00000000fa3e",
            token: T3_TOKEN,
            method: "bearer-access-token",
            scopes: ["orchestration:read", "orchestration:operate"],
            issuedAt: issuedAt.toISOString(),
            expiresAt: expiresAt.toISOString(),
          }),
        },
      ],
    };
    const tailscale: Script = { answers: [{ argv: ["serve", "status", "--json"], stdout: "{}" }] };
    writeFileSync(join(this.fakes, "t3.json"), JSON.stringify(t3));
    writeFileSync(join(this.fakes, "tailscale.json"), JSON.stringify(tailscale));
  }

  /** Starts `agent-flow daemon` and waits for its local socket; fresh ports while one is taken. */
  private async startDaemon(): Promise<void> {
    for (let attempt = 1; ; attempt++) {
      const api = await freePort();
      let prototype = await freePort();
      while (prototype === api) prototype = await freePort();
      this.serve.upstream = api;
      this.ports = { api, prototype };
      const env = {
        ...this.env,
        AGENT_FLOW_TEST_API_PORT: String(api),
        AGENT_FLOW_TEST_PROTOTYPE_PORT: String(prototype),
      };
      const binary = process.env.SEAM2_BINARY;
      if (binary === undefined) throw new Error("SEAM2_BINARY is unset: run through global-setup");
      this.logs = "";
      const child = spawn(binary, ["daemon"], { env, cwd: this.home, stdio: "pipe" });
      running.add(child);
      child.once("exit", () => running.delete(child));
      child.stdout?.on("data", (chunk: Buffer) => {
        this.logs += chunk.toString("utf8");
      });
      child.stderr?.on("data", (chunk: Buffer) => {
        this.logs += chunk.toString("utf8");
      });
      const outcome = await this.waitForSocket(child);
      if (outcome === "up") {
        this.daemon = child;
        return;
      }
      if (outcome === "port taken" && attempt < DAEMON_START_ATTEMPTS) continue;
      throw new Error(`${this.id}: the daemon did not start (${outcome}):\n${this.logs}`);
    }
  }

  private async waitForSocket(child: ChildProcess): Promise<"up" | "port taken" | string> {
    const socket = join(this.stateDir, "daemon.sock");
    const deadline = Date.now() + DAEMON_START_MS;
    let exited: number | null | undefined;
    // `close` comes once its output is drained, so its last line is in `logs`.
    child.once("close", (code) => {
      exited = code;
    });
    while (Date.now() < deadline) {
      if (exited !== undefined) {
        return this.logs.includes("Address already in use") ? "port taken" : `exited ${exited}`;
      }
      if (existsSync(socket) && (await answers(socket))) return "up";
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    const state = processState(child.pid);
    child.kill("SIGKILL");
    return `no answer on its local socket; ${state}`;
  }

  /** Stops it: the daemon and serve both gone, as an Offline environment. */
  async stop(): Promise<void> {
    await this.serve.close();
    const daemon = this.daemon;
    this.daemon = undefined;
    if (daemon === undefined || daemon.exitCode !== null || daemon.signalCode !== null) return;
    await new Promise<void>((resolve) => {
      const kill = setTimeout(() => daemon.kill("SIGKILL"), 5_000);
      daemon.once("exit", () => {
        clearTimeout(kill);
        resolve();
      });
      daemon.kill("SIGTERM");
    });
  }

  /** Keeps its address open but answers nothing: an Environment that never replies. */
  goSilent(): void {
    this.serve.silent = true;
  }

  /**
   * Drops every connection to it, its event streams too, and takes new ones
   * at once at the same address: what the page sees of a daemon restarted
   * (a Release, a rollback) faster than its first retry. No request of the
   * page fails: only its streams break (ticket 36).
   */
  async dropConnections(): Promise<void> {
    await this.serve.close();
    await this.serve.listen(BOX_PORT_WAIT_MS);
  }

  /** Starts it again at the same address. */
  async restart(): Promise<void> {
    await this.serve.listen(BOX_PORT_WAIT_MS);
    await this.startDaemon();
  }

  /** Runs the binary with `args` against this instance (a verb). */
  run(args: string[]): { code: number; stdout: string; stderr: string } {
    const binary = process.env.SEAM2_BINARY ?? "agent-flow";
    const ran = spawnSync(binary, args, {
      env: {
        ...this.env,
        AGENT_FLOW_TEST_API_PORT: String(this.ports.api),
        AGENT_FLOW_TEST_PROTOTYPE_PORT: String(this.ports.prototype),
      },
      cwd: this.home,
      encoding: "utf8",
    });
    return { code: ran.status ?? -1, stdout: ran.stdout, stderr: ran.stderr };
  }

  /** What its daemon printed. */
  daemonLogs(): string {
    return this.logs;
  }

  /** Stops everything and removes its temp dir. */
  async dispose(): Promise<void> {
    await this.stop();
    await this.t3.close();
    await this.whois.close();
    rmSync(this.root, { recursive: true, force: true });
  }
}

/** Every daemon running, killed if the worker exits before its teardown. */
const running = new Set<ChildProcess>();
process.once("exit", () => {
  for (const child of running) child.kill("SIGKILL");
});

/**
 * What a daemon that never answered is doing, from `/proc`: its CPU time,
 * and each thread's state and where it waits (`D` in a kernel wait is disk
 * work), so a failed start says why (ticket 102).
 */
function processState(pid: number | undefined): string {
  if (pid === undefined) return "no pid";
  if (!existsSync("/proc/self")) return "no /proc to read it from";
  const read = (path: string): string => {
    try {
      return readFileSync(path, "utf8").trim();
    } catch {
      return "?";
    }
  };
  // The fields after `(comm) `: state is the 1st, utime the 12th, stime the 13th.
  const fields = (path: string): string[] => {
    const stat = read(path);
    return stat.slice(stat.lastIndexOf(")") + 2).split(" ");
  };
  const stat = fields(`/proc/${pid}/stat`);
  const utime = stat[11] ?? "?";
  const stime = stat[12] ?? "?";
  let tids: string[] = [];
  try {
    tids = readdirSync(`/proc/${pid}/task`);
  } catch {
    return "its process is gone";
  }
  const threads = tids.map((tid) => {
    const task = `/proc/${pid}/task/${tid}`;
    return `${read(`${task}/comm`)} ${fields(`${task}/stat`)[0] ?? "?"} in ${read(`${task}/wchan`)}`;
  });
  return `cpu ${utime}+${stime} ticks, threads [${threads.join("; ")}]`;
}

/** Whether a unix socket accepts a connection. */
function answers(path: string): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = connect(path);
    socket.once("connect", () => {
      socket.destroy();
      resolve(true);
    });
    socket.once("error", () => resolve(false));
  });
}

// --- The page --------------------------------------------------------------

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
  ".txt": "text/plain",
};

/** Serves `web/dist` on loopback: a file when one matches, else `index.html`. */
async function serveSite(): Promise<{ origin: string; close(): Promise<void> }> {
  const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url ?? "/", "http://site").pathname);
    let file = join(DIST, normalize(path));
    if (!file.startsWith(DIST) || !existsSync(file) || statSync(file).isDirectory()) {
      // A page's path falls back to index.html; a missing file is a 404, so a
      // script the build failed to emit is not answered with the page.
      if (extname(path) !== "") {
        response.writeHead(404, { "content-type": "text/plain" });
        response.end("Not Found\n");
        return;
      }
      file = join(DIST, "index.html");
    }
    response.writeHead(200, {
      "content-type": TYPES[extname(file)] ?? "application/octet-stream",
      "cache-control": "no-store",
    });
    createReadStream(file).pipe(response);
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", () => resolve()));
  const { port } = server.address() as AddressInfo;
  return {
    origin: `http://127.0.0.1:${port}`,
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}

// --- Injecting the browser's store ----------------------------------------

/** A snapshot to seed (`web/src/store/snapshots.ts`'s SnapshotRow). */
export interface SeedSnapshot {
  environment: string;
  route: string;
  /** `JSON.stringify([params, query])`, as `web/src/api/useModel.ts` keys it (`"[{},{}]"` for home). */
  params: string;
  protocol: number;
  body: unknown;
  at: number;
}

/** A prepared answer to seed (`web/src/store/prepared.ts`'s PreparedRow). */
export interface SeedPrepared {
  environment: string;
  effort: string;
  ask: string;
  route: string;
  body: unknown;
  preparedAt: number;
}

/** What `openPaired` puts in the page's store. */
export interface Seed {
  snapshots?: SeedSnapshot[];
  prepared?: SeedPrepared[];
}

/** The rows the browser side writes. */
interface Injected {
  rows: unknown[];
  keys: {
    environment: string;
    device: string;
    privateJwk: webcrypto.JsonWebKey;
    publicJwk: unknown;
  }[];
  snapshots: SeedSnapshot[];
  prepared: SeedPrepared[];
}

/** Opens `path` on a page whose store holds these Environments, paired, and `seed`. */
export async function openPaired(
  page: Page,
  site: string,
  path: string,
  environments: TestEnvironment[],
  seed: Seed = {},
): Promise<void> {
  await page.goto(`${site}/settings`);
  const now = Date.now();
  const injected: Injected = {
    rows: environments.map((environment, index) => ({
      id: environment.id,
      name: environment.name,
      address: environment.address,
      hostname: environment.name,
      version: "0.0.0",
      protocol: 1,
      state: "paired",
      pairedAt: now + index,
      lastOnline: null,
    })),
    keys: environments.map((environment) => ({
      environment: environment.id,
      device: environment.device.id,
      privateJwk: environment.device.privateJwk,
      publicJwk: environment.device.publicJwk,
    })),
    snapshots: seed.snapshots ?? [],
    prepared: seed.prepared ?? [],
  };
  await page.evaluate(inject, injected);
  await page.goto(`${site}${path}`);
}

// The browser side. Typed by the few IndexedDB members it uses, because the
// test tree compiles without the DOM library.
interface IdbRequest<T> {
  result: T;
  error: unknown;
  onsuccess: (() => void) | null;
  onerror: (() => void) | null;
  onupgradeneeded?: (() => void) | null;
  transaction?: { abort(): void } | null;
}
interface IdbTransaction {
  objectStore(name: string): { put(value: unknown): unknown };
  oncomplete: (() => void) | null;
  onerror: (() => void) | null;
}
interface IdbDatabase {
  objectStoreNames: { contains(name: string): boolean };
  transaction(names: string[], mode: "readwrite"): IdbTransaction;
  close(): void;
}
interface BrowserGlobals {
  indexedDB: { open(name: string): IdbRequest<IdbDatabase> };
}

/** In the page: waits for the page's own database, then writes the rows. */
async function inject(injected: Injected): Promise<void> {
  const { indexedDB } = globalThis as unknown as BrowserGlobals;
  const open = (): Promise<IdbDatabase | null> =>
    new Promise((resolve, reject) => {
      const request = indexedDB.open("agent-flow");
      // Not made yet: leave it to the page, which makes it at its own version.
      request.onupgradeneeded = () => {
        request.transaction?.abort();
        resolve(null);
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => resolve(null);
      void reject;
    });
  let db: IdbDatabase | null = null;
  for (let tries = 0; tries < 200 && db === null; tries++) {
    db = await open();
    if (db !== null && !db.objectStoreNames.contains("environments")) {
      db.close();
      db = null;
    }
    if (db === null) await new Promise((resolve) => setTimeout(resolve, 50));
  }
  if (db === null) throw new Error("the page never made its database");
  const keys = await Promise.all(
    injected.keys.map(async (key) => ({
      environment: key.environment,
      device: key.device,
      privateKey: await crypto.subtle.importKey(
        "jwk",
        key.privateJwk,
        { name: "ECDSA", namedCurve: "P-256" },
        false,
        ["sign"],
      ),
      publicJwk: key.publicJwk,
    })),
  );
  const database = db;
  await new Promise<void>((resolve, reject) => {
    const tx = database.transaction(["environments", "keys", "snapshots", "prepared"], "readwrite");
    for (const row of injected.rows) tx.objectStore("environments").put(row);
    for (const row of keys) tx.objectStore("keys").put(row);
    for (const row of injected.snapshots) tx.objectStore("snapshots").put(row);
    for (const row of injected.prepared) tx.objectStore("prepared").put(row);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(new Error("the seed was not written"));
  });
  database.close();
}

/** Reads every record of one object store of the page's database (for assertions). */
export async function readStore(page: Page, store: string): Promise<Record<string, unknown>[]> {
  return page.evaluate(async (name) => {
    const { indexedDB } = globalThis as unknown as BrowserGlobals;
    const db = await new Promise<IdbDatabase>((resolve, reject) => {
      const request = indexedDB.open("agent-flow");
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(new Error("the page's database did not open"));
    });
    const tx = db.transaction([name], "readwrite") as unknown as {
      objectStore(name: string): { getAll(): IdbRequest<Record<string, unknown>[]> };
    };
    const request = tx.objectStore(name).getAll();
    const rows = await new Promise<Record<string, unknown>[]>((resolve, reject) => {
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(new Error(`${name} was not read`));
    });
    db.close();
    // A CryptoKey does not cross to the test: say what it is instead.
    return rows.map((row) =>
      Object.fromEntries(
        Object.entries(row).map(([field, value]) => {
          const key = value as { algorithm?: unknown; type?: string; extractable?: boolean } | null;
          return [
            field,
            key !== null && typeof key === "object" && key.algorithm !== undefined
              ? { cryptoKey: key.type, extractable: key.extractable }
              : value,
          ];
        }),
      ),
    );
  }, store);
}

/**
 * Writes one snapshot into the store of the page as it is open, over the one
 * it holds: what an earlier page left there, read at the next load.
 */
export async function plantSnapshot(page: Page, snapshot: SeedSnapshot): Promise<void> {
  await page.evaluate(async (row) => {
    const { indexedDB } = globalThis as unknown as BrowserGlobals;
    const db = await new Promise<IdbDatabase>((resolve, reject) => {
      const request = indexedDB.open("agent-flow");
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(new Error("the page's database did not open"));
    });
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(["snapshots"], "readwrite");
      tx.objectStore("snapshots").put(row);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(new Error("the snapshot was not written"));
    });
    db.close();
  }, snapshot);
}

// --- The fixtures -----------------------------------------------------------

/** What a test gets. */
export interface Seam2 {
  /** The page's origin. */
  site: string;
  /** The box, `env-seam2-box`, with the effort `alpha-2026-12-12`. */
  box: TestEnvironment;
  /** The Mac, `env-seam2-mac`, with the effort `beta-2026-12-12`. */
  mac: TestEnvironment;
}

/** What a test may ask for (`test.use({...})`). */
export interface Seam2Options {
  /** The box listens at the page's default Environment address (SEAM2_BOX_PORT). */
  boxIsDefault: boolean;
  /** The box's options. */
  boxOptions: EnvironmentOptions;
  /** The Mac's options. */
  macOptions: EnvironmentOptions;
}

export const test = base.extend<Seam2 & Seam2Options, { siteServer: { origin: string } }>({
  boxIsDefault: [false, { option: true }],
  boxOptions: [{}, { option: true }],
  macOptions: [{}, { option: true }],
  siteServer: [
    // biome-ignore lint/correctness/noEmptyPattern: Playwright's fixture signature.
    async ({}, use) => {
      const site = await serveSite();
      await use(site);
      await site.close();
    },
    { scope: "worker" },
  ],
  site: async ({ siteServer }, use) => {
    await use(siteServer.origin);
  },
  box: async ({ site, boxIsDefault, boxOptions }, use, testInfo) => {
    const port = boxIsDefault ? Number(process.env.SEAM2_BOX_PORT) : undefined;
    const box = await TestEnvironment.start("box", site, { ...boxOptions, port });
    await use(box);
    if (testInfo.status !== testInfo.expectedStatus) {
      await testInfo.attach("box daemon", { body: box.daemonLogs(), contentType: "text/plain" });
    }
    await box.dispose();
  },
  mac: async ({ site, macOptions }, use, testInfo) => {
    const mac = await TestEnvironment.start("mac", site, macOptions);
    await use(mac);
    if (testInfo.status !== testInfo.expectedStatus) {
      await testInfo.attach("mac daemon", { body: mac.daemonLogs(), contentType: "text/plain" });
    }
    await mac.dispose();
  },
});

export { expect } from "@playwright/test";

/** A DPoP proof's header and claims, decoded (not verified: the daemon verifies). */
export function decodeProof(proof: string): {
  header: Record<string, unknown>;
  claims: Record<string, unknown>;
} {
  const [head = "", body = ""] = proof.split(".");
  return {
    header: JSON.parse(Buffer.from(head, "base64url").toString("utf8")),
    claims: JSON.parse(Buffer.from(body, "base64url").toString("utf8")),
  };
}
