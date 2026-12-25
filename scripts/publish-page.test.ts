// Tests for scripts/publish-page.ts (REL-9, SCR-5): the whole command, its body
// in-process with testIo, over a temp clone of a local bare origin (real git).
// `bun` is EXE-6's fake behind a wrapper that records the environment of the
// calls that matter, writes the built page on `run build` and runs a test's
// hook during the sweep; wrangler is only ever an argv of that fake. The
// published site is a map, the clock a fake one: nothing here reaches the
// network or the real wrangler, and nothing really waits.
import { afterAll, beforeEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { type Answer, FAKES_ENV, readLog, writeScript } from "../test/fakes/fake.ts";
import { run, shellQuote } from "./lib/exec.ts";
import { type TestIo, testIo } from "./lib/io.ts";
import { main, publishPage, type World } from "./publish-page.ts";

const FAKE = join(import.meta.dir, "../test/fakes/fake.ts");
const SCRIPT = join(import.meta.dir, "publish-page.ts");
const SITE = "https://board.agent-flow.basalticware.com";
const ACCOUNT = "acc0unt1d";
const EMAIL = "someone@example.invalid";
const EARLIER = "11111111-aaaa-4aaa-8aaa-111111111111";
const NEW = "22222222-bbbb-4bbb-8bbb-222222222222";
const ROLLBACK = `bun x wrangler@4.156.0 rollback ${EARLIER} --yes`;

// A run spawns a dozen programs; a busy box makes that slow, never wrong.
setDefaultTimeout(60_000);

const WHOAMI = ["x", "wrangler@4.156.0", "whoami", "--json"];
const INSTALL = ["install", "--frozen-lockfile"];
const BROWSERS = ["x", "playwright", "install", "chromium"];
const SWEEP = ["scripts/sweep.ts", "--strict"];
const BUILD = ["run", "build"];
const STATUS = ["x", "wrangler@4.156.0", "deployments", "status", "--json"];
const DEPLOY = ["x", "wrangler@4.156.0", "deploy", "--message", "*"];

const temps: string[] = [];
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

/** The page `bun run build` writes: a binary font, a nested asset, and the headers file. */
const BUILT: Record<string, Uint8Array> = {
  _headers: text("/*\n  X-Content-Type-Options: nosniff\n"),
  "assets/index-new1.js": text("the new page's code"),
  "fonts/a b.woff2": new Uint8Array([0, 255, 254, 128, 10, 13]),
  "index.html": text("<!doctype html>new"),
  "sw.js": text("the worker"),
};
/** What the site answers once that page is live. `_headers` is never a file of the site. */
const LIVE: Record<string, Uint8Array> = {
  "/": text("<!doctype html>new"),
  "/assets/index-new1.js": text("the new page's code"),
  "/environments/add": text("<!doctype html>new"),
  "/fonts/a%20b.woff2": new Uint8Array([0, 255, 254, 128, 10, 13]),
  "/sw.js": text("the worker"),
};

function text(value: string): Uint8Array {
  return new TextEncoder().encode(value);
}

/** The published site and the clock: a sleep ends at once, its time added to `now`. */
class FakeWorld implements World {
  site: Record<string, Uint8Array> = { ...LIVE };
  status = 200;
  readonly asked: string[] = [];
  readonly slept: number[] = [];
  during: (slept: number) => void = () => {};
  private at = 0;
  now(): number {
    return this.at;
  }
  async sleep(ms: number): Promise<void> {
    this.at += ms;
    this.slept.push(ms);
    this.during(this.at);
  }
  async read(url: string): Promise<{ status: number; body: Uint8Array }> {
    expect(url.startsWith(`${SITE}/`)).toBe(true);
    const path = url.slice(SITE.length);
    this.asked.push(path);
    // Workers static assets: a path that is no file is the page, with 200.
    const body = this.site[path] ?? this.site["/"];
    if (body === undefined) throw new Error("connection refused");
    return { status: this.status, body };
  }
}

let root: string;
let repo: string;
let home: string;
let fakes: string;
let env: Record<string, string>;
let world: FakeWorld;
let head: string;

beforeEach(async () => {
  root = mkdtempSync(join(tmpdir(), "publish-page-test-"));
  temps.push(root);
  repo = join(root, "repo");
  home = join(root, "home");
  fakes = join(root, "fakes");
  const bin = join(root, "bin");
  for (const dir of [home, fakes, bin]) mkdirSync(dir);
  const git = Bun.which("git");
  if (git === null) throw new Error("these tests need git on PATH");
  symlinkSync(git, join(bin, "git"));
  fakeBun(join(bin, "bun"));
  env = {
    PATH: bin,
    HOME: home,
    [FAKES_ENV]: fakes,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: join(root, "gitconfig"),
    GIT_AUTHOR_NAME: "Fixture",
    GIT_AUTHOR_EMAIL: "fixture@example.invalid",
    GIT_COMMITTER_NAME: "Fixture",
    GIT_COMMITTER_EMAIL: "fixture@example.invalid",
  };
  world = new FakeWorld();
  for (const [path, bytes] of Object.entries(BUILT)) put(join(fakes, "built", path), bytes);
  answers();

  put(join(repo, ".gitignore"), "web/dist/\nweb/.env*\n");
  put(join(repo, "web/package.json"), "{}\n");
  put(
    join(repo, "wrangler.jsonc"),
    `// The page.\n{\n  "account_id": "${ACCOUNT}", // not a secret\n  "routes": [],\n}\n`,
  );
  await runGit(root, "init", "--quiet", "--bare", "--initial-branch=main", "origin.git");
  await runGit(repo, "init", "--quiet", "--initial-branch=main");
  await runGit(repo, "add", "-A");
  await runGit(repo, "commit", "--quiet", "-m", "fixture");
  await runGit(repo, "remote", "add", "origin", join(root, "origin.git"));
  await runGit(repo, "push", "--quiet", "origin", "main");
  await runGit(root, "clone", "--quiet", "origin.git", "other");
  head = (await runGit(repo, "rev-parse", "HEAD")).trim();
});

/**
 * EXE-6's fake named `bun`, behind a wrapper: the environment of the browsers,
 * sweep, build and deploy calls goes to `<fakes>/<call>.env`; a `run build`
 * copies `<fakes>/built` to `dist` under its working directory; the sweep first
 * runs the test's `<fakes>/on-sweep.sh`, when there is one. With
 * `<fakes>/whoami-dies`, whoami writes the email on stderr and is killed.
 */
function fakeBun(path: string): void {
  const dir = shellQuote(fakes);
  writeFileSync(
    path,
    [
      "#!/bin/sh",
      'case "$1 $2 $3" in',
      '  "x playwright install") call=browsers ;;',
      '  "scripts/sweep.ts --strict ") call=sweep ;;',
      '  "run build ") call=build ;;',
      '  "x wrangler@4.156.0 deploy") call=deploy ;;',
      "  *) call= ;;",
      "esac",
      `[ "$3" != whoami ] || [ ! -e ${dir}/whoami-dies ] || { echo ${EMAIL} >&2; kill -9 $$; }`,
      `[ -z "$call" ] || /usr/bin/env > ${dir}/$call.env`,
      `[ "$call" != build ] || /usr/bin/env PATH=/usr/bin:/bin cp -R ${dir}/built dist`,
      `[ "$call" != sweep ] || [ ! -e ${dir}/on-sweep.sh ] || /bin/sh ${dir}/on-sweep.sh || exit 97`,
      `exec ${shellQuote(process.execPath)} ${shellQuote(FAKE)} bun "$@"`,
      "",
    ].join("\n"),
  );
  chmodSync(path, 0o755);
}

/** `whoami --json` as wrangler 4.156.0 answers it: the email is the account's holder's. */
function whoami(accounts: string[] = ["other", ACCOUNT], loggedIn = true): string {
  return JSON.stringify({
    loggedIn,
    authType: "OAuth Token",
    email: EMAIL,
    accounts: accounts.map((id) => ({ id, name: `${EMAIL}'s Account` })),
  });
}

/** `deployments status --json`: every deployment names its author's email. */
function deployment(...versions: string[]): string {
  return JSON.stringify({
    id: "d3p10y",
    author_email: EMAIL,
    versions: versions.map((id) => ({ version_id: id, percentage: 100 / versions.length })),
  });
}

/** Scripts the fake bun: `first` answers win over a run where everything passes. */
function answers(...first: Answer[]): void {
  writeScript(fakes, "bun", {
    answers: [
      ...first,
      { argv: WHOAMI, stdout: whoami() },
      { argv: STATUS, stdout: deployment(EARLIER) },
      { argv: DEPLOY, stdout: `Uploaded 3 files for ${EMAIL}\nCurrent Version ID: ${NEW}` },
      ...[INSTALL, BROWSERS, SWEEP, BUILD].map((argv) => ({ argv })),
    ],
  });
}

function put(path: string, bytes: string | Uint8Array): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, bytes);
}

