// The one program fake (EXE-6; ADR 0040). Ported from matt-board's
// `test/fixture/bin/gh` (its stub `gh`), generalised to any program name.
//
// Usage: bun test/fakes/fake.ts <name> [args...]
// It is reached through a two-line `#!/bin/sh` wrapper named <name> on a test
// PATH, `exec <absolute bun> <absolute test/fakes/fake.ts> <name> "$@"`
// (`writeFake` writes one; Seam 1's fixture writes its own).
//
// Reads  $AGENT_FLOW_TEST_FAKES/<name>.json, the script for that name:
//   { "fail"?: "<stderr line>",        every call fails with it, exit 1
//     "hang"?: true | <ms>,            every call hangs (10 min, or <ms>)
//     "answers"?: [ { "argv": [...],   matched in order; "*" is any one
//                                      argument, a last "**" any rest
//                     "stdout"?: "...", "stderr"?: "...", "exit"?: <code>,
//                     "fail"?: "<stderr line>", "hang"?: true | <ms> } ] }
// Writes $AGENT_FLOW_TEST_FAKES/<name>.log: each call's argv, one JSON line,
//   appended before it answers.
// An argv no answer matches fails with `fake: <name>: no answer for <argv>`.
// stdout and stderr are written line by line, each line ending in a newline.

import {
  appendFileSync,
  chmodSync,
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { shellQuote } from "../../scripts/lib/exec.ts";
import { type Io, runMain } from "../../scripts/lib/io.ts";

export const FAKES_ENV = "AGENT_FLOW_TEST_FAKES";
/** How long `"hang": true` hangs: far past any timeout a caller sets. */
export const DEFAULT_HANG_MS = 10 * 60_000;

export interface Answer {
  argv: string[];
  stdout?: string;
  stderr?: string;
  exit?: number;
  fail?: string;
  hang?: boolean | number;
}

export interface Script {
  fail?: string;
  hang?: boolean | number;
  answers?: Answer[];
}

const NAME = /^[A-Za-z0-9._-]+$/;

export async function main(argv: string[], io: Io): Promise<number> {
  const [name, ...args] = argv;
  if (name === undefined || !NAME.test(name)) {
    io.err("fake: usage: bun test/fakes/fake.ts <name> [args...]");
    return 2;
  }
  const dir = io.env[FAKES_ENV];
  if (!dir) {
    io.err(`fake: ${FAKES_ENV} is not set`);
    return 1;
  }
  mkdirSync(dir, { recursive: true });
  appendFileSync(join(dir, `${name}.log`), `${JSON.stringify(args)}\n`);

  const scriptPath = join(dir, `${name}.json`);
  if (!existsSync(scriptPath)) {
    io.err(`fake: ${name}: no script at ${scriptPath}`);
    return 1;
  }
  const script = JSON.parse(readFileSync(scriptPath, "utf8")) as Script;
  if (script.hang) await hang(script.hang);
  if (script.fail !== undefined) {
    io.err(script.fail);
    return 1;
  }

  const answer = (script.answers ?? []).find((a) => matches(a.argv, args));
  if (!answer) {
    io.err(`fake: ${name}: no answer for ${JSON.stringify(args)}`);
    return 1;
  }
  if (answer.hang) await hang(answer.hang);
  if (answer.fail !== undefined) {
    io.err(answer.fail);
    return 1;
  }
  for (const line of lines(answer.stdout)) io.out(line);
  for (const line of lines(answer.stderr)) io.err(line);
  return answer.exit ?? 0;
}

function matches(pattern: string[], args: string[]): boolean {
  for (let i = 0; i < pattern.length; i++) {
    const want = pattern[i];
    if (want === "**" && i === pattern.length - 1) return true;
    if (i >= args.length) return false;
    if (want !== "*" && want !== args[i]) return false;
  }
  return pattern.length === args.length;
}

function lines(text: string | undefined): string[] {
  if (!text) return [];
  const all = text.split("\n");
  if (all[all.length - 1] === "") all.pop();
  return all;
}

async function hang(how: boolean | number): Promise<void> {
  await Bun.sleep(typeof how === "number" ? how : DEFAULT_HANG_MS);
}

// --- Helpers for tests that put the fake on a PATH ------------------------

/** Writes EXE-6's sh wrapper `<bin>/<name>` around this fake; returns its path. */
export function writeFake(bin: string, name: string): string {
  if (!NAME.test(name)) throw new Error(`fake: bad program name ${JSON.stringify(name)}`);
  mkdirSync(bin, { recursive: true });
  const path = join(bin, name);
  writeFileSync(
    path,
    `#!/bin/sh\nexec ${shellQuote(process.execPath)} ${shellQuote(import.meta.path)} ${name} "$@"\n`,
  );
  chmodSync(path, 0o755);
  return path;
}

/** Writes the script the fake named `name` answers from. */
export function writeScript(fakes: string, name: string, script: Script): void {
  mkdirSync(fakes, { recursive: true });
  writeFileSync(join(fakes, `${name}.json`), JSON.stringify(script));
}

/** Every argv the fake named `name` was called with, in order. */
export function readLog(fakes: string, name: string): string[][] {
  const path = join(fakes, `${name}.log`);
  if (!existsSync(path)) return [];
  return readFileSync(path, "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => JSON.parse(line) as string[]);
}

if (import.meta.main) await runMain("fake", main);
