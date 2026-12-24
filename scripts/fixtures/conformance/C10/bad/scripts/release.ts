import { run } from "./lib/exec.ts";

export async function mac(host: string) {
  await run({ program: "ssh", args: [host, "sh -c 'cd ~/agent-flow && bun run release'"] });
  await run({ program: 'zsh', args: ["-lc", "release"] });
  await run({ program: `/usr/bin/sh`, args: [] });
  await run({ program: "/opt/homebrew/bin/fish", args: [] });
  await run({ program: "ssh", args: [host, "bash -e -lc 'bun run release'"] });
}