async function runGit(cwd: string, ...args: string[]): Promise<string> {
  const outcome = await run({ program: "git", args, cwd, env, timeoutMs: 30_000 });
  if (!outcome.ok) throw new Error(outcome.line);
  return outcome.stdout;
}

/** Another clone pushes one commit to `main`; its SHA. */
async function mainMoves(): Promise<string> {
  const other = join(root, "other");
  await runGit(other, "commit", "--quiet", "--allow-empty", "-m", "newer");
  await runGit(other, "push", "--quiet", "origin", "main");
  return (await runGit(other, "rev-parse", "HEAD")).trim();
}

/** Runs the command, and checks no line it printed holds the sign-in's email. */
async function publish(...argv: string[]): Promise<{ code: number; out: TestIo }> {
  const out = testIo({ cwd: repo, env });
  const code = await publishPage(argv, out, world);
  expect([...out.stdout, ...out.stderr].join("\n")).not.toContain("@example");
  return { code, out };
}

/** The bun calls made, in order. */
function calls(): string[][] {
  return readLog(fakes, "bun");
}

/** The environment the wrapper recorded for a call. */
function envOf(call: "browsers" | "sweep" | "build" | "deploy"): Record<string, string> {
  const lines = readFileSync(join(fakes, `${call}.env`), "utf8").split("\n");
  return Object.fromEntries(
    lines.filter((l) => l !== "").map((l) => [l.split("=", 1)[0], l.slice(l.indexOf("=") + 1)]),
  );
}

