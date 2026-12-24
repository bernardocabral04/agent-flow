// The SCOPE walk and repo-relative file reads (SCR-3; ADR 0038, 0040).
//
// Every path in and out is repo-relative with `/` separators. Reads only:
// nothing here writes.

import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

/** The contract's SCOPE field (docs/agents/patterns.md). */
export const SCOPE: readonly string[] = [
  "crates/**/*.rs",
  "web/src/**/*.ts",
  "web/src/**/*.tsx",
  "web/src/**/*.css",
  "harness/*.md",
  "scripts/**/*.ts",
];

/** The roots `bun scripts/conformance.ts <root>` takes, one per SCOPE area. */
export const ROOTS: readonly string[] = ["crates", "web/src", "harness", "scripts"];

/** The contract's LEDGER field: one `C<n>.txt` per check. */
export const LEDGERS = "docs/agents/ledgers";

/** Directories the walk never enters. */
const SKIPPED = /(^|\/)(node_modules|target|\.git)\//;

export function matchesAny(path: string, globs: readonly string[]): boolean {
  return globs.some((glob) => new Bun.Glob(glob).match(path));
}

/** Files under `root` that match a glob of `globs` and no glob of `except`, sorted. */
export function walk(
  repo: string,
  root: string,
  globs: readonly string[],
  except: readonly string[] = [],
): string[] {
  if (!existsSync(join(repo, root))) return [];
  const found = new Set<string>();
  for (const glob of globs) {
    for (const path of new Bun.Glob(glob).scanSync({ cwd: repo, onlyFiles: true })) {
      const rel = path.replaceAll("\\", "/");
      if (!rel.startsWith(`${root}/`) || SKIPPED.test(rel)) continue;
      if (!matchesAny(rel, except)) found.add(rel);
    }
  }
  return [...found].sort();
}

export function exists(repo: string, path: string): boolean {
  return existsSync(join(repo, path));
}

/** The file's text, or null when it is missing or not a file. */
export function readText(repo: string, path: string): string | null {
  const full = join(repo, path);
  if (!existsSync(full) || !statSync(full).isFile()) return null;
  return readFileSync(full, "utf8");
}
