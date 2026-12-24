---
status: accepted
ticket: decision:13 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 9)
date: 2026-12-11
amends: 0027 (a lane is a Sub-session; the Sub-session cap; required capability 3 and optional capability a), 0030 (liveness: `waiting`; native-lane liveness), 0021 (DISPATCHABLE), 0016 (step facts of native lanes)
---

# Every lane is a Sub-session: native subagents are only helpers, the Sub-session cap is 10, a lane reports by ending its turn

ADR 0027 made a lane a native background subagent by default, addressed by its `agentId`. T3's system prompt for Claude says: *"Subagents: use your native tool … (Claude `Agent`, `run_in_background:false` …). … Background agent: `delegate_task`, never a background `Agent`."* (`packages/provider-core/src/server/orchestrationInstructions.ts:12`). For Codex it says `spawn_agent, then wait`. So T3 accepts native subagents only in the foreground, and wants all background work in its own threads. In research 09a, Haiku refused five times, but those messages came through `t3 thread send`, prefixed as "not from the user".

Research 13a probed it the way the flow would run:
- A T3 Claude thread on Sonnet 5.5 launched a native background `Agent` on the first try when the order came from a skill invoked by a slash command.
- The lane's end woke main, and `SendMessage` to the finished lane's `agentId` resumed it.
- One T3 Claude thread costs about **795 MB**, mostly MCP servers from `~/.claude`: chrome-devtools about 324 MB and playwright about 220 MB. A native lane runs inside main's process and adds almost nothing.
- While the lane ran, main's thread read `status:"waiting"` with `pendingRequestCount:0`.

Bernardo weighed both: a native lane is cheap, but goes against T3; a Sub-session is robust, but costs memory and a slot. He chose robustness.

## The decision

- **Every lane is a Sub-session** of its launcher: a `delegate_task` with `mode` async, `isolation:"shared"` and runtime full access, on the provider and model its launcher chose, whether main runs on Claude or Codex.
  - It works in its own worktree, `cd`-ing into `.worktrees/<ticket>` (ADR 0027).
  - Its address is its thread id.
  - An Orch's lanes are the Orch's own Sub-sessions.
  - OpenAI lanes still run one at a time while the Codex quota is shared (ADR 0027).
- **A native subagent is never a lane.** The flow uses native subagents only for **helpers**: one-shot, in the foreground (`run_in_background:false`), as T3 asks. A lane or an Orch launches a helper only when its brief says it may, because T3 tells every child to start no subagents unless its task says to.
- **The Sub-session cap is 10 per effort** (was 8), counting rooms, Orchs and lanes, live or unloaded. A helper counts against no cap of the flow's.
- **A lane reports by ending its turn.**
  - READY, BLOCKED and QUESTION are always the last message of one of the lane's turns. The turn's end wakes its launcher.
  - The launcher answers and gives verdicts with `t3_thread_send` to the lane's thread, and the lane goes on in the same thread.
  - A lane never messages its launcher mid-turn.
  - Main's skill overrides two T3 prompt rules for lanes. A verdict always goes back to the same lane, never to a new `delegate_task`. Main never fixes a lane's findings itself, because it never edits a lane's owned files.
- **A cut lane resumes by its thread id.** T3 continues a cut turn after a server restart, and resumes an unloaded thread on its next message. A lane is re-launched from its brief only when its thread is gone.
- **Memory stays as it is for now.** A working lane costs about 800 MB, about 8 GB at the cap of 10. The build measures it. The known remedy is a T3 Claude instance for lanes that starts without the chrome-devtools and playwright MCP servers (about 250 MB a lane). It changes T3's settings, and it is unproven that T3 passes those launch arguments through.
- **Liveness, as ADR 0030's table now reads:**

  | Thread state | Reads as |
  |---|---|
  | `pendingRequestCount` > 0 | waiting on a person in T3: Requires attention, with the thread's T3 link |
  | `waiting`, `pendingRequestCount` 0 | idle with work in the background (commands, monitors, children), never Requires attention |

  The other rows of ADR 0030's table are unchanged.

## Considered options

- **A native background lane by default, falling back to a Sub-session if main refuses or the Harness probe fails.** This was the room's recommendation; it saves about 800 MB and a slot per lane. Rejected by Bernardo for robustness:
  - it goes against T3's prompt, which a later T3 may harden;
  - T3 cancels cut native subagents on a restart (`orchestration-v2/ProviderRuntimeRecoveryService.ts:795-797`), and resuming them by `agentId` is unproven;
  - native lanes die with main's process;
  - Codex in T3 has no background native subagents, so a Codex main would need the other path anyway;
  - the drill would keep two lane paths.
- **A native background lane always, a Sub-session only on another provider** (ADR 0027 as written). Rejected for the same reasons, and it has no way out when the model refuses.
- **A native lane in the foreground.** Rejected. Main blocks until every lane in the batch ends, which brings back the stage barrier ADR 0021 retired. Meanwhile main answers no ask, takes no Send and runs no drill, and a lane's QUESTION waits for the whole batch.
- **The cap kept at 8, or 8 for lanes only with rooms and Orchs outside it.** Rejected by Bernardo for 10 in total.
- **A lane instance without the heavy MCP servers now.** Deferred: the worst case fits on the box, and the instance needs its own proof.
- **A QUESTION sent mid-turn with `t3_thread_send`, the lane working on.** Rejected. Ending the turn gives one path for all three reports and no doubled message, and a waiting lane is unloaded, costing no memory.

## Consequences

- **ADR 0027 is amended.**
  - "A lane is a native background subagent by default" becomes "every lane is a Sub-session".
  - Required capability 3 (native background subagents) is removed. Capability 2 (Sub-sessions) covers lanes.
  - Optional capability a (resuming a native subagent by `agentId`) is removed.
  - The cap is 10 Sub-sessions per effort.
  - A lane's report is the last message of its turn, not its final message as a subagent. `SendMessage` to main for a QUESTION goes.
  - Helpers stay one-shot native subagents, in the foreground.
- **ADR 0030 is amended.**
  - In the liveness table, `waiting` alone no longer reads as waiting on a person.
  - The native-lane rows go: "a native lane is running while it is in its launcher's `pendingBackgroundTasks`" and its transcript steps. Every lane is read like any Sub-session, and its steps come from its own `pendingBackgroundTasks`.
  - `attach --agent-id` is no longer needed for lanes. `--thread` addresses every lane.
  - "Sub-sessions N of 8" on main's live line becomes "N of 10".
- **ADR 0021 is amended:** a ticket is DISPATCHABLE when its owned files overlap no ticket with a lane and the effort has fewer than 10 Sub-sessions open.
- **ADR 0016 is amended:** the row "step facts, native lanes: Claude transcripts" goes.
- **The drill loses its native-lane branch** when it is ported: today's `server/src/liveness/drill/live.ts:130-163`, `harness-files.ts:181-192` (lane transcripts) and `diagnose.ts:484-488, 620`.
- **The Harness files.** Their probe no longer proves native background subagents. The Codex file notes that `codex-personal` accepts only `openai/`-prefixed model ids.
- **ADR 0029's carry is proven** (research 13a): a T3 Codex thread ran a Codex plugin skill (`$onion-lasagna-kit:onion-lasagna`), injected as a `<skill>` block, and its `T3CODE_THREAD_ID` is set.
- Terms in CONTEXT.md: **Lane**, **Sub-session cap**, **Lane cap** (retired), **Offline agent** and **Dispatchable** reworded.
- Facts: research 13a (probed on this box, T3 0.1.15, Claude Code 2.1.345), research 09a and 08b, and the T3 v0.1.15 source cited above.
