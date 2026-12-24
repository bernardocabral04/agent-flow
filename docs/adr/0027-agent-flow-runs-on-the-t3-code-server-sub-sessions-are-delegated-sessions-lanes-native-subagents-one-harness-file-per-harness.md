---
status: accepted
ticket: decision:08 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 5)
date: 2026-12-11
amends: 0026 (main on any harness; Phase 1 verifies Claude Code CLI; a Sub-session on any harness), 0021 (the lane cap bounds dispatch)
---

# agent-flow runs on the T3 Code server: Sub-sessions are delegated sessions, lanes native subagents, one Harness file per harness

ADR 0026 settled what main, a room, a lane and an Orch are. It left this ticket to settle what they run on and how they are addressed. That covers launch, address, reports, a message mid-run, resume after a death, worktrees, the cap, the providers a lane may use, and the required and optional capabilities. Probes and source reads found:
- On Claude Code CLI 2.1.345, a room could run as a `claude --bg` session that main messages by name. But such a session parks after about 60 minutes idle, and then nothing can reach it. Each one also loads every user MCP server, at 0.7 to 0.9 GB (research 08a).
- In T3 Code 0.1.15, a `delegate_task` child is durable, shows inside its parent, takes messages by thread id, and may itself delegate. T3 unloads an idle child after 2 minutes and resumes it on its next message (research 08b).

Bernardo decided that a Sub-session is T3's delegated session, and that agent-flow depends on the T3 Code server.

## The decision

- **agent-flow depends on the T3 Code server.** Main is always a T3 thread. Phase 1 verifies **Claude in T3**. Codex in T3 becomes a main once it passes the same check, with no new decision. Claupit is no longer where main runs.
- **Invoked in a terminal.** `agent-flow:init` outside T3 first checks the T3 server, and stops if it is not running. It then offers to create the T3 session. On yes, it:
  1. runs `t3 project add` if the repo is not a T3 project yet;
  2. runs `t3 thread start` on the provider instance of the same Pool, with the same model, and `/agent-flow:init <args>` as the first message;
  3. prints the T3 link and stops.
- **A Sub-session is a T3 delegated session:** a `delegate_task` call made with `mode` async, `isolation:"shared"` and runtime full access. Its address is its thread id.
  - A room reports `OPEN` and `RESOLVED` with `t3_thread_send` `mode:"auto"` to its parent. It finds its parent with `t3_thread_read` on its own `T3CODE_THREAD_ID`.
  - Main sends `DECIDED` and `PENDING` with `t3_thread_send` to the room's thread id.
  - A room's turn end still wakes main, and main ignores it (ADR 0026).
- **A lane is a native background subagent by default.**
  - It is an Agent call **without `name`**: on the CLI with agent teams on, a `name` makes a teammate. The `description` is the lane's name, and its address is the `agentId`.
  - Its READY or BLOCKED report is its **final message**, which wakes its launcher as a task notification. Only a QUESTION mid-run uses `SendMessage` to main.
  - The launcher steers it and gives verdicts with `SendMessage` to the `agentId`, which resumes it if it has finished.
- **A lane on OpenAI** is a Sub-session: a `delegate_task` whose target is a Codex provider instance. It works in the lane's worktree, and runs one at a time while the Codex quota is shared. GPT leaves Claude Code: no GPT agent types run as Claude subagents.
- **An Orch is a Sub-session** launched like a room. Its brief says it may launch lanes, because T3's system prompt otherwise tells it not to.
  - Its lanes are its own native subagents, or its own Sub-sessions.
  - It reports to main with `t3_thread_send`.
  - While it waits on its children, its task stays `waiting_for_children` and main is not woken.
- **Helpers** stay one-shot native subagents with no conversation.
- **Worktrees belong to the flow** on every harness, as today: `git worktree add .worktrees/<ticket> -b feat/<ticket> <int-branch>`, with the path in the brief.
  - A child in `isolation:"shared"` starts in its parent's folder and `cd`s into the worktree.
  - The flow never uses a harness's own isolation, and it removes a worktree on merge.
- **Caps.**
  - The flow puts no cap on native subagents (lanes and helpers). The harness keeps its own.
  - An effort has at most **8 Sub-sessions open**, counting rooms, Orchs and lanes that are Sub-sessions, live or unloaded. The count comes from the Records.
- **Resume.**
  - A Sub-session resumes by its thread id: T3 continues a cut turn after a server restart, and resumes an unloaded thread on its next message.
  - A cut native lane is first tried by its `agentId`. If that fails, it is re-launched from its brief in its own worktree, where its edits survive.
  - On a change of main, the new main cannot adopt the old main's children. It re-launches every live room and lane as its own child, and the old threads are told to stop.
