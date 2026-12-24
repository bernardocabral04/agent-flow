// T3 wire: generates the T3 reach's wire types from T3's own schemas
// (RCH-2, RCH-3, RCH-10; ADR 0030, 0038, 0040, 0043, 0050).
//
// Usage: bun scripts/t3-wire.ts <t3 checkout> <tag>   (alias: bun run t3:wire)
//        e.g. bun scripts/t3-wire.ts ~/Projects/personal/t3code v0.1.15
// Reads  <t3 checkout>'s `packages/contracts/src` and `pnpm-workspace.yaml` at
//        <tag> through `git` (the checkout's working tree is never read or
//        changed), and this repo's `node_modules/effect`.
// Writes crates/t3/schema/t3-<version>.json and crates/t3/src/wire/generated.rs,
//        which cargo-typify makes of it. Both are committed and never edited
//        by hand: a change is a rerun. typify runs on a scratch copy of the
//        JSON Schema and prints its Rust, so the pair is written together,
//        only once typify has succeeded: a failure leaves both untouched.
// Needs  on PATH: git; cargo-typify 0.11.0 (`cargo install --locked
//        cargo-typify@0.11.0`, whose output differs between versions); rustfmt,
//        which cargo-typify formats with. This repo's `effect` must be the
//        version the tag's pnpm catalog pins, so that the schemas compile the
//        same here as in T3.
//        generated.rs needs the crates serde (derive), serde_json and json-serde.
//
// How it works:
// 1. It imports every module of the exported `packages/contracts/src`
//    in-process (Bun runs TypeScript), so each T3 schema is T3's own value.
// 2. For the RPCs in RPCS, it runs Effect's JSON Schema compiler over each
//    payload, success and error schema, and over each schema in LEAVES:
//    `Schema.toCodecJson`, then
//    `SchemaRepresentation.toRepresentations` and `toJsonSchemaMultiDocument`,
//    which is `Schema.toJsonSchemaDocument` for several roots sharing one
//    table of definitions. A definition is named after the T3 export it is,
//    so `OrchestrationV2ThreadShell` keeps its name.
// 3. A post-pass on that JSON Schema closes the gaps typify has (POST_PASS):
//    each rule names the typify shortfall it works around.
// 4. typify turns the JSON Schema into Rust. quicktype stays the fallback,
//    unused while the post-pass closes every gap.
//
// The compacted shell options stay off (RCH-2): the shell stream is
// `OrchestrationV2ShellStreamItemBase`, the plain wire a client gets without
// `compactShell` and `compactIds`, and the thread stream is the union under
// `OrchestrationV2ThreadStreamItem`'s id-table codec, the plain wire without
// `acceptCompactIds`. The generated types ignore unknown fields (RCH-3).
//
// Serves SCR-1, SCR-2, SCR-4 (ADR 0038, 0040).

import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import * as Schema from "effect/Schema";
import * as SchemaRepresentation from "effect/SchemaRepresentation";
import { type Outcome, run } from "./lib/exec.ts";
import { readText } from "./lib/files.ts";
import { type Io, runMain } from "./lib/io.ts";

const NAME = "t3-wire";
const USAGE = `${NAME}: usage: bun scripts/t3-wire.ts <t3 checkout> <tag>`;
const CONTRACTS = "packages/contracts/src";
const TYPIFY = "cargo-typify";
export const TYPIFY_VERSION = "0.11.0";
const GIT_TIMEOUT_MS = 30_000;
const VERSION_TIMEOUT_MS = 30_000;
const TYPIFY_TIMEOUT_MS = 10 * 60_000;

/** Where the two outputs go, under the working directory. */
export function schemaPath(version: string): string {
  return `crates/t3/schema/t3-${version}.json`;
}
export const GENERATED_PATH = "crates/t3/src/wire/generated.rs";

/** One schema of an RPC: the export of a contracts module that holds it. */
interface Ref {
  module: string;
  export: string;
  /**
   * Drop the schema's outermost encoding: `withRecordIdTable` decodes the
   * plain wire from ParsedJson, and the plain wire is what lies under it.
   */
  plainWire?: true;
}

interface RpcEntry {
  method: string;
  stream: boolean;
  payload: Ref;
  success: Ref;
  errors: Ref[];
}