describe("the refusals, before anything slow", () => {
  /** A refusal: exit 1, one stderr line, and at most the sign-in asked. */
  async function refused(line: string, asked: string[][] = []): Promise<void> {
    const { code, out } = await publish();
    expect(out.stderr).toEqual([`publish-page: ${line}`]);
    expect(code).toBe(1);
    expect(calls()).toEqual(asked);
  }

  test("a changed file", async () => {
    writeFileSync(join(repo, "wrangler.jsonc"), "{}\n");
    await refused("the tree is dirty ( M wrangler.jsonc)");
  });

  test("an untracked file, even when git is told to hide those", async () => {
    await runGit(repo, "config", "status.showUntrackedFiles", "no");
    put(join(repo, "notes/new.md"), "");
    await refused("the tree is dirty (?? notes/new.md)");
  });

  test("a commit that is not pushed", async () => {
    await runGit(repo, "commit", "--quiet", "--allow-empty", "-m", "local");
    const local = (await runGit(repo, "rev-parse", "HEAD")).trim();
    await refused(`HEAD ${local.slice(0, 12)} is not origin/main's tip ${head.slice(0, 12)}`);
  });

  test("a commit main has left behind, seen only by a fetch", async () => {
    const tip = await mainMoves();
    await refused(`HEAD ${head.slice(0, 12)} is not origin/main's tip ${tip.slice(0, 12)}`);
  });

  test("an origin that cannot be fetched", async () => {
    rmSync(join(root, "origin.git"), { recursive: true });
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toHaveLength(1);
    expect(out.stderr[0]).toStartWith("publish-page: git: exited 128: ");
    expect(calls()).toEqual([]);
  });

  test("an env file of web/, which git ignores and the build would read", async () => {
    for (const name of [".env.development", ".env.production.local"]) {
      put(join(repo, "web", name), "VITE_AGENT_FLOW_BOX=http://127.0.0.1:1\n");
      await refused(`web/${name} would reach the build; move it away`);
      rmSync(join(repo, "web", name));
    }
  });

  test("wrangler signed out, quoting nothing it wrote", async () => {
    answers({ argv: WHOAMI, stdout: whoami([], false), stderr: `no ${EMAIL}`, exit: 1 });
    await refused("wrangler is not signed in: run `bun x wrangler@4.156.0 login`", [WHOAMI]);
  });

  test("a whoami that exits 0 and says signed out", async () => {
    answers({ argv: WHOAMI, stdout: whoami([], false) });
    await refused("wrangler is not signed in: run `bun x wrangler@4.156.0 login`", [WHOAMI]);
  });

  test("a whoami that is not JSON, quoting nothing of it", async () => {
    answers({ argv: WHOAMI, stdout: `You are ${EMAIL}` });
    await refused("wrangler is not signed in: run `bun x wrangler@4.156.0 login`", [WHOAMI]);
  });

  test("a whoami that is killed, quoting nothing it wrote", async () => {
    put(join(fakes, "whoami-dies"), "");
    await refused("cannot ask wrangler for its sign-in (bun: killed by SIGKILL)");
  });

  test("a sign-in that does not reach wrangler.jsonc's account", async () => {
    answers({ argv: WHOAMI, stdout: whoami(["other"]) });
    await refused(`the wrangler sign-in does not reach wrangler.jsonc's account ${ACCOUNT}`, [
      WHOAMI,
    ]);
  });

  test("a wrangler.jsonc that names no account, and a machine without bun", async () => {
    writeFileSync(join(repo, "wrangler.jsonc"), "{}\n");
    await runGit(repo, "commit", "--quiet", "-am", "no account");
    await runGit(repo, "push", "--quiet", "origin", "main");
    await refused("wrangler.jsonc names no account_id");

    await runGit(repo, "revert", "--no-edit", "HEAD");
    await runGit(repo, "push", "--quiet", "origin", "main");
    rmSync(join(root, "bin/bun"));
    await refused("cannot ask wrangler for its sign-in (bun: not found on PATH)");
  });

  test("an unknown argument is a usage error", async () => {
    for (const argv of [["--force"], ["--dry-run", "--dry-run"], ["dry-run"]]) {
      const out = testIo({ cwd: repo, env });
      expect(await main(argv, out)).toBe(2);
      expect(out.stderr).toEqual(["publish-page: usage: bun scripts/publish-page.ts [--dry-run]"]);
    }
    expect(calls()).toEqual([]);
  });
});

