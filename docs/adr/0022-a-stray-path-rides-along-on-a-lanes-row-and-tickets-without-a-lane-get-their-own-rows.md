---
status: accepted
ticket: decision:10 (drill); accepted by Bernardo on 2026-11-10 (Sends 1 and 2)
date: 2026-11-10
amends: 0019 (the lane table, a table for tickets without a lane, the effort table, one threshold, main's order, the recovery ladder), 0021 (the merge gate gains a check; owned files may grow; a lane on a ticket with no owned files holds every dispatch)
---

# A stray path rides along on a lane's row, and tickets without a lane get their own rows

ADR 0021 made owned files (`**Owns:**` lines) the basis of dispatch and gave the drill two conditions that ask main for action: a build ticket with no owned files, and a lane whose branch or uncommitted files leave its owned files. ADR 0019 had closed before it and has no row for either. ADR 0021 also left `AT-BARRIER` with no case, and said that a ticket which is ready to start and not dispatchable prints why it waits, without saying where.

This ADR names the rows, places them and says what main does. A **stray path** is a path that a lane's branch or uncommitted files change and that is outside its ticket's owned files.

## The rules

### Lanes

`AT-BARRIER` leaves the lane table. Two rows join it, just above `OK`. The order is now:

`UNKNOWN`, `LINGERING`, `STARTING`, `OFFLINE`, `READY-UNREVIEWED`, `BLOCKED`, `REQUIRES-ATTENTION`, `ACCEPTED-UNMERGED`, `AWAITING-MAIN`, `UNATTENDED-STEP`, `STALLED`, `QUIET`, `OVERRUN`, `OWNS-MISSING`, `STRAYED`, `OK`.

| Diagnosis | When | Main's action |
|---|---|---|
| `OWNS-MISSING` | in a turn, nothing else wrong, and its ticket has no owned files | add the ticket's `**Owns:**` lines, from the lane's branch and uncommitted files, and record it again |
| `STRAYED` | in a turn, nothing else wrong, and it has a stray path that main has not steered about within the steer grace | steer the lane |

- **A stray path has its own row only when the lane is otherwise fine.** On every earlier row the stray paths ride along: the row lists them in its reason, and its own action covers them.

  | Row | What its action does with the stray paths |
  |---|---|
  | `OFFLINE` | the re-spawn brief names them |
  | `READY-UNREVIEWED` | main never accepts a READY with a stray path: it rejects, or first adds the path |
  | `BLOCKED`, `AWAITING-MAIN` | the reply carries the steer |
  | `UNATTENDED-STEP`, `STALLED` | the wake carries the steer |
  | `QUIET`, `OVERRUN` | the probe or the question carries the steer |
  | `ACCEPTED-UNMERGED` | the merge gate refuses (below) |
  | `REQUIRES-ATTENTION` | listed only; the answer to the lane carries the steer when it comes |

  A ticket with a lane and no owned files rides along the same way.
- **The steer.** One message that names each stray path and the ticket that owns it, and says: undo it, or send `QUESTION` saying why you need it.
- **Main may add a stray path to the ticket's owned files** when no other unmerged ticket that has a lane owns it. Main adds the `**Owns:**` line, records the ticket again and writes one INDEX Decisions line. A path that an unmerged ticket with a lane owns is never added: the lane undoes it. A ticket without a lane that owns the same path then waits by the overlap rule.
- **A lane asks first.** A lane that needs a path outside its owned files sends `QUESTION` before it touches it.
- **The steer grace is 30 min.** After a steer the paths ask for nothing more for 30 min: the row reads `OK`, with the paths and "steered" in its reason. It guards a lane that is still undoing, or inside a long tool call.
- **The merge gate checks for stray paths first.** That check is never skipped, also when the head has not moved. A stray path voids the acceptance like a red gate: the same lane fixes it and reports READY again.
- **What counts.** The lane's branch against the base it forked from, plus its changed, staged and untracked files. Ignored files never count. Paths that arrived by merging the integration head on main's steer never count. A rename counts under both names. It is checked while the ticket is working, blocked, ready or accepted.
- **When the drill cannot read a lane's files** (no worktree, branch or base on record, or git fails), a lane that would otherwise be `OK` is `UNKNOWN`, and the reason names the missing fact. When the lane's address is missing, the action is to attach the lane again with it. On earlier rows the reason says "owned files not checked".
- **A lane on a ticket with no owned files holds every dispatch.** It exists only in a build begun before this ships, or when a lane was spawned against ADR 0021's rule. Until main adds the lines, no other ticket is dispatchable, because overlap with it cannot be tested.

### Tickets without a lane

A build ticket that has no lane and is not merged or cancelled gets a row from this table. The first match wins. `DISPATCHABLE` moves here from the effort table.

| # | Diagnosis | When | Main's action |
|---|---|---|---|
| 1 | `OWNS-MISSING` | it has no owned files | add its `**Owns:**` lines and record it again |
| 2 | `DISPATCHABLE` | it is dispatchable (ADR 0021) | dispatch it off the current head |
| 3 | `QUEUED` | it is ready to start and not dispatchable | none; the row names the overlapping paths and the ticket that holds them, the lane cap, or the ask that stops the build |

- **`OWNS-MISSING` applies at once,** also while the ticket's blockers are open. Main names the files from the ownership map or the ticket's text. It never asks Bernardo: a wrong guess shows later as a stray path.
- **`DISPATCHABLE` is printed only for tickets that can all start together.** Where two ready-to-start tickets overlap each other, or fewer slots are free under the lane cap than tickets, the lower numbers are `DISPATCHABLE` and the others are `QUEUED`, naming them.
- **A ticket that waits on a blocker gets no row,** unless it is `OWNS-MISSING`. The graph already draws the edge.
- The effort table keeps `REQUIRES-ATTENTION`, `TICK-MISSING`, `TICK-EXPIRING` and `PARKED`.

### Main's order, the ladder and Drill late

- **Main's order through a drill** (ADR 0019) reads: the drill record; re-spawns; wakes, probes and steers; replies; tick repairs and `LINGERING` stops; owned files; dispatches; merges; reviews; `PARKED`'s `NEXT:`.
- **`STRAYED` counts on the recovery ladder.** The steer is the first rung, then a re-spawn whose brief names the paths, then the hard stop. Nothing new means every steered path is still stray after the steer grace and no `QUESTION` came. A commit elsewhere does not count. Stray paths that ride on another row do not count by themselves.
- **`OWNS-MISSING` and `QUEUED` never count.** There is no lane to recover. An `OWNS-MISSING` row that asks twice in one turn is left to the next tick with one Decisions line.
- **Drill late** (ADR 0020's ticket rule):

  | Row | Timed as | Limit |
  |---|---|---|
  | `STRAYED` | an action that gets someone moving | 45 min |
  | `OWNS-MISSING` | queued work | 90 min |
  | `DISPATCHABLE` | queued work, as before | 90 min |
  | `QUEUED` | asks for nothing | not timed |

  A row that carries stray paths keeps its own limit.
- **Chips** (ADR 0020). `STRAYED` and `OWNS-MISSING` show a chip with their age. `QUEUED` shows none, and its reason is in the ticket's detail.

## Considered options

- **`STRAYED` high in the order, above `READY-UNREVIEWED`.** Rejected. It would hide a stall's cause or a reply main owes for as long as the lane takes to undo the path.
- **Two diagnoses per lane,** one for liveness and one for owned files. Rejected. It ends "one diagnosis per row" (ADR 0019), and a ticket could show two chips.
- **Owned files fixed at stage 5.** Rejected. A lane sometimes needs a file nobody planned (a lockfile, a barrel export, a snapshot). Each such gap would cost a new ticket where one reply is enough.
- **Adding any stray path, also one that a ticket with a lane owns.** Rejected. Two lanes would share a path, which is what owned files exist to prevent.
- **`OWNS-MISSING` only when the ticket is ready to start.** Rejected. The gap would show exactly when the ticket could have started, and cost a drill round then.
- **No row for a ticket that is ready to start and not dispatchable,** or one diagnosis per reason. Rejected. With no row the Board has nowhere to show why the ticket waits. Two names buy nothing, because main does nothing either way.
- **Keeping `AT-BARRIER` as a row that never applies.** Rejected. The drill is not built yet, so no drill record carries the name.
- **`STRAYED` off the ladder,** with the review and the merge gate as the only backstops. Rejected. Main would steer the same lane at every drill without end, which is the silent loop ADR 0019's one ladder exists to stop.
- **Both new rows at 45 min, or both at 90.** Rejected. ADR 0020 splits a message to a lane (45) from main's own backlog (90), and the two rows fall on either side.
- **The names `UNOWNED`, `OUT-OF-BOUNDS` and `NOT-CLEAR`.** Rejected. `UNOWNED` reads as a ticket nobody builds, and `NOT-CLEAR` is wrong for a ticket that waits on the lane cap.

## Consequences

- **ADR 0019** has one dated line: its lane table, effort table, thresholds, main's order and the ladder read as above.
- **ADR 0021** has one dated line: the merge gate checks stray paths, owned files may grow during the build, and a lane on a ticket with no owned files holds every dispatch. Its "the lower number goes first" is what `DISPATCHABLE` and `QUEUED` print.
- **matt-lane and the lane brief** gain two rules: send `QUESTION` before touching a path outside the owned files, and on a steer undo the paths or send `QUESTION`.
- **matt-team-loop** gains the steer, the rule for adding a path, and the stray-path check in its merge gate.
- **The steer grace** is a named default the spec lists with ADR 0019's thresholds. How the drill knows that main has steered is for the spec, with how it counts rungs.
- Bernardo wrapped up after Round 1. Everything here beyond the seven Round 1 answers was put to him as assumptions on the Resolution card, and he accepted them with it.
- The terms Stray path and Queued are in CONTEXT.md, and Owned files is widened there.

_Amended 2026-11-11 by ADR 0023 (decision ticket 11): "the ask that stops the build" in the `QUEUED` row is a `pr` ask, an `fyi` ask or a hard stop that names no ticket. A hard stop that names a ticket stops only that ticket, whose row reads `REQUIRES-ATTENTION`._
