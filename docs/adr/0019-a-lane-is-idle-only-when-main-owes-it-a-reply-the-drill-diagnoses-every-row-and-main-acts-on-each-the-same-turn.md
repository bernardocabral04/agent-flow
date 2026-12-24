---
status: accepted
ticket: decision:04 (drill)
date: 2026-11-10
amends: 0016 (the word "verdict" reads "diagnosis"; one more transcript fact; the Board also computes for an effort with an open room), matt-flow's "DECIDED is the one wake you send a room"
---

# A lane is idle only when main owes it a reply; the drill diagnoses every row and main acts on each the same turn

On 2026-11-10 lane B2 of the garden effort ended its turn with the words "waiting on the baseline run to finish". Main believed them. The memory reaper killed the run 36 minutes later, and the lane sat idle with nothing running for 20 minutes until Bernardo noticed. Research 01 (`https://github.com/bernardocabral04/matt-board/blob/main/.scratch/drill/research/01-liveness-signals.md`) found the two facts under it: a step's notification never wakes an idle lane (0 of 57 cases, two builds), and the reaper kills a background step only when memory is critical and no agent of the session is in a turn. ADR 0016 settled where the drill takes its facts from. This ADR settles what the drill says about each row, what lanes owe it, and what main does with it.

## The rules

### What a lane owes

- **A lane waits on its step inside its turn.** It never ends a turn while a step of its own runs. A lane in a turn sees its step die and reacts at once, and it keeps the reaper away.
- **A lane ends a turn only after a message to main that opens `READY`, `BLOCKED` or `QUESTION`.** Main then owes it a reply. Any other idle is trouble. `READY` and `BLOCKED` already open that way; `QUESTION` is the new word.
- **No commit rule.** Commits are never liveness (research 01), `READY` already requires one, and a re-spawned lane finds its dirty files in the worktree.
- These two rules live in matt-lane and the lane brief. They hold in a Transcript-only build too, which has no drill (ADR 0016).
  _Amended 2026-11-11 by ADR 0023: there is no Transcript-only build. A hard stop names the ticket it concerns and stops only that ticket; several may be open at once, and Bernardo's answer starts the ladder again from its first rung._

### Diagnosis

The drill gives each lane, each room and the effort itself one **diagnosis**, with the action it asks of main. The word replaces "verdict" for the drill: a verdict stays main's `accepted` or `rejected` on a `READY`. The drill prints the action on every row, so main never works it out.

**Lanes.** One row per build ticket with a lane. The first match wins, and ticket state is checked before liveness, so a lane that is rightly idle after `READY` is never called stalled.

| # | Diagnosis | When | Main's action |
|---|---|---|---|
| 1 | `UNKNOWN` | no source could establish a fact the row needs (ADR 0016) | ask the lane directly (below) |
| 2 | `LINGERING` | ticket merged, cancelled or superseded, lane still listed | stop the lane |
| 3 | `STARTING` | spawned under the spawn grace ago, not listed yet | none |
| 4 | `OFFLINE` | lane not listed, and it has work to do: ticket `working`, or `blocked` on main | re-spawn from its brief; recovery report first |
| 5 | `READY-UNREVIEWED` | ticket `ready` | review it and give the verdict |
| 6 | `BLOCKED` | ticket `blocked`, and the question is main's to answer | answer it, or open a room |
| 7 | `REQUIRES-ATTENTION` | ticket `blocked`, and main has put the question to Bernardo | none, ever |
| 8 | `ACCEPTED-UNMERGED` | ticket `accepted`, and the barrier lets it merge | preflight and merge |
| 9 | `AT-BARRIER` | ticket `accepted`, barrier not met | none; the row names the tickets it waits on |
| 10 | `AWAITING-MAIN` | idle; its last message opens `READY`, `BLOCKED` or `QUESTION`, and main has not replied | read it and reply now |
| 11 | `UNATTENDED-STEP` | idle, and a step of its own is still running | wake: "wait on step X inside your turn" |
| 12 | `STALLED` | idle, and main owes it nothing | wake with the cause, its uncommitted files and its exact next step |
| 13 | `QUIET` | in a turn, nothing of its own running (no step, no helper), nothing written to its transcript for the quiet time | probe in one line |
| 14 | `OVERRUN` | in a turn, and a step has run past the step limit | ask: hung, or fine? |
| 15 | `OK` | in a turn, anything else | none |

- **`STALLED` always names its cause**, from a closed list: step ended (with its exit code), step killed (and by what), the turn died on an API error, nothing running and nothing said. Only the last waits out the idle grace. The others act at once.
- **An offline lane is re-spawned only when it has work.** A ticket that is `ready`, `accepted` or `blocked` on Bernardo keeps its own row, with "lane offline" in the reason. Main re-spawns the lane when it has a rejection or an answer to hand it.
- `OVERRUN` is a question, asked again after every further step limit of the same step. A lane's own one-shot helpers get no row.
- "The barrier lets it merge" is the stage rule of the day. Decision ticket 06 owns that rule.

