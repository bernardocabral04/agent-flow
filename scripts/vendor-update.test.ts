// Tests for scripts/vendor-update.ts (VND-1 to VND-4; SCR-5): main in-process
// with testIo over a temp repo. The upstream is a local git repo built in a
// temp dir from scripts/fixtures/vendor/, fetched by commit over a file path:
// no network. `git` is the only program on the test PATH. Every git run is
// cut off from the user's setup (HOME and GIT_CONFIG_GLOBAL in a temp dir,
// GIT_CONFIG_NOSYSTEM) and may use the file transport only
// (protocol.allow=never, protocol.file.allow=always), so no case can reach the
// network. git's own `url.<fixture>.insteadOf`, given through the
// environment, turns the script's fixed upstream URL into the fixture's path.
// The git-fails line is proven with EXE-6's fake git.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { readLog, writeFake, writeScript } from "../test/fakes/fake.ts";
import { run } from "./lib/exec.ts";
import { testIo } from "./lib/io.ts";
import { BEGIN, END, main, VENDORED } from "./vendor-update.ts";

const FIXTURE = join(import.meta.dir, "fixtures/vendor");
const UPSTREAM = "https://github.com/mattpocock/skills.git";
const VENDOR = "vendor/mattpocock-skills";
const LOCK = "vendor/mattpocock-skills.lock.json";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

/** A bin dir holding only `git`, a HOME without git config: the test's PATH. */
let bin: string;
let home: string;
beforeAll(() => {
  const gitPath = Bun.which("git");
  if (gitPath === null) throw new Error("these tests need git on PATH");
  bin = temp("vendor-bin-");
  symlinkSync(gitPath, join(bin, "git"));
  home = temp("vendor-home-");
});

function gitEnv(extra: Record<string, string> = {}): Record<string, string> {
  return {
    PATH: bin,
    HOME: home,
    TMPDIR: temp("vendor-tmp-"),
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: join(home, "gitconfig"),
    GIT_CONFIG_COUNT: "2",
    GIT_CONFIG_KEY_0: "protocol.allow",
    GIT_CONFIG_VALUE_0: "never",
    GIT_CONFIG_KEY_1: "protocol.file.allow",
    GIT_CONFIG_VALUE_1: "always",
    GIT_AUTHOR_NAME: "Fixture",
    GIT_AUTHOR_EMAIL: "fixture@example.invalid",
    GIT_COMMITTER_NAME: "Fixture",
    GIT_COMMITTER_EMAIL: "fixture@example.invalid",
    ...extra,
  };
}

/** The env under which the script's fetch of UPSTREAM reaches the fixture repo at `url`. */
function upstreamEnv(url: string): Record<string, string> {
  return gitEnv({
    GIT_CONFIG_COUNT: "3",
    GIT_CONFIG_KEY_2: `url.${url}.insteadOf`,
    GIT_CONFIG_VALUE_2: UPSTREAM,
  });
}

async function git(cwd: string, args: string[]): Promise<string> {
  const outcome = await run({ program: "git", args, cwd, env: gitEnv(), timeoutMs: 30_000 });
  if (!outcome.ok) throw new Error(outcome.line);
  return outcome.stdout.trim();
}

/** The fixture upstream as a git repo, `change` applied before its one commit; returns its path and commit. */
async function upstream(
  change: (dir: string) => void = () => {},
): Promise<{ url: string; commit: string }> {
  const dir = temp("vendor-upstream-");
  cpSync(FIXTURE, dir, { recursive: true });
  change(dir);
  await git(dir, ["init", "-q"]);
  await git(dir, ["add", "-A"]);
  await git(dir, ["-c", "commit.gpgsign=false", "commit", "-q", "-m", "fixture"]);
  return { url: dir, commit: await git(dir, ["rev-parse", "HEAD"]) };
}

const NOTICE_HEAD = "Agent Flow\n\nThird-party work in this tree, with its license.\n\n";
const NOTICE_TAIL = "\nA closing line the script never touches.\n";

/** A target repo whose NOTICE holds the marked section. */
function target(notice = `${NOTICE_HEAD}${BEGIN}\nold text\n${END}\n${NOTICE_TAIL}`): string {
  const dir = temp("vendor-target-");
  writeFileSync(join(dir, "NOTICE"), notice);
  return dir;
}

function read(dir: string, path: string): string {
  return readFileSync(join(dir, path), "utf8");
}

function sha256(dir: string, path: string): string {
  return new Bun.CryptoHasher("sha256").update(readFileSync(join(dir, path))).digest("hex");
}

/** Every file under `root`, relative and sorted. */
function files(root: string): string[] {
  return [...new Bun.Glob("**").scanSync({ cwd: root, onlyFiles: true, dot: true })]
    .map((p) => p.replaceAll("\\", "/"))
    .sort();
}

