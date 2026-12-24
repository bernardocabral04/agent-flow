// Tests for scripts/sweep.ts (RS-15, GEN-2, SCR-5): fake steps prove the order
// and the stop at the first failure; the real step list runs against EXE-6's
// fake cargo, git and bun on PATH, so nothing real runs.
import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { FAKES_ENV, readLog, writeFake, writeScript } from "../test/fakes/fake.ts";
import { testIo } from "./lib/io.ts";
import { main, STEPS, type Step, sweep } from "./sweep.ts";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

let home: string;
let bin: string;
let fakes: string;
let repo: string;

beforeEach(() => {
  home = temp("sweep-test-");
  bin = join(home, "bin");
  fakes = join(home, "fakes");
  repo = join(home, "repo");
  mkdirSync(repo);
  for (const name of ["step", "cargo", "git", "bun"]) {
    writeFake(bin, name);
    writeScript(fakes, name, { answers: [{ argv: ["**"] }] });
  }
});

function io() {
  return testIo({ cwd: repo, env: { PATH: bin, [FAKES_ENV]: fakes } });
}

function touch(path: string) {
  const full = join(repo, path);
  if (path.endsWith("/")) {
    mkdirSync(full, { recursive: true });
  } else {
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, "");
  }
}

/** Every input a step needs (RS-15's skip rule). */
const EVERY_INPUT = [
  "Cargo.toml",
  "web/src/generated/",
  "web/package.json",
  "vendor/mattpocock-skills.lock.json",
  "test/seam2/",
];

const fakeSteps: Step[] = [
  { id: 1, name: "one", program: "step", args: ["1"] },
  { id: 2, name: "two", program: "step", args: ["2"] },
  { id: 3, name: "three", program: "step", args: ["3"] },
];

describe("STEPS", () => {
  test("is RS-15's eight steps, in order", () => {
    expect(
      STEPS.map((s) => [`${s.id} ${s.name}`, s.needs ?? null, [s.program, ...s.args].join(" ")]),
    ).toEqual([
      ["1 fmt", "Cargo.toml", "cargo fmt --all --check"],
      ["2 clippy", "Cargo.toml", "cargo clippy --workspace --all-targets -- -D warnings"],
      ["3 nextest", "Cargo.toml", "cargo nextest run --workspace -j 2"],
      [
        "3 release budget",
        "Cargo.toml",
        "cargo nextest run --release -E test(/^budget::/) | test(/sixty_two_legacy/) | test(an_effort_of_real_weight_compiles_its_moments_in_linear_time) | test(a_shell_of_megabytes_leaves_no_memory_behind_at_rest_nor_after_a_reconnect)",
      ],
      ["4 generated drift", "web/src/generated/", "git diff --exit-code web/src/generated"],
      [
        "4 generated uncommitted",
        "web/src/generated/",
        "git status --porcelain --untracked-files=all -- web/src/generated",
      ],
      ["5 tsc web", "web/package.json", "bun x tsc --noEmit -p web"],
      ["5 tsc web worker", "web/package.json", "bun x tsc --noEmit -p web/src/sw"],
      ["5 tsc scripts", null, "bun x tsc --noEmit -p ."],
      ["5 biome web", "web/package.json", "bun x biome check web"],
      ["5 biome scripts", null, "bun x biome check scripts test"],
      ["6 script tests", null, "bun test ./scripts/ ./test/fakes/"],
      [
        "6 vendor verify",
        "vendor/mattpocock-skills.lock.json",
        "bun scripts/vendor-update.ts --verify",
      ],
      ["7 conformance crates", null, "bun scripts/conformance.ts crates"],
      ["7 conformance web/src", null, "bun scripts/conformance.ts web/src"],
      ["7 conformance harness", null, "bun scripts/conformance.ts harness"],
      ["7 conformance scripts", null, "bun scripts/conformance.ts scripts"],
      ["7 ledger-count", null, "bun scripts/ledger-count.ts"],
      [
        "8 seam2",
        "test/seam2/",
        "bun x playwright test -c test/seam2/playwright.config.ts --workers=2",
      ],
    ]);
  });
});