**Rooms.** A room's row uses its Record and the Mod's list only (ADR 0016).

| Diagnosis | When | Main's action |
|---|---|---|
| `REQUIRES-ATTENTION` | the room waits on Bernardo: status `waiting`, every Send applied | none, ever |
| `OFFLINE` | ticket open, room not listed | re-spawn with the same prompt, also while it waits on Bernardo, so his next Send finds it |
| `STALLED` | idle with a Send it has not applied for the idle grace, or idle while its Record says `working` | the doorbell (below) |
| `AWAITING-MAIN` | its Record says resolved, and main has not recorded the ticket (a lost `RESOLVED`) | main does its record step |
| `LINGERING` | ticket resolved and recorded, room still listed | stop it |
| `OK` | in a turn | none |

- **The doorbell.** Main sends a stalled room one fixed line, `PENDING NN`. The room treats it like a Send's doorbell (ADR 0009): it runs `room pending`, applies what that prints, finishes what its Record says it was doing, and ends on its Round. The line carries no answer and no instruction. It is the second message main may send a room, beside `DECIDED`.
- A research helper that vanished with its ticket unresolved is `OFFLINE`: main runs it again.
- Rooms have no `QUIET`. Without the transcript the drill cannot tell a hung room from a prototype room that rightly works an hour in one turn.

**The effort.**

| Diagnosis | When | Main's action |
|---|---|---|
| `REQUIRES-ATTENTION` | main has an open ask to Bernardo (a hard stop, the PR) | none |
| `DISPATCHABLE` | a build ticket may start now under the stage rules, and has no lane | dispatch it |
| `TICK-MISSING` | the watch tick is not armed, or main is idle and the last fire is older than the interval plus the tick slack | arm it |
| `TICK-EXPIRING` | the tick was armed longer ago than the renewal age | re-arm it |
| `PARKED` | nothing is moving, nothing waits on Bernardo, no other row asks for action, and the effort is not handed back | do the INDEX `NEXT:` line now |

### Thresholds

| Threshold | Value | What it guards against |
|---|---|---|
| Spawn grace | 2 min | a just-spawned lane read as `OFFLINE` and spawned twice |
| Idle grace | 2 min | a message still on its way to or from the lane; it applies only to a stall with no cause on file |
| Quiet time | 30 min | a turn that hangs |
| Step limit | 60 min | a hung step the lane keeps waiting on |
| Tick slack | 10 min | a tick that is only late |
| Tick renewal | day 6 | the 7-day expiry of a session cron |

### Cadence

- The watch tick fires **every 15 min**, off-minute, from charting until the hand-back deletes it. It keeps firing while everything waits on Bernardo, so a room that goes offline is back before he answers.
- Main also drills **before it ends any turn** and **after every merge**.
- A clean tick answers in one line, then does `NEXT:` unless the build is `RELIEVED`.

### How main works through a drill

1. **Whatever gets someone else moving goes first.** The drill prints its rows in this order: the drill record, when the drill prints one (ADR 0016: it is what main saw, so it is written before main acts); re-spawns; wakes and probes; replies (`AWAITING-MAIN`, `BLOCKED`); tick repairs and `LINGERING` stops; dispatches; merges; reviews; `PARKED`'s `NEXT:`.
2. **No parking.** Every row that asks for action is acted on in that turn. Main cannot set a row aside with a note. There is no `HELD` line.
3. **Main ends a turn only on a clean drill** (exit 0), or with every `UNKNOWN` lane asked. After acting it drills again and acts on anything new. A row that asks for the same action twice in one turn is left to the next tick with one Decisions line, and counts on the ladder. This holds for every turn of main while the tick is armed, including one that answers Bernardo.

### The recovery ladder

- A ticket gets **two automatic recoveries in a row**: a wake (or probe), then a re-spawn. A third trouble with nothing new in between is a hard stop to Bernardo: the ticket goes `blocked` and the ask opens.
- **Trouble** is `STALLED`, `UNATTENDED-STEP`, `QUIET` or `OFFLINE`, for lanes and rooms alike. A lane that is not there skips the wake.
- **Nothing new** means no commit on the lane's branch and no `READY`, `BLOCKED` or `QUESTION` since the last recovery. For a room: no Send applied and no new Round.
- **Never counts:** a stall on an API error (the lane is woken on every drill until the API is back), a lane lost because main itself restarted, an `OVERRUN` question.
- The drill prints which rung a row is on.

### When the drill cannot see

- **One row is `UNKNOWN`:** main first acts on every other row, then asks that lane directly, in one line: what are you doing, and what is running. The reply is a turn, so the lane is moving again or says what it waits for.
- **The whole drill fails:** main keeps building. On each tick it asks every working lane directly, as it did before the drill, and it tells Bernardo once that the build runs without its drill.

## The B2 stall, replayed

