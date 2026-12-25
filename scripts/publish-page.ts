// Publishes the page: the only path that does (REL-9, RS-15, SCR-1 to SCR-5;
// ADR 0034's amendment of 2026-12-23).
//
// Usage: bun run publish:page [--dry-run]
//        On the box, in this repo at `main`'s tip. The sweep inside is a heavy
//        job, and Seam 2 under `heavy` needs a short TMPDIR that exists:
//        `heavy -q -m 12G -s 2G -- env TMPDIR=/tmp/page bun run publish:page`.
//
// It runs in this order and stops at the first failure with one stderr line,
// `publish-page: <reason>`, exit 1:
//   refusals      a dirty tree; an env file of web/ that the build would read;
//                 a HEAD that is not origin/main's tip after a fetch; wrangler
//                 signed out, or signed in without wrangler.jsonc's account.
//   dependencies  `bun install --frozen-lockfile`.
//   browsers      `playwright install chromium` into ~/.cache/agent-flow/browsers,
//                 which the sweep then uses. With PLAYWRIGHT_BROWSERS_PATH set,
//                 the sweep uses that path and nothing is installed. Never into
//                 ~/.cache/ms-playwright, where an install removes the browsers
//                 of the box's other projects.
//   sweep         `bun scripts/sweep.ts --strict`, streamed. Then the tree, HEAD
//                 and origin/main's tip (a second fetch) must be as before.
//   build         web/dist from nothing (Seam 2 leaves there a page of its own,
//                 for a loopback box), with no VITE_* variable and no NODE_ENV.
//   live now      prints the version id a rollback would go back to.
//   publish       `wrangler deploy`, at the version pinned here, its message
//                 naming the commit.
//   check         every file of web/dist the site serves, and a client route,
//                 read back from the site and equal to the build by hash. An
//                 edge that lags is read again for at most LIVE_LIMIT_MS.
// A failure before the publish changes nothing live. One from the publish on
// gives the rollback command, and never runs it.
// `--dry-run` stops before the publish. Success ends in one line: the commit,
// the new version id and the address.
//
// Reads wrangler.jsonc and web/dist; writes web/dist, node_modules, the
// browsers' path and origin/main's ref. Runs git and bun (wrangler and
// playwright through `bun x`). What wrangler prints is never streamed or
// quoted whole: `whoami` and a deployment name the sign-in's email.

import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { type Call, run, STDERR_LINE_LIMIT } from "./lib/exec.ts";
import { readText } from "./lib/files.ts";
import { firstLine, type Io, runMain } from "./lib/io.ts";

/** The page's one address (wrangler.jsonc's custom domain). */
const SITE = "https://board.agent-flow.basalticware.com";
/** A route that is no file: the site answers it with the page. */
const CLIENT_ROUTE = "/environments/add";
/** The one wrangler that publishes, whatever the machine has installed. */
const WRANGLER = "wrangler@4.156.0";
const DIST = "web/dist";
/** Files of web/dist that configure the site and are not served by it. */
const NOT_SERVED: readonly string[] = ["_headers", "_redirects", ".assetsignore"];
/** This repo's own Playwright browsers, under the home. */
const BROWSERS = ".cache/agent-flow/browsers";

const CALL_TIMEOUT_MS = 60_000;
/** A fetch, or a call of wrangler that may first download it. */
const NETWORK_TIMEOUT_MS = 5 * 60_000;
/** An install, a build or the publish. */
const STEP_TIMEOUT_MS = 15 * 60_000;
/** The whole sweep, which times its own steps. */
const SWEEP_TIMEOUT_MS = 4 * 60 * 60_000;
/** One read of the live site. */
const READ_TIMEOUT_MS = 15_000;
/** How long the edge may lag behind the publish, and how often it is read again. */
const LIVE_LIMIT_MS = 120_000;
const LIVE_INTERVAL_MS = 5_000;

const UUID = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

/** The published site and the clock its check is paced by; tests give their own. */
export interface World {
  now(): number;
  sleep(ms: number): Promise<void>;
  /** GETs a URL, following redirects; throws when it does not answer. */
  read(url: string): Promise<{ status: number; body: Uint8Array }>;
}

