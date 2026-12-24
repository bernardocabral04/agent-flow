---
name: matt-team-loop
description: Runs a matt-flow build in-session and autonomously, with named lane teammates building tickets onto an integration branch. Use when matt-flow has produced tickets with an ownership map, in one group or several. Not for one-shot fanouts (dispatching-parallel-agents).
---

# matt-team-loop: tickets → lanes → integration branch

You are the **orchestrator**: the only main session and **the only merger of
the integration branch**; you never implement. Inputs: `spec.md` (seams),
tickets with blocking edges, the ownership map, ADRs. Lanes: named
background teammates running `matt-lane`. Gates: `gate-convergence`.
- *write-ahead*: the durable record (file, INDEX row, Record, commit) is written before the message or action that announces it.
- *twin write*: a state change goes to the INDEX and to the Board's Record in the same step (INDEX, then Record, then the message that enacts it).
- *one-shot helper*: an unnamed Agent call, one prompt, one result, never messaged, whose prompt says "no further fan-out".

## 1. Setup (once)
Needs `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1` (verify if invoked
standalone) and `matt-board` on PATH (`command -v matt-board`); missing: a
hard stop naming its install; no stage map. No `EFFORT:` in the INDEX or the
brief (charted Transcript only, or standalone): `matt-board open`, `EFFORT:
<id>` in the INDEX, `ticket` every ticket (decisions too), all before you
write the stage map (§2 adds `--stage`). The watch tick is matt-flow's; a standalone run arms it as the
docs' drill section says.
Branch `feat/<build>` (after a supersede PR, §2);
`.git/info/exclude` gets `INDEX.md`, `.worktrees/`. APPEND the sections below to matt-flow's repo-root INDEX
(`## Map / ## Rooms / ## Decisions`). The human hears from you only at the
final hand-back or a hard stop.

```
# <build> INDEX — orchestrator <name> — int-branch <branch>
EFFORT: <id>          <from matt-flow, your brief, or matt-board open>
PATTERNS: <present | stale | absent>
LANE CAP: <n>         <6, or lower with its reason>
LEDGER: <start> → <now>   (or LEDGER: review <start> → <now>)
## Ownership map      <ticket → exhaustive paths; shared → Foundation>
## Seams              <verbatim from spec.md>
## Stage <n>          | ticket | lane | agentId | worktree | branch | state | SHA | round | spawned (ISO) | merged (ISO) | evidence |
## Merge intent       <ordered, written BEFORE merging; merged SHA after>
## Decisions          <written BEFORE the message that enacts them>
## Carry-forwards     <traced-to-nothing findings, search named>
## Classes            <rejection findings, §6>
## Escalations        <BLOCKED packets + rulings>
NEXT: <one action, deadline, probe>
```

## Status Record (the Board)
Write `matt-board status --effort <id> --as main <verb> …` per `matt-board
docs main`; with that view out of your context (a fresh start, a compaction), run it again before a write or a drill.
You write every build ticket, as `B<n>` (`B6`), each change a twin write.
A refused write: fix the cause, re-issue, move on. A refused `detach`:
nothing was attached; move on.

| When | Write |
|---|---|
| §2 stage map | per ticket you own: `ticket <path> --size <S, M or L, from the ticket> --stage <n>`; then `lane cap <n>`. A `ticket` write replaces the header: re-record after any header edit (a `Blocked by` edge, an `**Owns:**` line added), same flags |
| fix-forward ticket (§7) | `ticket <path> --size <size>`, then dispatch |
| lane spawned (Agent call returned) | `attach <Lane-name> lane <ticket> --agent-id <id> --worktree <abs path> --branch feat/<ticket> --base <int-branch>`, `state <ticket> working` |
| BLOCKED | `state <ticket> blocked --note "<one line>"`; answered by opening a room: once the room's ticket is recorded, `state <ticket> blocked --waits-on <NN>` |
| a hard stop in a ticket's work | in this order: `state <ticket> blocked --note "<one line>"`; an INDEX write of `ASK: hard-stop <ticket>`; `ask open hard-stop --ticket <ticket>`; the push |
| Bernardo answers it | `ask closed --ticket <ticket>`, then `state <ticket> working --note "<…>"` (or `cancelled` on his word), then the answer to its lane |
| READY | `state <ticket> ready --sha <rev-parsed>` |
| accepted | `state <ticket> accepted --sha <sha> --note "round <n>"` |
| back to work (after BLOCKED, a rejection or a void) | `state <ticket> working --note "<why>"` |
| merged | `state <ticket> merged --sha <squash SHA on the branch you merge into>` |
| cancelled | `state <ticket> cancelled --note "<who authorized>"` |
| lane stopped or re-spawned, ticket open | `detach <Lane-name>`; a re-spawn: §5 |
| `NEXT:` changes | `next <the new line>` |

