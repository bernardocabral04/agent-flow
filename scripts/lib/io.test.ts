// Tests for scripts/lib/io.ts (SCR-1, SCR-2, SCR-5): the captured testIo,
// and runMain's exit codes and failure line, run as a real child process.
import { afterAll, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "./exec.ts";
import { testIo } from "./io.ts";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

const IO_TS = join(import.meta.dir, "io.ts");

function scriptRunning(body: string): string {
  const dir = temp("io-test-");
  const file = join(dir, "probe.ts");
  writeFileSync(
    file,
    `import { type Io, runMain } from ${JSON.stringify(IO_TS)};\n` +
      `export async function main(argv: string[], io: Io): Promise<number> {\n${body}\n}\n` +
      `if (import.meta.main) await runMain("probe", main);\n`,
  );
  return file;
}

async function runProbe(body: string, args: string[] = []) {
  return run({
    program: "bun",
    args: [scriptRunning(body), ...args],
    timeoutMs: 20_000,
    env: { PATH: process.env.PATH },
  });
}

describe("testIo", () => {
  test("captures out and err lines and carries the given env and cwd", () => {
    const io = testIo({ env: { A: "1" }, cwd: "/somewhere" });
    io.out("one");
    io.err("two");
    io.out("three");
    expect(io.stdout).toEqual(["one", "three"]);
    expect(io.stderr).toEqual(["two"]);
    expect(io.env).toEqual({ A: "1" });
    expect(io.cwd).toBe("/somewhere");
  });

  test("defaults to an empty env", () => {
    expect(testIo().env).toEqual({});
  });
});

describe("runMain", () => {
  test("passes argv, writes out lines to stdout and exits with main's code", async () => {
    const result = await runProbe(`io.out(argv.join(",")); return 0;`, ["a", "b c"]);
    expect(result).toEqual({ ok: true, stdout: "a,b c\n" });
  });

  test("a failure exits 1 with the one stderr line main wrote", async () => {
    const result = await runProbe(`io.err("probe: it broke"); return 1;`);
    expect(result).toEqual({ ok: false, line: "bun: exited 1: probe: it broke" });
  });

  test("a usage error exits 2", async () => {
    const result = await runProbe(`io.err("probe: usage: bun probe.ts"); return 2;`);
    expect(result).toEqual({ ok: false, line: "bun: exited 2: probe: usage: bun probe.ts" });
  });

  test("an unexpected throw prints <name>: internal error: <message> and exits 1", async () => {
    const result = await runProbe(`throw new Error("boom");`);
    expect(result).toEqual({ ok: false, line: "bun: exited 1: probe: internal error: boom" });
  });

  test("io.env and io.cwd are the process's own", async () => {
    const result = await run({
      program: "bun",
      args: [scriptRunning(`io.out(io.env.PROBE_VALUE ?? "unset"); io.out(io.cwd); return 0;`)],
      timeoutMs: 20_000,
      env: { PATH: process.env.PATH, PROBE_VALUE: "seen" },
      cwd: tmpdir(),
    });
    expect(result).toEqual({ ok: true, stdout: `seen\n${tmpdir()}\n` });
  });
});
