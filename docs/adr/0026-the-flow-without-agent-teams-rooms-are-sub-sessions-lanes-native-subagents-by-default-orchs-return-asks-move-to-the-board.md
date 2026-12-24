---
status: accepted
ticket: decision:07 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 10)
date: 2026-12-11
amends: 0001 (asks off the Board), 0003 (rooms as teammates; Transcript only), 0005 (a Send is never consent; the secret Card rejected), 0014 (one orchestrator per build), 0023 (a Transcript-only build)
---

# The flow without agent teams: rooms are Sub-sessions, lanes native subagents by default, Orchs return, asks move to the Board

The flow becomes a plugin that must run without Claude Code agent teams: from Claupit (Claude Code CLI) in Phase 1, and inside T3 Code (Claude through the Agent SDK, Codex and others) as the design target. Without teammates there is no `/tasks`, no named `SendMessage` between agents and no transcript Bernardo can type into for a plain subagent (research 02, F12). This ADR settles what main, a room, a lane and an Orch are, who talks to whom and where, and what the flow promises on a harness that lacks something. How each one runs (the substrate) is ticket 08's; how the daemon reaches it is ticket 09's.

## The rules

- **Main** is the conversation Bernardo invoked the flow in, on any harness that has every required capability. It is the effort's top orchestrator and owns its rooms and its PR. An effort may pass through several mains, one at a time, on different harnesses: a new main resumes it and re-launches from their briefs the rooms and lanes the old one left live (rooms replay their Sends).
- **A Sub-session** is a conversation of its own, with a composer Bernardo can type into, launched by main (or an Orch) for one ticket, on a harness and model its launcher chose, and reporting to its launcher. Where the harness allows, it shows inside its launcher's session (in T3, a `delegate_task` child shows as a card in the parent's timeline, with its own composer).
- **A room is always a Sub-session.** Bernardo answers on the Board or in the room's conversation; both land on the same Cards (ADR 0003's Transcript, now on every harness). A room asks only through its Cards and its Round's text and ends its turn; it never uses a harness's own ask-the-user prompt (`AskUserQuestion`, Codex's input request). Main may be woken each time a room ends a turn (in T3 a child always wakes its parent, research 07a); it ignores everything but `OPEN` and `RESOLVED`, as it does with teammates today.
- **A lane** is by default a native subagent of its launcher's harness, to spare the box; its launcher makes it a Sub-session when it wants another harness or model. Only its launcher talks to it: anything Bernardo types into a lane goes to the launcher as a `QUESTION`, and the lane does not act on it.
- **Main chooses each Sub-session's harness and model** per ticket, by default its own. Bernardo may pin a choice at invocation or on a ticket, and main follows it. A harness missing a required capability is never chosen, and main says why.
- **Helpers** stay one-shot native subagents, with no conversation of their own.
- **An Orch returns, as an exception.** In an effort too heavy for main alone, main makes a Sub-session the Orch of a Group of build tickets, and writes it in the plan. One level only: an Orch never makes an Orch. An Orch launches, judges and merges its own lanes under the same merge gate and owned files; only it talks to them, and only main talks to it. It never opens a room: it asks main, which does. The PR stays main's.
- **Bernardo's surfaces**: main's conversation (the invocation, asks, the hand-back), the rooms (on the Board or in their conversation), and the PR (merged on GitHub). Lanes and Orchs never talk to him; what they need reaches him as main's ask.
- **Asks move to the Board.** Each of main's asks (an FYI, a hard stop) is a Card of main's on the Board, pushed to his phone, answered on the Board or in main's conversation, landing on the same Card. An answer on the Board reaches main as a numbered Send and wakes it. A hard stop stops what it stopped before (ADR 0023).
- **An answer to an ask on the Board is Bernardo's own answer, consent included.** It must reach main as his own message in main's conversation, not as another agent's (ticket 09 decides how). The Board's edge (ADR 0005, Allowed devices only) is what guards it. A room's Send is still never consent; rooms never ask for it.
- **A credential is answered on a Secret Card**: masked, kept apart from the Send log in a file only Bernardo can read, and main receives only where it is. Only main's asks have one; a room never asks for a secret.
- **Transcript only is retired.** The flow and the Board ship as one plugin, so every effort has the Board; a Board that does not answer stops the flow, it is not a mode.
- **A harness that lacks a capability.** The flow keeps a fixed set of required capabilities: if one is missing, `agent-flow:init` stops and names it. Every other capability is optional: its absence is said at start and shown on the Board, never silent. Tickets 08 and 09 fix the list. Phase 1 verifies Claude Code CLI (Claupit), Phase 2 Claude in T3; Codex or another harness can be main once it passes the same check, with no new decision.

## Considered options

- **Main as the daemon, sessions as workers.** Rejected: the daemon would make judgement calls (verdicts, gates, the recovery ladder) a model makes today.
- **The Board as the only place to answer a room.** Rejected: T3 gives a room a composer for free, and Bernardo wants rooms as conversations.
- **Main relaying what Bernardo tells it to a room.** Rejected again: route, never relay.
- **A room as a separate top-level thread (in T3, `t3_thread_launch`)**, which wakes nobody. Rejected: it no longer shows as part of main's session, and main already ignores a room's turn ends.
- **Lanes always Sub-sessions, or always native.** Rejected for "native by default, Sub-session when needed": a native subagent is lighter on memory, and some work needs another harness.
- **Keeping ADR 0014 (one orchestrator), or deferring Orchs past Phase 1.** Rejected by Bernardo. ADR 0014's second reason, the `SPAWN`/`SPAWNED` relay because a teammate could not spawn teammates, is gone: a Sub-session can launch its own lanes.
- **Main alone merging every ticket, the Orch only judging.** Rejected: judging and merging is the load an Orch exists to take, and owned files never overlap between live lanes.
- **Asks staying off the Board, or display-only.** Rejected: Bernardo answers from the phone.
- **Consent and credentials only in main's conversation.** Rejected by Bernardo: everything is answerable on the Board.
- **A credential never typed as an answer** (the ask names where to put it, he answers "done"). Rejected for the Secret Card.
- **A harness's ask-the-user prompt, with the daemon learning to read and answer each.** Rejected: such a question is invisible to the Board, a plain message does not answer it (research 07a, F19), and it drags main in.
- **Only fully verified harnesses, or running anywhere and degrading silently.** Rejected for the required/optional rule.
- **An effort bound to the harness it was charted in.** Rejected: switching harness is the same case as re-launching after a death.

## Consequences

- ADR 0001's "asks off the Board" and its root-node rule are superseded: the Board shows and takes asks. ADR 0005's "a Send is never consent" now covers room Sends only, and a secret Card is accepted for asks.
- ADR 0003's rooms as teammates and its "Without the Board" paragraph, and ADR 0023's Transcript-only build, are retired.
- ADR 0014 is amended: one top orchestrator, with Orchs as an exception. The Board's Orch records (`orch:` writer, `group`, `delegate`) are written again, not only read.
- Ticket 08 picks each Sub-session's substrate per harness (in T3 a `delegate_task` child wakes its parent on every new turn; a top-level thread does not), and how a Board Send and an ask answer reach a Sub-session or main.
- Ticket 09 fixes the required and optional capabilities, delivers an ask answer as Bernardo's own message, stores Secret Cards, and watches Orchs and Sub-sessions.
- Ticket 12 draws main's Cards, the Secret Card and any extra confirmation before a consent answer.
- The skills drop every teammate, `/tasks` and `SendMessage`-by-name path, and add the rule that rooms never use a harness's ask-the-user prompt.
- Facts: research 07a (messages to T3 sub-sessions, probed) and room 07's reading of T3's UI source (`delegate_task` children show inside the parent session with their own composer; native subagents read-only; `t3_thread_launch` threads separate).
