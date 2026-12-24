// Tests for scripts/ledger-count.ts (LEDGER-COUNT; SCR-5): main in-process
// with testIo over a temp repo.
import { afterAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { main } from "./ledger-count.ts";
import { testIo } from "./lib/io.ts";

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

const REPO = join(import.meta.dir, "..");

function repoWithLedgers(ledgers: Record<string, string>): string {
  const repo = temp("ledger-count-");
  mkdirSync(join(repo, "docs/agents/ledgers"), { recursive: true });
  for (const [name, text] of Object.entries(ledgers)) {
    writeFileSync(join(repo, "docs/agents/ledgers", name), text);
  }
  return repo;
}

describe("ledger-count", () => {
  test("prints 0 for empty ledgers", async () => {
    const io = testIo({ cwd: repoWithLedgers({ "C1.txt": "", "C2.txt": "" }) });
    expect(await main([], io)).toBe(0);
    expect(io.stdout).toEqual(["0"]);
    expect(io.stderr).toEqual([]);
  });

  test("counts the non-blank lines across every ledger", async () => {
    const io = testIo({
      cwd: repoWithLedgers({
        "C1.txt": "web/src/a.css: color: #fff;\n\n  \nweb/src/b.css: color: #000;\n",
        "C5.txt": "web/src/a.ts: localStorage.clear();",
        "notes.md": "not a ledger\n",
      }),
    });
    expect(await main([], io)).toBe(0);
    expect(io.stdout).toEqual(["3"]);
  });

  test("a repo without the ledger folder counts 0", async () => {
    const io = testIo({ cwd: temp("ledger-count-") });
    expect(await main([], io)).toBe(0);
    expect(io.stdout).toEqual(["0"]);
  });

  test("an argument is a usage error", async () => {
    const io = testIo({ cwd: repoWithLedgers({}) });
    expect(await main(["extra"], io)).toBe(2);
    expect(io.stdout).toEqual([]);
    expect(io.stderr).toEqual(["ledger-count: usage: bun scripts/ledger-count.ts"]);
  });

  // The Garden's first ledgers (C8 9, C9 6, C10 0, C11 1; ticket 110): a
  // ledger only shrinks, so this count only goes down.
  test("this repo's ledgers count 16", async () => {
    const io = testIo({ cwd: REPO });
    expect(await main([], io)).toBe(0);
    expect(io.stdout).toEqual(["16"]);
  });
});
