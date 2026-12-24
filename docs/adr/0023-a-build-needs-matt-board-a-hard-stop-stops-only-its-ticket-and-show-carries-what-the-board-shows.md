---
status: accepted
ticket: decision:11 (drill); accepted by Bernardo on 2026-11-11 (Sends 1 and 2)
date: 2026-11-11
amends: 0016 (a Transcript-only build), 0019 (the lane rules in a Transcript-only build; what a hard stop stops), 0020 (when the watchdog is silent; ship day), 0021 (which ask stops a dispatch), 0022 (the ask a `QUEUED` row names), 0004 (a standing Main down row on ship day)
---

# A build needs matt-board, a hard stop stops only its ticket, and show carries what the Board shows

The spec draft for the liveness drill, and its adversarial review, found four product behaviours that no accepted ADR settles.

1. ADR 0021 and ADR 0022 route dispatch, the stray-path check and lane recovery through the drill. ADR 0016 says a Transcript-only build has no drill and "keeps the old tick". Nothing says how such a build dispatches or merges once the stage barrier is retired.
2. matt-flow's hard stop "writes the packet, then stops": the whole build waits. With early dispatch and a hard stop per ticket (the recovery ladder's third rung), nothing says whether the other tickets go on, or whether the watchdog still watches main meanwhile. ADR 0020 raises no alarm "while main is stopped on an ask".
3. The spec adds diagnoses, alarms and main's live line to the Board's pages, and no field to the snapshot `matt-board show` prints. The Claupit block draws only that snapshot.
4. ADR 0020 says an effort already Main down when the watchdog ships "raises nothing". ADR 0004's dated line ties the Requires-attention row to the alarm. Read together, shipping would drop every such effort from Requires attention.

Two facts from this box shaped the answers. All 40 efforts on it are on the Board, and none is Transcript only. Nine efforts are Main down today and neither finished nor abandoned; the oldest is from 2026-10-01.

## The decision

### A build needs `matt-board`

- The `matt-board` command is a prerequisite of matt-team-loop. Where it is missing, main stops and names the install, as for any missing prerequisite.
- "Needs" means installed. The Board service may be down: the drill reads the journals itself (ADR 0016).
- An effort can still be charted, decided, specified and cut into tickets **Transcript only**. It cannot be built that way. The old tick and the stage barrier survive nowhere.
- A build always has an effort on the Board.
  - An effort charted Transcript only that reaches the build: main stops on the missing prerequisite. Once the command is installed, main opens the effort on the Board and records its tickets, then builds. It never builds first and records later.
  - matt-team-loop run standalone, with no `EFFORT:` in its brief, opens an effort before the stage map.

### A hard stop about one ticket stops only that ticket

- **A hard stop names the ticket it concerns.** These name one: the recovery ladder's third rung, the ledger hard stop, a round-3 gate escalation, and any other hard stop that arises in one ticket's work (a destructive operation, a credential or a deploy that one ticket needs). These name none: a missing prerequisite, a scope expansion beyond the map.
- **Only the named ticket stops.** Main keeps drilling, reviewing, merging and dispatching every other ticket. A ticket blocked by the stopped one waits on its `Blocked by` edge, as always.
- **The stopped ticket** is `blocked`, and its row reads `REQUIRES-ATTENTION`: no action, never timed, never rung, off the ladder. Its lane is kept, and main sends it nothing until Bernardo answers.
- **Several hard stops may be open at once**, one per ticket. Each is recorded with its ticket, pushed once by main as a hard stop is today, and closed by itself when Bernardo answers it.
- **Each open hard stop Requires attention** as one row that names its ticket and never its content. Bernardo answers in main's terminal, and the ticket reads "needs you".
- **The answer.** Main closes that ask and the ticket goes back to `working`, or is cancelled on Bernardo's word. His answer counts as something new: the recovery ladder starts again from its first rung.
- **A hard stop that names no ticket stops every dispatch**, as an open `pr` or `fyi` ask does. A waiting ticket reads `QUEUED` with the ask as its reason. Main still drills, reviews and merges every ticket that has a lane.
- **The watchdog under a hard stop.** A `pr` or `fyi` ask and a handed-back effort keep it silent, as before. Under an open hard stop it is silent only while nothing is left for main to serve: no ticket has a lane except those the open hard stops name, no ticket is dispatchable, and no room is open. Otherwise both alarms work as usual, and a stopped ticket's own row never counts toward Drill late.

### `matt-board show` and the Claupit block carry what the Board shows

