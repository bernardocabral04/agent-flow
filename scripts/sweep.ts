// The FULL sweep: the one list of its steps, run in order, stopping at the
// first failure and naming it (RS-15, GEN-2). A new step is added here and
// nowhere else.
//
// Usage: bun scripts/sweep.ts [--strict]   (alias: bun run sweep)
//        A step whose input is missing skips; `--strict` makes that a
//        failure, and is how it runs on the box before every merge
//        (`heavy -q -- bun scripts/sweep.ts --strict`), inside
//        `bun run publish:page` before the page is published (REL-9), and in
//        GitHub's workflow, which is started by hand only.
// Reads which step inputs exist under the working directory and runs each
// step's program there, its output streamed. Writes nothing itself. Prints
// `run <step>` before a step, `skip <step>: <missing input>` for a step whose
// input does not exist yet, and `pass: <n> run, <m> skipped` at the end. A
// failing step exits 1 with `sweep: step <step>: <its failure line>`. A step
// whose output is a failure (`outputIsFailure`) is captured, not streamed: any
// stdout prints, then fails it with `sweep: step <step>: <reason>: <its first
// line>`. Under
// `--strict` a skip is a failure: exit 1 with
// `sweep: step <step>: skipped under --strict (no <input>)`.
// Serves SCR-1, SCR-2, SCR-4 (ADR 0038, 0039, 0040).

import { run } from "./lib/exec.ts";
import { exists, ROOTS } from "./lib/files.ts";
import { type Io, runMain } from "./lib/io.ts";

export interface Step {
  /** RS-15's step number; a step may run in several parts. */
  id: number;
  name: string;
  /** A repo-relative path the step needs; without it the step is skipped. */
  needs?: string;
  program: string;
  args: string[];
  /**
   * The step fails when it prints anything on stdout, with this reason: for
   * a program that reports a finding by listing it and still exits 0.
   */
  outputIsFailure?: string;
}

/** No step of the sweep runs longer than this. */
export const STEP_TIMEOUT_MS = 60 * 60_000;

const CARGO = "Cargo.toml";
const WEB = "web/package.json";

export const STEPS: readonly Step[] = [
  { id: 1, name: "fmt", needs: CARGO, program: "cargo", args: ["fmt", "--all", "--check"] },
  {
    id: 2,
    name: "clippy",
    needs: CARGO,
    program: "cargo",
    args: ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
  },
  {
    id: 3,
    name: "nextest",
    needs: CARGO,
    program: "cargo",
    args: ["nextest", "run", "--workspace", "-j", "2"],
  },
  {
    // RS-9's RssAnon ≤ 20 MB holds only in a release build: the budget tests
    // assert it there alone, so they run again under --release (ruling on 68).
    // So does the compiler's 50 ms for an effort of real weight (ticket 50).
    // So does what T3's shell of megabytes leaves behind (ticket 56).
    id: 3,
    name: "release budget",
    needs: CARGO,
    program: "cargo",
    args: [
      "nextest",
      "run",
      "--release",
      "-E",
      "test(/^budget::/) | test(/sixty_two_legacy/) | test(an_effort_of_real_weight_compiles_its_moments_in_linear_time) | test(a_shell_of_megabytes_leaves_no_memory_behind_at_rest_nor_after_a_reconnect)",
    ],
  },
  {
    id: 4,
    name: "generated drift",
    needs: "web/src/generated/",
    program: "git",
    args: ["diff", "--exit-code", "web/src/generated"],
  },
  {
    // `git diff` misses a generated file never committed, and a staged one.
    id: 4,
    name: "generated uncommitted",
    needs: "web/src/generated/",
    program: "git",
    args: ["status", "--porcelain", "--untracked-files=all", "--", "web/src/generated"],
    outputIsFailure: "not committed",
  },
  {
    id: 5,
    name: "tsc web",
    needs: WEB,
    program: "bun",
    args: ["x", "tsc", "--noEmit", "-p", "web"],
  },
  {
    // The service worker has its own tsconfig (the WebWorker lib clashes with the page's DOM).
    id: 5,
    name: "tsc web worker",
    needs: WEB,
    program: "bun",
    args: ["x", "tsc", "--noEmit", "-p", "web/src/sw"],
  },
  { id: 5, name: "tsc scripts", program: "bun", args: ["x", "tsc", "--noEmit", "-p", "."] },
  { id: 5, name: "biome web", needs: WEB, program: "bun", args: ["x", "biome", "check", "web"] },
  {
    id: 5,
    name: "biome scripts",
    program: "bun",
    args: ["x", "biome", "check", "scripts", "test"],
  },
  { id: 6, name: "script tests", program: "bun", args: ["test", "./scripts/", "./test/fakes/"] },
  {
    id: 6,
    name: "vendor verify",
    needs: "vendor/mattpocock-skills.lock.json",
    program: "bun",
    args: ["scripts/vendor-update.ts", "--verify"],
  },
  ...ROOTS.map(
    (root): Step => ({
      id: 7,
      name: `conformance ${root}`,
      program: "bun",
      args: ["scripts/conformance.ts", root],
    }),
  ),
  { id: 7, name: "ledger-count", program: "bun", args: ["scripts/ledger-count.ts"] },
  {
    id: 8,
    name: "seam2",
    needs: "test/seam2/",
    program: "bun",
    args: ["x", "playwright", "test", "-c", "test/seam2/playwright.config.ts", "--workers=2"],
  },
];

/** Runs `steps` in order under `io.cwd`, stopping at the first failure. */
export async function sweep(
  io: Io,
  steps: readonly Step[],
  options: { strict?: boolean } = {},
): Promise<number> {
  let ran = 0;
  let skipped = 0;
  for (const step of steps) {
    const label = `${step.id} ${step.name}`;
    if (step.needs !== undefined && !exists(io.cwd, step.needs)) {
      if (options.strict) {
        io.err(`sweep: step ${label}: skipped under --strict (no ${step.needs})`);
        return 1;
      }
      io.out(`skip ${label}: ${step.needs}`);
      skipped++;
      continue;
    }
    io.out(`run ${label}`);
    const outcome = await run({
      program: step.program,
      args: step.args,
      timeoutMs: STEP_TIMEOUT_MS,
      cwd: io.cwd,
      env: io.env,
      inherit: step.outputIsFailure === undefined,
    });
    if (!outcome.ok) {
      io.err(`sweep: step ${label}: ${outcome.line}`);
      return 1;
    }
    if (step.outputIsFailure !== undefined && outcome.stdout.trim() !== "") {
      const lines = outcome.stdout.split("\n").filter((line) => line.trim() !== "");
      for (const line of lines) io.out(line);
      io.err(`sweep: step ${label}: ${step.outputIsFailure}: ${lines[0]}`);
      return 1;
    }
    ran++;
  }
  io.out(`pass: ${ran} run, ${skipped} skipped`);
  return 0;
}

export async function main(argv: string[], io: Io): Promise<number> {
  const strict = argv.length === 1 && argv[0] === "--strict";
  if (argv.length > 0 && !strict) {
    io.err("sweep: usage: bun scripts/sweep.ts [--strict]");
    return 2;
  }
  return sweep(io, STEPS, { strict });
}

if (import.meta.main) await runMain("sweep", main);
