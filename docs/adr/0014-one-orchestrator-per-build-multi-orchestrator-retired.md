---
status: accepted
ticket: none (Bernardo, 2026-10-31: "I think it'd safe to deprecate the multi-orch", then chose a flat matt-team-loop for builds of several groups)
date: 2026-10-31
supersedes: matt-flow's stage-6 switch to `matt-master-team-loop`
---

# One orchestrator per build; the multi-orchestrator loop is retired

matt-flow sent a build whose tickets fell into two or more groups to `matt-master-team-loop`. That loop put an `Orch-*` teammate over each group's lanes. A teammate cannot spawn named teammates, so every lane went through a `SPAWN` / `SPAWNED` relay from its Orch to main. In the month to 2026-10-31 it ran for one build, Seaview storefront-rework (2026-10-06 to 2026-10-10, 7 groups). That build left the loop for a review Workflow. Every other build that month ran `matt-team-loop`: 28 of the 31 sessions that spawned lanes. None has spawned an Orch since.

## The rules

- **matt-flow always invokes `matt-team-loop`.** The main session is the only orchestrator. Every lane reports to it, whatever the shape of the ticket graph.
- **Several groups are stages in that one loop.** Whatever two groups both touch is the build's Foundation and runs first. Each group's private Foundation is a ticket of its own, and only that group's tracks wait for it. The usual track rules decide what runs concurrently.
- **Stage size follows review load.** Every lane reports to main, so main sizes a stage by what it can review. It stages groups apart before raising the running-agent cap.
  _Amended 2026-11-10 by ADR 0021: a stage no longer gates a merge or a dispatch. What bounds the lanes running at once is the build's recorded lane cap (default 6), and a ticket gets its lane as soon as it is dispatchable._
- **`matt-master-team-loop` stays as a stub.** It says the loop is retired and points to `matt-team-loop`. It is hidden from the model. The installer only overwrites skills a profile already holds, so a deleted file would leave the old text live.

## Considered options

- **Groups one after another, each its own `matt-team-loop` run.** Rejected. It is the simplest to reason about, but it gives up concurrency between groups whose files are disjoint.
- **A Workflow per group.** Rejected. It drops the room, lane and gate protocol, and the Board's Status Records with them.
- **Remove the Board's Orch support too** (the `orch:` writer, `group`, `delegate`, the group swimlanes). Rejected. storefront-rework's history is written in those records, and the Board must still read and draw it.

## Consequences

- The `matt-flow`, `matt-team-loop` and `matt-status` skills drop every Orch, master and group-ledger path.
- The Board, its schema and `matt-board docs` are unchanged. Old efforts still render, and nothing new writes `--as orch:…`, `group` or `delegate`.
- Moving lanes and rooms from teammates to subagents gets easier: the Orch level was the part that depended most on teammate semantics. Subagent-to-subagent messages are synchronous, and the cron tools are missing.
