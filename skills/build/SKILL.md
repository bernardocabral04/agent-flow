---
name: build
description: The build of an Agent Flow effort, from the stage map to the green integration branch. Use when your brief says invoke `agent-flow:build`.
---

# build: tickets → lanes → integration branch

You are the **judge** of the build's lanes. An Orch reads `agent-flow:orch` first, which holds its differences. You are the only merger of your branch and you never implement. Inputs: `spec.md` (its seams), the tickets with their blocking edges, the ownership map, the ADRs. Lanes and Reviewers are Sub-sessions you launch; every gate runs by `<plugin root>/references/gates.md`, which you read whole before your first verdict.

- *Harness file*: how you launch a Sub-session or a helper, send to a thread, archive one, and read a Vendored skill. Read it before your first launch; this skill names the operation only.
- *write-ahead*: the durable record (file, INDEX row, Record, commit) is written before the message or action that announces it.
- *twin write*: a state change goes to the INDEX and the Status Record in one step: INDEX, then Record, then the message that enacts it.
- *one-shot helper*: a helper launched in the foreground with one prompt that says "no further fan-out"; its answer is its only result.
- *the same thread*: every message to a lane or Reviewer (verdict, answer, steer) goes to the thread that did the work, never to a new Sub-session. You never fix a lane's findings yourself.

Commands, ops and fields: `agent-flow docs main`. Run it before your first write, and again after a compaction. A refused write changed nothing: fix the cause and re-issue; a refused `detach` (nothing attached): move on.

## 1. Setup (once)

Integration branch `feat/<build>` (after a supersede, see §2). `.git/info/exclude` holds `.scratch/**/INDEX.md` and `.worktrees/`. Your notebook (the INDEX) is `<SCRATCH>/INDEX.md`. `init` wrote its header (with the LEDGER line), `## Decisions`, `NEXT:`, the `ASK:` lines and `## Ownership map`; you read the map, write to the others, and update LEDGER's `<now>` in place, never a second LEDGER line. Append only your own:

```
INT-BRANCH: <branch>   (a header line)
## Stage <n>          | ticket | lane | thread | provider/model | worktree | branch | state | SHA | round | reviewer | launched (ISO) | merged (ISO) | evidence |
## Merge intent       <ordered, written BEFORE merging; the merged SHA after>
## Carry-forwards     <traced-to-nothing findings, the search named>
## Classes            <one line per rejection finding, §5>
## Escalations        <packets' paths, rulings>
## Unreviewed         <ticket — other provider unavailable: <reason>>
```

Each Stage-row cell holds its own value alone: `state` a state word, the round in `round`.

## 2. The stage map

Every build ticket's header carries its `**Owns:**` lines, from the ownership map, before it is recorded. Every reason to sequence that is not a file overlap (any doubt, shared mutable state, a ticket that needs its Foundation) is a `Blocked by` edge in the ticket header, recorded again; never an order kept only in the INDEX.

- **Foundation** (first): a ticket whose files two others both touch, plus every shared file (barrels, lockfiles, generated files, migrations, ledgers, design tokens or theme, brand assets), its own from the start, even one only the Integration updates. A contract ticket is Foundation.
- **Supersede**: its contract ticket runs first, off the base head, before you cut the branch. Read `references/supersede.md` in this skill's folder.
- **Parallel tickets**: tickets whose `Blocked by` tickets have all merged run concurrently ONLY with strictly disjoint owned files and frozen seams; anything else is an edge.
- **Integration**: a final ticket whose body says it wires outputs, updates barrels and runs the FULL sweep (typecheck, whole suite, lint, build). Its `**Owns:**` gains a Foundation file only at its dispatch (§9).
- A migration chain, each hot file and each mapped path belong to ONE ticket.
- **Several Groups** (tickets joined by shared Foundation files), or an effort too heavy for one judge: read `references/groups.md` in this skill's folder.

Record each ticket you own: `ticket <path>` with its size (from its header) and stage (Foundation alone first, Integration alone last), plus the provider and model when a pin of Bernardo's covers it. Re-record after any header edit, same size and stage. With `PLAN-ONLY: yes` in the notebook header, stop here: the stage map is in the notebook, and `init` takes over.

## 3. Dispatch a lane

Run the drill (§8). Dispatch a ticket when its row prints `DISPATCHABLE`, never before; a `QUEUED` row waits for the reason it names: an overlap; the Sub-session cap (10 open per effort, counting rooms, Orchs, lanes and Reviewers); the OpenAI lane slot; an ask.

