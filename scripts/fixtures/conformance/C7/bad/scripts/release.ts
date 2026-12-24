import { execFileSync } from "node:child_process";

export async function main() {
  execFileSync("cargo", ["build"]);
  await Bun.$`ls`;
  Bun.spawn(["ls"]);
  return Bun.spawnSync(["true"]).exitCode;
}