const V2 = "orchestrationV2.ts";
const AUTH_ERROR: Ref = { module: "auth.ts", export: "EnvironmentAuthorizationError" };
const SHELL_ERROR: Ref = { module: V2, export: "OrchestrationV2GetShellSnapshotError" };
const PROJECTION_ERROR: Ref = { module: V2, export: "OrchestrationV2GetThreadProjectionError" };

/**
 * The RPCs the T3 reach calls (RCH-10): the shell and thread subscriptions,
 * create (`projects.mutate` and `launchThread`), dispatch, read and archive
 * (a `dispatchCommand`), and a Project's icon URL (`assets.createUrl`). Each
 * schema is the one `rpc.ts` gives the method at the tag, except where a
 * comment says why not.
 */
export const RPCS: readonly RpcEntry[] = [
  {
    method: "orchestration.subscribeShell",
    stream: true,
    payload: { module: V2, export: "OrchestrationV2SubscribeShellInput" },
    // `OrchestrationV2ShellStreamItem` is this base under the compact codec.
    success: { module: V2, export: "OrchestrationV2ShellStreamItemBase" },
    errors: [SHELL_ERROR, AUTH_ERROR],
  },
  {
    method: "orchestration.subscribeThread",
    stream: true,
    payload: { module: V2, export: "OrchestrationV2SubscribeThreadInput" },
    // `withRecordIdTable` wraps the union in ParsedJson to expand compact ids.
    success: { module: V2, export: "OrchestrationV2ThreadStreamItem", plainWire: true },
    errors: [PROJECTION_ERROR, AUTH_ERROR],
  },
  {
    method: "orchestration.launchThread",
    stream: false,
    payload: { module: V2, export: "OrchestrationV2ThreadLaunchInput" },
    success: { module: V2, export: "OrchestrationV2ThreadLaunchResult" },
    errors: [{ module: V2, export: "OrchestrationV2ThreadLaunchError" }, AUTH_ERROR],
  },
  {
    method: "orchestration.dispatchCommand",
    stream: false,
    payload: { module: V2, export: "OrchestrationV2Command" },
    success: { module: V2, export: "OrchestrationV2DispatchCommandResult" },
    errors: [{ module: V2, export: "OrchestrationV2DispatchCommandError" }, AUTH_ERROR],
  },
  {
    method: "orchestration.getThreadProjection",
    stream: false,
    payload: { module: V2, export: "OrchestrationV2GetThreadProjectionInput" },
    success: { module: V2, export: "OrchestrationV2ThreadProjection" },
    errors: [PROJECTION_ERROR, AUTH_ERROR],
  },
  {
    method: "projects.mutate",
    stream: false,
    payload: { module: "project.ts", export: "ProjectMutation" },
    success: { module: "project.ts", export: "Project" },
    errors: [{ module: "project.ts", export: "ProjectMutationError" }, AUTH_ERROR],
  },
  // A Project's icon URL (ADR 0043): on the resource `project-favicon`, which
  // T3 authorises on `orchestration:read` alone (`RpcAuthorization.ts`).
  {
    method: "assets.createUrl",
    stream: false,
    payload: { module: "assets.ts", export: "AssetCreateUrlInput" },
    success: { module: "assets.ts", export: "AssetCreateUrlResult" },
    errors: [{ module: "assets.ts", export: "AssetAccessError" }, AUTH_ERROR],
  },
];

/**
 * Schemas the reach decodes out of an RPC it reads raw, generated alone.
 *
 * The Machine kind (ADR 0050) comes on `subscribeServerConfig`, whose
 * snapshot carries T3's whole `ServerConfig`: generated whole it is some
 * 600 KB of Rust for one enum, past typify's output cap, and a strict decode
 * of the whole config could fail the read. So that RPC has no entry in RPCS,
 * and the reach's read of it (ticket 27) is to decode only the enum's values
 * out of the raw JSON, as `crates/t3/src/client.rs`'s doc says (main's call
 * on ticket 15, a deviation from RCH-2).
 */
export const LEAVES: readonly Ref[] = [
  { module: "environment.ts", export: "EnvironmentMachineKind" },
];

type Json = null | boolean | number | string | Json[] | JsonObject;
type JsonObject = { [key: string]: Json };

