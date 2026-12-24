---
status: accepted
ticket: decision:10 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0005 (the Board's origin), 0006 (repo, install, paths, shim, unit), 0010 (how the Mod is delivered), 0027 (capability 4: how the skills reach Codex)
---

# Agent Flow is a new repo, installed by one local Release as one plugin for Claude Code and Codex, with one Cutover from matt-board

The repo and the plugin are named `agent-flow`, and `/matt-flow` becomes `agent-flow:init` (given). ADR 0027 makes agent-flow depend on the T3 Code server. That left this ticket to settle how skills, the UI and the daemon ship as one install, and where each one lands.

Research 04 found:
- One source tree can serve Claude Code, the Agent SDK (T3) and Codex.
- No plugin part can run an always-on daemon by itself.
- A plugin's cache directory moves on every update, so a daemon must run from a stable copy.

A read of the T3 0.1.15 source for this room found:
- T3 can add one MCP server to nearly every provider.
- T3 cannot install skills, share instructions across providers, or show MCP prompts.
- T3 does not pass a thread's id to that MCP server.

T3's caches for its Codex instances already list the `onion-lasagna-kit` plugin's skills as `plugin:skill`, read from `~/.codex/plugins/cache/`.

## The decision

- **A new repo, `bernardocabral04/agent-flow` (private).**
  - It starts with the decisions only: ADRs 0001 onward with their numbers kept, `CONTEXT.md` and `DESIGN.md`.
  - The build ports the code ticket by ticket.
  - The matt-board repo is archived on GitHub after the Cutover.
- **One local Release.** `bun run release`, run in the agent-flow repo, is the only install and upgrade. It:
  1. builds;
  2. writes the whole plugin tree into a versioned directory that is never rewritten, `~/.local/opt/agent-flow/<version>/`, and flips `current` and `previous`;
  3. installs or updates the plugin in Claude Code (`~/.claude`, scope user), which reaches the CLI and T3's Claude threads;
  4. does the same in Codex (`~/.codex`, through `.codex-plugin/plugin.json` and `codex plugin add`), which reaches T3's Codex threads;
  5. writes the `agent-flow` shim on PATH and the `agent-flow.service` user unit;
  6. restarts the daemon.

  The Release stamps one version into both manifests. Rollback flips `current` back. No build output goes into git, and there is no GitHub marketplace. The plugin tree is the same either way, so one can be added later without a redesign.
- **The plugin tree** holds:
  - the skills;
  - the Harness files (`harness/<harness>.md`);
  - the built daemon (server, command, web);
  - the two manifests and the two marketplace files;
  - hooks, only if ticket 09 keeps a Mod. A Mod is Claude-only, and Codex never loads it.
- **The Release is the daemon's only writer.**
  - The plugin has no lifecycle hook: nothing runs at every session start, and nothing needs Codex hook trust.
  - `agent-flow:init`'s required check "the Board answers" (ADR 0027, capability 6) also compares the Board's version with the plugin's. When they differ, init stops and names the command to run.
- **Instructions are skills, per harness. Tools are the `agent-flow` command in the shell.**
  - Every harness has a shell, so the command already reaches all of them.
  - The flow does not register an MCP server in T3. It would only move the instructions into tool results, which compaction drops and a skill survives, and it gives no slash command.
  - Each new harness still needs its own probe and Harness file (ADR 0027).
- **Data** lives in `~/.local/state/agent-flow/` (0700), configuration in `~/.config/agent-flow/`, and builds in `~/.local/opt/agent-flow/`. Never in `CLAUDE_PLUGIN_DATA`: its id changes with how the plugin was loaded, and it is deleted on the last uninstall.
- **Names.**
  - The plugin is `agent-flow`, and its skills are `agent-flow:<role>`, the same in Claude Code and Codex: `init` (was matt-flow), `room`, `lane`, `build` (was matt-team-loop), `status` and `board-block`.
  - The command is `agent-flow`, and the unit is `agent-flow.service`.
  - The Board moves to the Tailscale Service `svc:agent-flow`, at `https://agent-flow.tailce967b.ts.net`.
  - Which skills survive or merge belongs to the skill-set ticket. This ADR fixes only the naming rule.
- **One Cutover**, at a moment Bernardo chooses when no matt-board effort is live. Until then matt-board runs untouched, and the agent-flow build tests only on dev instances (ADR 0006). The Cutover:
  1. runs the first Release;
  2. stops and disables `matt-board.service`;
  3. moves `~/.local/state/matt-board/` and `~/.config/matt-board/` to their agent-flow paths, once, so finished efforts stay on the Board;
  4. removes the `matt-*` skills, the `matt-board` shim and the Mod folder from `env.CLAUDE_CODE_PLUGIN_DIRS`;
  5. makes `board.<tailnet>` redirect to `agent-flow.<tailnet>` until it is retired;
  6. archives the matt-board repo.

## Considered options

- **Renaming this repo in place.** Recommended, but Bernardo chose a new repo.
- **Importing a snapshot of today's code into the new repo.** Rejected by Bernardo: the new repo starts from the decisions only.
- **A GitHub marketplace with the build committed to a `release` branch.** Rejected. The daemon only lives on this box (systemd, the Tailscale Service, T3). It would need committed builds and something to copy the daemon out of a moving cache and notice the new version.
- **A `SessionStart` hook that compares versions and restarts the daemon, or init running the setup itself.** Rejected for one writer: no code runs at every session start in every harness, and nothing needs Codex hook trust.
- **Everything through T3: the daemon as an MCP server registered in T3's settings, with no skills.** Rejected. Tools already reach every harness through the shell, and T3 cannot carry instructions except as tool results, which compaction drops. There is no slash command, and T3 gives the server no thread identity.
- **Copying the skills into `~/.agents/skills` for Codex.** Recommended, but Bernardo chose the Codex plugin. T3's Codex caches show that plugin skills load and keep their `plugin:skill` names.
- **Keeping the matt-board paths, or starting empty.** Rejected: the names should match, and the effort history should stay visible.
- **Keeping `svc:board`.** Rejected by Bernardo for `svc:agent-flow`.
- **A Cutover right after the merge with a `matt-board` alias, or both Boards side by side.** Rejected. The first depends on Record compatibility that ticket 09 has not settled. The second gives two Boards to watch.

## Consequences

- **ADR 0006 is amended.** The repo, the paths, the shim and the unit take the agent-flow names, and install and upgrade become the Release. Running from a versioned directory, `current` and `previous`, the system Node and the single always-on unit all stay.
- **ADR 0005 is amended:** the Board's origin is `svc:agent-flow`. Creating the Service is Bernardo's step in the Tailscale admin console, on the Mac.
- **ADR 0010 is superseded for delivery.** If a Mod survives ticket 09, it ships in the Claude plugin's hooks. The Release puts it in place, and the start-time copy and the `CLAUDE_CODE_PLUGIN_DIRS` entry are retired.
- **ADR 0027, capability 4, now reads:** the flow's skills load from the agent-flow plugin, in `~/.claude` for Claude and `~/.codex` for Codex. The Codex Harness file's probe must show a T3 Codex thread invoking `agent-flow:room` from the plugin.
- The build carries the port of every part of the code as tickets, because the new repo starts without code.
- Notifications (ntfy, Pushover) and `agent-flow:board-block` graduate on the map under these names.
- Terms: **Release** and **Cutover** in `CONTEXT.md`.
- Facts:
  - research 04;
  - the room's read of the T3 0.1.15 source (MCP servers, instructions, prompts);
  - `~/.t3/caches/codex-*.json`, which list `onion-lasagna-kit:*` skills.

## Amendment, 2026-12-23: the repo is public, under the MIT licence, and starts with no history

Colleagues will install Agent Flow, and without a licence nobody but Bernardo had the right to use it. Bernardo chose a new public repo at the same address (ask 10, option A). Where the text above says "A new repo, `bernardocabral04/agent-flow` (private)", read:

- **`bernardocabral04/agent-flow` is public, under the MIT licence.** `LICENSE` holds it; `Cargo.toml`, `package.json` and both plugin manifests name it, and the Release puts `LICENSE` beside `NOTICE` in the plugin tree.
- **ADR 0005 is private.** This repo carries a short ADR of the same number, with the rules the code enforces; the full decision is in the private notes.
- **It starts from one commit, with no history.** The repo as it was, with every commit, pull request and working note, stays private under the name `agent-flow-private`: it is the archive that holds the history. Rewriting that history in place would not have cleaned it, since GitHub keeps each pull request's old commits.
- **The working notes stay out.** `.scratch/` is ignored by git. An ADR that cites a file there, or a ticket, points at the private notes.
- **Bernardo's own values leave the code.** The Release seeds the box's T3 address from the machine's own Tailscale address, and the login the gate lets through from Tailscale too (ADR 0005). The Allowed-device list starts empty. A file that already exists stays as it is.

What stays: one local Release is the only install and upgrade, and there is no GitHub marketplace. The tailnet's name stays in the code until colleagues' installs move it out.