13:08: the lane ends its turn on a message that is not `READY`, `BLOCKED` or `QUESTION`, with its run still going. That is `UNATTENDED-STEP` at main's next drill: its own next turn end, or the 13:37 tick at the latest. Woken, the lane waits inside its turn, so the reaper leaves the run alone. Had it still been idle at 13:44: `STALLED: step killed by the memory reaper`, with no grace.

## Considered options

- **A lane may end its turn with a step running, and main wakes it when the step ends.** Rejected. Every long step would wait up to a tick for main, and the step stays open to the reaper.
- **The proposal's commit rules** (commit or name dirty files before any turn ends; a WIP commit every 30 min). Rejected. The drill would not read them, and a turn now ends only on `READY`, `BLOCKED` or `QUESTION`.
- **No lane rule: any unanswered lane message counts as an owed reply.** Rejected. The drill could not print the right action, nor say who is late, the lane or main.
- **A hard stop at the second stall.** Rejected. A fresh lane from the brief usually fixes a lane that lost the thread, without Bernardo.
- **Re-spawn without limit.** Rejected. A lane that dies at every spawn would loop silently.
- **A ladder for `STALLED` only.** Rejected for the same reason: `OFFLINE` and `QUIET` loop too.
- **A 10 min tick.** Rejected. It buys 5 minutes on a rare event for half as many main turns again, each growing main's context. Main's turn-end drills catch most stalls sooner than any tick.
- **Lanes only.** Rejected. A room stuck with an unapplied Send costs Bernardo's time directly, and only he noticed.
- **Re-spawning a stalled room at once.** Rejected. It throws away where the room was in its interview.
- **`DRIFT`** (INDEX against Board). Dropped: the drill never reads the INDEX (ADR 0016). A missed Record write still surfaces through the lane rows: a `READY` main never recorded reads `AWAITING-MAIN`.
- **`MAIN-BACKLOG`.** Dropped: `AWAITING-MAIN` names each lane main owes.
- **The proposal's thresholds** (10, 5 and 90 min). Rejected. They covered weak signals: commit age, and a notification that never lands on an idle lane.
- **The proposal's order** (review a `READY` before waking a stalled lane). Rejected. A 15 min review kept that lane stalled.
- **A `HELD` line for a row main cannot act on.** Rejected. It let main talk itself into leaving a stalled lane, and the drill has no INDEX to read it from.
- **A hard stop when the whole drill fails.** Rejected. A build without the drill is where every build was before it, and Bernardo is told.
- **"Verdict" for both the drill and the review, always qualified.** Rejected. A qualifier gets dropped in a three-line skill text.

## Consequences

- **ADR 0016's wording.** Its "verdict" reads "diagnosis" (a dated line there). No decision of ADR 0016 or 0017 changes. The glossary's Result code entry lists "diagnosis" under Avoid.
- **ADR 0016's table of facts gains one row:** when a lane in a turn last wrote to its transcript, for `QUIET`.
- **The Board computes live for an effort with an attached lane or an open room,** where ADR 0016 says only a lane.
- **How the drill counts rungs is for the spec.** For a room it must do so from Records alone.
- **matt-lane and the lane brief** gain the two lane rules. **matt-team-loop** arms the 15 min tick with the drill, drops "the tick probes a lane only past its `NEXT:` deadline", and gains the four rules for working through a drill. **matt-flow** arms the tick at charting and gains the third rung as a hard stop. **matt-room** gains `PENDING NN`.
- **Decision ticket 06 owns the barrier.** `ACCEPTED-UNMERGED`, `AT-BARRIER` and `DISPATCHABLE` follow whatever stage rule it settles.
  _Amended 2026-11-10 by ADR 0021: the barrier is retired. `ACCEPTED-UNMERGED` is every accepted ticket not yet merged, and its action is the merge gate, then the merge. `AT-BARRIER` has no case left. `DISPATCHABLE` is a ticket that is ready to start, whose owned files overlap no ticket with a lane, in a build below its lane cap. Two conditions that ask for action (a ticket with no owned files, a lane outside its owned files) have no row here yet._
  _Amended 2026-11-10 by ADR 0022: `AT-BARRIER` leaves the lane table. `OWNS-MISSING` and `STRAYED` join it just above `OK`, and stray paths ride along on every earlier row. Tickets without a lane get their own table: `OWNS-MISSING`, `DISPATCHABLE` (moved from the effort table), `QUEUED`. The thresholds gain a 30 min steer grace. Main's order reads "wakes, probes and steers" and has "owned files" before dispatches. `STRAYED` counts on the recovery ladder; `OWNS-MISSING` and `QUEUED` never do._
- **Decision ticket 05 owns what Bernardo sees and hears:** chips, banners, and the channel for "the build runs without its drill". The third rung is a hard stop like any other.
- **Not judged:** a room in a long turn, and a build after `RELIEVED`.
- The terms Diagnosis, Unattended step, Stall, Wake, Probe, Owed reply, Recovery ladder, Parked and Watch tick are in CONTEXT.md; Drill and Step are reworded there.
