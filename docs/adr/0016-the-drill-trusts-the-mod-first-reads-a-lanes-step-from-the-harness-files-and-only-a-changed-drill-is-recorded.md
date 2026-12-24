---
status: accepted
ticket: decision:03 (drill)
date: 2026-11-10
amends: 0004 (liveness is never recorded), 0006 (liveness), 0008 (the Board reads no harness file; what the Mod reports), 0011 (what the Mod sends)
---

# The drill trusts the Mod first, reads a lane's step from the harness's files, and only a changed drill is recorded

On 2026-11-10 a lane (B2 of the garden effort) ended its turn waiting on a background job. The memory-pressure reaper killed the job, and the lane sat idle with nothing running for 20 minutes. Bernardo noticed; the flow did not. Research 01 (`https://github.com/bernardocabral04/matt-board/blob/main/.scratch/drill/research/01-liveness-signals.md`) replayed it. The Mod's agent list read `idle` the whole time, exactly as for a lane waiting on a live job, and a task notification never wakes an idle teammate (0 of 57 cases). Only the job's output file (`[killed]`) and the absence of any process holding it told the truth. The **drill** is the check that catches this. This ADR settles where the drill takes each fact from, when it answers Unknown, where it lives, and what is recorded.

## The decision

- **One verb.** The drill is `matt-board drill <effort>` and nothing else. It works with the Board down: it reads the journals itself and falls back as below. A Transcript-only build has no drill. It keeps the old tick, and its tick text says so.
  _Amended 2026-11-11 by ADR 0023: a build needs `matt-board`. "A Transcript-only build has no drill. It keeps the old tick, and its tick text says so" no longer holds: an effort can be charted, decided, specified and cut into tickets Transcript only, and cannot be built that way._
- **Order of trust.** Each fact has one first source. A fallback is read only when the first source is missing, never to cross-check it.

  | Fact | Believed first | Only when that is missing | Never |
  |---|---|---|---|
  | Which lanes exist, ticket states | the Status Record | none | the INDEX |
  | A lane is alive; in a turn or idle | the Mod's agent list | the lane's transcript tail and the team roster | commit age, the lane's word |
  | A lane has a step running | the harness's files (next rule) | none | `heavy ps`, cwd matching |
  | A lane's idle-since time; who owes a reply | the lane's transcript | none | |
  | Main: in a turn or idle, tick armed, last fire | the Mod, from the engine's own events | main's transcript | |
  | Commits, dirty files, last edit | git with `--no-optional-locks` | none | deciding whether a lane is moving |

  "Missing" means no linked Mod speaks for main, or the Board did not answer within a second. When the Mod and a transcript disagree, the Mod wins.
