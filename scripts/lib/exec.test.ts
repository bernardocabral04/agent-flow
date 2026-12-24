// Tests for scripts/lib/exec.ts (SCR-4, EXE-2, EXE-4): programs are EXE-6's
// fake on a temp PATH, so nothing real runs and nothing reaches the network.
import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { FAKES_ENV, readLog, writeFake, writeScript } from "../../test/fakes/fake.ts";
import { remote, run, shellQuote } from "./exec.ts";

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
let env: Record<string, string>;

beforeEach(() => {
  const home = temp("exec-test-");
  bin = join(home, "bin");
  fakes = join(home, "fakes");
  for (const name of ["gh", "ssh"]) writeFake(bin, name);
  env = { PATH: bin, [FAKES_ENV]: fakes };
});

describe("run", () => {
  test("a pass returns the program's stdout", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["pr", "list"], stdout: "a\nb\n" }] });
    expect(await run({ program: "gh", args: ["pr", "list"], timeoutMs: 20_000, env })).toEqual({
      ok: true,
      stdout: "a\nb\n",
    });
  });

  test("each argument is one argv element, never through a shell", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["**"] }] });
    const args = ["$(touch pwned)", "a b", "'q'", "*", "; ls"];
    await run({ program: "gh", args, timeoutMs: 20_000, env });
    expect(readLog(fakes, "gh")).toEqual([args]);
  });

  test("a program not on PATH fails as not found on PATH", async () => {
    expect(await run({ program: "cargo", args: [], timeoutMs: 20_000, env })).toEqual({
      ok: false,
      line: "cargo: not found on PATH",
    });
  });

  test("a program past its timeout is killed and fails as no answer", async () => {
    writeScript(fakes, "gh", { hang: true });
    const started = Date.now();
    expect(await run({ program: "gh", args: [], timeoutMs: 400, env })).toEqual({
      ok: false,
      line: "gh: no answer within 0.4 s",
    });
    expect(Date.now() - started).toBeLessThan(10_000);
  });

  test("the timeout holds when a grandchild keeps the output open", async () => {
    const holder = join(bin, "holder");
    writeFileSync(holder, "#!/bin/sh\nsleep 10 &\nsleep 10\n");
    chmodSync(holder, 0o755);
    const started = Date.now();
    const result = await run({
      program: "holder",
      args: [],
      timeoutMs: 300,
      env: { PATH: `${bin}:${process.env.PATH ?? ""}` },
    });
    expect(result).toEqual({ ok: false, line: "holder: no answer within 0.3 s" });
    expect(Date.now() - started).toBeLessThan(5_000);
  });

  test("a non-zero exit fails with stderr's first line, at most 200 characters", async () => {
    const long = "x".repeat(250);
    writeScript(fakes, "gh", {
      answers: [{ argv: ["**"], stdout: "token-abc\n", stderr: `${long}\nsecond`, exit: 3 }],
    });
    expect(await run({ program: "gh", args: [], timeoutMs: 20_000, env })).toEqual({
      ok: false,
      line: `gh: exited 3: ${"x".repeat(200)}`,
    });
  });

  test("quoting the error line: its first Error: line, else stderr's last line; the default stays the first", async () => {
    const stderr =
      "WARNING: proceeding anyway\nhint: none\nError: failed to resolve CODEX_HOME\nmore\n";
    writeScript(fakes, "gh", { answers: [{ argv: ["**"], stderr, exit: 1 }] });
    const call = { program: "gh", args: [], timeoutMs: 20_000, env };
    expect(await run(call)).toEqual({
      ok: false,
      line: "gh: exited 1: WARNING: proceeding anyway",
    });
    expect(await run({ ...call, quote: "error-line" })).toEqual({
      ok: false,
      line: "gh: exited 1: Error: failed to resolve CODEX_HOME",
    });

    writeScript(fakes, "gh", {
      answers: [{ argv: ["**"], stderr: "WARNING: x\nerror: lower case\n", exit: 1 }],
    });
    expect(await run({ ...call, quote: "error-line" })).toEqual({
      ok: false,
      line: "gh: exited 1: error: lower case",
    });

    const long = "y".repeat(250);
    writeScript(fakes, "gh", {
      answers: [{ argv: ["**"], stderr: `WARNING: x\n${long}\n\n`, exit: 2 }],
    });
    expect(await run({ ...call, quote: "error-line" })).toEqual({
      ok: false,
      line: `gh: exited 2: ${"y".repeat(200)}`,
    });
  });

  test("a failure never quotes stdout", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["**"], stdout: "secret-token", exit: 1 }] });
    expect(await run({ program: "gh", args: [], timeoutMs: 20_000, env })).toEqual({
      ok: false,
      line: "gh: exited 1",
    });
  });

  test("stdout above 1 MB is unreadable output", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["**"], stdout: "y".repeat(1024 * 1024 + 1) }] });
    expect(await run({ program: "gh", args: [], timeoutMs: 20_000, env })).toEqual({
      ok: false,
      line: "gh: unreadable output (stdout above 1 MB)",
    });
  });

  test("stdin is given only when the call carries it", async () => {
    const path = { PATH: process.env.PATH ?? "" };
    expect(
      await run({ program: "cat", args: [], timeoutMs: 20_000, env: path, stdin: "fed" }),
    ).toEqual({
      ok: true,
      stdout: "fed",
    });
    expect(await run({ program: "cat", args: [], timeoutMs: 20_000, env: path })).toEqual({
      ok: true,
      stdout: "",
    });
  });

  test("runs in the given cwd", async () => {
    const dir = temp("exec-cwd-");
    const path = { PATH: process.env.PATH ?? "" };
    expect(await run({ program: "pwd", args: [], timeoutMs: 20_000, env: path, cwd: dir })).toEqual(
      {
        ok: true,
        stdout: `${dir}\n`,
      },
    );
  });

  test("inherit streams the program's output and still reports its exit", async () => {
    writeScript(fakes, "gh", { answers: [{ argv: ["ok"] }, { argv: ["bad"], exit: 101 }] });
    expect(
      await run({ program: "gh", args: ["ok"], timeoutMs: 20_000, env, inherit: true }),
    ).toEqual({
      ok: true,
      stdout: "",
    });
    expect(
      await run({ program: "gh", args: ["bad"], timeoutMs: 20_000, env, inherit: true }),
    ).toEqual({
      ok: false,
      line: "gh: exited 101",
    });
  });
});