class Refusal extends Error {}

export async function main(argv: string[], io: Io): Promise<number> {
  if (argv.length !== 2) {
    io.err(USAGE);
    return 2;
  }
  const [checkout, tag] = argv as [string, string];
  const version = /^v(\d+\.\d+\.\d+)$/.exec(tag)?.[1];
  if (version === undefined) {
    io.err(`${NAME}: ${tag} is not a release tag (vX.Y.Z)`);
    return 2;
  }
  const scratch = mkdtempSync(join(io.env.TMPDIR || "/tmp", `${NAME}-`));
  try {
    const typify = await typifyTools(io);
    const commit = (await git(io, checkout, ["rev-parse", "--verify", `${tag}^{commit}`])).trim();
    await checkEffect(io, checkout, tag);
    const files = (await git(io, checkout, ["ls-tree", "-r", "--name-only", tag, "--", CONTRACTS]))
      .split("\n")
      .filter((path) => path.endsWith(".ts") && !path.endsWith(".test.ts"));
    if (!files.some((path) => path === `${CONTRACTS}/${V2}`)) {
      throw new Refusal(`${tag} has no ${CONTRACTS}/${V2}`);
    }
    for (const path of files) {
      const text = await git(io, checkout, ["show", `${tag}:${path}`]);
      mkdirSync(dirname(join(scratch, path)), { recursive: true });
      writeFileSync(join(scratch, path), text);
    }
    // The exported modules import `effect`; they find this repo's copy.
    symlinkSync(join(io.cwd, "node_modules"), join(scratch, "node_modules"));

    const document = await generate(join(scratch, CONTRACTS), files, tag, commit);
    const json = `${JSON.stringify(document, null, 2)}\n`;
    const jsonPath = schemaPath(version);
    const scratchJson = join(scratch, basename(jsonPath));
    writeFileSync(scratchJson, json);

    const rust = await runTypify(io, typify, scratchJson);
    if (rust.trim() === "") throw new Refusal(`${TYPIFY} printed no Rust`);
    writeRepoFile(io.cwd, jsonPath, json);
    writeRepoFile(io.cwd, GENERATED_PATH, `${rustHeader(tag, commit)}${withReasons(rust)}`);
    const types = (rust.match(/^pub (?:struct|enum) /gm) ?? []).length;
    const definitions = Object.keys(document.$defs as JsonObject).length;
    io.out(`wrote ${jsonPath} (${definitions} definitions) and ${GENERATED_PATH} (${types} types)`);
    return 0;
  } catch (error) {
    if (error instanceof Refusal) {
      io.err(`${NAME}: ${error.message}`);
      return 1;
    }
    throw error;
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

// --- The programs ----------------------------------------------------------

async function git(io: Io, checkout: string, args: string[]): Promise<string> {
  return ok(
    await run({
      program: "git",
      args: ["-C", checkout, ...args],
      timeoutMs: GIT_TIMEOUT_MS,
      env: io.env,
    }),
  );
}

/** Checks cargo-typify is TYPIFY_VERSION; returns the rustfmt it formats with. */
async function typifyTools(io: Io): Promise<{ rustfmt: string }> {
  const version = ok(
    await run({
      program: TYPIFY,
      args: ["typify", "--version"],
      timeoutMs: VERSION_TIMEOUT_MS,
      env: io.env,
    }),
  ).trim();
  if (version !== `${TYPIFY} ${TYPIFY_VERSION}`) {
    throw new Refusal(`${TYPIFY} is ${version || "of no version"}, not ${TYPIFY_VERSION}`);
  }
  // cargo-typify finds rustfmt only through RUSTFMT or rustup.
  const rustfmt = io.env.RUSTFMT || Bun.which("rustfmt", { PATH: io.env.PATH ?? "" });
  if (!rustfmt) throw new Refusal(`rustfmt: not found on PATH (${TYPIFY} formats with it)`);
  return { rustfmt };
}

/** typify's Rust for the JSON Schema at `jsonPath`, printed to stdout (`--output -`). */
async function runTypify(io: Io, typify: { rustfmt: string }, jsonPath: string): Promise<string> {
  return ok(
    await run({
      program: TYPIFY,
      args: ["typify", "--no-builder", jsonPath, "--output", "-"],
      timeoutMs: TYPIFY_TIMEOUT_MS,
      cwd: io.cwd,
      env: { ...io.env, RUSTFMT: typify.rustfmt },
    }),
  );
}

function ok(outcome: Outcome): string {
  if (!outcome.ok) throw new Refusal(outcome.line);
  return outcome.stdout;
}

/** The tag's pnpm catalog pins `effect`; this repo must have that version. */
async function checkEffect(io: Io, checkout: string, tag: string): Promise<void> {
  const workspace = await git(io, checkout, ["show", `${tag}:pnpm-workspace.yaml`]);
  const pinned = /^\s+effect:\s*["']?([^\s"']+)["']?\s*$/m.exec(workspace)?.[1];
  if (pinned === undefined) throw new Refusal(`${tag}'s pnpm-workspace.yaml pins no effect`);
  const manifest = readText(io.cwd, "node_modules/effect/package.json");
  const have = manifest === null ? null : (JSON.parse(manifest) as { version?: string }).version;
  if (have !== pinned) {
    throw new Refusal(
      `${tag} pins effect ${pinned}, this repo has ${have ?? "none"} (bun add -d --exact effect@${pinned})`,
    );
  }
}

// --- Generation ------------------------------------------------------------

type AnySchema = Schema.Top;

async function generate(
  contracts: string,
  files: string[],
  tag: string,
  commit: string,
): Promise<JsonObject> {
  const modules = new Map<string, Record<string, unknown>>();
  for (const path of files) {
    const module = path.slice(CONTRACTS.length + 1);
    modules.set(module, (await import(join(contracts, module))) as Record<string, unknown>);
  }

  // Every schema a contracts module exports, by the AST its JSON codec has:
  // the reference policy names a shared definition after its export.
  const exportNames = new Map<unknown, string>();
  for (const module of [...modules.keys()].sort()) {
    const exports = modules.get(module) ?? {};
    for (const name of Object.keys(exports).sort()) {
      const value = exports[name];
      if (!Schema.isSchema(value)) continue;
      const ast = Schema.toCodecJson(value).ast;
      if (!exportNames.has(ast)) exportNames.set(ast, name);
    }
  }

  const roots: { name: string; schema: AnySchema }[] = [];
  const seen = new Set<string>();
  const addRoot = (ref: Ref): void => {
    if (seen.has(ref.export)) return;
    seen.add(ref.export);
    const value = modules.get(ref.module)?.[ref.export];
    if (!Schema.isSchema(value)) {
      throw new Refusal(`${tag}'s ${ref.module} exports no schema ${ref.export}`);
    }
    roots.push({ name: ref.export, schema: ref.plainWire ? plainWire(value, tag, ref) : value });
  };
  for (const entry of RPCS) {
    for (const ref of [entry.payload, entry.success, ...entry.errors]) addRoot(ref);
  }
  for (const ref of LEAVES) addRoot(ref);

  let anonymous = 0;
  const asts = roots.map((root) => Schema.toCodecJson(root.schema).ast);
  const representation = SchemaRepresentation.toRepresentations(
    asts as [(typeof asts)[number], ...typeof asts],
    {
      referencePolicy: ({ ast, identifier, occurrences }) => {
        const structural = ast._tag === "Objects" || ast._tag === "Union" || ast._tag === "Arrays";
        const exported = exportNames.get(ast);
        if (exported !== undefined && structural) return exported;
        if (identifier !== undefined) return identifier;
        // An object used twice is one definition, not two copies.
        if (occurrences > 1 && ast._tag === "Objects" && ast.propertySignatures.length > 0) {
          anonymous += 1;
          return `${ANONYMOUS}${anonymous}`;
        }
        return undefined;
      },
    },
  );
  const compiled = SchemaRepresentation.toJsonSchemaMultiDocument(representation) as unknown as {
    schemas: JsonObject[];
    definitions: Record<string, JsonObject>;
  };

  const defs: Record<string, JsonObject> = { ...compiled.definitions };
  const rootRefs: Record<string, string> = {};
  compiled.schemas.forEach((schema, index) => {
    const name = (roots[index] as { name: string }).name;
    const target = refName(schema);
    if (target !== undefined) {
      rootRefs[name] = target;
    } else {
      if (name in defs) throw new Refusal(`two schemas are named ${name}`);
      defs[name] = schema;
      rootRefs[name] = name;
    }
  });

  const { defs: passed, renamed } = postPass(defs);
  const resolve = (name: string) => renamed.get(name) ?? name;
  const rpcs: JsonObject = {};
  for (const entry of RPCS) {
    const ref = (r: Ref): JsonObject => ({
      $ref: `#/$defs/${resolve(rootRefs[r.export] as string)}`,
    });
    rpcs[entry.method] = {
      stream: entry.stream,
      payload: ref(entry.payload),
      success: ref(entry.success),
      errors: entry.errors.map(ref),
    };
  }
  const leaves: JsonObject = {};
  for (const leaf of LEAVES) {
    leaves[leaf.export] = { $ref: `#/$defs/${resolve(rootRefs[leaf.export] as string)}` };
  }
  return {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    $comment: `Generated by scripts/t3-wire.ts from T3 ${tag} (${commit}), packages/contracts. Do not edit: rerun the script (RCH-2).`,
    "x-t3-rpcs": rpcs,
    "x-t3-leaves": leaves,
    $defs: sortKeys(passed),
  };
}

/**
 * The union under a codec that decodes it from another wire: the same member
 * schemas (so their definitions keep their names) in a union of its own,
 * which has no encoding.
 */
function plainWire(value: AnySchema, tag: string, ref: Ref): AnySchema {
  const ast = value.ast;
  if (ast._tag !== "Union") throw new Refusal(`${tag}'s ${ref.export} is no union`);
  return Schema.Union(ast.types.map((member) => Schema.make(member)));
}

function refName(schema: Json): string | undefined {
  if (!isObject(schema) || typeof schema.$ref !== "string" || Object.keys(schema).length !== 1) {
    return undefined;
  }
  return defName(schema.$ref);
}

/** The definition a `#/$defs/<name>` reference names. */
function defName(ref: string): string | undefined {
  return /^#\/\$defs\/(.+)$/.exec(ref)?.[1];
}

// --- The post-pass ---------------------------------------------------------

/** How deep placeholders may nest inside placeholders and still be named. */
const MAX_NESTED_PLACEHOLDERS = 8;

/** The placeholder name of a shared object no export names; renamed by its first use. */
const ANONYMOUS = "Anonymous__";

/**
 * Validation typify would turn into one constrained newtype per check. The
 * reach reads what T3 sends and T3 validates what it receives, so a check here
 * adds a type and proves nothing.
 */
const CHECK_KEYWORDS = new Set([
  "minLength",
  "maxLength",
  "pattern",
  "format",
  "minimum",
  "maximum",
  "exclusiveMinimum",
  "exclusiveMaximum",
  "multipleOf",
  "minItems",
  "maxItems",
  "uniqueItems",
  "minProperties",
  "maxProperties",
]);

/**
 * The post-pass, in order. Each rule rewrites one schema node; `walk` applies
 * them bottom-up to every definition.
 */
const POST_PASS: readonly ((node: JsonObject) => JsonObject)[] = [
  // typify reads `anyOf` as "any subset of these" and flattens every member
  // into one struct of optional fields, which fails for a member that is not
  // an object. Effect's unions are exclusive: one member matches. Effect
  // writes `anyOf` where a member is approximate, and repeats `null`.
  function exclusiveUnions(node) {
    if (!Array.isArray(node.anyOf)) return node;
    const { anyOf, ...rest } = node;
    const members = uniqueJson(anyOf);
    if (members.length === 1) return { ...rest, ...(members[0] as JsonObject) };
    return { ...rest, oneOf: members };
  },
  // typify tags a union only when every member is an object, so a `null`
  // member makes it untagged and every variant's literal a type of its own.
  // `oneOf [A, B, null]` becomes `oneOf [oneOf [A, B], null]`: an Option of a
  // tagged union.
  function hoistNull(node) {
    if (!Array.isArray(node.oneOf)) return node;
    const nulls = node.oneOf.filter(isNullSchema);
    const rest = node.oneOf.filter((member) => !isNullSchema(member));
    if (nulls.length === 0 || rest.length < 2) return node;
    const members: Json[] = [{ oneOf: rest }, { type: "null" }];
    return { ...node, oneOf: members };
  },
  // typify will not tag a union whose members allow extra properties. Without
  // the keyword an object is still open (serde ignores unknown fields, RCH-3).
  function dropOpenMarker(node) {
    if (node.additionalProperties !== true) return node;
    const { additionalProperties: _open, ...rest } = node;
    return rest;
  },
  function dropChecks(node) {
    const out: JsonObject = {};
    for (const [key, value] of Object.entries(node)) {
      if (!CHECK_KEYWORDS.has(key)) out[key] = value;
    }
    return out;
  },
];

export function postPass(input: Record<string, JsonObject>): {
  defs: Record<string, JsonObject>;
  renamed: Map<string, string>;
} {
  const walked: Record<string, JsonObject> = {};
  for (const [name, schema] of Object.entries(input)) walked[name] = walk(schema) as JsonObject;
  const deduped = dedupe(walked);
  const named = nameAnonymous(deduped.defs);
  // Where each name of the input went: merged into another, then renamed.
  const renamed = new Map<string, string>();
  for (const name of Object.keys(input)) {
    const kept = deduped.renamed.get(name) ?? name;
    const final = named.renamed.get(kept) ?? kept;
    if (final !== name) renamed.set(name, final);
  }
  return { defs: titleInlineTypes(named.defs), renamed };
}

function walk(node: Json): Json {
  if (Array.isArray(node)) return node.map(walk);
  if (!isObject(node)) return node;
  let out: JsonObject = {};
  for (const [key, value] of Object.entries(node)) out[key] = walk(value);
  for (const rule of POST_PASS) out = rule(out);
  return out;
}

/**
 * Effect keeps structurally equal schemas as distinct definitions; typify then
 * makes one type per copy. Equal definitions become one, until none are
 * equal. An export's name wins over a placeholder, then the first in order.
 */
function dedupe(input: Record<string, JsonObject>): {
  defs: Record<string, JsonObject>;
  renamed: Map<string, string>;
} {
  let defs = input;
  const renamed = new Map<string, string>();
  for (;;) {
    const byBody = new Map<string, string>();
    const merge = new Map<string, string>();
    const order = Object.keys(defs).sort(
      (a, b) => Number(a.startsWith(ANONYMOUS)) - Number(b.startsWith(ANONYMOUS)) || compare(a, b),
    );
    for (const name of order) {
      const body = canonical(defs[name] as JsonObject);
      const kept = byBody.get(body);
      if (kept === undefined) byBody.set(body, name);
      else merge.set(name, kept);
    }
    if (merge.size === 0) return { defs, renamed };
    for (const [from, to] of merge) renamed.set(from, to);
    for (const [from, to] of renamed) renamed.set(from, merge.get(to) ?? to);
    const next: Record<string, JsonObject> = {};
    for (const [name, schema] of Object.entries(defs)) {
      if (!merge.has(name)) next[name] = rewriteRefs(schema, merge) as JsonObject;
    }
    defs = next;
  }
}

/** A placeholder definition is named by where it is first used. */
function nameAnonymous(input: Record<string, JsonObject>): {
  defs: Record<string, JsonObject>;
  renamed: Map<string, string>;
} {
  const taken = new Set(Object.keys(input).map(typeKey));
  const firstUse = new Map<string, string>();
  const noteUses = (name: string, owner: string) =>
    visit(input[name] as JsonObject, owner, (node, path) => {
      const target = refName(node);
      if (target?.startsWith(ANONYMOUS) && !firstUse.has(target)) firstUse.set(target, path);
    });
  for (const name of Object.keys(input).sort(compare)) {
    if (!name.startsWith(ANONYMOUS)) noteUses(name, name);
  }
  // A placeholder used only by other placeholders takes its name from theirs,
  // one level of nesting per round.
  for (let round = 0; round < MAX_NESTED_PLACEHOLDERS; round++) {
    for (const name of Object.keys(input).sort(compare)) {
      const owner = firstUse.get(name);
      if (name.startsWith(ANONYMOUS) && owner !== undefined) noteUses(name, owner);
    }
  }
  const renamed = new Map<string, string>();
  for (const name of Object.keys(input).sort(compare)) {
    if (!name.startsWith(ANONYMOUS)) continue;
    const wanted = firstUse.get(name) ?? "Shared";
    renamed.set(name, unique(wanted, taken));
  }
  const defs: Record<string, JsonObject> = {};
  for (const [name, schema] of Object.entries(input)) {
    defs[renamed.get(name) ?? name] = rewriteRefs(schema, renamed) as JsonObject;
  }
  return { defs, renamed };
}

/**
 * typify names an inline type after its parent and property, which can be the
 * name of a definition too: it then fails on two types of one name. Every
 * inline node that becomes a type gets a `title`, unique across the document,
 * which typify takes as its name.
 */
function titleInlineTypes(input: Record<string, JsonObject>): Record<string, JsonObject> {
  const taken = new Set(Object.keys(input).map(typeKey));
  const out: Record<string, JsonObject> = {};
  for (const name of Object.keys(input).sort(compare)) {
    out[name] = titled(input[name] as JsonObject, name, taken, true);
  }
  return out;
}

function titled(node: JsonObject, path: string, taken: Set<string>, named: boolean): JsonObject {
  let owner = path;
  const out: JsonObject = { ...node };
  if (!named && becomesType(node) && typeof node.title !== "string") {
    owner = unique(path, taken);
    out.title = owner;
  } else if (typeof node.title === "string" && !named) {
    owner = node.title;
  }
  if (isObject(node.properties)) {
    const properties: JsonObject = {};
    for (const [key, value] of Object.entries(node.properties)) {
      properties[key] = isObject(value) ? titled(value, owner + pascal(key), taken, false) : value;
    }
    out.properties = properties;
  }
  if (Array.isArray(node.oneOf)) {
    const nullable = node.oneOf.length === 2 && node.oneOf.some(isNullSchema);
    out.oneOf = node.oneOf.map((member, index) => {
      if (!isObject(member) || isNullSchema(member)) return member;
      // `X | null` is an Option of X: X keeps the owner's name.
      if (nullable) return titled(member, owner, taken, false);
      // A union's object member is an enum variant, not a type.
      const variant = owner + (tagValue(member) ?? `Variant${index}`);
      return titled(member, variant, taken, member.type === "object");
    });
  }
  if (isObject(node.items)) out.items = titled(node.items, `${owner}Item`, taken, false);
  if (Array.isArray(node.prefixItems)) {
    out.prefixItems = node.prefixItems.map((item, index) =>
      isObject(item) ? titled(item, `${owner}Item${index}`, taken, false) : item,
    );
  }
  if (isObject(node.additionalProperties)) {
    out.additionalProperties = titled(node.additionalProperties, `${owner}Value`, taken, false);
  }
  return out;
}

/** Whether typify makes a named type of this inline node. */
function becomesType(node: JsonObject): boolean {
  if (refName(node) !== undefined) return false;
  if (Array.isArray(node.enum)) return true;
  if (node.type === "object" && isObject(node.properties)) {
    return Object.keys(node.properties).length > 0;
  }
  if (Array.isArray(node.oneOf)) return node.oneOf.filter((m) => !isNullSchema(m)).length > 1;
  return false;
}

/** A union member's tag: the one-value string enum of `type`, `kind` or `_tag`. */
function tagValue(member: JsonObject): string | undefined {
  if (!isObject(member.properties)) return undefined;
  for (const key of ["type", "kind", "_tag"]) {
    const property = member.properties[key];
    if (isObject(property) && Array.isArray(property.enum) && property.enum.length === 1) {
      const value = property.enum[0];
      if (typeof value === "string") return pascal(value);
    }
  }
  return undefined;
}

function visit(node: Json, path: string, see: (node: JsonObject, path: string) => void): void {
  if (Array.isArray(node)) {
    node.forEach((item, index) => {
      visit(item, `${path}Variant${index}`, see);
    });
    return;
  }
  if (!isObject(node)) return;
  see(node, path);
  for (const [key, value] of Object.entries(node)) {
    if (key === "properties" && isObject(value)) {
      for (const [property, schema] of Object.entries(value)) {
        visit(schema, path + pascal(property), see);
      }
    } else if (key === "oneOf" && Array.isArray(value)) {
      value.forEach((member, index) => {
        const tag = isObject(member) ? tagValue(member) : undefined;
        const nullable = value.length === 2 && value.some(isNullSchema);
        visit(member, nullable ? path : path + (tag ?? `Variant${index}`), see);
      });
    } else if (key === "items") {
      visit(value, `${path}Item`, see);
    } else if (key === "additionalProperties") {
      visit(value, `${path}Value`, see);
    } else if (Array.isArray(value) || isObject(value)) {
      visit(value, path, see);
    }
  }
}

function rewriteRefs(node: Json, names: Map<string, string>): Json {
  if (Array.isArray(node)) return node.map((item) => rewriteRefs(item, names));
  if (!isObject(node)) return node;
  const out: JsonObject = {};
  for (const [key, value] of Object.entries(node)) {
    if (key === "$ref" && typeof value === "string") {
      const target = defName(value);
      const to = target === undefined ? undefined : names.get(target);
      out[key] = to === undefined ? value : `#/$defs/${to}`;
    } else {
      out[key] = rewriteRefs(value, names);
    }
  }
  return out;
}

/** A Rust type name typify will not confuse with another: case and separators folded. */
function typeKey(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]/g, "");
}