describe("the sweep and the build", () => {
  test("every step runs in order, the publish last, and success ends in one line", async () => {
    const { code, out } = await publish();
    expect(out.stderr).toEqual([]);
    expect(code).toBe(0);
    const commit = head.slice(0, 12);
    expect(calls()).toEqual([
      WHOAMI,
      INSTALL,
      BROWSERS,
      SWEEP,
      BUILD,
      STATUS,
      [...DEPLOY.slice(0, -1), `main ${commit}, published from the box`],
    ]);
    expect(out.stdout).toEqual([
      `run refusals`,
      "run dependencies",
      `run browsers: ${home}/.cache/agent-flow/browsers`,
      `run sweep: ${commit}`,
      "run build",
      `live now: ${EARLIER}`,
      "run publish",
      `run check: ${SITE}`,
      `published ${commit} as ${NEW} at ${SITE}`,
    ]);
  });

  test("the sweep and its browsers share this repo's own path, never the shared cache", async () => {
    await publish();
    const own = join(home, ".cache/agent-flow/browsers");
    expect(envOf("browsers").PLAYWRIGHT_BROWSERS_PATH).toBe(own);
    expect(envOf("sweep").PLAYWRIGHT_BROWSERS_PATH).toBe(own);
  });

  test("a PLAYWRIGHT_BROWSERS_PATH that is set is used, and nothing is installed there", async () => {
    env.PLAYWRIGHT_BROWSERS_PATH = join(home, ".cache/ms-playwright");
    const { code, out } = await publish();
    expect(code).toBe(0);
    expect(calls()).not.toContainEqual(BROWSERS);
    expect(out.stdout.filter((l) => l.startsWith("run browsers"))).toEqual([]);
    expect(envOf("sweep").PLAYWRIGHT_BROWSERS_PATH).toBe(join(home, ".cache/ms-playwright"));
  });

  test("an empty PLAYWRIGHT_BROWSERS_PATH counts as unset", async () => {
    env.PLAYWRIGHT_BROWSERS_PATH = "";
    await publish();
    expect(envOf("browsers").PLAYWRIGHT_BROWSERS_PATH).toBe(
      join(home, ".cache/agent-flow/browsers"),
    );
  });

  test("a failed install stops before the sweep", async () => {
    for (const argv of [INSTALL, BROWSERS]) {
      rmSync(join(fakes, "bun.log"), { force: true });
      answers({ argv, exit: 1 });
      const { code, out } = await publish();
      expect(code).toBe(1);
      expect(out.stderr).toEqual([`publish-page: \`bun ${argv.join(" ")}\` failed (exited 1)`]);
      expect(calls().at(-1)).toEqual(argv);
    }
  });

  test("a failing sweep publishes nothing", async () => {
    answers({ argv: SWEEP, exit: 1 });
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      "publish-page: the sweep failed (exited 1); nothing was published",
    ]);
    expect(calls().at(-1)).toEqual(SWEEP);
    expect(world.asked).toEqual([]);
  });

  test("main moving during the sweep publishes nothing", async () => {
    const other = shellQuote(join(root, "other"));
    const git = shellQuote(join(root, "bin/git"));
    writeFileSync(
      join(fakes, "on-sweep.sh"),
      `${git} -C ${other} commit --quiet --allow-empty -m newer && ${git} -C ${other} push --quiet origin main\n`,
    );
    const { code, out } = await publish();
    const tip = (await runGit(join(root, "other"), "rev-parse", "HEAD")).trim();
    expect(tip).not.toBe(head);
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: after the sweep: HEAD ${head.slice(0, 12)} is not origin/main's tip ${tip.slice(0, 12)}`,
    ]);
    expect(calls().at(-1)).toEqual(SWEEP);
  });

  test("HEAD moving with main during the sweep publishes nothing: that commit was not swept", async () => {
    const git = `${shellQuote(join(root, "bin/git"))} -C ${shellQuote(repo)}`;
    writeFileSync(
      join(fakes, "on-sweep.sh"),
      `${git} commit --quiet --allow-empty -m newer && ${git} push --quiet origin main\n`,
    );
    const { code, out } = await publish();
    const moved = (await runGit(repo, "rev-parse", "HEAD")).trim();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: after the sweep: HEAD moved from ${head.slice(0, 12)} to ${moved.slice(0, 12)}`,
    ]);
    expect(calls().at(-1)).toEqual(SWEEP);
  });

  test("a sweep that leaves the tree dirty publishes nothing", async () => {
    writeFileSync(join(fakes, "on-sweep.sh"), `echo x > ${shellQuote(join(repo, "left.txt"))}\n`);
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual(["publish-page: after the sweep: the tree is dirty (?? left.txt)"]);
    expect(calls().at(-1)).toEqual(SWEEP);
  });

  test("the page is built afresh, and no VITE_ variable reaches the build", async () => {
    env.VITE_AGENT_FLOW_BOX = "http://127.0.0.1:1";
    env.VITE_OTHER = "x";
    env.NODE_ENV = "development";
    // Seam 2's own build, left there by the sweep.
    put(join(repo, "web/dist/assets/seam2.js"), "a loopback box");
    const { code } = await publish();
    expect(code).toBe(0);
    expect(existsSync(join(repo, "web/dist/assets/seam2.js"))).toBe(false);
    expect(existsSync(join(repo, "web/dist/index.html"))).toBe(true);
    const built = Object.keys(envOf("build"));
    expect(built).toContain("HOME");
    expect(built.filter((name) => name.startsWith("VITE_") || name === "NODE_ENV")).toEqual([]);
  });

  test("a failed build, or one that writes no page, publishes nothing", async () => {
    answers({ argv: BUILD, exit: 2 });
    const failed = await publish();
    expect(failed.code).toBe(1);
    expect(failed.out.stderr).toEqual(["publish-page: `bun run build` failed (exited 2)"]);

    answers();
    rmSync(join(fakes, "built/index.html"));
    const empty = await publish();
    expect(empty.code).toBe(1);
    expect(empty.out.stderr).toEqual(["publish-page: the build wrote no web/dist/index.html"]);
    expect(calls().filter((argv) => argv.includes("deploy"))).toEqual([]);
  });
});

describe("the publish and the check of the live files", () => {
  test("reads every file the site serves, and a client route", async () => {
    expect((await publish()).code).toBe(0);
    expect(world.asked.toSorted()).toEqual(Object.keys(LIVE).toSorted());
    expect(world.slept).toEqual([]);
  });

  test("an unreadable or split live version publishes nothing", async () => {
    const refusals: [Answer, string][] = [
      [
        { argv: STATUS, stderr: `A request by ${EMAIL} failed.`, exit: 1 },
        "cannot read the live version (bun: exited 1: A request by <hidden> failed.)",
      ],
      [
        { argv: STATUS, stdout: deployment(EARLIER, NEW) },
        "cannot read the live version (not one version at 100%)",
      ],
      [
        { argv: STATUS, stdout: deployment(`$(touch ${EMAIL})`) },
        "cannot read the live version (not one version at 100%)",
      ],
      [{ argv: STATUS, stdout: EMAIL }, "cannot read the live version (not one version at 100%)"],
    ];
    for (const [answer, line] of refusals) {
      answers(answer);
      const { code, out } = await publish();
      expect(code).toBe(1);
      expect(out.stderr).toEqual([`publish-page: ${line}; nothing was published`]);
    }
    expect(calls().filter((argv) => argv.includes("deploy"))).toEqual([]);
  });

  test("a failed publish names the way back, since it may have changed the page", async () => {
    answers({ argv: DEPLOY, stderr: `✘ [ERROR] ${EMAIL} may not\n  more`, exit: 1 });
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: the publish failed (bun: exited 1: ✘ [ERROR] <hidden> may not) and may have changed the page; to go back, in this repo: ${ROLLBACK}`,
    ]);
    expect(world.asked).toEqual([]);
  });

  test("a failure line cut in the middle of the email shows none of it", async () => {
    // exec quotes 200 characters: here the cut falls inside "someone@…".
    answers({ argv: DEPLOY, stderr: `${"x ".repeat(98)}${EMAIL}`, exit: 1 });
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr[0]).toContain("x x …) and may have changed the page");
    expect(out.stderr[0]).not.toContain("some");
  });

  test("a publish that names no new version fails the same way", async () => {
    answers({ argv: DEPLOY, stdout: `Aborted by ${EMAIL}` });
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: the publish failed (it named no version) and may have changed the page; to go back, in this repo: ${ROLLBACK}`,
    ]);
  });

  test("an edge that lags is read again, within the bound", async () => {
    const old = text("<!doctype html>old");
    world.site = { "/": old, "/sw.js": text("the old worker") };
    world.during = (slept) => {
      if (slept >= 20_000) world.site = { ...LIVE };
    };
    const { code, out } = await publish();
    expect(out.stderr).toEqual([]);
    expect(code).toBe(0);
    expect(world.slept).toEqual([5_000, 5_000, 5_000, 5_000]);
  });

  test("a mismatch at the bound names the first file that differs and the rollback, and runs none", async () => {
    world.site = { ...LIVE, "/fonts/a%20b.woff2": text("other"), "/sw.js": text("other") };
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: published ${NEW}, but after 120 s ${SITE}/fonts/a%20b.woff2 is not the build's fonts/a b.woff2; to go back, in this repo: ${ROLLBACK}`,
    ]);
    expect(world.slept.reduce((sum, ms) => sum + ms, 0)).toBe(120_000);
    expect(calls().filter((argv) => argv.includes("rollback"))).toEqual([]);
  });

  test("a client route that is not the new page fails the check", async () => {
    world.site = { ...LIVE, "/environments/add": text("a landing page") };
    const { code, out } = await publish();
    expect(code).toBe(1);
    expect(out.stderr).toEqual([
      `publish-page: published ${NEW}, but after 120 s ${SITE}/environments/add is not the build's index.html; to go back, in this repo: ${ROLLBACK}`,
    ]);
  });

  test("the right bytes under another status, and a site that does not answer, fail the check", async () => {
    world.status = 404;
    const missing = await publish();
    expect(missing.code).toBe(1);
    expect(missing.out.stderr[0]).toContain(
      `${SITE}/assets/index-new1.js is not the build's assets/index-new1.js (it answers 404)`,
    );

    world = new FakeWorld();
    world.site = {};
    const silent = await publish();
    expect(silent.code).toBe(1);
    expect(silent.out.stderr[0]).toContain(
      `${SITE}/assets/index-new1.js is not the build's assets/index-new1.js (connection refused)`,
    );
    expect(silent.out.stderr[0]).toEndWith(ROLLBACK);
  });
});

