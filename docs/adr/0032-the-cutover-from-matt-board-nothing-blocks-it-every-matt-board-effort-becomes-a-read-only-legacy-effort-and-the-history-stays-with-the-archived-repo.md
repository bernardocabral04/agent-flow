---
status: accepted
ticket: decision:11 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0029 (when the Cutover runs, what it does, the `board.` redirect), 0030 (Old Records)
---

# The Cutover from matt-board: nothing blocks it, every matt-board effort becomes a read-only Legacy effort, and the history stays with the archived repo

ADR 0029 settled what the Cutover does, and ADR 0030 settled that old Records read as finished only. This ticket settled the rest: what blocks the Cutover, how matt-board's efforts read afterwards, where their history goes, and what else on the box is cleaned.

On 2026-12-11, `~/.local/state/matt-board/efforts/` held 62 efforts:
- 41 finished;
- 3 with a live main: `cloudflare-move-2026-12-08`, `bakery-2026-12-10` and `new-flow-plugin-2026-12-11`, this one;
- 18 unfinished and Main down, among them the stalled `subagent-rooms-lanes-2026-10-31`;
- none on the Settled shelf.

## The decision

- **When.** Bernardo runs the Cutover at a moment he chooses, after new-flow-plugin's hand-back. This effort finishes on matt-board, and the first real agent-flow effort is the Phase 2 pilot.
- **Nothing blocks it.**
  - The Cutover first lists every matt-board effort still live, with its name, phase and open tickets, and goes on only after Bernardo confirms.
  - The listed efforts are then abandoned: their mains and rooms stop working once the `matt-*` skills and the shim are gone.
  - To continue that work, Bernardo starts a new agent-flow effort from the same spec or map, by hand. The Cutover converts nothing live.
- **Every matt-board effort becomes a Legacy effort.**
  - It sits on the Settled shelf with a `matt-board` chip and is read-only for good.
  - A finished effort stays Finished. Every other effort, live or Main down, becomes an Abandoned effort that never comes back, because its main was never a T3 thread.
  - Its Mod-era fields are not shown: the profile dir, main's session id, the Session chain, Mod liveness and the `claude --resume` command.
  - The home page starts with agent-flow efforts only.
- **`subagent-rooms-lanes-2026-10-31` is dropped now, before the Cutover.**
  - Its rooms 02, 03 and 04 become `dropped`, with the note "superseded by new-flow-plugin (ADRs 0026–0030)", and the effort goes to the Settled shelf.
  - Its research 01 and 06, which this map cites, are copied into `.scratch/new-flow-plugin/research/`.
  - Its worktree and branches stay with the archived repo.
- **The history stays with the archived matt-board repo.**
  - `INDEX-matt-board-v1.md` and `INDEX-mod-delivery.md` are git-excluded today. They are committed into the matt-board repo before it is archived.
  - The `.scratch/` of matt-board's own past efforts (drill, garden, matt-board, mod-delivery, skill-refactor) stays there.
  - The ADRs in agent-flow cite those `.scratch/…` files in the archived repo on GitHub.
  - Only `.scratch/new-flow-plugin/` moves to agent-flow, as its founding effort.
  - Other repos' efforts keep their `.scratch/` in their own repos.
- **What else the Cutover cleans.** It cleans what runs or loads, renames what gives instructions, and leaves history as it is.
  - Removed: `~/.local/opt/matt-board/` (every old build, with the Mod's `board-block` skill, which becomes `agent-flow:board-block`), the `matt-board.service` unit file and the `matt-board` shim.
  - Renamed to the agent-flow names: `gate-convergence`'s mention of matt loops, and every memory that tells an agent to run or invoke matt-board or a `matt-*` skill.
  - Left as they are: memories that only record what happened, and the Claupit Interactive Blocks in past sessions, which stop updating.
- **The `board.` redirect** leaves the Cutover's steps. Ticket 16, which decides where the hosted view lives, decides what `board.<tailnet>` points to and for how long. This decision only requires that an old `board.…/e/<effort>` link keeps opening its Legacy effort until Bernardo retires it.

## Considered options

- **Only efforts with a live main block, and Main-down ones are abandoned.** Recommended, but Bernardo chose that nothing blocks.
- **Every unfinished effort blocks until it is finished or dropped (21 of them).** Rejected: triaging them by hand delays the Cutover without changing the result.
- **The Cutover abandons live efforts without warning.** Rejected: an effort Bernardo forgot was running would be lost silently.
- **The Cutover as this effort's last build ticket, or this effort moving to agent-flow mid-build.** Rejected: both carry a live effort across Boards, which ADR 0029 rejected and ADR 0030's Old Records do not allow.
- **Carrying a live effort's open tickets into a new agent-flow effort.** Rejected: code for a case that happens once.
- **Finished matt-board efforts on the home page, or with no chip.** Rejected: 62 old efforts would bury "Next for you", and the chip explains why an effort has no T3 thread.
- **All past `.scratch/` and the notebooks moved to agent-flow's `docs/history/`, or the notebooks left local-only.** Rejected: agent-flow starts from the decisions only (ADR 0029), and local-only notebooks depend on a checkout no one uses.
- **Only ADR 0029's list cleaned, or a `matt-board show` kept so old blocks stay live.** Rejected: a memory that says "run /matt-flow" makes an agent fail after the Cutover, and a shim kept for old blocks contradicts removing the shim.

## Consequences

- **ADR 0029 is amended.**
  - The Cutover runs at a moment Bernardo chooses after new-flow-plugin's hand-back. "When no matt-board effort is live" is gone.
  - It gains three steps: confirm, then abandon the live efforts; turn every effort into a Legacy effort; and clean as this ADR says.
  - Step 5, the `board.` redirect, moves to ticket 16.
- **ADR 0030's Old Records is amended.** An old Record reads as a Legacy effort: Finished or Abandoned, on the Settled shelf, read-only. It is no longer assumed that no effort was live at the Cutover.
- **Before the Cutover:**
  - Main drops `subagent-rooms-lanes-2026-10-31` and copies its research 01 and 06.
  - The INDEX notebooks are committed into matt-board.
  - Each step that is hard to reverse takes Bernardo's consent.
- **The build carries:**
  - the Cutover's live-effort list and confirmation;
  - the Legacy effort view (chip, read-only, Mod-era fields hidden);
  - the rewrite of the ADRs' `.scratch/` citations to the archived repo;
  - the memory and skill rename pass.
- Terms: **Legacy effort** (new) and **Cutover** (revised) in `CONTEXT.md`.
- Facts: the room's read of `~/.local/state/matt-board/efforts/` through `matt-board show`, the matt-board repo's tracked `.scratch/` and its exclude file, `~/.claude/skills`, `~/.local/opt/matt-board/`, and the memories under `~/.claude/projects/*/memory`, all on 2026-12-11.