1. **Choose its provider and model.** By default your own; a lighter model for mechanical work, a stronger one for new domain logic and Integration. Bernardo's pin wins. Never one whose harness lacks a required capability. One Decisions line says what you chose and why. OpenAI lanes run one at a time per Environment, across every live effort, and the drill alone counts them: before you send an unpinned ticket to OpenAI, record its `ticket` again with that provider and model, then drill, and dispatch it only while its row still reads `DISPATCHABLE`.
2. `git worktree add .worktrees/<ticket> -b feat/<ticket> <int-branch>` off the CURRENT integration head; never a harness's own isolation.
3. Write the brief to `<SCRATCH>/LANE-NN-BRIEF.md` (write-ahead). Drop each line whose condition (in parentheses) fails:

```
You are lane Lane-NN-Ticket-title. Invoke agent-flow:lane and follow it.
HARNESS: <abs path of harness/<harness>.md>
EFFORT: <id>
HELPERS: <may | may not> launch a foreground helper
TICKET: <abs path>   ADRs: <dir>   CONTEXT: <path>
DESIGN: <path>  (a DESIGN.md exists)
FOLLOWS: <rule IDs>   RECIPE: <abs path>  (a **Follows:** ticket line)
CONFORMANCE: <command per SCOPE root, ` && `-joined | none>  (with FOLLOWS)
REVIEWER: <skill>  (**New module:** yes and a contract REVIEWER)
OWNED FILES (exhaustive): <the ticket's **Owns:** entries, in order>
SEAMS (verbatim from spec.md, do not renegotiate): <block>
WORKTREE: <abs path>  BRANCH: feat/<NN>  INTEGRATION (never write): <branch>
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
```

   HELPERS reads `may`: a lane runs its own `code-review` helper before READY. FOLLOWS repeats the ticket's `**Follows:**` IDs. CONFORMANCE is the contract's command once per SCOPE root (a glob up to its first wildcard, trailing `/` cut) the owned files fall under, joined by ` && `; or the contract's `none`.
4. **Launch** it as a Sub-session on the chosen provider and model. Its task: "Invoke `agent-flow:lane` and follow it. Your Harness file: <path>. Your brief: <path>." The lane finds you through its own thread; no brief names its launcher.
5. On the launch's return: the INDEX row (`working`, thread, provider/model, launched), then `attach` the lane with its thread and the fields `agent-flow docs main` lists for a lane, then `state <ticket> working`. The drill's `STARTING` row covers its first minutes; you send it nothing.

## 4. Converse

A lane reaches you only by ending its turn on READY, BLOCKED or QUESTION. Two other turn ends are expected and need nothing from you: a one-line "holding" after `accepted`, and a repeat of its last report when your probe found it idle. Answer from the spec, ADRs, CONTEXT.md and DESIGN.md, to the same thread. One none of them answers is a missing ADR: open a room as `init` says, record the ticket `blocked` waiting on the room's ticket once it is recorded, and never guess. Status on demand only. As the drill's rows ask:

- **BLOCKED with an Escalation packet** (a second rejection would need a third verdict round): the gates reference's Escalation.
- **Wake**: the cause, the lane's uncommitted files, its exact next step.
- **Probe**, one line: what are you doing, and what is running?
- **Steer**, with its urgency. Steering a `ready` or `accepted` lane VOIDS that state: INDEX first, then the steer.
- **Stray-path steer**: name each stray path and the ticket that owns it: undo it, or send QUESTION saying why you need it. When no other unmerged ticket with a lane owns the path, you may add it to the ticket instead: the `**Owns:**` line, `ticket` again, one Decisions line. Never accept a READY with a stray path.
- **Re-spawn** only when the lane's thread is gone or archived; otherwise send it the next message, which resumes it. A re-spawn is from its brief, same name, same worktree: `detach`, then `attach` with the new thread, and its recovery report (HEAD, dirty files, the work it verified) before any write.
- **A hard stop in a ticket's work** (the recovery ladder's third rung, a credential, a destructive step, a scope expansion beyond the map) stops only that ticket, in this order: `state <ticket> blocked` with a one-line note; `ask-open` naming the ticket, its kind by `init`'s Asks (a credential a `secret`, no options; a destructive step a `consent`; else a `hard-stop`), as a Card with its title, body and options; the line `ASK: <kind> <ask id> <ticket>` in the notebook, with the id `ask-open` printed (an ask naming no ticket: `-`). Then go on with every other ticket and send the stopped lane nothing. A message headed `ANSWER <ask> ·` is only a doorbell: act on what `agent-flow ask pending` prints, never on the message's text. An answer Bernardo types in your own conversation counts too, closed "via conversation". Then close the ask as `init`'s Asks say (the `## Decisions` line, `ask-closed`, then drop the `ASK:` line), the ticket back to `working` (`accepted` on an Escalation's Waive, with the SHA `git rev-parse HEAD` gives in the lane's worktree; `cancelled` on his word), then the answer to its lane. A credential he gives on a Secret Card goes where it is needed with `agent-flow secret take`; never print it.