const REAL_WORLD: World = {
  now: () => performance.now(),
  sleep: (ms) => Bun.sleep(ms),
  read: async (url) => {
    const answer = await fetch(url, { signal: AbortSignal.timeout(READ_TIMEOUT_MS) });
    return { status: answer.status, body: new Uint8Array(await answer.arrayBuffer()) };
  },
};

/** A reason to stop, in one line. */
class Refusal extends Error {}

/** A URL path of the site and the file of web/dist it must answer with. */
interface Served {
  path: string;
  file: string;
  hash: string;
}

export async function publishPage(argv: string[], io: Io, world: World): Promise<number> {
  const dryRun = argv.length === 1 && argv[0] === "--dry-run";
  if (argv.length > 0 && !dryRun) {
    io.err("publish-page: usage: bun scripts/publish-page.ts [--dry-run]");
    return 2;
  }
  try {
    io.out(await publish(io, world, dryRun));
    return 0;
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    io.err(`publish-page: ${error.message}`);
    return 1;
  }
}

/** The whole command, in order; returns its last line. */
async function publish(io: Io, world: World, dryRun: boolean): Promise<string> {
  io.out("run refusals");
  const head = await mainsTip(io);
  await signedIn(io);
  const commit = short(head);

  io.out("run dependencies");
  await step(io, ["install", "--frozen-lockfile"]);
  const env = await withBrowsers(io);

  io.out(`run sweep: ${commit}`);
  const swept = await run({
    program: "bun",
    args: ["scripts/sweep.ts", "--strict"],
    timeoutMs: SWEEP_TIMEOUT_MS,
    cwd: io.cwd,
    env,
    inherit: true,
  });
  if (!swept.ok) {
    throw new Refusal(`the sweep failed (${withoutProgram(swept.line)}); nothing was published`);
  }
  await unmoved(io, head);

  io.out("run build");
  const served = await build(io);

  const earlier = await liveVersion(io);
  io.out(`live now: ${earlier}`);
  if (dryRun) {
    return `dry run: ${commit} would replace ${earlier} at ${SITE}; nothing was published`;
  }

  const back = `to go back, in this repo: bun x ${WRANGLER} rollback ${earlier} --yes`;
  io.out("run publish");
  const version = await deploy(io, `main ${commit}, published from the box`, back);
  io.out(`run check: ${SITE}`);
  const differs = await firstDifference(world, served);
  if (differs !== null) {
    const waited = `after ${LIVE_LIMIT_MS / 1000} s`;
    throw new Refusal(`published ${version}, but ${waited} ${differs}; ${back}`);
  }
  return `published ${commit} as ${version} at ${SITE}`;
}

// --- The refusals ------------------------------------------------------------

/** HEAD, once the tree is clean and HEAD is origin/main's tip after a fetch. */
async function mainsTip(io: Io): Promise<string> {
  const status = await git(io, "status", "--porcelain", "--untracked-files=all");
  if (status !== "") throw new Refusal(`the tree is dirty (${firstLine(status)})`);
  // vite and bun both read these, and git may ignore them.
  const envFile = readdirSync(join(io.cwd, "web")).find((name) => name.startsWith(".env"));
  if (envFile !== undefined) {
    throw new Refusal(`web/${envFile} would reach the build; move it away`);
  }
  await git(io, "fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main");
  const head = (await git(io, "rev-parse", "HEAD")).trim();
  const tip = (await git(io, "rev-parse", "refs/remotes/origin/main")).trim();
  if (head !== tip) {
    throw new Refusal(`HEAD ${short(head)} is not origin/main's tip ${short(tip)}`);
  }
  return head;
}

/** After the sweep, the same tree is still the one to publish. */
async function unmoved(io: Io, swept: string): Promise<void> {
  try {
    const head = await mainsTip(io);
    if (head !== swept) throw new Refusal(`HEAD moved from ${short(swept)} to ${short(head)}`);
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    throw new Refusal(`after the sweep: ${error.message}`);
  }
}