- **One Harness file per harness**, the same table of operations in each: launch, address, report, a message mid-run, resume, worktree, cap and capabilities.
  - `agent-flow:init` detects the harness and reads only its file, and each brief names the file to read.
  - The `agent-flow` command does only what a process outside the conversation can do.
  - The capabilities and the verified versions are declared in the file and proven by a probe that whoever maintains the plugin runs.
  - An unknown harness stops init. A version newer than the newest verified runs, with the Harness unverified banner.

### Required and optional capabilities (this ticket's part; ticket 09 adds the daemon's)

Required. If one is missing, init stops and names it:
1. The T3 Code server is running, and main is in a T3 thread (`T3CODE_THREAD_ID`, the `t3-code` MCP server).
2. Sub-sessions work:
   - `delegate_task` runs async, shared and full access;
   - `t3_thread_send` works both ways by thread id;
   - a child finds its parent with `t3_thread_read`.
3. Native background subagents: a launch, a message from the launcher by id, and the end of the run waking the launcher.
4. The flow's skills load in the harness: from the plugin in `~/.claude` for Claude, from `.agents/skills` for Codex (ticket 10).
5. A shell with git and the `agent-flow` command, and a runtime that never prompts.
6. The Board answers.

Optional. If one is missing, init says so at start and the Board shows it:
- a. Resuming a native subagent by its `agentId` after its thread was cut. This is unproven for Claude in T3; without it, the lane is re-launched from its brief.
- b. Sub-sessions on another provider (a Codex or Claude instance configured in T3).
- c. Steering a running Sub-session (`mode:"steer"`). Without it, a message waits for the next turn.
- d. Scheduled wake-ups (cron) in main: Claude has them, Codex is unproven. Ticket 09 decides whether this becomes required.

## Considered options

- **A Sub-session per harness, `claude --bg` on the CLI** (proved to work by research 08a). Rejected by Bernardo: a Sub-session is T3's delegated session. On the CLI it would park, unreachable, after an hour, cost 0.7 to 0.9 GB per room, and not show inside main.
- **On the CLI, a room as a native subagent answered only on the Board, or a teammate.** Rejected: the first loses the room as a conversation, and the second keeps the dependency on agent teams.
- **Init stopping in a terminal and telling Bernardo to open T3.** Rejected for the offer to create the T3 session.
- **Codex lanes from a CLI main through `codex exec`.** No longer needed, because main is always in T3.
- **Branches in every skill, or everything behind the command.** Rejected for Harness files. Branches cost characters in skills at their caps. The command cannot call `delegate_task`, which only a thread may call, and `t3 thread start` makes only top-level threads, rejected by ADR 0026.
- **Runtime Supervised, or `isolation:"worktree"` for rooms.** Rejected. Only a person approves a child's prompt, and nobody watches T3. A T3 worktree is never cleaned up, and its branch is renamed `t3/<slug>`, while a room writes to the effort's branch.
- **A lane also messaging main before it ends.** Rejected: the same text would arrive twice.
- **A self-test at every init.** Rejected: it costs a minute or two and tokens per init, and leaves T3 threads behind.
- **The 6-lane cap kept, a cap on live processes only, or a cap per box.** Rejected for no cap on native subagents and 8 open Sub-sessions per effort.
- **Always re-launching from the brief.** Rejected: T3 already resumes threads, and a room would lose context that is not in its Cards.

## Consequences

- ADR 0026 is amended:
  - "main on any harness with every required capability" becomes "main in a T3 thread on any provider that passes the check";
  - "Phase 1 verifies Claude Code CLI (Claupit)" becomes "Phase 1 verifies Claude in T3";
  - its Sub-session is T3's delegated session.
- ADR 0021 is amended: the lane cap is retired. A ticket is `DISPATCHABLE` when its owned files overlap no ticket with a lane and, for a lane that is a Sub-session, when the effort has fewer than 8 Sub-sessions open.
- The map's destination ("runs from Claupit as today") changes: Claupit only starts the T3 session.
- The skills drop `/tasks`, teammate names and `SendMessage` by name, and `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS` and `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` as prerequisites. They read their Harness file instead.
- Ticket 09 owns the rest:
  - the address shape in Records (thread id, `agentId`, harness);
  - the stamp that replaces `CLAUDE_CODE_SESSION_ID`, which T3 strips;
  - delivering Sends and ask answers;
  - liveness, the drill, the watchdog and the Secret Card.
- Ticket 10 installs the lane and room skills where Codex reads them (`.agents/skills`).
- In full access, settings `ask` rules and Claude's safety checks still wait for a person in T3, so a brief never asks for anything that triggers one.
- Facts:
  - research 08a: CLI `--bg` sessions, probed;
  - research 08b: the T3 v0.1.15 source;
  - research 01, 02 and 07a.
