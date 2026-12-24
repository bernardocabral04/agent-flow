---
status: accepted
ticket: drill effort, decision ticket 06 (`https://github.com/bernardocabral04/matt-board/blob/main/.scratch/drill/issues/06-early-merge-and-early-dispatch.md`); accepted by Bernardo on 2026-11-10 (Sends 1 to 3)
date: 2026-11-10
amends: 0014 (stage size follows review load), 0015 (early dispatch was out of scope), 0019 (`AT-BARRIER` has no case left; what `ACCEPTED-UNMERGED` and `DISPATCHABLE` mean)
---

# A ticket merges when accepted and is dispatched when clear; the stage barrier is retired

matt-team-loop built in stages. No ticket of a stage merged until every ticket of that stage was accepted, cancelled or superseded (the **barrier**). Main then preflighted the complete merge sequence once and merged serially. The next stage's tickets were dispatched at stage close. The liveness-drill proposal asked to loosen both: merge an accepted ticket early, and dispatch a ticket whose blockers are merged early, with a free-text `HELD` line in the INDEX for the exceptions.

This ADR goes further than the proposal. The barrier is removed, and so is the stage as a gate. Nothing is held by a note.

## What the Records showed

Measured on the Status Records of 32 efforts, 2026-10-01 to 2026-11-10: 1,350 merged build tickets, 1,024 of them merged inside a stage. The scripts are in `https://github.com/bernardocabral04/matt-board/tree/main/.scratch/drill/room-06/`.

| Fact | Number |
|---|---|
| Accepted tickets that waited for a sibling's acceptance | 510 of 1,024 (49%) |
| That wait, in active time | median 15 min; 184 over 30 min; 39 over 2 h |
| Dependent tickets whose blockers could have merged 15+ active minutes sooner | 245 of 1,084 (23%) |
| Tickets with merged blockers held 15+ active minutes behind an earlier stage's remaining merges | 94 of 1,194 (8%) |
| Acceptances voided before the merge | 30 (3%) |
| Voided by a red test, typecheck or lint once work combined | at least 14 |
| Voided by a textual conflict | 6 |
| Voided by a late finding or a steer | 6 |
| Whole-stage re-plans, or a `superseded` state | 0 |
| Lanes with a ticket at once, typical; peak per effort | 2 to 3; median 6, highest 14 |
| Main's review time per READY | 2 to 4 min at every load, 9 or more lanes included |

- **The barrier's one power is voiding an accepted ticket before anything lands.** Its re-plan of a whole stage was never used. On every recorded conflict, main reconciled one ticket onto the other.
- **A gate at each merge catches the same conflicts.** Of the 10 conflicts whose note names the sibling, 8 would have gone the same way: the sibling was already merged, or the voided ticket was the later one.
- **Stalls inflate the waits.** On 2026-11-09, B16 and B18 waited 3 h and 10 h because B17 was stalled. The drill removes that part. The direction of the gain is certain and its size is not.
- **Merging early saves wall-clock only together with dispatching early.** A stage still ends when its slowest ticket is accepted. The gain is the later ticket that starts sooner.

## The rules

**Merge**

- **An accepted ticket merges at once.** It never waits for another ticket's acceptance. Several accepted tickets merge one at a time, in acceptance order, with the merge intent written to the INDEX before each.
- **The merge gate runs first,** on a throwaway branch off the current integration head. It is a conflict check, then typecheck and lint on the whole tree, plus the ticket's slice and its CONFORMANCE command (the ones its READY names). Main runs it through `heavy`. It is skipped when nothing merged since the lane branched: that tree is the one the READY already proved.
- **A conflict or a red gate voids the acceptance.** The same lane merges the integration head, named by SHA, into its branch, fixes and reports READY again. A lane merges the integration branch only on that steer. A new lane takes over only when the old one is dead.
- **A finding after the merge becomes a fix-forward ticket.** Main opens it itself: the next free build number, with the files it fixes as its owned files. It is recorded, dispatched and given a verdict like any ticket, and noted in the INDEX Decisions. Merged work is never reverted and never edited by hand.
- **`superseded` leaves the skill.** The Board's vocabulary keeps it, so older efforts still read.