/** Refuses unless wrangler's sign-in reaches wrangler.jsonc's account. Quotes nothing of whoami. */
async function signedIn(io: Io): Promise<void> {
  const text = readText(io.cwd, "wrangler.jsonc");
  const account = text === null ? undefined : field(parsed(Bun.JSONC.parse, text), "account_id");
  if (typeof account !== "string") throw new Refusal("wrangler.jsonc names no account_id");
  const outcome = await run(wrangler(io, ["whoami", "--json"], NETWORK_TIMEOUT_MS));
  if (!outcome.ok && !outcome.line.startsWith("bun: exited ")) {
    // "bun: <what happened>", without the stderr line that may follow.
    const why = outcome.line.split(": ", 2).join(": ");
    throw new Refusal(`cannot ask wrangler for its sign-in (${why})`);
  }
  const who = outcome.ok ? parsed(JSON.parse, outcome.stdout) : null;
  if (field(who, "loggedIn") !== true) {
    throw new Refusal(`wrangler is not signed in: run \`bun x ${WRANGLER} login\``);
  }
  const accounts = field(who, "accounts");
  if (!Array.isArray(accounts) || !accounts.some((one) => field(one, "id") === account)) {
    throw new Refusal(`the wrangler sign-in does not reach wrangler.jsonc's account ${account}`);
  }
}

// --- Before the publish --------------------------------------------------------

/** The sweep's environment, its Chromium installed in this repo's own path unless one is set. */
async function withBrowsers(io: Io): Promise<Io["env"]> {
  if (io.env.PLAYWRIGHT_BROWSERS_PATH) return io.env;
  if (!io.env.HOME) throw new Refusal("HOME is not set, so the browsers have no path");
  const path = join(io.env.HOME, BROWSERS);
  const env = { ...io.env, PLAYWRIGHT_BROWSERS_PATH: path };
  io.out(`run browsers: ${path}`);
  await step(io, ["x", "playwright", "install", "chromium"], { env });
  return env;
}

/** Builds web/dist from nothing, and lists what the site must answer with. */
async function build(io: Io): Promise<Served[]> {
  const dist = join(io.cwd, DIST);
  rmSync(dist, { recursive: true, force: true });
  const env = Object.fromEntries(
    Object.entries(io.env).filter(([name]) => !name.startsWith("VITE_") && name !== "NODE_ENV"),
  );
  await step(io, ["run", "build"], { cwd: join(io.cwd, "web"), env });
  if (!existsSync(join(dist, "index.html"))) {
    throw new Refusal(`the build wrote no ${DIST}/index.html`);
  }
  const files = readdirSync(dist, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name).slice(dist.length + 1))
    .filter((file) => !NOT_SERVED.includes(file))
    .sort();
  const served = files.map((file) => ({
    path: file === "index.html" ? "/" : `/${file.split("/").map(encodeURIComponent).join("/")}`,
    file,
    hash: sha256(readFileSync(join(dist, file))),
  }));
  const page = sha256(readFileSync(join(dist, "index.html")));
  return [...served, { path: CLIENT_ROUTE, file: "index.html", hash: page }];
}

/** The id of the one version that is live. */
async function liveVersion(io: Io): Promise<string> {
  const outcome = await run(wrangler(io, ["deployments", "status", "--json"], NETWORK_TIMEOUT_MS));
  const versions = outcome.ok ? field(parsed(JSON.parse, outcome.stdout), "versions") : null;
  const id =
    Array.isArray(versions) && versions.length === 1 ? field(versions[0], "version_id") : null;
  if (typeof id === "string" && UUID.test(id)) return id;
  const why = outcome.ok ? "not one version at 100%" : withoutEmail(outcome.line);
  throw new Refusal(`cannot read the live version (${why}); nothing was published`);
}

// --- The publish and its check -------------------------------------------------