- `show` carries, for each ticket, the drill's whole row: the diagnosis, since when, the rung when it has one, the reason and the action asked of main. It carries the standing alarm: which alarm, which rule, since when, and "push not sent" when so. It carries main's live line as the Board composes it. Its loopback read answers the same (ADR 0018).
- The block draws the diagnosis chip beside the ticket's state word, under the Board's own rule: while the row asks main for an action or is Unknown; "needs you" for a ticket that waits on Bernardo; nothing for a ticket that is fine; none while Main down. It draws main's line under "main live", and the Drill late Banner and its Requires-attention row with the others. The reason and the action are read in `show`'s output and on the Board's ticket detail.
- Both are live only. With no answer from the Board, `show` compiles with none of the three, and the block says "Board not answering" as today.
- The snapshot version goes up once, in the drill's own tickets, and the block changes in the same effort.

### Ship day

- On the first start with the watchdog, every effort that is Main down when the start grace ends is taken as under a Main down alarm that stands from before. Its row, Banner, counts and ETA line show as today. Neither push is ever sent for that spell.
- A main that still runs the old Mod is refused its hello and reads as Main down. It counts among them.
- The spell ends when its main is linked. A later lapse is a new alarm: 3 min, the row, the push.

## Considered options

- **A Transcript-only build keeps the stage barrier and the old tick.** Rejected. matt-team-loop would hold two build models, about 700 chars more in a skill near its cap, and the barrier ADR 0021 retired would live on. The stall this effort exists to end would stay possible in one of them.
- **A Transcript-only build gets early dispatch without the drill**, with main working out dispatch and stray paths by hand. Rejected. It is the case ADR 0016 rejected: main deriving the build's state by hand, where a wrong OK is worse than no drill. Nothing would watch its lanes.
- **The whole build stops on any hard stop**, as today. Rejected. The dispatch rule keeps every other ticket's files apart from the stopped one, and Bernardo's answer concerns one ticket. Healthy lanes would sit idle for the hours he is away.
- **Nothing new starts, but main reviews and merges what is in flight.** Rejected for a hard stop that names a ticket, for the same reason. It is what a hard stop that names no ticket does.
- **A hard stop always silences the watchdog** (ADR 0020 as written). Rejected. With the build still running, a main that dies would leave every other lane unwatched until Bernardo happened to answer.
- **A hard stop never silences the watchdog.** Rejected. When nothing is left for main to serve, the effort already waits on Bernardo with main's own push, and a Main down alarm would ring through Do Not Disturb for an effort that cannot move.
- **`show` carries the alarm only**, through the attention list and banner lines it already has (the spec draft). Rejected. The block would read "working" for a ticket the Board shows as `STALLED 25m`, and agents read `show` too.
- **The alarm and main's line, no per-ticket diagnoses.** Rejected for the same ticket.
- **A ship-day effort loses its row.** Rejected. Nine stopped efforts would leave the count because the Board was upgraded.
- **A ship-day effort gets one alarm.** Rejected. One push would name all nine, and an emergency push would follow for each one not opened, for efforts that have sat for weeks.

## Consequences

- matt-flow's prerequisites, or matt-team-loop's setup, gain `matt-board`. The Transcript-only lines leave the build's text: the old tick prompt in matt-flow and matt-team-loop, "these hold in a Transcript-only build too" in matt-lane, and the spec's stories 34 and 81. matt-room's Transcript only section stays. This frees chars in matt-flow.
- The ask's Record must carry the ticket a hard stop names, and several asks may be open at once. Main had already decided the first half for review finding B1. How the Record carries both is the spec's.
- The spec's open question 6 changes in one place: a hard stop stops no dispatch only when it names a ticket. Its open questions 1 and 6, and review findings B2 and S7, are closed by this ADR.
- "Nothing is left for main to serve" is read from Records alone. The Board computes no diagnosis while main is not linked (ADR 0016), and Main down must still know whether to stay silent. How it reads it is the spec's.
- Room 09's "`show` prints what it prints today" holds for the UI Foundation ticket only. `matt-board eta` changes only as the spec already says.
- The standing alarm of ship day is a fact the watchdog keeps in its own file with its other alarms. The glossary's Alarm and Requires attention hold as written: such an effort is under an alarm, one that was never pushed.
- Bernardo wrapped up after Round 1. Everything here beyond the four Round 1 answers was put to him as assumptions on the Resolution card, and he accepted them with it.
- The terms Transcript only and Hard stop are in CONTEXT.md, and Ask, Requires attention and Queued are reworded there.
