// Tests for scripts/t3-wire.ts (RCH-2, RCH-3; SCR-5): main in-process with
// testIo over a temp repo. git serves a sample T3 checkout
// (scripts/fixtures/t3-wire/) and cargo-typify answers, both EXE-6's fake on
// a temp PATH: nothing real runs and nothing reaches the network.
import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Answer, FAKES_ENV, readLog, writeFake, writeScript } from "../test/fakes/fake.ts";
import { testIo } from "./lib/io.ts";
import { ALLOW_REASON, GENERATED_PATH, main, schemaPath } from "./t3-wire.ts";

const REPO = join(import.meta.dir, "..");
const SAMPLE = join(import.meta.dir, "fixtures/t3-wire");
const CHECKOUT = "/t3/checkout";
const TAG = "v9.9.9";
const COMMIT = "0123456789abcdef0123456789abcdef01234567";
const MODULES = ["assets.ts", "auth.ts", "environment.ts", "orchestrationV2.ts", "project.ts"];
const TYPIFY_OUTPUT = "#![allow(clippy::clone_on_copy)]\n\npub struct A {}\npub enum B {}\n";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

let repo: string;
let fakes: string;
let env: Record<string, string>;

beforeEach(() => {
  const home = temp("t3-wire-test-");
  const bin = join(home, "bin");
  fakes = join(home, "fakes");
  repo = join(home, "repo");
  mkdirSync(repo);
  // The sample modules import `effect`, found through the repo's node_modules.
  symlinkSync(join(REPO, "node_modules"), join(repo, "node_modules"));
  for (const name of ["git", "cargo-typify", "rustfmt"]) writeFake(bin, name);
  env = { PATH: bin, [FAKES_ENV]: fakes, TMPDIR: home };
  writeScript(fakes, "git", { answers: gitAnswers() });
  writeScript(fakes, "cargo-typify", { answers: typifyAnswers() });
});

function sample(path: string): string {
  return readFileSync(join(SAMPLE, path), "utf8");
}

function gitAnswers(over: { workspace?: string; modules?: string[] } = {}): Answer[] {
  const modules = over.modules ?? MODULES;
  const listed = [...modules, "orchestrationV2.test.ts"].map(
    (module) => `packages/contracts/src/${module}`,
  );
  return [
    { argv: ["-C", CHECKOUT, "rev-parse", "--verify", `${TAG}^{commit}`], stdout: `${COMMIT}\n` },
    {
      argv: ["-C", CHECKOUT, "show", `${TAG}:pnpm-workspace.yaml`],
      stdout: over.workspace ?? sample("pnpm-workspace.yaml"),
    },
    {
      argv: ["-C", CHECKOUT, "ls-tree", "-r", "--name-only", TAG, "--", "packages/contracts/src"],
      stdout: `${listed.join("\n")}\n`,
    },
    ...modules.map((module) => ({
      argv: ["-C", CHECKOUT, "show", `${TAG}:packages/contracts/src/${module}`],
      stdout: sample(`contracts/${module}`),
    })),
  ];
}

function typifyAnswers(version = "cargo-typify 0.11.0", rust = TYPIFY_OUTPUT): Answer[] {
  return [
    { argv: ["typify", "--version"], stdout: `${version}\n` },
    { argv: ["typify", "--no-builder", "*", "--output", "-"], stdout: rust },
  ];
}

/** A committed pair from an earlier run, which a failed run must leave as it is. */
function earlierPair(): void {
  mkdirSync(join(repo, "crates/t3/src/wire"), { recursive: true });
  mkdirSync(join(repo, "crates/t3/schema"), { recursive: true });
  writeFileSync(join(repo, GENERATED_PATH), "earlier rust\n");
  writeFileSync(join(repo, schemaPath("9.9.9")), "earlier json\n");
}

function pairUntouched(): void {
  expect(readFileSync(join(repo, GENERATED_PATH), "utf8")).toBe("earlier rust\n");
  expect(readFileSync(join(repo, schemaPath("9.9.9")), "utf8")).toBe("earlier json\n");
}

async function wire(args = [CHECKOUT, TAG], extra: Record<string, string> = {}) {
  const io = testIo({ cwd: repo, env: { ...env, ...extra } });
  const code = await main(args, io);
  return { code, io };
}

