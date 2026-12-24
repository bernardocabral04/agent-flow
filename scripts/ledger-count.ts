// LEDGER-COUNT: prints one integer, the non-blank lines across
// `docs/agents/ledgers/*.txt` (the contract's LEDGER-COUNT field).
//
// Usage: bun scripts/ledger-count.ts   (alias: bun run ledger-count)
// Reads the ledgers under the working directory; writes nothing.
// Serves SCR-1, SCR-2 and the ledger hard stop (ADR 0036, 0038, 0040).

import { LEDGERS, readText, walk } from "./lib/files.ts";
import { type Io, runMain } from "./lib/io.ts";

export async function main(argv: string[], io: Io): Promise<number> {
  if (argv.length > 0) {
    io.err("ledger-count: usage: bun scripts/ledger-count.ts");
    return 2;
  }
  let count = 0;
  for (const ledger of walk(io.cwd, LEDGERS, [`${LEDGERS}/*.txt`])) {
    const text = readText(io.cwd, ledger) ?? "";
    count += text.split("\n").filter((line) => line.trim() !== "").length;
  }
  io.out(String(count));
  return 0;
}

if (import.meta.main) await runMain("ledger-count", main);