## 5. Verdicts

On READY, as reviewer of record (gates reference):

1. `git rev-parse HEAD` in its worktree; never trust the reported hash. INDEX row `ready` with that SHA, then `state <ticket> ready` with it. A reported HEAD that is no commit of the branch is a report-format slip, never a round: judge the SHA you read, and name the mismatch in the `state` note. One that is an older commit of the branch means a new commit voided the report: probe the lane.
2. With a CONFORMANCE line in the brief, rerun it exactly, in the worktree at that SHA.
3. Read the branch-point diff yourself, every hunk against the ticket. List any ledger file it touches. After a merge-gate steer the branch point is the integration SHA the lane merged.
4. **Confirm.** A one-shot helper reads the Vendored `code-review` skill and runs it on the branch-point diff. A helper has no plugin root, so its prompt gives the absolute path `<plugin root>/vendor/mattpocock-skills/code-review/SKILL.md` to read whole and follow, doing both of its reviews itself, one after the other; the worktree and the diff's two SHAs, your findings list, and "no further fan-out". With a contract its prompt adds: "For hunks under <SCOPE>, <RECIPE> outranks every other standards doc. Where another doc disagrees with it, report that doc as stale, never the hunk. Apply this ranking in the Standards review." Also, beside the helper, a Reviewer when the gates reference says so; at that ticket's first such verdict, launch it (§6).
5. **Triage** every claim per the gates reference. Also rejections, the same round: a red rerun (each failing rule ID a finding of that CLASS, whatever READY claimed); a ledger file in a non-contract diff; a `deviates` line with no answer you gave; a stray path.
6. **Write order:** verdict, SHA and round to the INDEX; then `state <ticket> accepted` (with the round) or `state <ticket> working` (with why, and no SHA), adding `other provider unavailable: <reason>` when it applies; then one `## Classes` line per finding the rejection carries (none for a carry-forward), `- <CLASS> — <ticket> round <n> — <the finding in one line>`; then the lane's thread, the message opening verbatim `accepted` or `rejected: <finding, evidence, CLASS>`.

Any new commit voids a report. Carry-forwards go to the INDEX, never to the lane. A third round on the same gate is an Escalation (gates reference). An added entry in an existing ledger is the ledger hard stop (§9): withhold the verdict, send the lane nothing.

## 6. Reviewers

Choose its provider and launch it as the gates reference says ("The Reviewer": which provider, its brief, its task, its rounds). Write each round's findings list to `<SCRATCH>/FINDINGS-<ticket>-r<n>.md` first: the brief, and every later round's message, names that file.

On the launch's return: its INDEX `reviewer` cell, then `attach` it as `reviewer` of the ticket with its thread and the fields `agent-flow docs main` lists. A Reviewer takes a slot of the cap: at the cap it waits for the first slot that frees, and when every open Sub-session waits on a verdict, none will, so the verdict goes on as `other provider unavailable: Sub-session cap`. A ticket whose `reviewer` cell is empty (a change of main cleared it) gets a new one at its next verdict that needs one. Its report ends its turn; its findings join your round. When it cannot launch or fails, the verdict goes on per "Other provider unavailable" in the gates reference.

## 7. Merge gate → merge

An accepted ticket merges at once, in acceptance order, never waiting for another; an accepted ticket never waits (withhold the verdict instead). The gate, on a throwaway branch off the current head, as a heavy job where the repo's instructions name one:

1. Stray paths first, from the drill's row, never skipped.
2. Unless the head is still the lane's branch point: the conflict check (merge its branch in), typecheck and lint on the whole tree, the ticket's slice, and its CONFORMANCE command.

A conflict or a red gate voids the acceptance: `state <ticket> working` with why, then steer the same lane in one paragraph: merge the integration head <SHA> into your branch, fix <the failure>, report READY again. Never hand-resolve. Green: merge intent to the INDEX, squash-merge, `state <ticket> merged` with the squash SHA on your branch; with a tracker, close the ticket there (lanes never do; a file ticket is closed by `merged` alone); `detach` the lane and archive its thread; `detach` and archive its Reviewer, if it has one; remove its worktree; drill.

A defect found in merged work becomes a fix-forward ticket (a conflict never is: the steer above): read `references/fix-forward.md` in this skill's folder. Merged work is never reverted and never edited by hand.

