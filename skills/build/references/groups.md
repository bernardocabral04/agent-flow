# Several Groups, and the Orchs that run them

Read this when the stage map has two or more Groups (tickets joined by shared Foundation files), or when the effort is too heavy for you to judge alone. Only main reads the "Orchs" part: an Orch never makes an Orch.

## Staging several Groups

- What two Groups both touch is the **build Foundation**: staged first and alone.
- Each Group's private Foundation is a ticket of its own, blocked only by the build Foundation, like any other ticket.
- A Group's other tickets wait only for their own Foundation, never for another Group's.
- One **build Integration** ticket comes last: the cross-Group wiring and the FULL sweep on the integration head. A Group's Integration is not a stage's Integration: with a pattern contract, the recipe is no Group's file, so the Planned step runs only at main's Integrations.

One judge holds every Group by default. Each Group's tickets still run under `build` as written.

## Making an Orch (main only)

Make a Sub-session the **Orch** of a Group only when the effort is too heavy for you: its Groups would keep more verdicts and merges waiting on you than you can give promptly. Write it in the plan: the stage map names each Orch and its Group, and one Decisions line says why. One level only.

An Orch launches, judges and merges its own lanes under the same merge gate and owned files, runs its Group's Integration, and talks only to you. Its lanes and Reviewers count against the effort's Sub-session cap.

### Its branch

1. After the build Foundation merges, cut `git worktree add .worktrees/<group> -b group/<group> <int-branch>` off the integration head.
2. The Orch is the only merger of `group/<group>`. Its lanes branch off it and merge into it.
3. You merge `group/<group>` into the integration branch when the Orch reports the Group done.

### Records, before the launch

- Per build ticket of the Group: `ticket <path>` with its size and stage, then `delegate <ticket> <Orch name>`. From then on only that Orch writes the ticket's state or records its header again. The build Foundation and the build Integration stay yours.
- Write the Group's **charter** to `<SCRATCH>/ORCH-<group>-CHARTER.md`: its tickets, its file set (exhaustive), the frozen cross-Group seams, its done. Review it as reviewer of record before the launch.

### Its brief

Write `<SCRATCH>/ORCH-<group>-BRIEF.md`, then launch it on the provider and model you chose, its task "Invoke `agent-flow:orch` and follow it. Your Harness file: <path>. Your brief: <path>.". Drop each line whose condition (in parentheses) fails:

```
You are Orch-Group-title, an Orch. Invoke agent-flow:orch and follow it.
HARNESS: <abs path of harness/<harness>.md>
EFFORT: <id>
HELPERS: may launch a foreground helper
LAUNCH: you may launch Sub-sessions: your Group's lanes and their Reviewers
GROUP: <title>   ATTACHED TO: <the Group's Integration ticket>
ROOT: <repo root>   SCRATCH: <root>/.scratch/<feature>
CHARTER: <abs path>
GROUP FILE SET (exhaustive): <paths>
SEAMS (verbatim from spec.md, do not renegotiate): <block>
SPEC: <path>   ADRs: <dir>   CONTEXT: <path>
DESIGN: <path>  (a DESIGN.md exists)
PATTERNS: <abs path of the contract>  (with a pattern contract)
PINS: <Bernardo's pins on this Group's tickets | none>
GROUP WORKTREE: <abs path>  BRANCH: group/<group>  INTEGRATION (never write): <int-branch>
INDEX: <SCRATCH>/groups/<group>/INDEX.md
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
```

The Orch finds you through its own thread; no brief names its launcher.

On the launch's return: its INDEX row, then `attach` it as `orch` of its ATTACHED TO ticket with its thread and the fields `agent-flow docs main` lists. If that ticket is cancelled while the Group still works, attach the Orch to another open ticket of its Group.

### Serving an Orch

Your drill has one row per Orch. Its lanes' rows ring the Orch, never you. An Orch's turn ends often, as its lanes report to it: a turn end whose last message opens neither `READY`, `BLOCKED` nor `QUESTION` is the Orch at work, and you leave it.

- **QUESTION**: answer from the spec, ADRs, CONTEXT.md and DESIGN.md. When it asks for a room, or none of them answers, open the room as `init` says and send the Orch the room's ticket number, so it records its ticket blocked on it.
- **BLOCKED** carries, per stopped ticket, what only Bernardo can answer: an Escalation's packet, the ledger hard stop's packet, or another hard stop of `build` §4. The Orch already recorded the ticket `blocked`; its state stays the Orch's to write. For an Escalation, write its packet to file and record it as the gates reference says. Then `ask-open` the ask naming the ticket (its kind as `build` §4 says), and the notebook line `ASK: <kind> <ask id> <ticket>` with the id it printed (the ledger stop answered Allow or Refuse; an Escalation with the gates reference's options). On Bernardo's answer (from `agent-flow ask pending`): close the ask as `init`'s Asks say (the `## Decisions` line, `ask-closed`, then drop the `ASK:` line), and send the ruling to the Orch's thread.
- **READY** is the Group done: its head SHA, ticket table, FULL sweep on the Group head, its Integration verdict with the Reviewer's, its `## Classes`, `## Unreviewed` and carry-forward lines. Run the merge gate on `group/<group>`, as a heavy job where the repo's instructions name one: its paths against the GROUP FILE SET; then the conflict check, typecheck and lint on the whole tree, the tests of the Group's owned files, and its tickets' CONFORMANCE commands. Red: steer the Orch as `build` §7 steers a lane. Green: merge it into the integration branch, copy its Classes, Unreviewed and carry-forward lines into your INDEX, then `detach` and archive the Orch and remove its worktree.
- **A re-spawn** only when its thread is gone: from its brief, `detach`, then `attach` the new thread to an open ticket of its Group.