**Dispatch**

- **A build ticket gets its lane as soon as it is dispatchable:** its blockers are merged, it has no lane, its owned files overlap no unmerged ticket that has a lane, and the build is below its lane cap. Its worktree is cut from the current integration head.
- **Owned files are declared in the ticket header,** as `**Owns:**` lines written at stage 5 from the ownership map. `matt-board status ticket` parses them as it parses `Blocked by`, and records them on the `ticket` op. The INDEX map and the lane brief copy from the ticket.
- **An entry is a repo path, or a directory ending in `/`.** No globs. Two entries overlap when they are equal or one is a directory holding the other, so overlap is an exact test. When two ready-to-start tickets overlap each other, the lower number goes first.
- **A build ticket with no owned files is never dispatchable.** The field is optional in the schema, so older Records still read. The drill reports such a ticket as needing its `**Owns:**` lines.
- **Containment.** The drill compares each lane's branch diff and dirty files (from the worktree, branch and base that `attach` records, ADR 0016) with its ticket's owned files. A path outside them needs action, while the lane still works.

**Waiting**

- **There is no HELD line and no hold op.** A ticket waits for exactly one of four recorded facts: a blocker edge, a file overlap, the lane cap, or an open ask.
  _Amended 2026-11-11 by ADR 0023: the open ask that makes a ticket wait is a `pr` ask, an `fyi` ask or a hard stop that names no ticket. A hard stop that names a ticket stops only that ticket._
- **Every reason to sequence that is not a file overlap is a `Blocked by` edge.** matt-team-loop §2 writes it into the ticket header and records the ticket again. This covers "any doubt → sequential", shared mutable state, and a ticket that needs its Foundation.
- **An accepted ticket is never held.** Main withholds the verdict instead.

**The lane cap**

- **Main records the lane cap at the stage map,** with a new main-only Status op. It counts tickets that are working, blocked or ready. Accepted tickets do not count: they merge at once.
- **The default is 6,** and it applies when none is recorded. Main may lower it for a named constraint (one Simulator, heavy suites), with the reason in the INDEX. Another number comes from Bernardo's invocation.

**What stays**

- **A stage groups the plan and gates nothing.** The stage map, `--plan-only` and the Board's swimlanes keep it. Stage close keeps its housekeeping (the LEDGER count, the memory mirror, stopping finished lanes) when a stage's last ticket merges or is cancelled.
- **The Integration ticket is unchanged.** It is a ticket blocked by what it wires, and its FULL sweep reruns on the actual head. It covers what a slice cannot see.
- **A contract PR still stops the whole build** (ADR 0015). Nothing is dispatched before the integration branch is cut.
- **Steering an accepted lane still voids the acceptance.** The window is now only the merge gate.

**What the drill computes.** ADR 0019 names the drill's rows and left three of them to this ADR's stage rule. They now read:

| ADR 0019's row | Under this ADR |
|---|---|
| `ACCEPTED-UNMERGED` | every ticket that is accepted and not merged. Its action reads "run the merge gate and merge". |
| `AT-BARRIER` | has no case left: there is no barrier. |
| `DISPATCHABLE` | a ticket that is dispatchable as defined above. Its action is "dispatch off the current head". |

A ticket that is ready to start and not dispatchable asks for no action. The drill prints why it waits: the overlapping paths and the ticket that holds them, or the lane cap.

Two conditions ask for action and have no row in ADR 0019:

| Condition | Action |
|---|---|
| A build ticket with no lane and no owned files | add its `**Owns:**` lines and record it again |
| A lane's branch or dirty files outside its owned files | steer the lane back inside its owned files, or reject its READY |

