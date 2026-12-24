// Tests for test/fakes/fake.ts (EXE-6): run through its sh wrapper on a PATH,
// as Seam 1 and the script tests run it.
import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../scripts/lib/exec.ts";
import { FAKES_ENV, readLog, writeFake, writeScript } from "./fake.ts";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

let bin: string;
let fakes: string;

beforeEach(() => {
  const home = temp("fake-test-");
  bin = join(home, "bin");
  fakes = join(home, "fakes");
  writeFake(bin, "gh");
});

function gh(args: string[], timeoutMs = 20_000) {
  return run({ program: "gh", args, timeoutMs, env: { PATH: bin, [FAKES_ENV]: fakes } });
}

describe("the fake", () => {
  test("answers by argv from its script", async () => {
    writeScript(fakes, "gh", {
      answers: [
        { argv: ["--version"], stdout: "gh version 2.99.0-fake\n" },
        { argv: ["pr", "view", "https://x/pr/1", "--json", "state"], stdout: '{"state":"OPEN"}' },
      ],
    });
    expect(await gh(["pr", "view", "https://x/pr/1", "--json", "state"])).toEqual({
      ok: true,
      stdout: '{"state":"OPEN"}\n',
    });
    expect(await gh(["--version"])).toEqual({ ok: true, stdout: "gh version 2.99.0-fake\n" });
  });

  test("an argv element * matches any one argument and a last ** matches the rest", async () => {
    writeScript(fakes, "gh", {
      answers: [
        { argv: ["pr", "view", "*"], stdout: "one" },
        { argv: ["api", "**"], stdout: "rest" },
      ],
    });
    expect(await gh(["pr", "view", "https://x/pr/9"])).toEqual({ ok: true, stdout: "one\n" });
    expect(await gh(["pr", "view", "a", "b"])).toEqual({
      ok: false,
      line: 'gh: exited 1: fake: gh: no answer for ["pr","view","a","b"]',
    });
    expect(await gh(["api", "x", "--paginate"])).toEqual({ ok: true, stdout: "rest\n" });
  });

  test("an answer can exit with a given code and stderr", async () => {
    writeScript(fakes, "gh", {
      answers: [{ argv: ["auth", "status"], stderr: "not logged in\nmore", exit: 4 }],
    });
    expect(await gh(["auth", "status"])).toEqual({
      ok: false,
      line: "gh: exited 4: not logged in",
    });
  });

  test("the script can fail every call with a given stderr line", async () => {
    writeScript(fakes, "gh", { fail: "HTTP 502: Bad Gateway", answers: [{ argv: ["**"] }] });
    expect(await gh(["pr", "view", "u"])).toEqual({
      ok: false,
      line: "gh: exited 1: HTTP 502: Bad Gateway",
    });
  });

  test("an answer can fail with a given stderr line", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["x"], fail: "x failed" }] });
    expect(await gh(["x"])).toEqual({ ok: false, line: "gh: exited 1: x failed" });
  });

  test("it can hang past a timeout", async () => {
    writeScript(fakes, "gh", { hang: true });
    expect(await gh(["pr", "view", "u"], 300)).toEqual({
      ok: false,
      line: "gh: no answer within 0.3 s",
    });
  });

  test("an unscripted argv fails with one line naming it", async () => {
    writeScript(fakes, "gh", { answers: [] });
    expect(await gh(["nope"])).toEqual({
      ok: false,
      line: 'gh: exited 1: fake: gh: no answer for ["nope"]',
    });
  });

  test("a missing script fails with one line", async () => {
    expect(await gh(["x"])).toEqual({
      ok: false,
      line: `gh: exited 1: fake: gh: no script at ${join(fakes, "gh.json")}`,
    });
  });

  test("without its env it fails with one line", async () => {
    const result = await run({ program: "gh", args: [], timeoutMs: 20_000, env: { PATH: bin } });
    expect(result).toEqual({ ok: false, line: `gh: exited 1: fake: ${FAKES_ENV} is not set` });
  });

  test("appends each argv as one JSON line to its log, failed calls included", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["a", "b c"] }] });
    await gh(["a", "b c"]);
    await gh(["unknown", "'quoted'"]);
    expect(readLog(fakes, "gh")).toEqual([
      ["a", "b c"],
      ["unknown", "'quoted'"],
    ]);
  });

  test("an empty log reads as no calls", () => {
    expect(readLog(fakes, "gh")).toEqual([]);
  });
});
