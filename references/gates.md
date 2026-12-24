# Gates

The one set of gate rules for every Agent Flow role (ADR 0036, 0037). A **gate** is any point where work is judged before it moves on: a spec, the tickets, a lane's diff before READY, a verdict on a READY, an Integration verdict. Your Role skill says when you stand at one; this file says how every gate runs. How to launch a helper or a Sub-session, or send to a thread, is in your Harness file.

A **one-shot helper** is a native helper launched in the foreground, as your Harness file says: one prompt, which says "no further fan-out", and one result; it is never sent a message.

## Who does what at a gate

- **Reviewer of record**: the agent answerable for the gate's result. The author, for its own artifact (a lane for its diff before READY, main for its spec and tickets). The **judge**, for a verdict: main for its lanes, an Orch for its own.
- **Confirming review**: what the reviewer of record consults after its own review. By default the judge's one-shot helper running the Vendored `code-review` skill, on whatever provider the judge runs. A lane still runs its own `code-review` helper before READY.
- **Reviewer**: a Sub-session on another provider that confirms one ticket's verdicts (below).

A defect a confirming review finds that your own review could have found is a process failure: record it as one (the judge: a `## Decisions` line in the INDEX; a lane: in READY's self-review findings), never as a routine round.

## The gate, in order

1. **Review.** Read the artifact against its requirements the way a reviewer will, and write your findings list. Fix each finding, then hunt its siblings across the whole artifact: fix the **class**, not the instance. Done when every requirement of the ticket (or spec) traces to its code and its proving test, or to a finding.
2. **Consult.** Run the confirming review with a prompt that carries your findings list and what you fixed.
3. **Triage** every claim against the real artifact:
   - **blocker**: it traces to a requirement, test, seam or invariant of the artifact's ticket or spec. Fix it class-wide.
   - **reviewer error**: refute it with evidence, and record it.
   - **carry-forward**: it traces to none of them. Record it with the requirement search that came up empty, and do not act on it. "Non-blocker" is never a label for a traced finding.
4. **Resolve** every blocker, or put it to whoever you answer to with its evidence and get an explicit "proceed as is".
5. **Pass.** Record the round count beside the verdict (the judge: in the INDEX and the Status Record; a lane: in READY).

## The two-round budget

A **round** is one consult plus one fix cycle on findings about the artifact. A report-format correction (a missing SHA, a missing field) is a steer, never a round.

- **Round 1** finds defects; each is fixed class-wide, then consulted again.
- **Round 2**'s consult names the round-1 findings, checks their fixes, and flags only blockers beyond them. A blocker first seen in round 2 is fixed class-wide and self-reviewed; the gate passes on your review, the fix and its unconfirmed status recorded. No third consult on it.
- **A third round on the same gate is an Escalation.** It is never run silently.

## Rejecting someone else's work (the judge)

A rejection carries each finding with its evidence and its CLASS: the broken recipe rule ID, else a lowercase kebab-case slug of two to five words naming the defect family (reuse a listed one). It reads `rejected: <finding, evidence, CLASS>`. Carry-forwards go to the INDEX, never into the rejection.

## The Escalation

A gate that would need a third round stops for Bernardo. Only main asks him.

- **The packet** is valid only with all four:
  1. your findings list, per round;
  2. the reviewer's findings, per round;
  3. the class-fix evidence, per finding;
  4. one diagnosis: **reviewer drift** (new, unrelated findings each round), **spec ambiguity** (the requirement admits both readings), or **missing self-review** (round-1 findings were catchable in step 1; send the step-1 review you should have done with it).

  Every diagnosis, spec ambiguity included, is this hard stop for Bernardo, never a room: the gate has already spent its rounds.
- **A lane** sends it to its launcher as BLOCKED, the packet in the report.
- **An Orch** holds a lane's packet, or its own, in its INDEX `## Escalations` first (write-ahead), then passes it to main as BLOCKED, the packet in the report.
- **Main** writes the packet to `<SCRATCH>/ESCALATION-<ticket>-<gate>.md` before anything else (write-ahead) and records that file as a Document. Then, in this order: `state <ticket> blocked` (for an Orch's ticket the Orch already wrote it), `ask-open` a hard stop naming the ticket, and the notebook line `ASK: hard-stop <ask id> <ticket>` with the id it printed. The hard stop's Card:
  - title: `<ticket> — the gate does not converge (round 3)` (ADR 0036's literal title);
  - body: the diagnosis in one line, a table of rounds (round, own findings, reviewer's findings, fixed), and the packet's path;
  - options: Waive (accepted as is, his words recorded verbatim in the `## Decisions` line that closes the ask), One more round, Re-scope (in his words), Cancel the ticket; he may answer in his own words.
- Only that ticket stops; the rest of the build goes on.
- **On his answer**: close the ask as `init`'s Asks say (the `## Decisions` line, `ask-closed`, then drop the `ASK:` line), then the ticket's state: `accepted` on Waive, with the SHA `git rev-parse HEAD` gives in the lane's worktree; `working` on One more round or Re-scope, `cancelled` on Cancel. For an Orch's ticket, main sends the ruling to the Orch, which writes the state.

## The Reviewer

A Reviewer is a Sub-session the judge launches on **another provider** than the one that wrote the work, to confirm a ticket's verdicts. A provider is whose model runs; your Harness file names each provider's instances.

- **When:**
  - Bernardo pinned one, at invocation or on the ticket;
  - the judge chose one for a risky ticket;
  - always at every Integration verdict, over the whole diff since the branch point (the Group's for an Orch, the build's for main), beside the contract's REVIEWER.

  Spec and ticket gates get one only when Bernardo asks. At a verdict none of these covers, the judge's helper confirms alone; at one they cover, the helper still confirms beside the Reviewer.
- **Which provider**: a Reviewer Bernardo pinned runs where his pin says. Otherwise the judge chooses it this way, whatever its own provider:
  - per ticket: not the provider the ticket's lane ran on;
  - at Integration: not the provider most of the diff's tickets ran on; on a tie, not the judge's.
- **Its model**: on the judge's other provider, the one the Harness file's "Review on another provider" names; on the judge's own provider, the judge's own model. The judge may choose another and says why.
- **One per ticket.** Launched at the ticket's first verdict that needs one. The same thread confirms every round of that ticket, so round 2 checks round 1's findings from its own memory: send each later round to that thread, never to a new Sub-session (unless a change of main archived it: `build` §6).
- **It reads and never edits**, talks only to its judge, and reports by ending its turn. Anything Bernardo types into it goes to the judge as a QUESTION.
- **It holds a slot** of the effort's Sub-session cap until it is archived. The judge detaches and archives it when its ticket merges or is cancelled.
- **Its findings** join the judge's round and are triaged like any confirming review's.

### Launching a Reviewer

The judge writes its findings list for the round to a file, then the brief to `<SCRATCH>/REVIEW-<ticket>-BRIEF.md`, then launches the Reviewer as a Sub-session on an instance of the chosen provider, as the Harness file's "Launch" says (its "Review on another provider" applies only when that provider is the judge's other one), its task "Invoke `agent-flow:review` and follow it. Your Harness file: <path>. Your brief: <path>.". Drop each line whose condition (in parentheses) fails:

```
You are the Reviewer of ticket NN. Invoke agent-flow:review and follow it.
HARNESS: <abs path of harness/<harness>.md>
EFFORT: <id>
TICKET: <abs path>   ADRs: <dir>   CONTEXT: <path>
DIFF: <branch-point SHA>..<SHA> in <worktree abs path>
FINDINGS: <abs path of the judge's findings list for this round>
RECIPE: <abs path>  (the ticket has FOLLOWS; RECIPE outranks every other standards doc for its SCOPE)
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
```

- **At Integration**, TICKET is the Integration ticket and DIFF runs from the branch point to the Integration head.
- **At the spec or tickets gate** (only when Bernardo pinned one), the same template with `ARTIFACT: <abs path>` in place of DIFF. No build ticket is recorded yet, so the Reviewer attaches to the map's lowest-numbered ticket, the NN of its first line; TICKET reads the map, `<SCRATCH>/MAP.md`, at the spec gate, and the spec, `<SCRATCH>/spec.md`, at the tickets gate. The spec gate's Reviewer and the tickets gate's are two Sub-sessions, each attached, detached and archived on its own; the same pin covers both.
- **Every later round** goes to the same Reviewer thread as one message naming the new DIFF (or ARTIFACT) and the new FINDINGS file; the brief is never rewritten. The Reviewer numbers its own rounds: the brief is round 1, each such message one more.

## Other provider unavailable

The chosen provider is unavailable when the instance you would launch the Reviewer on shows any condition your Harness file lists for an instance (missing, disabled, not authenticated, an error, a failed launch, a spent quota), whichever provider you chose. Then:

1. The verdict goes on with the judge's helper. Nothing waits on Bernardo for it.
2. The verdict's Status Record write carries `other provider unavailable: <reason>`, so the ticket shows it on the Board.
3. The judge lists the ticket in the INDEX `## Unreviewed` section; the PR lists every ticket judged without its asked Reviewer.

A Reviewer that fails mid-ticket counts the same: the next round goes on with the helper.
