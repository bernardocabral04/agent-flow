---
status: accepted
ticket: decision:09 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 7)
date: 2026-12-11
supersedes: 0008, 0011, 0010 (what ADR 0029 left of it: the real-CLI probe and the verified-versions list)
amends: 0006 (liveness), 0009 (what carries a Send), 0016 (where each fact comes from), 0019 (the drill runs only in the build; no tick rows; Orch rows), 0020 (Drill late and the ring only in the build; no tick rule; Main down), 0021 (DISPATCHABLE, as ADR 0027 put it), 0027 (required and optional capabilities)
---

# The daemon reaches the work through T3: the Mod retires, a thread id is the address, ask answers arrive as Bernardo's, and the Board rings main only when needed

ADR 0027 put main and every Sub-session in a T3 thread, and left this ticket to settle how the daemon sees and reaches them. Until now the **Mod** was the Board's only reach into Claude Code (ADR 0008, 0011). It delivered Sends, listed agents, reported main's turns and crons, and rang main. The drill also read Claude Code's files (ADR 0016, 0019, 0020).

Research 08b and 09a found this no longer holds in T3:
- The Mod links only interactive sessions (`mod/hooks/register.ts:210`), and a T3 thread runs through the Agent SDK.
- T3 closes an idle Claude process after 2 minutes, so a Mod link would lapse whenever main is idle.
- Codex has no Mods.
- T3 strips the inherited `CLAUDE_CODE_SESSION_ID`, though Claude sets its own again inside the thread (09a Q1).
- A `t3 thread send` reaches the model prefixed "this message came through T3 Code's tools, not from the user typing", and the model treats it as not Bernardo's (09a Q7, correcting 07a).
- A session cron fires in T3, but nothing outside can see it (09a Q6).

## The decision

- **The Mod retires.** The agent-flow plugin ships no hooks (ADR 0029). `mod/` is not ported. The link hub, its socket listener, its routes and its sync (`server/src/mod/`) give way to one module, the **T3 reach**.
- **The T3 reach is T3's WebSocket RPC**, from Phase 1:
  - it subscribes to thread state (`orchestration.subscribeShell`, `subscribeThread`) and sends with `orchestration.dispatchCommand`;
  - its token is a session the daemon issues itself on this box with `t3 auth session issue`, scopes `orchestration:read` and `orchestration:operate`;
  - the token is kept in `~/.config/agent-flow/` (0600), and the daemon renews it without a person.

  Only the T3 reach talks to T3. The `t3` CLI is not used for polling: each call writes two `auth_sessions` rows to T3's sqlite (09a Q3), and it cannot list child threads.
- **The address is a thread id.**
  - The `agent-flow` command stamps `T3CODE_THREAD_ID`, which both Claude and Codex in T3 have. It refuses without it ("run it from a T3 thread").
  - On Claude it adds `CLAUDE_CODE_SESSION_ID`, which equals the transcript's name and holds across unloads, for transcript reads.
  - Every Record's address is `{harness, threadId, claudeSessionId?}`:
    - main: its own thread;
    - a room or an Orch: its **own** thread, not main's;
    - `main-session` becomes `main-thread <id>` on a change of main;
    - `attach` gains `--thread` (for an Orch, or a lane that is a Sub-session), while a native lane keeps `--agent-id`, and it carries each agent's provider and model (ADR 0028; the shapes are the spec's).
  - A room belongs to its effort when its thread's `parentThreadId` is main's thread. This replaces the Lineage.
- **Liveness comes from the thread state T3 pushes:**

  | `status` (and fields) | Reads as |
  |---|---|
  | `running`, `starting`, `queued`, `preparing` | in a turn |
  | `idle`, `completed` | idle. An unloaded thread is invisible and does not matter: a message resumes it. |
  | `waiting`, or `pendingRequestCount` > 0 | waiting on a person in T3: Requires attention, with the thread's T3 link |
  | `failed`, `interrupted` or `cancelled` with no later run; archived; missing | offline |

  - `QUIET` reads `itemCount` unchanged for the quiet time.
  - An owed reply reads the thread's last assistant message.
  - A native lane is running while it is in its launcher's `pendingBackgroundTasks` (`kind:"subagent"`). Its steps come from its Claude transcript, through ADR 0016's module, unchanged.
  - A lane that is a Sub-session has a step running while its own `pendingBackgroundTasks` holds a `command`, `monitor` or `background_task`. There is no `/proc` scan for it.