Their diagnosis names, their place in ADR 0019's order and whether they count on its recovery ladder are not settled here. Ticket 04 closed before this ADR, so they go to the spec, or back to ticket 04 if main reopens it.

_Amended 2026-11-10 by ADR 0022 (decision ticket 10): the two conditions are `OWNS-MISSING` and `STRAYED`, and a ticket that is ready to start and not dispatchable is `QUEUED`. The merge gate checks for stray paths first, and never skips that check. Main may add a path to a ticket's owned files during the build, when no other unmerged ticket with a lane owns it. A lane on a ticket with no owned files holds every dispatch until main adds them._

## Considered options

- **Leave both out of this effort and decide later on cleaner data.** Rejected. It was this room's first recommendation, and it rested on keeping the effort small. Judged on correctness, the barrier's protection mattered in under 1% of merges, while about half of all accepted tickets waited behind it.
- **Merge early only when it unblocks another ticket.** Rejected. It keeps the right to void where merging buys nothing, but it leaves two merge paths and the re-plan path nobody used.
- **Early dispatch with main judging overlap from the INDEX.** Rejected. The one dangerous judgement (is this ticket clear of every running lane?) would stay in prose. A ticket dispatched onto a file a running lane owns fails late, at a merge.
- **A conflict-only merge gate.** Rejected. At least 14 of the 30 voided acceptances were red checks on combined work. With lanes cut from every intermediate head, a red head spreads.
- **The FULL sweep before every merge.** Rejected. It is one whole suite per ticket, and lanes running suites in parallel is what exhausted the box's RAM.
- **A new reconciliation lane that supersedes the acceptance** (the old text). Rejected. `superseded` was never written in 1,350 merged tickets. The notes show the same lane reconciling, which keeps its context and the ticket's one identity.
- **Owned files passed by a flag, with the INDEX map as the source.** Rejected. Two copies drift, which is why ADR 0004 parses blockers from the header and never retypes them.
- **Globs in owned files.** Rejected. Whether two globs overlap cannot be decided exactly, so the check would have to guess.
- **A `HELD` line in the INDEX** (the proposal). Rejected. The drill has no source for a line main writes there (ADR 0016), and ADR 0004 rejected free-text states.
- **A `hold` Status op.** Rejected. Every real reason to wait traces to a ticket that has not merged, and the graph already draws that edge. A hold with no ticket behind it can be forgotten.
- **No lane cap, or a default of 8.** Rejected. Without a cap the harness limit (20 agents, shared with every lane's helpers) fails a helper spawn at the worst moment. 6 is the median peak of 32 efforts and leaves room for two helpers per lane.

## Consequences

- `skills/matt-team-loop/SKILL.md`: §2 writes every order as an edge and records the lane cap; §7 becomes the merge gate and gets shorter; the lane states and the Status table lose `superseded`; "the next stage's first action" at stage close becomes a dispatch whenever a ticket is dispatchable.
- `skills/matt-lane/SKILL.md`: the lane merges the integration head into its branch when main's steer names the SHA, and never otherwise.
- `skills/matt-flow/SKILL.md`: stage 5 writes `**Owns:**` lines on every build ticket.
- The Status Record gains an optional owned-files field on the `ticket` op and a lane-cap op. Both stay within the current schema version, following the Pattern draft's OP rules. `command/src/ticket-header.ts` parses the new lines.
- The changed §2 and §7 need eval scenarios before they ship.
- The Board's "ready to start" is unchanged. Dispatchable is the drill's stricter fact, and whether the Board shows it is for tickets 05 and 09.
- A merged ticket can no longer be voided. A late finding costs a fix-forward ticket and a cold lane, where it used to cost a steer to a warm one. The Records put that at 6 cases in 1,024.
- The terms Owned files, Dispatchable, Lane cap, Merge gate and Fix-forward ticket are in CONTEXT.md, and Stage is reworded.
