// Tests for scripts/lib/files.ts (SCR-3): the SCOPE walk over a temp repo,
// with repo-relative paths.
import { afterAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { exists, matchesAny, ROOTS, readText, SCOPE, walk } from "./files.ts";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

function repoWith(files: Record<string, string>): string {
  const repo = temp("files-test-");
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(repo, path)), { recursive: true });
    writeFileSync(join(repo, path), text);
  }
  return repo;
}

describe("SCOPE", () => {
  test("is the contract's SCOPE field and its four roots", () => {
    expect(SCOPE).toEqual([
      "crates/**/*.rs",
      "web/src/**/*.ts",
      "web/src/**/*.tsx",
      "web/src/**/*.css",
      "harness/*.md",
      "scripts/**/*.ts",
    ]);
    expect(ROOTS).toEqual(["crates", "web/src", "harness", "scripts"]);
  });

  test("equal the SCOPE field of docs/agents/patterns.md and its roots", () => {
    const contract = readFileSync(join(import.meta.dir, "../../docs/agents/patterns.md"), "utf8");
    const field = contract.split("\n").find((line) => line.startsWith("SCOPE: "));
    const globs = (field ?? "").slice("SCOPE: ".length).split(", ");
    expect(SCOPE).toEqual(globs);
    // ADR 0015: a glob's root is its part before the first wildcard, without the slash.
    const roots = globs.map((glob) => glob.slice(0, glob.indexOf("*")).replace(/\/$/, ""));
    expect(ROOTS).toEqual([...new Set(roots)]);
  });
});

describe("walk", () => {
  test("lists the files under a root that match the globs, repo-relative and sorted", () => {
    const repo = repoWith({
      "scripts/b.ts": "",
      "scripts/lib/a.ts": "",
      "scripts/notes.md": "",
      "crates/cli/src/main.rs": "",
      "web/src/app.tsx": "",
      "web/src/node_modules/x/index.ts": "",
    });
    expect(walk(repo, "scripts", SCOPE)).toEqual(["scripts/b.ts", "scripts/lib/a.ts"]);
    expect(walk(repo, "crates", SCOPE)).toEqual(["crates/cli/src/main.rs"]);
    expect(walk(repo, "web/src", SCOPE)).toEqual(["web/src/app.tsx"]);
  });

  test("leaves out the paths an except glob matches", () => {
    const repo = repoWith({
      "crates/cli/src/io.rs": "",
      "crates/cli/src/main.rs": "",
      "crates/cli/tests/seam1/main.rs": "",
    });
    expect(
      walk(repo, "crates", ["crates/**/*.rs"], ["crates/cli/src/io.rs", "crates/*/tests/**"]),
    ).toEqual(["crates/cli/src/main.rs"]);
  });

  test("a root that does not exist lists nothing", () => {
    expect(walk(repoWith({}), "crates", SCOPE)).toEqual([]);
  });
});

describe("matchesAny", () => {
  test("matches repo-relative paths against globs", () => {
    expect(matchesAny("web/src/store/db.ts", ["web/src/store/**"])).toBe(true);
    expect(matchesAny("web/src/storage.ts", ["web/src/store/**"])).toBe(false);
    expect(matchesAny("harness/claude-t3.md", ["harness/*.md"])).toBe(true);
    expect(matchesAny("harness/x/y.md", ["harness/*.md"])).toBe(false);
  });
});

describe("exists and readText", () => {
  test("read repo-relative paths", () => {
    const repo = repoWith({ "Cargo.toml": "[workspace]\n", "web/src/generated/a.ts": "" });
    expect(exists(repo, "Cargo.toml")).toBe(true);
    expect(exists(repo, "web/src/generated/")).toBe(true);
    expect(exists(repo, "web/package.json")).toBe(false);
    expect(readText(repo, "Cargo.toml")).toBe("[workspace]\n");
    expect(readText(repo, "missing.txt")).toBeNull();
  });
});