- **Main down** is the T3 reach getting no answer from the T3 server, or main's thread being archived, missing or failed. **An idle main is not down.** The resume command becomes "Open in T3", the thread's link (ADR 0028).
- **Sends** go to the room's thread by `dispatchCommand`, headed `SEND N · from Bernardo on the Board · …`. A Send is still never consent (ADR 0009). `delivered` is written when T3 accepts the command. Delivery stays at least once, and the Send log stays the only queue. Each Send wakes main, as ADR 0026 accepted.
- **An answer to an ask reaches main as Bernardo's own message.**
  - It goes by `dispatchCommand` the moment he sends it (ADR 0028). T3 records every WebSocket dispatch as `createdBy:"user"` (`apps/server/src/ws.ts:2683-2688`), so it reaches the model with no T3 prefix, like a message he typed in T3.
  - Its text says who made it: `ANSWER <ask> · from Bernardo on the Board · created by agent-flow · <his words>`. For a Consent ask, the words are the option he held (ADR 0028).
  - Main acts on it only once `agent-flow ask pending` shows the same answer in the Board's ask log. The log decides, as ADR 0009 rules for Sends. A message the log does not hold, or a doubled one, changes nothing.
- **A Secret Card's value** goes to a 0600 file in a 0700 folder, `~/.local/state/agent-flow/secrets/<effort>/<ask>`.
  - It is never staged, never in the Send or ask log (which record only that a secret was stored), never in a push, and never in the message to main, which carries only the path.
  - Main reads it once, with `agent-flow secret take <ask> --to <destination>`. That writes the value to the destination (0600, or a pipe) and **deletes the file**. Main never prints it into its conversation, which T3 keeps.
  - The Card then says "deleted" and when. Replace stores a new value, and main is told again.
  - The daemon also deletes what is left of an effort's secrets when it finishes or is abandoned.
- **The drill runs only in the build**, from the first dispatch of a build ticket to the hand-back. Before that there is no drill, no ring and no Drill late, and the watchdog watches only Main down. T3 already wakes main on every room's turn end and failure (research 07a, 08b). A room whose thread failed shows as offline on the Board, with "Open in T3".
- **There is no watch tick.** Main arms no cron.
  - In the build, the Board rings main only when a drill row starts asking it for an action; an `UNKNOWN` row counts. The ring goes by `dispatchCommand` as `RING · from the Board · created by agent-flow · run the drill`.
  - No WebSocket client can create a message as `system`: T3 rewrites `createdBy` to `user`. So the ring, like an answer, names its maker in its text.
  - `TICK-MISSING`, `TICK-EXPIRING` and Drill late's tick rule are retired. Drill late keeps the ticket rule, plus "main took no turn 5 minutes after a ring".
- **Orchs.**
  - An Orch writes its own Status Record (writer `orch:`), stamped with its own thread.
  - Main's drill has one row per Orch: a Sub-session's diagnoses, plus `AWAITING-MAIN` on its `QUESTION`.
  - The Orch runs the drill for its group and acts on its lanes' rows. The Board rings an Orch as it rings main.
  - Drill late stays main's alone.
