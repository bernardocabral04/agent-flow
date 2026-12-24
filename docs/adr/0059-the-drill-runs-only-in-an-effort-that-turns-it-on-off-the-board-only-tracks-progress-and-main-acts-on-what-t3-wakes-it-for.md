---
status: accepted
ticket: decision:16 (effort agent-flow-2026-12-24, Room 16); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
amends: 0016, 0019, 0020 and 0030 (the drill, the ring, Drill late and the live diagnoses hold only where the Drill switch is on), 0021 and 0022 (which tickets may start is read apart from the drill; stray paths are checked at the merge gate in every effort)
---

# The drill runs only in an effort that turns it on; off, the Board only tracks progress and main acts on what T3 wakes it for

Every build ran the drill: main at the end of each turn and after each merge, the Board beside it, ringing main and raising Drill late. The user does not want that sent to the agent in every effort. T3 also wakes main now whenever a lane's turn ends or fails, which it did not when the drill was designed. So the drill is off unless an effort turns it on.

## The decision

**The Drill switch is off by default**, and covers the whole effort, its Orchs included.

| | Off | On |
|---|---|---|
| Rings, to main and to Orchs | no | yes |
| Main and Orchs run the drill at each turn's end and after each merge | no | yes |
| Diagnoses on the Board | no | yes |
| Drill late | no | yes |
| Main down; the pushes for rooms, asks and the PR; T3's permission prompts | yes | yes |
| The Dispatch check: which tickets may start, and what the others wait for | yes | yes |

- **Off, a stopped lane is main's to notice when T3 wakes it.** A lane whose turn ended with no `READY`, `BLOCKED` or `QUESTION`, or failed, save the two ends the `build` skill expects (a hold after `accepted`, a repeat of its last report), is handled in that turn, by the same steps as the recovery ladder: wake, re-spawn, then a hard stop.
- **Off, nobody is told of the rest.** A lane hung inside a turn, or an effort in which nothing moves and nothing waits on the user, raises no push and no ring. The Board shows how long there has been no sign, for whoever looks.
- **The user decides, at any moment, both ways:** at invocation, by telling main, or with a switch on the effort's page. The last change wins. Main may propose the drill in the ask that lists the tickets; unanswered, it stays off.
- **The effort's page always says in words** whether the drill is on or off.
- **Efforts open when this version arrives:** one whose build has begun keeps the drill to its end unless the user turns it off; every other one is off.

## Considered options

- **Off removes the Dispatch check too.** Rejected: main would work out file overlaps and the cap by hand, and cannot see the OpenAI lanes of other efforts.
- **Off stops only the rings and the alarm, main still drilling.** Rejected: the agent still does the work the user wants gone.
- **One push to the user when the whole effort has stopped for 30 minutes.** Recommended by the room, since it sends nothing to the agent. The user chose that off means the Board only tracks progress.
- **A push, or a ring, for a lane silent for 30 minutes.** Rejected: many such lanes are only thinking.
- **Main turns it on by itself for a heavy build.** Rejected: that brings it back unasked.
- **No switch on the Board.** Recommended by the room as enough for a rare change. The user wants the switch.
- **Every open effort off at once.** Rejected: a main in mid-build has read the old instructions and relies on the rings.

## Consequences

- An effort with the drill off can sit stopped for hours, a night included, until someone looks. That is the accepted price, and the reason to turn it on for a long unattended build.
- The switch is there from the effort's opening to its hand-back, and changes on one tap. Before the build it takes effect when the build begins.
- Turned on in mid-build, the Board rings main once, and no earlier time counts toward Drill late. Turned off, a standing Drill late clears and main gets no message: it learns so when it next goes to drill.
- Asked to "run the drill now", main runs it once, and the switch does not move.
- The merge gate always checks for stray paths itself, since no drill row may be there to name them.
- The Scrubber still shows the diagnoses an effort recorded.
- The Role skills `init`, `build` and `orch` need both ways of working; today `build` gets its dispatches, its stray paths and its only clock from the drill.