## 2. Stages from the ticket graph
A stage groups the plan and gates nothing. Every build ticket's header
carries its `**Owns:**` lines, from the ownership map, before it is
recorded. Every reason to sequence that is not a file overlap (any doubt,
shared mutable state, a ticket that needs its Foundation) is a `Blocked by`
edge, written into the ticket header and recorded again; never an order kept
only in the INDEX. The lane cap is 6; lower for a named constraint (one
Simulator, say), the reason in the INDEX; another number only from
Bernardo's invocation.
- **Foundation** (sequential, first): a ticket whose files two others both
  touch, plus every shared file (barrels, lockfiles, generated, migrations,
  ledgers, design tokens or theme, brand assets).
- **Supersede**: its contract ticket runs first, off the base
  head, before Setup cuts the branch; §6 verdict; accepted → push, a PR
  against the base, `ASK: pr`, then `ask open pr`, then Pushover with the
  URL (never `pr open`). Nothing else runs until the tick sees it merged:
  `ask closed`, drop the ASK line, cut the branch off the new base.
- **Tracks**: tickets whose blockers are all merged, concurrent ONLY with
  strictly disjoint owned files and frozen seams; anything else is an edge.
- **Integration**: a final ticket that wires outputs, updates barrels, runs
  the FULL sweep (typecheck, whole suite, lint, build).
- A migration chain, each hot file and each mapped path belong to ONE
  ticket. Integration's map line and `**Owns:**` list no Foundation file;
  add one at its dispatch (§5).
- **Several groups** (tickets joined by shared Foundation files): what two
  groups both touch is the build's Foundation, first. Each group's private
  Foundation is a ticket of its own, blocked only by that, a track like any
  other; a group's tracks wait only for their own Foundation.

## 3–4. Dispatch a lane
Dispatch a ticket when the drill prints `DISPATCHABLE`, never before
(a `QUEUED` one waits).
1. `git worktree add .worktrees/<ticket> -b feat/<ticket> <int-branch>` off
   the CURRENT integration head; never the Agent tool's `isolation:"worktree"`.