describe("sweep", () => {
  test("runs every step in order and passes", async () => {
    const out = io();
    expect(await sweep(out, fakeSteps)).toBe(0);
    expect(readLog(fakes, "step")).toEqual([["1"], ["2"], ["3"]]);
    expect(out.stdout).toEqual(["run 1 one", "run 2 two", "run 3 three", "pass: 3 run, 0 skipped"]);
    expect(out.stderr).toEqual([]);
  });

  test("stops at the first failure and names it", async () => {
    writeScript(fakes, "step", { answers: [{ argv: ["2"], exit: 101 }, { argv: ["**"] }] });
    const out = io();
    expect(await sweep(out, fakeSteps)).toBe(1);
    expect(readLog(fakes, "step")).toEqual([["1"], ["2"]]);
    expect(out.stdout).toEqual(["run 1 one", "run 2 two"]);
    expect(out.stderr).toEqual(["sweep: step 2 two: step: exited 101"]);
  });

  test("a step whose input is missing prints skip and the sweep goes on", async () => {
    const out = io();
    const steps: Step[] = [
      { id: 1, name: "one", program: "step", args: ["1"], needs: "Cargo.toml" },
      { id: 2, name: "two", program: "step", args: ["2"] },
    ];
    expect(await sweep(out, steps)).toBe(0);
    expect(readLog(fakes, "step")).toEqual([["2"]]);
    expect(out.stdout).toEqual(["skip 1 one: Cargo.toml", "run 2 two", "pass: 1 run, 1 skipped"]);
  });

  test("a step whose output is a failure passes when it prints nothing", async () => {
    const out = io();
    const steps: Step[] = [
      { id: 1, name: "one", program: "step", args: ["1"], outputIsFailure: "not committed" },
      { id: 2, name: "two", program: "step", args: ["2"] },
    ];
    expect(await sweep(out, steps)).toBe(0);
    expect(out.stdout).toEqual(["run 1 one", "run 2 two", "pass: 2 run, 0 skipped"]);
  });

  test("a step whose output is a failure fails on any stdout, naming its first line", async () => {
    writeScript(fakes, "step", {
      answers: [{ argv: ["1"], stdout: "?? a.ts\n M b.ts" }, { argv: ["**"] }],
    });
    const out = io();
    const steps: Step[] = [
      { id: 1, name: "one", program: "step", args: ["1"], outputIsFailure: "not committed" },
      { id: 2, name: "two", program: "step", args: ["2"] },
    ];
    expect(await sweep(out, steps)).toBe(1);
    expect(readLog(fakes, "step")).toEqual([["1"]]);
    expect(out.stdout).toEqual(["run 1 one", "?? a.ts", " M b.ts"]);
    expect(out.stderr).toEqual(["sweep: step 1 one: not committed: ?? a.ts"]);
  });

  test("a step whose output is a failure still fails on its exit code", async () => {
    writeScript(fakes, "step", { answers: [{ argv: ["**"], exit: 128 }] });
    const out = io();
    const steps: Step[] = [
      { id: 1, name: "one", program: "step", args: ["1"], outputIsFailure: "not committed" },
    ];
    expect(await sweep(out, steps)).toBe(1);
    expect(out.stderr).toEqual(["sweep: step 1 one: step: exited 128"]);
  });

  test("a program missing from PATH fails its step", async () => {
    const out = io();
    expect(await sweep(out, [{ id: 1, name: "one", program: "nothere", args: [] }])).toBe(1);
    expect(out.stderr).toEqual(["sweep: step 1 one: nothere: not found on PATH"]);
  });
});