- **DISPATCHABLE** follows ADR 0027. A ticket is dispatchable when its owned files overlap no ticket that has a lane and, for a lane that is a Sub-session, when the effort has fewer than 8 Sub-sessions open. The count comes from the Records: rooms not resolved or dropped, Orchs whose group is not all merged, and Sub-session lanes not merged or cancelled.
- **The cap on the Board.** Main's live line (ADR 0020) always shows "Sub-sessions N of 8". A ticket `QUEUED` by the cap says so, in its detail and its chip: waiting for a free Sub-session.
- **Capabilities** (adding to ADR 0027's list):
  - Required: the T3 WebSocket RPC answers on the daemon's token, and a dispatched message reaches the model with no T3 prefix.
  - The probe in the Harness file proves both and lists the verified T3 versions. A newer T3 shows the Harness unverified Banner.
  - Optional capability d (scheduled wake-ups in main) is removed.
  - A missing optional capability shows as ADR 0028's neutral Banner.
- **Old Records.** At the Cutover (ADR 0029) no matt-board effort is live. Old Records keep their shape (`profileDir`, `mainSessionId`) and read as finished efforts only, with no liveness and no delivery.

## Open contradiction (for room 08)

T3's system prompt says *"Background agent: `delegate_task`, never a background `Agent`."* (`packages/provider-core/src/server/orchestrationInstructions.ts:5-14`). In probe 09a, Haiku refused five times. ADR 0027 makes a lane a native background subagent by default. If main's model follows T3, a native lane runs only in the foreground, blocking main, or becomes a Sub-session under the cap. This room sees both kinds of lane, so it does not depend on the answer. Bernardo chose to have main reopen room 08's lane default before the spec.

## Considered options

- **Keeping the Mod as an extra source for a Claude main.** Rejected: two paths for one fact, a link that lapses every 2 idle minutes, and Claude only.
- **The `t3` CLI for everything, behind a module, with WebSocket later.** Recommended by the room, but Bernardo chose WebSocket from Phase 1. The CLI writes to T3's sqlite on every call, cannot list child threads and has no events.
- **An ask answer as a slash command (`/agent-flow:answer …`), which T3 passes unprefixed.** No longer needed with WebSocket: it relied on a T3 parsing detail.
- **An ask answer as plain text with T3's "not the user" prefix.** Rejected: the model may refuse a consent it reads as not Bernardo's.
- **The ring created as `system`.** Asked for by Bernardo. Not possible: T3 stamps every client dispatch `user`.
- **A secret kept until main says it is placed, or for at most 24 hours.** Rejected by Bernardo: it is deleted on first read.
- **The Board as a tick every 15 minutes, main's own `CronCreate`, or a T3 `schedule_task`.** Rejected for rings only when needed. The cron works only on Claude and is invisible from outside. `schedule_task` cannot be listed by the daemon. A Board that is down already stops the flow (ADR 0026).
- **A drill from charting on.** Rejected by Bernardo: the room phases need none, because T3 wakes main on every room turn end.
- **Showing the cap only when it is reached, or leaving it to the spec.** Rejected: the count explains in advance why a room or a lane does not start.

## Consequences

- **ADRs 0008, 0011 and what was left of 0010 are superseded.** The `mod.sock` listener, the `heard` and `facts` reads, the Lineage and the real-CLI probe go. The Harness file's probe replaces the probe.
- **ADR 0006:** liveness is computed from the T3 reach, never recorded.
- **ADR 0009:** a Send is carried by `dispatchCommand`. The doorbell rule is unchanged, and now covers ask answers too.
- **ADR 0016:** the table of sources changes:

  | Fact | Was | Now |
  |---|---|---|
  | lane and room liveness; main's turn state | the Mod | the T3 reach |
  | step facts, native lanes | Claude transcripts | unchanged |
  | step facts, Sub-session lanes | `/proc` and transcripts | T3's `pendingBackgroundTasks` |
  | team roster; cron fallback | read | gone |

- **ADR 0019:** the drill runs only in the build; the tick rows go; Orch rows join.
- **ADR 0020:** Drill late and the ring apply only in the build, and the tick rule goes. Main down is watched always, and now includes "T3 not answering".
- **ADR 0021:** DISPATCHABLE as ADR 0027 put it.
- **ADR 0027:** two required capabilities are added and optional d is removed.
- The skills:
  - main's skill confirms every ask answer against the log;
  - main never prints a secret;
  - the lane and room skills drop `SendMessage` to main for `OPEN`/`RESOLVED`, which ADR 0027 already moved to `t3_thread_send`;
  - the watch-tick instructions go.
- The command gains `ask pending`, `secret take` and `main-thread`, and `room create` and `open` stamp the thread id.
- Terms in CONTEXT.md:
  - new: **T3 reach**;
  - retired: **Mod**, **Lineage**, **Watch tick**;
  - reworded: **Linked**, **Main down**, **Offline room**, **Offline agent**, **Delivered**, **Ring**, **Drill late**, **Harness unverified**, **Secret Card**, **Dispatchable**, **Queued**, **Drill**.
- Facts:
  - research 09a (probed on this box, T3 0.1.15);
  - research 07a, 08b and 01;
  - the T3 v0.1.15 source at `apps/server/src/ws.ts:2660-2700`, `orchestration-v2/ThreadManagementService.ts:90-113` and `packages/contracts/src/orchestrationV2.ts:102-112, 719-747`.