type Schema = Record<string, unknown>;
function written(): { defs: Record<string, Schema>; doc: Schema } {
  const doc = JSON.parse(readFileSync(join(repo, schemaPath("9.9.9")), "utf8")) as Schema;
  return { doc, defs: doc.$defs as Record<string, Schema> };
}

function everyNode(node: unknown, see: (node: Schema) => void): void {
  if (Array.isArray(node)) for (const item of node) everyNode(item, see);
  else if (typeof node === "object" && node !== null) {
    see(node as Schema);
    for (const value of Object.values(node)) everyNode(value, see);
  }
}

describe("t3-wire", () => {
  test("writes the JSON Schema and the Rust typify makes of it", async () => {
    const { code, io } = await wire();
    expect(io.stderr).toEqual([]);
    expect(code).toBe(0);
    const { doc, defs } = written();
    expect(io.stdout).toEqual([
      `wrote crates/t3/schema/t3-9.9.9.json (${Object.keys(defs).length} definitions) and crates/t3/src/wire/generated.rs (2 types)`,
    ]);
    expect(doc.$comment).toBe(
      `Generated by scripts/t3-wire.ts from T3 ${TAG} (${COMMIT}), packages/contracts. Do not edit: rerun the script (RCH-2).`,
    );
    expect(readFileSync(join(repo, GENERATED_PATH), "utf8")).toBe(
      `// @generated by scripts/t3-wire.ts from T3 ${TAG} (${COMMIT}),\n` +
        "// packages/contracts, with cargo-typify 0.11.0. Do not edit: rerun\n" +
        "// `bun scripts/t3-wire.ts <t3 checkout> <tag>` (RCH-2).\n" +
        `#![allow(clippy::large_enum_variant, reason = "${ALLOW_REASON}")]\n` +
        `#![allow(clippy::clone_on_copy, reason = "${ALLOW_REASON}")]\n` +
        "\npub struct A {}\npub enum B {}\n",
    );
    const typify = readLog(fakes, "cargo-typify");
    expect(typify[0]).toEqual(["typify", "--version"]);
    // typify reads a scratch copy of the schema and prints its Rust.
    expect(typify[1]).toEqual(["typify", "--no-builder", expect.any(String), "--output", "-"]);
    expect(typify[1]?.[2]).toStartWith(join(env.TMPDIR as string, "t3-wire-"));
    expect(typify[1]?.[2]).toEndWith("/t3-9.9.9.json");
    // The checkout is read only at the tag, and never a test file.
    for (const argv of readLog(fakes, "git")) expect(argv.slice(0, 2)).toEqual(["-C", CHECKOUT]);
    expect(readLog(fakes, "git").some((argv) => argv.join(" ").includes(".test.ts"))).toBe(false);
  });

  test("lists the RPCs the reach calls, each schema a definition named after its T3 export", async () => {
    expect((await wire()).code).toBe(0);
    const { doc, defs } = written();
    const rpcs = doc["x-t3-rpcs"] as Record<string, Schema>;
    expect(Object.keys(rpcs)).toEqual([
      "orchestration.subscribeShell",
      "orchestration.subscribeThread",
      "orchestration.launchThread",
      "orchestration.dispatchCommand",
      "orchestration.getThreadProjection",
      "projects.mutate",
      "assets.createUrl",
    ]);
    expect(rpcs["orchestration.launchThread"]).toEqual({
      stream: false,
      payload: { $ref: "#/$defs/OrchestrationV2ThreadLaunchInput" },
      success: { $ref: "#/$defs/OrchestrationV2ThreadLaunchResult" },
      errors: [
        { $ref: "#/$defs/OrchestrationV2ThreadLaunchErrorEncoded" },
        { $ref: "#/$defs/EnvironmentAuthorizationErrorEncoded" },
      ],
    });
    // Every reference resolves.
    everyNode(doc, (node) => {
      if (typeof node.$ref === "string") {
        expect(defs[node.$ref.replace("#/$defs/", "")]).toBeDefined();
      }
    });
    // A shared export keeps its name, wherever it is used.
    expect(defs.OrchestrationV2ThreadShell).toBeDefined();
    expect(defs.OrchestrationV2ShellThreadStatus).toEqual({
      type: "string",
      enum: ["idle", "running", "failed"],
    });
  });

  test("a Project's icon URL: assets.createUrl, its input, result and errors", async () => {
    expect((await wire()).code).toBe(0);
    const { doc, defs } = written();
    const rpcs = doc["x-t3-rpcs"] as Record<string, Schema>;
    expect(rpcs["assets.createUrl"]).toEqual({
      stream: false,
      payload: { $ref: "#/$defs/AssetCreateUrlInput" },
      success: { $ref: "#/$defs/AssetCreateUrlResult" },
      errors: [
        { $ref: "#/$defs/AssetAccessError" },
        { $ref: "#/$defs/EnvironmentAuthorizationErrorEncoded" },
      ],
    });
    const resource = defs.AssetResource as Schema;
    const tags = (resource.oneOf as Schema[]).map(
      (member) => ((member.properties as Record<string, Schema>)._tag as Schema).enum,
    );
    expect(tags).toEqual([["workspace-file"], ["project-favicon"]]);
    // Its 4096-character cap is a check the post-pass drops.
    const result = (defs.AssetCreateUrlResult as Schema).properties as Record<string, Schema>;
    expect(result.relativeUrl).toEqual({ type: "string" });
  });

  test("the Machine kind is a leaf: its enum alone, with no RPC of its own", async () => {
    expect((await wire()).code).toBe(0);
    const { doc, defs } = written();
    expect(doc["x-t3-leaves"]).toEqual({
      EnvironmentMachineKind: { $ref: "#/$defs/EnvironmentMachineKind" },
    });
    expect(defs.EnvironmentMachineKind).toEqual({
      type: "string",
      enum: ["server", "cloud", "linux", "desktop", "laptop", "mac-mini", "mac-studio"],
    });
    // The config stream it comes on is read raw: neither the RPC nor its
    // schemas are generated.
    expect(Object.keys(doc["x-t3-rpcs"] as Schema)).not.toContain("subscribeServerConfig");
    expect(defs.ExecutionEnvironmentPlatform).toBeUndefined();
  });

  test("the compacted shell options stay off: the streams are the plain wire", async () => {
    expect((await wire()).code).toBe(0);
    const { doc, defs } = written();
    const rpcs = doc["x-t3-rpcs"] as Record<string, Schema>;
    expect(rpcs["orchestration.subscribeShell"]?.success).toEqual({
      $ref: "#/$defs/OrchestrationV2ShellStreamItemBase",
    });
    // The thread stream is the union under its codec, not a JSON string.
    const thread = defs.OrchestrationV2ThreadStreamItem as Schema;
    expect(thread.type).toBeUndefined();
    const kinds = (thread.oneOf as Schema[]).map(
      (member) => ((member.properties as Record<string, Schema>).kind as Schema).enum,
    );
    expect(kinds).toEqual([["synchronized"], ["snapshot"]]);
  });

  test("the post-pass: no anyOf, no open-object marker, no checks; null hoisted out of a union", async () => {
    expect((await wire()).code).toBe(0);
    const { defs } = written();
    everyNode(defs, (node) => {
      expect(node.anyOf).toBeUndefined();
      expect(node.additionalProperties).not.toBe(true);
      for (const key of ["minLength", "maxLength", "pattern", "format"]) {
        expect(node[key]).toBeUndefined();
      }
    });
    const shell = (defs.OrchestrationV2ThreadShell as Schema).properties as Record<string, Schema>;
    expect(shell.lastErrorCode).toEqual({ oneOf: [{ type: "string" }, { type: "null" }] });
    const startedBy = shell.startedBy?.oneOf as Schema[];
    expect(startedBy[1]).toEqual({ type: "null" });
    expect(startedBy[0]?.title).toBe("OrchestrationV2ThreadShellStartedBy");
    expect(startedBy[0]?.oneOf).toHaveLength(2);
  });

  test("an object used twice and exported by no module is one definition named by its first use", async () => {
    expect((await wire()).code).toBe(0);
    const { defs } = written();
    expect(defs.OrchestrationV2ThreadProjectionCursor).toEqual({
      type: "object",
      properties: { sequence: { type: "integer" }, at: { type: "string" } },
      required: ["sequence", "at"],
    });
    const shell = (defs.OrchestrationV2ThreadShell as Schema).properties as Record<string, Schema>;
    expect(shell.cursor).toEqual({ $ref: "#/$defs/OrchestrationV2ThreadProjectionCursor" });
    expect(Object.keys(defs).some((name) => name.includes("Anonymous"))).toBe(false);
  });

  test("an inline type is titled, never with a definition's name", async () => {
    expect((await wire()).code).toBe(0);
    const { defs } = written();
    const shell = (defs.OrchestrationV2ThreadShell as Schema).properties as Record<string, Schema>;
    // typify would name it OrchestrationV2ThreadShellNativeMetadata, an export's name.
    expect(defs.OrchestrationV2ThreadShellNativeMetadata).toBeDefined();
    expect(shell.nativeMetadata?.title).toBe("OrchestrationV2ThreadShellNativeMetadata2");
    expect(shell.status).toEqual({ $ref: "#/$defs/OrchestrationV2ShellThreadStatus" });
  });

  test("two runs write the same bytes", async () => {
    expect((await wire()).code).toBe(0);
    const first = readFileSync(join(repo, schemaPath("9.9.9")), "utf8");
    expect((await wire()).code).toBe(0);
    expect(readFileSync(join(repo, schemaPath("9.9.9")), "utf8")).toBe(first);
  });

  test("a wrong argument count or a tag that is not vX.Y.Z is a usage error", async () => {
    const none = await wire([]);
    expect(none.code).toBe(2);
    expect(none.io.stderr).toEqual(["t3-wire: usage: bun scripts/t3-wire.ts <t3 checkout> <tag>"]);
    const bad = await wire([CHECKOUT, "main"]);
    expect(bad.code).toBe(2);
    expect(bad.io.stderr).toEqual(["t3-wire: main is not a release tag (vX.Y.Z)"]);
    expect(readLog(fakes, "git")).toEqual([]);
  });

  test("a tag git cannot resolve fails with git's line", async () => {
    writeScript(fakes, "git", { fail: `fatal: Needed a single revision` });
    const { code, io } = await wire();
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-wire: git: exited 1: fatal: Needed a single revision"]);
    expect(io.stdout).toEqual([]);
  });

  test("refuses when this repo's effect is not the one the tag pins", async () => {
    writeScript(fakes, "git", {
      answers: gitAnswers({ workspace: "catalog:\n  effect: 4.3.1\n" }),
    });
    const { code, io } = await wire();
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-wire: v9.9.9 pins effect 4.3.1, this repo has 4.2.0 (bun add -d --exact effect@4.3.1)",
    ]);
  });

  test("refuses a cargo-typify of another version, whose output differs", async () => {
    writeScript(fakes, "cargo-typify", { answers: typifyAnswers("cargo-typify 0.12.0") });
    const { code, io } = await wire();
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-wire: cargo-typify is cargo-typify 0.12.0, not 0.11.0"]);
  });

  test("refuses without rustfmt, which cargo-typify formats with", async () => {
    const bin = temp("t3-wire-bin-");
    for (const name of ["git", "cargo-typify"]) writeFake(bin, name);
    const { code, io } = await wire([CHECKOUT, TAG], { PATH: bin });
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-wire: rustfmt: not found on PATH (cargo-typify formats with it)",
    ]);
  });

  test("refuses a tag whose contracts lack a schema of the list", async () => {
    writeScript(fakes, "git", {
      answers: gitAnswers({ modules: ["orchestrationV2.ts", "project.ts"] }),
    });
    const { code, io } = await wire();
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-wire: v9.9.9's auth.ts exports no schema EnvironmentAuthorizationError",
    ]);
  });

  test("refuses a tag whose contracts lack a leaf's schema", async () => {
    writeScript(fakes, "git", {
      answers: gitAnswers({ modules: MODULES.filter((module) => module !== "environment.ts") }),
    });
    const { code, io } = await wire();
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-wire: v9.9.9's environment.ts exports no schema EnvironmentMachineKind",
    ]);
  });

  test("fails when typify fails, or prints nothing, and leaves the committed pair untouched", async () => {
    earlierPair();
    writeScript(fakes, "cargo-typify", {
      answers: [
        { argv: ["typify", "--version"], stdout: "cargo-typify 0.11.0\n" },
        { argv: ["typify", "**"], fail: "Error: Failed to convert JSON Schema to Rust code" },
      ],
    });
    const failed = await wire();
    expect(failed.code).toBe(1);
    expect(failed.io.stderr).toEqual([
      "t3-wire: cargo-typify: exited 1: Error: Failed to convert JSON Schema to Rust code",
    ]);
    pairUntouched();
    writeScript(fakes, "cargo-typify", { answers: typifyAnswers("cargo-typify 0.11.0", "\n") });
    const silent = await wire();
    expect(silent.code).toBe(1);
    expect(silent.io.stderr).toEqual(["t3-wire: cargo-typify printed no Rust"]);
    pairUntouched();
  });
});