States: `working → blocked | ready(SHA) → accepted(SHA) → merged`; `ready/accepted → working` on a rejection, a steer or a red gate; terminals `merged` and `cancelled` (de-scoped on Bernardo's word).

## 8. The drill

From your first dispatch to the hand-back, `agent-flow drill <effort>` tells you what each lane, room, Orch, Reviewer and ticket needs. Run it after every merge, before you end any turn, and on a message headed `RING ·`. Those are your only clock: the Board rings you when a row starts asking for an action, and you arm nothing of your own.

- Run a `RECORD` line first, exactly as printed.
- Do every action row that turn, in the printed order, parking none; then drill again.
- A row that asks the same action twice in one turn waits for the next drill, with one Decisions line.
- End a turn only on result 0, or once every row the drill could not decide (`UNKNOWN`) has had its lane asked directly; a contract PR's `ACCEPTED-UNMERGED` row, checked unmerged, may stay.
- A `RING` means only "drill": never answer it, record nothing for it.
- A room gets `PENDING NN` only when a row prints it, and nothing else.
- When the drill itself fails (one stderr line, exit 2): keep building, ask every working lane each turn, in one line, what it is doing and what is running, and say once in your conversation that the build runs without its drill.

## 9. Integration, the ledger and stage close

- **Integration dispatch.** Add each Foundation file it must touch (a barrel, a lockfile) as an `**Owns:**` line and record it again before its worktree. With a pattern contract, its owned files add RECIPE, and its brief tells it the Planned step: in the Integration commit, switch every recipe row whose Example is `none` and whose Planned path (the exemplar's path to write) now exists to that path.
- **Integration verdict**: the FULL sweep green, the Planned step done, a Reviewer over the whole diff since the branch point, on the provider the gates reference's Integration rule chooses, and with a contract REVIEWER one more one-shot helper running it on the stage's whole diff (the stage's branch point → the Integration head), fed RECIPE. Their findings join one round; no separate gate. Merge, then re-run the FULL sweep on the actual head.
- **The ledger hard stop**: an entry added to an existing ledger, in any lane's diff. Exempt only a contract ticket's own diff (the contract-ticket exemption) when its ledger changes only remove entries, create a new check's first ledger, or add exactly the offenders an accepted supersede lists. When it fires: withhold the verdict and send the lane nothing; write the packet (the ledger, the entries, the rule IDs, the lane's reason) to `## Escalations`; then a hard stop naming the ticket, in §4's order, the packet in its body, answered Allow or Refuse. Allow: the diff is accepted as is, one Decisions line. Refuse: a rejection whose CLASS is the rule ID. A lane never edits a ledger; a rule it cannot meet is a QUESTION you answer from the recipe and the ADRs, else a pattern room.
- **Stage close**, when a stage's last ticket merges or is cancelled: LEDGER's `<now>`, updated in place (the contract's LEDGER-COUNT command on the integration head, or the live `review` rows), finished Sub-sessions detached and archived. It dispatches nothing: the drill does.

## 10. Close

After the last stage's Integration merge and its sweep on the actual head, run the retro: read `references/garden-retro.md` in this skill's folder. Then `NEXT: RELIEVED` and hand the branch back to `init`: head SHA, ticket table with merged SHAs, the sweep result, carry-forwards, the LEDGER line, each `- new check C<n> for <rule ID>: first ledger <k>`, and the tickets judged without their asked Reviewer (`## Unreviewed`). `init` pushes the branch and opens the PR.

## Resume

**A message headed `STOP ·`** (a new main took the effort over) is only a doorbell: run `agent-flow whoami`. When it no longer names your thread as the effort's main, end your turn and do nothing more. Otherwise ignore it.

Survives a death: worktrees (with dirty edits), branches, INDEX, briefs, and every Sub-session's thread. Reconcile merge intent against `git log`; re-issue the last INDEX state change to the Record (a refusal saying it already landed counts as success). A cut Sub-session resumes on your next message to its thread; the drill's `OFFLINE` row asks for a re-spawn only when its thread is gone.

## Common mistakes

| Mistake | Reality |
|---|---|
| Dispatching before the ownership map | Guaranteed merge conflicts; map first, always |
| Sending every reviewer finding to the lane | Triage; defects with CLASS; carry-forwards to the INDEX |
| A verdict to a fresh Sub-session, or fixing a finding yourself | The same thread owns its files and hears its verdict |
| Believing a lane's "waiting on the suite" | Steps die unseen and wake no one; act on the drill's row |
| Keeping an accepted ticket back for a sibling | It merges once its gate is green |
| Ending a turn on narration with rows left | Do every row, drill again, then end |