/** Where each vendored file sits upstream in the fixture. */
const FIXTURE_FILES: Record<string, string> = {
  "code-review/SKILL.md": "skills/engineering/code-review/SKILL.md",
  "code-review/references/standards.md": "skills/engineering/code-review/references/standards.md",
  "codebase-design/SKILL.md": "skills/engineering/codebase-design/SKILL.md",
  "domain-modeling/SKILL.md": "skills/engineering/domain-modeling/SKILL.md",
  "grilling/SKILL.md": "skills/productivity/grilling/SKILL.md",
  "prototype/SKILL.md": "skills/engineering/prototype/SKILL.md",
  "research/SKILL.md": "skills/engineering/research/SKILL.md",
  "tdd/SKILL.md": "skills/engineering/tdd/SKILL.md",
  "tdd/tests.md": "skills/engineering/tdd/tests.md",
  "to-spec/SKILL.md": "skills/engineering/to-spec/SKILL.md",
  "to-tickets/SKILL.md": "skills/engineering/to-tickets/SKILL.md",
  "wayfinder/SKILL.md": "skills/engineering/wayfinder/SKILL.md",
};

/** A target vendored from a good fixture upstream. */
async function vendored(): Promise<{ dir: string; commit: string; url: string }> {
  const up = await upstream();
  const dir = target();
  const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });
  expect(await main([up.commit], io)).toBe(0);
  return { dir, commit: up.commit, url: up.url };
}

