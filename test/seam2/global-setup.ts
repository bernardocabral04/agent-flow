// Seam 2's global setup (ownership decision O13): builds the `agent-flow`
// binary and the page once per run, before any worker starts.
//
// - The binary: `cargo build -p agent-flow-cli --bin agent-flow -j 2`, into
//   `$CARGO_TARGET_DIR` (the repo's `target/` when unset).
// - The page: `vite build` into `web/dist`, its default Environment (the box,
//   `web/src/config.ts`) named `http://127.0.0.1:<SEAM2_BOX_PORT>`, a free
//   loopback port picked here, where the fixture's box listens when a test
//   asks for the default Environment (`fixture.ts`, `boxIsDefault`).
//
// What the workers need comes to them in the environment: SEAM2_BINARY,
// SEAM2_BOX_PORT and SEAM2_BUN (the `bun` the program fakes run on).

import { execFileSync } from "node:child_process";
import { createServer } from "node:net";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** The repository's root. */
export const REPO = fileURLToPath(new URL("../../", import.meta.url));

/** A free loopback port, as the kernel hands one out now. */
export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      server.close(() => resolve(port));
    });
  });
}

export default async function globalSetup(): Promise<void> {
  const target = process.env.CARGO_TARGET_DIR ?? join(REPO, "target");
  execFileSync("cargo", ["build", "-p", "agent-flow-cli", "--bin", "agent-flow", "-j", "2"], {
    cwd: REPO,
    stdio: "inherit",
    env: { ...process.env, CARGO_TARGET_DIR: target },
  });
  const boxPort = await freePort();
  execFileSync("bun", ["x", "vite", "build", "--logLevel", "warn"], {
    cwd: join(REPO, "web"),
    stdio: "inherit",
    env: { ...process.env, VITE_AGENT_FLOW_BOX: `http://127.0.0.1:${boxPort}` },
  });
  const bun = execFileSync("sh", ["-c", "command -v bun"], { encoding: "utf8" }).trim();
  process.env.SEAM2_BINARY = join(target, "debug", "agent-flow");
  process.env.SEAM2_BOX_PORT = String(boxPort);
  process.env.SEAM2_BUN = bun;
}
