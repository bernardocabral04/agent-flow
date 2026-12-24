// The only place a script runs a program (SCR-4, EXE-1, EXE-2, EXE-4; ADR 0040).
//
// `run` spawns the program with an argv array: no shell, stdin closed unless
// the call carries bytes, killed at its timeout. A failure is one line headed
// by the program, never quoting stdout (EXE-2):
//   <program>: not found on PATH
//   <program>: no answer within <n> s
//   <program>: exited <code>[: <stderr's first line, at most 200 characters>]
//     (with `quote: "error-line"`: stderr's first `Error:`/`error:` line, else
//     its last non-empty line, so a WARNING above the cause never hides it)
//   <program>: unreadable output (<what>)
// and, beyond EXE-2's four (SCR-4):
//   <program>: could not start (<reason>)
//   <program>: killed by <signal>
// `remote` runs a command on another machine through
// `ssh -o BatchMode=yes <host> <command>`,
// shell-quoting each argument into the one remote command string; with
// `remoteCwd`, `cd -- <quoted dir> && exec <command>`.

import { firstLine } from "./io.ts";

/** stdout above this is unreadable output. */
export const STDOUT_LIMIT_BYTES = 1024 * 1024;
/** A failure line quotes at most this much of stderr's first line. */
export const STDERR_LINE_LIMIT = 200;
/** After a kill at the timeout, how long to wait for the output to close. */
export const KILL_GRACE_MS = 1_000;

export interface Call {
  /** A bare name looked up on the call's PATH (or an absolute path). */
  program: string;
  args: readonly string[];
  timeoutMs: number;
  cwd?: string;
  /** Bytes fed to the program's stdin; without them stdin is closed. */
  stdin?: string | Uint8Array;
  /** Stream stdout and stderr to this process's own (the sweep's steps). */
  inherit?: boolean;
  /** The program's environment, PATH included: a script passes `io.env`. */
  env: Readonly<Record<string, string | undefined>>;
  /**
   * Which stderr line a failure quotes: its first (the default), or with
   * "error-line" its first `Error:`/`error:` line, else its last non-empty one.
   */
  quote?: "error-line";
}

export type Outcome = { ok: true; stdout: string } | { ok: false; line: string };

export async function run(call: Call): Promise<Outcome> {
  const env = definedOnly(call.env);
  const path = Bun.which(call.program, { PATH: env.PATH ?? "", cwd: call.cwd });
  if (path === null) return fail(call.program, "not found on PATH");

  let child: Bun.Subprocess<"ignore" | Uint8Array, "pipe" | "inherit", "pipe" | "inherit">;
  try {
    child = Bun.spawn([path, ...call.args], {
      cwd: call.cwd,
      env,
      stdin: call.stdin === undefined ? "ignore" : bytes(call.stdin),
      stdout: call.inherit ? "inherit" : "pipe",
      stderr: call.inherit ? "inherit" : "pipe",
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return fail(call.program, `could not start (${firstLine(message)})`);
  }

  let timedOut = false;
  const killed = Promise.withResolvers<void>();
  const timer = setTimeout(() => {
    timedOut = true;
    child.kill("SIGKILL");
    killed.resolve();
  }, call.timeoutMs);

  // A grandchild can keep the output open after the kill, so the wait for it
  // gives up KILL_GRACE_MS after the timeout.
  const finished = Promise.all([readAll(child.stdout), readAll(child.stderr), child.exited]);
  const settled = await Promise.race([
    finished,
    killed.promise.then(() => Bun.sleep(KILL_GRACE_MS)).then(() => "killed" as const),
  ]);
  clearTimeout(timer);

  if (timedOut || settled === "killed") {
    return fail(call.program, `no answer within ${call.timeoutMs / 1000} s`);
  }
  const [stdout, stderr] = settled;
  if (child.exitCode !== 0) {
    const what =
      child.exitCode === null
        ? `killed by ${child.signalCode ?? "a signal"}`
        : `exited ${child.exitCode}`;
    const reason = quoted(decodeLoose(stderr), call.quote).slice(0, STDERR_LINE_LIMIT);
    return fail(call.program, reason === "" ? what : `${what}: ${reason}`);
  }
  if (stdout.byteLength > STDOUT_LIMIT_BYTES) {
    return fail(call.program, "unreadable output (stdout above 1 MB)");
  }
  try {
    return { ok: true, stdout: new TextDecoder("utf-8", { fatal: true }).decode(stdout) };
  } catch {
    return fail(call.program, "unreadable output (stdout is not UTF-8)");
  }
}

/** An ssh host from an Instance's config: a plain name, never an option. */
const SSH_HOST = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;

/**
 * Runs `args` on `host` as `ssh -o BatchMode=yes <host> <each argument
 * shell-quoted>` (EXE-3, EXE-4): ssh never prompts. With `remoteCwd` the
 * command is `cd -- <dir> && exec <args>`, the directory quoted the same way
 * (`--`: a directory starting with `-` is never an option).
 */
export async function remote(
  host: string,
  args: readonly string[],
  call: Omit<Call, "program" | "args"> & { remoteCwd?: string },
): Promise<Outcome> {
  if (!SSH_HOST.test(host)) throw new Error(`exec: bad ssh host ${JSON.stringify(host)}`);
  const { remoteCwd, ...local } = call;
  const command = args.map(shellQuote).join(" ");
  return run({
    ...local,
    program: "ssh",
    args: [
      "-o",
      "BatchMode=yes",
      host,
      remoteCwd === undefined ? command : `cd -- ${shellQuote(remoteCwd)} && exec ${command}`,
    ],
  });
}

/** Quotes one argument for a POSIX shell. */
export function shellQuote(arg: string): string {
  return `'${arg.replaceAll("'", `'\\''`)}'`;
}

/** The stderr line a failure quotes (see `Call.quote`). */
function quoted(stderr: string, quote: Call["quote"]): string {
  if (quote !== "error-line") return firstLine(stderr);
  const lines = stderr.split("\n").filter((line) => line.trim() !== "");
  return (lines.find((line) => /^(?:Error|error):/.test(line)) ?? lines.at(-1) ?? "").trimEnd();
}

function fail(program: string, reason: string): Outcome {
  return { ok: false, line: `${program}: ${reason}` };
}

function definedOnly(env: Readonly<Record<string, string | undefined>>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(env)) if (value !== undefined) out[key] = value;
  return out;
}

function bytes(input: string | Uint8Array): Uint8Array {
  return typeof input === "string" ? new TextEncoder().encode(input) : input;
}

async function readAll(
  stream: ReadableStream<Uint8Array> | number | undefined,
): Promise<Uint8Array> {
  if (!(stream instanceof ReadableStream)) return new Uint8Array();
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

function decodeLoose(data: Uint8Array): string {
  return new TextDecoder().decode(data);
}