- **A step is running** only when all of these hold: the lane started a background task (the tool result's `backgroundTaskId` in its transcript); the transcript shows no notification and no `TaskStop` for it; its output file has no end trailer; and a live process holds that file open. Anything less is not running. A missing output file with no holder is not running, never Unknown.
- **The Mod reports main's own session.** Besides the agent list, the Mod sends main's turn state (`turn.start`, `turn.complete`), the armed session crons (the Stop hook's `session_crons`) and each tick's fire (a prompt whose origin is `scheduled-trigger`). The link protocol number goes up (ADR 0010). The engine's cron list is right after a restart, where the transcript still shows a lost cron as armed.
- **One module reads the harness's files.** Transcripts, task output files and `/proc/*/fd` are read in one module under `server/src/liveness/`, which the verb and the Board both call. It is tested with replays of real transcripts, one set per Claude Code version, the B2 stall among them. This is the one exception to ADR 0008's ban, and it covers only a lane's step and the facts in the table above. Main's and a room's liveness are still decided by the Mod alone.
- **`attach` carries the lane's address.** The op gains optional `agentId`, `worktree`, `branch` and `base` (the branch the lane forked from). matt-team-loop passes them at spawn. A lane attached without them takes its id from the Mod list by name, and is Unknown when it is not listed.
- **Unknown.** A row is Unknown when no source can establish a fact its verdict needs. It names the source that failed. It is never guessed and never read as fine. A Board that does not answer, or a main with no linked Mod, is not Unknown: the fallbacks answer, and the row says so. A Claude Code version outside the verified range adds one warning line and changes no row, as "Harness unverified" blocks nothing (ADR 0006).
- **Exit code.** 1 when any row needs action; else 2 when any row is Unknown or the drill could not run; else 0. Every failure of the verb itself is 2, never 1, so 1 always means "rows are printed: act". This is an exception to the command's rule (1 = refused or failed, 2 = usage).
- **The Board computes the verdicts itself.** It runs the same module on a timer, for each effort whose main is linked and that has an attached lane, and shows the result live. It uses no transcript fallback: while main is not linked it shows Main down and computes no lane verdict, as before. The verdict is live only. The Board never records it.
- **Main records a drill only when its result changed.** A **drill record** is a new Status Record op written by main. It carries the exit code and the rows that need action (ticket, verdict, reason), never the rows that need none. The drill compares its result with the last drill record and, when the set of rows or the exit code differs, prints the `status drill` line as one more action for main to run. The drill itself writes nothing. Under the Scrubber the Board shows drill records.
- **"Liveness is never recorded" now reads:** the Board records no liveness, and what it shows live is computed every time. A drill record is main's observation at one moment, as NEXT is main's claim.

## Considered options

- **The Mod alone, no harness files.** Rejected. It cannot tell a live step from a dead one, so it does not catch the B2 stall.
- **The Mod reporting background tasks** (the Stop hooks carry `background_tasks`). Rejected. It is the whole session's list, not one lane's, taken at the last turn end. The reaper kills after that, while everything is idle, so B2 would still read as running.
- **Main's transcript as the first source for main's tick.** Rejected. After a restart it shows a lost cron as armed, and the engine's own list is available to the Mod.
- **Cross-checking the Mod against the transcript and answering Unknown on a disagreement.** Rejected. They agreed 18 of 18 times, and two sources for one fact need a rule for which wins anyway.
- **Main records every drill and the Board shows the last one.** Rejected. The chip would be as old as main's last drill. With main stuck or its tick lost, the Board would know only that no drill came, not which lane stalled, and a long review turn would raise a false "drill late". A write every tick would also count as work in the ETA (`writesOf` reads every write) and add a Scrubber moment per drill.
- **The Board computes and nothing is recorded.** Rejected. A stall would leave no history for the Scrubber or the retro.
- **The Board recording what it computes.** Rejected, as in ADR 0004: it would be a source only the Board saw, which no one could rebuild.
- **Unknown wins the exit code.** Rejected. Each row stands on its own facts, and one unreadable transcript would hold up the answer every other lane waits for.
- **A standalone `matt-drill` script for Transcript-only builds.** Rejected. Its lane list would come from parsing the hand-edited INDEX (ADR 0004 found it does not parse), with no Mod behind it. A wrong OK is worse than no drill.
- **Finding a lane by convention** (`.worktrees/<ticket>`, `feat/<ticket>`, the id from the Mod list). Rejected. A dead lane has no id in the list, and a search by name picks the wrong transcript after a re-spawn.

## Consequences

- ADR 0008's "the Board never reads the harness's own files" holds for main and rooms, and no longer for a lane's step. The always-on server now reads transcripts, so a parse failure must end as an Unknown row, never as a failed compile.
- The Mod's new reports are typed in the engine's 2.1.322 plugin types, and `session_crons` on the Stop hook is confirmed in that binary. None has been run live. The build checks each against the real CLI first (ADR 0010's probe). One that the engine does not deliver stays on main's transcript, which the order of trust already allows.
- The drill never reads the INDEX. A verdict that compares the INDEX with the Board, or that reads a line main wrote in the INDEX, has no source in the drill. Tickets 04 and 06 decide theirs knowing that. There is no `DRILL:` line in the INDEX.
- A room's row uses its Record and the Mod list only. A room's transcript is never read.
- The command verb pattern (room 07) needs an exception for a verb whose exit code is its answer.
- What the Board does with a live verdict (chips, alerts, Requires attention) is for tickets 05 and 09.
- The terms Drill, Verdict, Step, Moving, Unknown and Drill record are in CONTEXT.md.

  _Amended 2026-11-10 by ADR 0019: "verdict" in this ADR reads "diagnosis", and the glossary term is Diagnosis (a verdict stays main's `accepted` or `rejected` on a READY). The table of facts gains one row: when a lane in a turn last wrote to its transcript, from the lane's transcript, for the `QUIET` diagnosis. The Board computes for an effort with an attached lane or an open room. No decision here changes._