describe("vendor-update <commit>", () => {
  test("names the ten skills of ADR 0037", () => {
    expect([...VENDORED].sort()).toEqual([
      "code-review",
      "codebase-design",
      "domain-modeling",
      "grilling",
      "prototype",
      "research",
      "tdd",
      "to-spec",
      "to-tickets",
      "wayfinder",
    ]);
  });

  test("a good copy: the ten folders whole and verbatim, the lock, the NOTICE section", async () => {
    const up = await upstream();
    const dir = target();
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });

    expect(await main([up.commit], io)).toBe(0);
    expect(io.stderr).toEqual([]);
    expect(io.stdout).toEqual([`vendored 10 skills, 12 files, at ${up.commit}`]);

    expect(files(join(dir, VENDOR))).toEqual(Object.keys(FIXTURE_FILES).sort());
    for (const [path, origin] of Object.entries(FIXTURE_FILES)) {
      expect(read(dir, `${VENDOR}/${path}`)).toBe(read(FIXTURE, origin));
    }

    const lock = JSON.parse(read(dir, LOCK));
    expect(lock.repo).toBe(UPSTREAM);
    expect(lock.commit).toBe(up.commit);
    expect(Object.keys(lock.files)).toEqual(Object.keys(FIXTURE_FILES).sort());
    for (const [path, origin] of Object.entries(FIXTURE_FILES)) {
      expect(lock.files[path]).toBe(sha256(FIXTURE, origin));
    }

    const notice = read(dir, "NOTICE");
    expect(notice.startsWith(`${NOTICE_HEAD}${BEGIN}\n`)).toBe(true);
    expect(notice.endsWith(`\n${END}\n${NOTICE_TAIL}`)).toBe(true);
    expect(notice).not.toContain("old text");
    expect(notice).toContain(`${UPSTREAM} at commit ${up.commit}`);
    expect(notice).toContain(read(FIXTURE, "LICENSE").trimEnd());
  });

  test("a rerun replaces the whole vendored tree, dropping a stale folder", async () => {
    const { dir, commit, url } = await vendored();
    mkdirSync(join(dir, VENDOR, "stale"), { recursive: true });
    writeFileSync(join(dir, VENDOR, "stale/SKILL.md"), "stale\n");
    writeFileSync(join(dir, VENDOR, "tdd/SKILL.md"), "hand edit\n");

    const io = testIo({ cwd: dir, env: upstreamEnv(url) });
    expect(await main([commit], io)).toBe(0);
    expect(files(join(dir, VENDOR))).toEqual(Object.keys(FIXTURE_FILES).sort());
    expect(read(dir, `${VENDOR}/tdd/SKILL.md`)).toBe(
      read(FIXTURE, "skills/engineering/tdd/SKILL.md"),
    );
  });

  test("a non-MIT LICENSE is refused and nothing is written", async () => {
    const up = await upstream((d) => {
      writeFileSync(join(d, "LICENSE"), "Apache License\nVersion 2.0, January 2004\n");
    });
    const notice = `${NOTICE_HEAD}${BEGIN}\nold text\n${END}\n`;
    const dir = target(notice);
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });

    expect(await main([up.commit], io)).toBe(1);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([`vendor-update: the LICENSE at ${up.commit} is not MIT`]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
    expect(existsSync(join(dir, LOCK))).toBe(false);
    expect(read(dir, "NOTICE")).toBe(notice);
  });

  test("a MIT LICENSE with an altered grant is refused", async () => {
    const up = await upstream((d) => {
      const text = readFileSync(join(d, "LICENSE"), "utf8");
      writeFileSync(join(d, "LICENSE"), text.replace("free of charge", "for a fee"));
    });
    const io = testIo({ cwd: target(), env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: the LICENSE at ${up.commit} is not MIT`]);
  });

  test("a symlink in a skill folder upstream is refused and nothing is written", async () => {
    const up = await upstream((d) => {
      symlinkSync("SKILL.md", join(d, "skills/engineering/tdd/link.md"));
    });
    const notice = `${NOTICE_HEAD}${BEGIN}\nold text\n${END}\n`;
    const dir = target(notice);
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(1);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([
      `vendor-update: skills/engineering/tdd/link.md at ${up.commit} is not a regular file (mode 120000)`,
    ]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
    expect(existsSync(join(dir, LOCK))).toBe(false);
    expect(read(dir, "NOTICE")).toBe(notice);
  });

  test("a file a .gitattributes rule rewrites on checkout is refused", async () => {
    const up = await upstream((d) => {
      writeFileSync(join(d, ".gitattributes"), "skills/engineering/tdd/SKILL.md text eol=crlf\n");
    });
    const dir = target();
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(1);
    expect(io.stderr).toEqual([
      `vendor-update: skills/engineering/tdd/SKILL.md at ${up.commit} checked out unlike its blob (a .gitattributes rule?)`,
    ]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
  });

  test("a symlink outside the ten skill folders is not vendored and not refused", async () => {
    const up = await upstream((d) => {
      symlinkSync("SKILL.md", join(d, "skills/misc/not-vendored/link.md"));
    });
    const io = testIo({ cwd: target(), env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(0);
    expect(io.stderr).toEqual([]);
  });

  test("a missing upstream skill is refused and nothing is written", async () => {
    const up = await upstream((d) => {
      rmSync(join(d, "skills/engineering/wayfinder"), { recursive: true });
    });
    const dir = target();
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(1);
    expect(io.stderr).toEqual([
      `vendor-update: no skill folder skills/*/wayfinder/ with a SKILL.md at ${up.commit}`,
    ]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
  });

  test("a NOTICE without the marked section is refused before anything is written", async () => {
    const up = await upstream();
    const dir = target("Agent Flow\n");
    const io = testIo({ cwd: dir, env: upstreamEnv(up.url) });
    expect(await main([up.commit], io)).toBe(1);
    expect(io.stderr).toEqual([
      "vendor-update: NOTICE has no marked mattpocock/skills section (one BEGIN line, then one END line)",
    ]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
    expect(read(dir, "NOTICE")).toBe("Agent Flow\n");
  });

  test("a commit the upstream does not hold fails with git's one line", async () => {
    const up = await upstream();
    const io = testIo({ cwd: target(), env: upstreamEnv(up.url) });
    expect(await main(["0".repeat(40)], io)).toBe(1);
    expect(io.stderr).toHaveLength(1);
    expect(io.stderr[0]).toStartWith("vendor-update: git: exited 128: ");
  });

  test("a failing git is git's one line, and nothing is written", async () => {
    const fakeBin = temp("vendor-fake-bin-");
    const fakes = temp("vendor-fakes-");
    writeFake(fakeBin, "git");
    writeScript(fakes, "git", {
      answers: [
        { argv: ["init", "**"], exit: 0 },
        { argv: ["-C", "*", "fetch", "**"], fail: "fatal: unable to access the upstream" },
      ],
    });
    const notice = `${NOTICE_HEAD}${BEGIN}\nold text\n${END}\n`;
    const dir = target(notice);
    const io = testIo({
      cwd: dir,
      env: { PATH: fakeBin, TMPDIR: temp("vendor-tmp-"), AGENT_FLOW_TEST_FAKES: fakes },
    });
    expect(await main(["a".repeat(40)], io)).toBe(1);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([
      "vendor-update: git: exited 1: fatal: unable to access the upstream",
    ]);
    const [init, fetch, ...later] = readLog(fakes, "git");
    expect(init?.slice(0, 2)).toEqual(["init", "-q"]);
    const checkout = init?.[2] ?? "";
    expect(fetch).toEqual([
      "-C",
      checkout,
      "fetch",
      "-q",
      "--depth",
      "1",
      "--no-tags",
      UPSTREAM,
      "a".repeat(40),
    ]);
    expect(later).toEqual([]);
    expect(existsSync(join(dir, VENDOR))).toBe(false);
    expect(read(dir, "NOTICE")).toBe(notice);
  });

  test("git missing from PATH is one line", async () => {
    const io = testIo({ cwd: target(), env: { PATH: temp("vendor-empty-bin-") } });
    expect(await main(["a".repeat(40)], io)).toBe(1);
    expect(io.stderr).toEqual(["vendor-update: git: not found on PATH"]);
  });

  test.each([[[]], [["c55ee46"]], [["main"]], [["v1.0.0"]], [["a".repeat(40), "extra"]]])(
    "%p is a usage error: a full commit sha only, never a branch or a tag",
    async (argv) => {
      const io = testIo({ cwd: target(), env: gitEnv() });
      expect(await main(argv, io)).toBe(2);
      expect(io.stdout).toEqual([]);
      expect(io.stderr).toEqual([
        "vendor-update: usage: bun scripts/vendor-update.ts <full commit sha> | --verify",
      ]);
    },
  );
});

describe("vendor-update --verify", () => {
  test("passes on a fresh copy", async () => {
    const { dir, commit } = await vendored();
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(0);
    expect(io.stderr).toEqual([]);
    expect(io.stdout).toEqual([`verified 12 files against the lock at ${commit}`]);
  });

  test("a hand edit is caught", async () => {
    const { dir } = await vendored();
    writeFileSync(join(dir, VENDOR, "tdd/SKILL.md"), "a hand edit\n");
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([`vendor-update: ${VENDOR}/tdd/SKILL.md changed since the lock`]);
  });

  test("an extra file is caught", async () => {
    const { dir } = await vendored();
    writeFileSync(join(dir, VENDOR, "grilling/.notes"), "mine\n");
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: ${VENDOR}/grilling/.notes is not in the lock`]);
  });

  test("an extra symlink is caught", async () => {
    const { dir } = await vendored();
    symlinkSync("SKILL.md", join(dir, VENDOR, "tdd/link.md"));
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: ${VENDOR}/tdd/link.md is not a regular file`]);
  });

  test("a missing file is caught, and the count of the rest is named", async () => {
    const { dir } = await vendored();
    rmSync(join(dir, VENDOR, "tdd/tests.md"));
    writeFileSync(join(dir, VENDOR, "wayfinder/SKILL.md"), "edited\n");
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([
      `vendor-update: ${VENDOR}/tdd/tests.md is missing (and 1 more file differs from the lock)`,
    ]);
  });

  test("a lock of no files, with no vendored folder, is a failure", async () => {
    const { dir } = await vendored();
    const lock = JSON.parse(read(dir, LOCK));
    writeFileSync(join(dir, LOCK), JSON.stringify({ ...lock, files: {} }));
    rmSync(join(dir, VENDOR), { recursive: true });
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual([
      `vendor-update: ${LOCK} locks no wayfinder/SKILL.md (a Vendored skill, ADR 0037)`,
    ]);
  });

  test("a skill removed with its lock entries is a failure", async () => {
    const { dir } = await vendored();
    const lock = JSON.parse(read(dir, LOCK));
    const files = Object.fromEntries(
      Object.entries(lock.files).filter(([path]) => !path.startsWith("tdd/")),
    );
    writeFileSync(join(dir, LOCK), JSON.stringify({ ...lock, files }));
    rmSync(join(dir, VENDOR, "tdd"), { recursive: true });
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([
      `vendor-update: ${LOCK} locks no tdd/SKILL.md (a Vendored skill, ADR 0037)`,
    ]);
  });

  test("no lock is a failure", async () => {
    const io = testIo({ cwd: target() });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: no lock at ${LOCK}`]);
  });

  test("an unreadable lock is a failure", async () => {
    const dir = target();
    mkdirSync(join(dir, "vendor"), { recursive: true });
    writeFileSync(join(dir, LOCK), "{ not json");
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: ${LOCK} is not a lock`]);
  });

  test("a lock naming another repo is a failure", async () => {
    const { dir } = await vendored();
    const lock = JSON.parse(read(dir, LOCK));
    writeFileSync(
      join(dir, LOCK),
      JSON.stringify({ ...lock, repo: "https://example.invalid/x.git" }),
    );
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: ${LOCK} is not a lock of ${UPSTREAM}`]);
  });

  test.each([
    ["files is a list", { files: [] }],
    ["files is a string", { files: "x" }],
    ["a hash is not a sha256", { files: { "tdd/SKILL.md": "abc" } }],
  ])("a malformed lock is not a lock: %s", async (_case, broken) => {
    const { dir } = await vendored();
    const lock = JSON.parse(read(dir, LOCK));
    writeFileSync(join(dir, LOCK), JSON.stringify({ ...lock, ...broken }));
    const io = testIo({ cwd: dir });
    expect(await main(["--verify"], io)).toBe(1);
    expect(io.stderr).toEqual([`vendor-update: ${LOCK} is not a lock`]);
  });
});
