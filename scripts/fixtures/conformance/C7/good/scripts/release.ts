// The Release: builds the binary (a good sample of a script that runs a
// program only through scripts/lib/exec.ts).
//
// Usage: bun scripts/release.ts   (alias: bun run release)
// Reads the working tree; runs `cargo build --release` there, which writes
// target/. Writes nothing else.
// Serves SCR-1, SCR-2, SCR-4 and REL-1 (ADR 0029, 0039, 0040).

import { run } from "./lib/exec.ts";
import { type Io, runMain } from "./lib/io.ts";

export async function main(argv: string[], io: Io): Promise<number> {
  if (argv.length > 0) {
    io.err("release: usage: bun scripts/release.ts");
    return 2;
  }
  const built = await run({
    program: "cargo",
    args: ["build", "--release"],
    timeoutMs: 600_000,
    env: io.env,
    cwd: io.cwd,
  });
  if (!built.ok) {
    io.err(`release: build: ${built.line}`);
    return 1;
  }
  io.out("built");
  return 0;
}

if (import.meta.main) await runMain("release", main);