describe("remote", () => {
  test("runs ssh -o BatchMode=yes <host> with every argument shell-quoted into one command", async () => {
    writeScript(fakes, "ssh", {
      answers: [{ argv: ["-o", "BatchMode=yes", "mac", "*"], stdout: "done" }],
    });
    const result = await remote("mac", ["git", "-C", "~/x y", "it's"], { timeoutMs: 20_000, env });
    expect(result).toEqual({ ok: true, stdout: "done\n" });
    expect(readLog(fakes, "ssh")).toEqual([
      ["-o", "BatchMode=yes", "mac", "'git' '-C' '~/x y' 'it'\\''s'"],
    ]);
  });

  test("with remoteCwd it runs `cd -- <dir> && exec <args>`, the directory quoted like every argument", async () => {
    writeScript(fakes, "ssh", {
      answers: [{ argv: ["-o", "BatchMode=yes", "mac", "*"], stdout: "done" }],
    });
    const result = await remote("mac", ["bun", "run", "release", "--t3-service"], {
      timeoutMs: 20_000,
      env,
      remoteCwd: "Projects/it's here",
    });
    expect(result).toEqual({ ok: true, stdout: "done\n" });
    expect(readLog(fakes, "ssh")).toEqual([
      [
        "-o",
        "BatchMode=yes",
        "mac",
        "cd -- 'Projects/it'\\''s here' && exec 'bun' 'run' 'release' '--t3-service'",
      ],
    ]);
  });

  test("a failure is headed by ssh", async () => {
    writeScript(fakes, "ssh", { fail: "ssh: connect to host mac port 22: Connection refused" });
    expect(await remote("mac", ["true"], { timeoutMs: 20_000, env })).toEqual({
      ok: false,
      line: "ssh: exited 1: ssh: connect to host mac port 22: Connection refused",
    });
  });

  test("refuses a host that could read as an option", async () => {
    await expect(remote("-oProxyCommand=x", ["true"], { timeoutMs: 20_000, env })).rejects.toThrow(
      "exec: bad ssh host",
    );
    expect(readLog(fakes, "ssh")).toEqual([]);
  });
});

describe("shellQuote", () => {
  test("quotes for a POSIX shell", () => {
    expect(shellQuote("plain")).toBe("'plain'");
    expect(shellQuote("")).toBe("''");
    expect(shellQuote("a'b")).toBe("'a'\\''b'");
  });
});