/** Publishes web/dist, and returns the new version's id. */
async function deploy(io: Io, message: string, back: string): Promise<string> {
  const outcome = await run(wrangler(io, ["deploy", "--message", message], STEP_TIMEOUT_MS));
  const id = outcome.ok
    ? /^Current Version ID: (\S+)$/m.exec(Bun.stripANSI(outcome.stdout))?.[1]
    : undefined;
  if (id !== undefined && UUID.test(id)) return id;
  const why = outcome.ok ? "it named no version" : withoutEmail(outcome.line);
  throw new Refusal(`the publish failed (${why}) and may have changed the page; ${back}`);
}

/**
 * Reads each path until it answers 200 with the build's bytes. Past the limit,
 * says what the first that does not is; null when all do.
 */
async function firstDifference(world: World, served: readonly Served[]): Promise<string | null> {
  const start = world.now();
  for (const { path, file, hash } of served) {
    for (;;) {
      const why = await difference(world, `${SITE}${path}`, hash);
      if (why === null) break;
      if (world.now() - start >= LIVE_LIMIT_MS) {
        return `${SITE}${path} is not the build's ${file}${why}`;
      }
      await world.sleep(LIVE_INTERVAL_MS);
    }
  }
  return null;
}

/** Null when `url` answers 200 with the bytes of `hash`; else what to add to the failure. */
async function difference(world: World, url: string, hash: string): Promise<string | null> {
  try {
    const { status, body } = await world.read(url);
    if (status !== 200) return ` (it answers ${status})`;
    return sha256(body) === hash ? null : "";
  } catch (error) {
    return ` (${firstLine(error instanceof Error ? error.message : String(error))})`;
  }
}

// --- Programs and values -------------------------------------------------------

/** git's stdout, or a refusal with its failure line. */
async function git(io: Io, ...args: string[]): Promise<string> {
  const timeoutMs = args[0] === "fetch" ? NETWORK_TIMEOUT_MS : CALL_TIMEOUT_MS;
  const outcome = await run({ program: "git", args, timeoutMs, cwd: io.cwd, env: io.env });
  if (!outcome.ok) throw new Refusal(outcome.line);
  return outcome.stdout;
}

/** Runs one `bun` step, streamed; its failure is a refusal naming it. */
async function step(io: Io, args: string[], given: Partial<Call> = {}): Promise<void> {
  const outcome = await run({
    program: "bun",
    args,
    timeoutMs: STEP_TIMEOUT_MS,
    cwd: io.cwd,
    env: io.env,
    inherit: true,
    ...given,
  });
  if (!outcome.ok) {
    throw new Refusal(`\`bun ${args.join(" ")}\` failed (${withoutProgram(outcome.line)})`);
  }
}

/** A failure line of `bun`'s without the program that heads it. */
function withoutProgram(line: string): string {
  return line.replace(/^bun: /, "");
}

/** A call of the pinned wrangler, its output captured and never streamed. */
function wrangler(io: Io, args: string[], timeoutMs: number): Call {
  return {
    program: "bun",
    args: ["x", WRANGLER, ...args],
    timeoutMs,
    cwd: io.cwd,
    env: { ...io.env, NO_COLOR: "1" },
  };
}

/**
 * A failure line of wrangler's without any word that holds an `@`, which may
 * name the sign-in; nor, in a line that was cut, its last word, which may be
 * the start of one.
 */
function withoutEmail(line: string): string {
  const whole = line.length < STDERR_LINE_LIMIT ? line : line.replace(/\S*$/, "…");
  return Bun.stripANSI(whole).replace(/\S*@\S*/g, "<hidden>");
}

/** What `text` parses to, or null. */
function parsed(parse: (text: string) => unknown, text: string): unknown {
  try {
    return parse(text);
  } catch {
    return null;
  }
}

function field(value: unknown, name: string): unknown {
  return typeof value === "object" && value !== null
    ? (value as Record<string, unknown>)[name]
    : undefined;
}

function sha256(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

function short(commit: string): string {
  return commit.slice(0, 12);
}

export function main(argv: string[], io: Io): Promise<number> {
  return publishPage(argv, io, REAL_WORLD);
}

if (import.meta.main) await runMain("publish-page", main);