function unique(wanted: string, taken: Set<string>): string {
  let name = wanted;
  for (let n = 2; taken.has(typeKey(name)); n++) name = `${wanted}${n}`;
  taken.add(typeKey(name));
  return name;
}

/** `thread.updated` → `ThreadUpdated`, `nativeMetadata` → `NativeMetadata`. */
function pascal(text: string): string {
  return text
    .split(/[^A-Za-z0-9]+/)
    .filter((part) => part !== "")
    .map((part) => (part[0] as string).toUpperCase() + part.slice(1))
    .join("");
}

function isNullSchema(node: Json): boolean {
  return isObject(node) && node.type === "null" && Object.keys(node).length === 1;
}

function isObject(node: Json | undefined): node is JsonObject {
  return typeof node === "object" && node !== null && !Array.isArray(node);
}

function uniqueJson(items: Json[]): Json[] {
  const seen = new Set<string>();
  return items.filter((item) => {
    const key = canonical(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

function canonical(node: Json): string {
  if (Array.isArray(node)) return `[${node.map(canonical).join(",")}]`;
  if (!isObject(node)) return JSON.stringify(node);
  return `{${Object.keys(node)
    .sort()
    .map((key) => `${JSON.stringify(key)}:${canonical(node[key] as Json)}`)
    .join(",")}}`;
}

function compare(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

function sortKeys(defs: Record<string, JsonObject>): JsonObject {
  const out: JsonObject = {};
  for (const name of Object.keys(defs).sort(compare)) out[name] = defs[name] as JsonObject;
  return out;
}

// --- Output ----------------------------------------------------------------

function writeRepoFile(repo: string, path: string, text: string): void {
  mkdirSync(dirname(join(repo, path)), { recursive: true });
  writeFileSync(join(repo, path), text);
}

/** Why the generated module may allow a lint (RS-3: an allow on a generated module has a reason). */
export const ALLOW_REASON = "generated by cargo-typify from T3's wire schema";
/** Lints clippy raises on typify's output that typify does not allow itself. */
const EXTRA_ALLOWS = ["clippy::large_enum_variant"];

function rustHeader(tag: string, commit: string): string {
  return [
    `// @generated by scripts/t3-wire.ts from T3 ${tag} (${commit}),`,
    `// packages/contracts, with ${TYPIFY} ${TYPIFY_VERSION}. Do not edit: rerun`,
    "// `bun scripts/t3-wire.ts <t3 checkout> <tag>` (RCH-2).",
    ...EXTRA_ALLOWS.map((lint) => `#![allow(${lint}, reason = "${ALLOW_REASON}")]`),
    "",
  ].join("\n");
}

/** Typify's own `#![allow(...)]` lines, each given RS-3's reason. */
function withReasons(rust: string): string {
  return rust.replace(/^#!\[allow\(([^()]*)\)\]$/gm, `#![allow($1, reason = "${ALLOW_REASON}")]`);
}

if (import.meta.main) await runMain(NAME, main);