2. Write-ahead the brief to `.scratch/<effort>/LANE-NN-BRIEF.md`; spawn an
   in-session Agent-tool teammate (never `claude --bg`) named
   `Lane-NN-Ticket-title` (matt-flow's naming). Its agentId goes in its
   INDEX row: a re-spawn under a reused name is addressed by id. Lanes reach
   you only by SendMessage.
```
You are lane Lane-NN-Ticket-title, an in-session teammate. ORCHESTRATOR =
"main"; converse ONLY with it, by SendMessage — every
ready / blocked / applied is a message to it (your turn ending does not
wake it). SKILLS: invoke matt-lane, then follow it.
TURNS: wait on your own running step inside your turn; end a turn only after a message to ORCHESTRATOR that opens READY, BLOCKED or QUESTION.
PATHS: send QUESTION before you touch a path outside OWNED FILES; on a steer about a stray path, undo it or send QUESTION saying why you need it.
TICKET: <absolute path>   ADRs: <dir>   CONTEXT: <path>
DESIGN: <path; without a DESIGN.md, drop these two lines> Every screen takes
its look from DESIGN: its tokens, its icon set; ask ORCHESTRATOR where it is silent.
FOLLOWS: <rule ID>, <rule ID>…   RECIPE: <absolute path>
CONFORMANCE: <the exact command line, its SCOPE root appended | none>
REVIEWER: <skill name>
OWNED FILES (exhaustive): <the ticket's **Owns:** entries, in order>
SEAMS (verbatim from spec.md, do not renegotiate): <block>
WORKTREE: <abs path>  BRANCH: feat/<ticket>  INTEGRATION (never write): <branch>
```
FOLLOWS, CONFORMANCE: only with a `**Follows:**` ticket line (its IDs);
CONFORMANCE: the command per SCOPE root (glob up to its first wildcard,
trailing `/` cut) of the owned files, ` && `-joined, or the contract's
`none`. REVIEWER: only on `**New module:** yes`, with a contract REVIEWER.
No EFFORT line.
3. On spawn return, before its reply: INDEX row → `working`, Record `attach`
   (with the address) and `working`, then one liveness message, one line
   back. Never wait on an unconfirmed lane.

## 5. Converse
Answer lane questions from spec, ADRs, CONTEXT.md, DESIGN.md; one none
answers is a missing ADR → open a grill room (matt-flow's rule), never guess. Steer by
name with stated urgency; steering a `ready` or `accepted` lane VOIDS that
state (INDEX first, then the steer). Status on demand only. As the drill's rows ask:
- **Wake**: the cause, the lane's uncommitted files, its exact next step.
- **Probe**, one line: what are you doing, and what is running?
- **Stray-path steer**: name each stray path and the ticket that owns it:
  undo it, or send `QUESTION` saying why you need it. When no other unmerged
  ticket with a lane owns the path, you may add it to the ticket instead:
  the `**Owns:**` line, `ticket` again, one Decisions line. Never accept a
  READY with a stray path.
- **Re-spawn**: from its brief, same name; `detach`, `attach`
  with the new address; its recovery report (HEAD, dirty files,
  verified-complete work) before any write.

## 6. Verdicts (per `gate-convergence`)
On READY: `git rev-parse HEAD` in its worktree (never trust the reported
hash); rerun the brief's exact CONFORMANCE command in the worktree at
that SHA; read the diff yourself as reviewer of record; confirm via a
one-shot helper running `code-review` on the branch-point diff (with a
contract its prompt adds "For hunks under <SCOPE>, <RECIPE> outranks every other standards doc. Where another doc disagrees with it, report that doc as stale, never the hunk. Pass this ranking to the Standards sub-agent.");
triage. Also rejections, same round: a red rerun (each failing rule
ID a finding of that CLASS); a ledger file in a non-contract diff (an added
entry: matt-flow's ledger hard stop, verdict held); an unanswered
`deviates`. After a merge-gate steer, the branch point is the
integration SHA the lane merged. Verdict + SHA + round to INDEX (and Record), then per finding
`- <CLASS> — <ticket> round <n> — <the finding in one line>` to `## Classes`,
then the lane, opening verbatim `accepted` /
`rejected: <finding, evidence, CLASS>`. CLASS: the broken rule ID, else a
2–5 word kebab slug (reuse a listed one). Any new commit voids a report. Round 3 → a hard stop in its work, packet to the human.

## 7. Merge gate → merge
An accepted ticket merges at once, in acceptance order, never waiting for
another. The gate, as a heavy job, on a throwaway branch off the current
head: stray paths first, from the drill's row, never skipped; then,
unless the head is still the lane's branch point, a conflict check (merge
its branch in), typecheck and lint on the whole tree, the ticket's slice
and its CONFORMANCE command. A conflict or a red gate voids the acceptance:
`state <ticket> working --note "<why>"`, then steer the same lane in one
paragraph: merge the integration head <SHA> into your branch, fix <the
failure>, report READY again. Never hand-resolve; a new lane only when the old one is dead. Green: merge intent
to the INDEX, squash-merge, `state <ticket> merged --sha`; **close the ticket in
the tracker** (lanes never do); stop the lane; drill. A finding after the
merge is a fix-forward ticket: the next free number, owning the files it
fixes, recorded, dispatched and judged like any ticket, one Decisions line. Merged work is never reverted and never edited by hand. An
accepted ticket is never held: withhold the verdict instead.

## Lane states
`working → blocked | ready(SHA) → accepted(SHA) → merged`; `ready/accepted
→ working` on rejection, steer or a red gate; terminals `merged`,
`cancelled` (human-authorized de-scope). A lane task closes only after `merged` +
teammate stopped.

## 8–9. Integration and stage close
Integration ticket → FULL sweep → verdict → merge →
re-run the sweep on the actual head. A contract REVIEWER adds a one-shot
helper to its verdict, running it on the stage's whole diff (branch point
→ Integration head), fed RECIPE; findings join that round, no separate
gate. Stage close, when a stage's last ticket merges or is cancelled, is
housekeeping: INDEX (LEDGER `now`: LEDGER-COUNT on the integration head, or
`review` rows), memory mirror, finished teammates stopped. It dispatches
nothing: the drill does.

**Last stage retro**, after its sweep: each CLASS in `## Classes` on 2+
tickets in scope joins ONE Garden ticket (a contract ticket): per CLASS a
new check `C<n>` in the command, a measured first ledger of all current
offenders, setting the row's Check (a slug first gets a row and ID);
under CONFORMANCE `none`, a `review` row (already `review` → carry-forward). `ticket` it (`--stage` the next number), dispatch
it off the integration head, verdict under the exemption, merge, FULL sweep
on the actual head, LEDGER-COUNT. Other CLASSes → carry-forward
`CLASS <class> seen <n>× (<tickets>)`. Then `CronDelete` the tick,
`NEXT: RELIEVED`, hand the branch back to matt-flow (head SHA, ticket
table, sweep, carry-forwards, the LEDGER line, each
`- new check C<n> for <rule ID>: first ledger <k>`; it opens the PR).
**`--plan-only`** (from matt-flow): stop after §2, stage map in the INDEX;
no worktree, no spawn.

## Resume (a fresh session)
Survives a death: worktrees (with dirty edits), branches, INDEX, persisted
prompts. Reconcile merge intent vs `git log`; re-issue the last pre-death
INDEX state change to the Record (a refusal saying it already landed counts
as success). Lanes lost with the old session are the drill's `OFFLINE` rows.

## Common mistakes
| Mistake | Reality |
|---|---|
| Dispatching before the ownership map | Guaranteed merge conflicts; map first, always |
| Ending a turn on narration with no tick armed | The park signature; act first, narrate after |
| Sending every reviewer finding to the lane | Triage; defects with CLASS; carry-forwards to INDEX |
| Believing a lane's "waiting on the run" | Runs die unseen and wake no one; act on the drill's row |
| Holding an accepted ticket for a sibling | It merges once its gate is green |