describe("main", () => {
  test("with no input present, skips every step that needs one and runs the rest", async () => {
    const out = io();
    expect(await main([], out)).toBe(0);
    expect(out.stdout.filter((l) => l.startsWith("skip "))).toEqual([
      "skip 1 fmt: Cargo.toml",
      "skip 2 clippy: Cargo.toml",
      "skip 3 nextest: Cargo.toml",
      "skip 3 release budget: Cargo.toml",
      "skip 4 generated drift: web/src/generated/",
      "skip 4 generated uncommitted: web/src/generated/",
      "skip 5 tsc web: web/package.json",
      "skip 5 tsc web worker: web/package.json",
      "skip 5 biome web: web/package.json",
      "skip 6 vendor verify: vendor/mattpocock-skills.lock.json",
      "skip 8 seam2: test/seam2/",
    ]);
    expect(readLog(fakes, "cargo")).toEqual([]);
    expect(readLog(fakes, "git")).toEqual([]);
    expect(readLog(fakes, "bun")).toEqual([
      ["x", "tsc", "--noEmit", "-p", "."],
      ["x", "biome", "check", "scripts", "test"],
      ["test", "./scripts/", "./test/fakes/"],
      ["scripts/conformance.ts", "crates"],
      ["scripts/conformance.ts", "web/src"],
      ["scripts/conformance.ts", "harness"],
      ["scripts/conformance.ts", "scripts"],
      ["scripts/ledger-count.ts"],
    ]);
  });

  test("with every input present, runs every step and skips none", async () => {
    for (const input of EVERY_INPUT) touch(input);
    const out = io();
    expect(await main([], out)).toBe(0);
    expect(out.stdout.filter((l) => l.startsWith("skip "))).toEqual([]);
    expect(out.stdout.at(-1)).toBe("pass: 19 run, 0 skipped");
    expect(readLog(fakes, "cargo")).toEqual([
      ["fmt", "--all", "--check"],
      ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
      ["nextest", "run", "--workspace", "-j", "2"],
      [
        "nextest",
        "run",
        "--release",
        "-E",
        "test(/^budget::/) | test(/sixty_two_legacy/) | test(an_effort_of_real_weight_compiles_its_moments_in_linear_time) | test(a_shell_of_megabytes_leaves_no_memory_behind_at_rest_nor_after_a_reconnect)",
      ],
    ]);
    expect(readLog(fakes, "git")).toEqual([
      ["diff", "--exit-code", "web/src/generated"],
      ["status", "--porcelain", "--untracked-files=all", "--", "web/src/generated"],
    ]);
    expect(readLog(fakes, "bun")).toEqual([
      ["x", "tsc", "--noEmit", "-p", "web"],
      ["x", "tsc", "--noEmit", "-p", "web/src/sw"],
      ["x", "tsc", "--noEmit", "-p", "."],
      ["x", "biome", "check", "web"],
      ["x", "biome", "check", "scripts", "test"],
      ["test", "./scripts/", "./test/fakes/"],
      ["scripts/vendor-update.ts", "--verify"],
      ["scripts/conformance.ts", "crates"],
      ["scripts/conformance.ts", "web/src"],
      ["scripts/conformance.ts", "harness"],
      ["scripts/conformance.ts", "scripts"],
      ["scripts/ledger-count.ts"],
      ["x", "playwright", "test", "-c", "test/seam2/playwright.config.ts", "--workers=2"],
    ]);
  });

  test("--strict with every input present runs every step and passes", async () => {
    for (const input of EVERY_INPUT) touch(input);
    const out = io();
    expect(await main(["--strict"], out)).toBe(0);
    expect(out.stdout.at(-1)).toBe("pass: 19 run, 0 skipped");
  });

  test("--strict fails on the first skip, naming the step, and runs nothing after it", async () => {
    for (const input of EVERY_INPUT.filter((i) => i !== "web/package.json")) touch(input);
    const out = io();
    expect(await main(["--strict"], out)).toBe(1);
    expect(out.stderr).toEqual([
      "sweep: step 5 tsc web: skipped under --strict (no web/package.json)",
    ]);
    expect(out.stdout.filter((l) => l.startsWith("skip "))).toEqual([]);
    expect(readLog(fakes, "cargo")).toHaveLength(4);
    expect(readLog(fakes, "git")).toHaveLength(2);
    expect(readLog(fakes, "bun")).toEqual([]);
  });

  test("an untracked file under web/src/generated fails step 4 and runs nothing after it", async () => {
    for (const input of EVERY_INPUT) touch(input);
    writeScript(fakes, "git", {
      answers: [
        { argv: ["status", "**"], stdout: "?? web/src/generated/NewType.ts" },
        { argv: ["**"] },
      ],
    });
    const out = io();
    expect(await main(["--strict"], out)).toBe(1);
    expect(out.stderr).toEqual([
      "sweep: step 4 generated uncommitted: not committed: ?? web/src/generated/NewType.ts",
    ]);
    expect(readLog(fakes, "bun")).toEqual([]);
  });

  test("an unknown argument is a usage error", async () => {
    for (const argv of [["--fast"], ["--strict", "--strict"], ["strict"]]) {
      const out = io();
      expect(await main(argv, out)).toBe(2);
      expect(out.stderr).toEqual(["sweep: usage: bun scripts/sweep.ts [--strict]"]);
    }
    expect(readLog(fakes, "bun")).toEqual([]);
  });
});