describe("--dry-run", () => {
  test("does all of it but the publish and the check", async () => {
    const { code, out } = await publish("--dry-run");
    expect(out.stderr).toEqual([]);
    expect(code).toBe(0);
    expect(calls()).toEqual([WHOAMI, INSTALL, BROWSERS, SWEEP, BUILD, STATUS]);
    expect(world.asked).toEqual([]);
    expect(out.stdout.at(-1)).toBe(
      `dry run: ${head.slice(0, 12)} would replace ${EARLIER} at ${SITE}; nothing was published`,
    );
  });

  test("refuses what a publish refuses", async () => {
    writeFileSync(join(repo, "wrangler.jsonc"), "{}\n");
    const { code, out } = await publish("--dry-run");
    expect(code).toBe(1);
    expect(out.stderr).toEqual(["publish-page: the tree is dirty ( M wrangler.jsonc)"]);
  });
});

test("the real process streams the sweep, and nothing it writes holds the email", async () => {
  // Every wrangler call writes the email on both streams; the publish fails, so
  // the process ends before it would read the live site.
  answers(
    { argv: WHOAMI, stdout: whoami(), stderr: EMAIL },
    { argv: SWEEP, stdout: "pass: 19 run, 0 skipped", stderr: "a test's own stderr" },
    { argv: STATUS, stdout: deployment(EARLIER), stderr: EMAIL },
    { argv: DEPLOY, stdout: EMAIL, stderr: EMAIL, exit: 1 },
  );
  const both = join(root, "both.sh");
  writeFileSync(
    both,
    `#!/bin/sh\n${shellQuote(process.execPath)} ${shellQuote(SCRIPT)} 2>&1\necho "exit $?"\n`,
  );
  chmodSync(both, 0o755);
  const outcome = await run({ program: both, args: [], cwd: repo, env, timeoutMs: 60_000 });
  if (!outcome.ok) throw new Error(outcome.line);
  expect(calls().at(-1)?.slice(0, 3)).toEqual(DEPLOY.slice(0, 3));
  expect(outcome.stdout).toContain("\npass: 19 run, 0 skipped\n");
  expect(outcome.stdout).toContain("\na test's own stderr\n");
  expect(outcome.stdout).toContain(ROLLBACK);
  expect(outcome.stdout).toEndWith("exit 1\n");
  expect(outcome.stdout).not.toContain("example.invalid");
});
