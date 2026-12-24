---
status: accepted
ticket: 10
date: 2026-09-30
---

# The Board reads an effort only from Records it stores outside the repo

The Board takes an effort's nodes, edges, states and history only from Records. It never parses the INDEX, the map, tickets or briefs for state. Those, and the other markdown files, are Documents it opens. Rooms already publish a room Record (ADR 0003). The main session and each Orch now publish a **Status Record** the same way, through the same command. Each write the command makes is stamped with the clock and kept append-only. The Record at any moment is the sum of its writes up to that moment, and that is what the scrubber replays. Every machine-written file of an effort lives in one folder per effort inside a directory the Board owns, outside every repo, profile and git. The markdown stays in the repo.

## The rules

- **Where it lives.** Each effort has one folder in the Board's directory, for example `~/.local/state/matt-board/efforts/<effort-id>/`. The folder holds:
  - every Record's write history: Status Records, room Records and Send logs;
  - each Record's copies of its Documents;
  - the Board's own per-effort file.

  This replaces the "Files" point of ADR 0003. Rooms never use paths: they write and replay through the command. The history survives removed worktrees, a `.scratch` cleanup, the repo being deleted and the harness's 30-day purge. Bernardo's answers stay out of git. Ticket 12 finds efforts by listing one directory.
- **The effort and its main sessions.** At charting, main opens the effort through the command, which mints the effort id (for example `matt-board-2026-09-25`). Main writes `EFFORT: <id>` into the INDEX header and every brief, and every write names its effort. A new or resumed main session records itself in main's Status Record, and the root node follows it.
- **Who writes.** Only orchestrators write Status Records.
  - Main records the tickets, rooms, helpers and Orchs it runs.
  - Each Orch records the lanes it directs, even though main spawns them on the Orch's `SPAWN`. "Orch directs Lane" is therefore the Record the lane appears in.
  - Rooms write only their room Record. Lanes and helpers write nothing: whoever receives their `READY` or `RESOLVED` records it.
- **Tickets and edges.**
  - The writer gives the command a ticket's file path. The command reads the header (id, title, type, blockers) and rejects one it cannot parse. It accepts only `Blocked by: 02, 06` and to-tickets' `**Blocked by:** 2, 4`, with `—` or `none` meaning no blockers. After editing a header, the owner records the ticket again.
  - A ticket's identity is its kind plus its number, `decision:NN` or `build:NN`, taken from the header's format. It is never the path, because folders move between efforts. Blockers resolve within the same kind.
  - Each ticket has exactly one owner at a time. Main owns the decision tickets, and the build tickets of a single-group build. In a master build, main records each build ticket with its group and then `delegated <Orch>`, and from then on only that Orch's Status Record writes its state.
  - The ticket→ADR edge comes from the room Record at resolution.
- **Fixed vocabularies.** The command rejects any other value. Free text goes only in a `note`.
  - Decision ticket: `open` → `claimed` → `resolved` (with an ADR, "terms only", or a research path). `dropped` is also terminal.
  - Build ticket: `open` → `working` → `blocked` | `ready(SHA)` → `accepted(SHA)` → `merged(SHA)`, with the terminals `cancelled` and `superseded`.
  - Room: `waiting`, `working`, `resolved` (ADR 0003).
  - Agent role: `room`, `helper`, `orch`, `lane`.
  - Main's ask kind: `fyi`, `hard-stop`, `pr`.

  No writer ever declares a ticket blocked or next. The Board derives both from the edges.
- **Agents.** The owner records `attach <name> <role> <ticket>` when an agent is spawned, and `detach <name>` when it finishes, is retired or is replaced. A re-spawn is a detach followed by a new attach. Resolving, merging or cancelling a ticket detaches its agents implicitly.
- **Other Status Record fields.**
  - An optional `size` (S, M or L) per ticket, estimated by to-tickets and the orchestrator; a ticket with no size counts as M.
  - An optional `stage` per build ticket. The groups are implicit, one per Orch's Status Record. The Board collapses by group and by stage.
  - One `NEXT` line per orchestrator, replaced on each write.
  - Main's ask flag: `ask open <kind>` before it stops, `ask closed` when it resumes, never the content, and never closed implicitly.
  - `pr open <url>`.
- **Time.** The command stamps every write with the clock (UTC, milliseconds). No agent passes a time and nothing is backfilled. A late write shows up late on the scrubber.
- **Disagreement.** No source has priority. If two Records claim the same ticket's state, the Board shows a broken node carrying the error (ADR 0002). A divergence between the INDEX and a Status Record is a writer bug, and the Board shows only the Record.
- **Documents.** Each write through the command copies into that Record's folder any Document the Record points at that has changed, so every copy has one writer:
  - main's Record points at its tickets, `CONTEXT.md` and the spec;
  - an Orch's Record points at its build tickets;
  - a room's Record points at its RESOLVED file and ADR.

  The Board opens the live file while it exists and the newest copy after that. Only the latest version is kept, as ADR 0001 requires.
  _Amended 2026-10-24 by ADR 0012: each write also copies the images its Record's text names and the images inside the Documents it points at, under the same rules, so a Finished effort replays with its pictures._
- **The end of an effort.** The Board checks the PR on GitHub with `gh` until it sees the PR merged. It then records that fact and its time once, in its own per-effort file. The Board is the only writer of that file, and the file can be rebuilt from GitHub. The effort then counts as a Finished effort.
- **Liveness.** Liveness is never recorded. In the live view, a dead room holding a queued Send and a dead main count as Requires attention, and Bernardo acts in the terminal or claupit.

  _Amended 2026-11-10 by ADR 0016: this now reads "the Board records no liveness, and what it shows live is computed every time". Main may record a drill, its observation at one moment as NEXT is its claim, and only when the drill's result changed._
  _Amended 2026-11-11 by ADR 0020: an effort under an alarm (Main down for 3 min, or Drill late) Requires attention, as one row per effort. A lane's or a room's diagnosis alone never does._
  _Amended 2026-11-11 by ADR 0023: an effort already Main down when the watchdog first starts keeps its row, as an alarm standing from before that is never pushed. Each open hard stop is one Requires-attention row that names its ticket._

  _Amended by orchestrator ruling at spec review (2026-09-30): on a Finished effort — and for rooms on a `dropped` ticket — rooms and a dead main no longer count as Requires attention, and Abandon and Send are refused. A Finished effort is read-only (CONTEXT.md) and nothing in it waits on Bernardo; without this, a merged effort whose main has exited could never be Settled._

  The scrubber shows only what the Records and Send logs say. Ticket 12 decides what counts as alive.
- **ETA.** The Board computes it and no Record stores it. The command exposes it as `matt-board eta <effort>`, and matt-status prints that output rather than computing an ETA from the INDEX. An effort without the Board shows `ETA unavailable without matt-board`.
  - _Rewritten 2026-10-12 (it replaces the step-duration simulation of 2026-09-30). A backtest of every finished effort (`scripts/eta-backtest.ts`) showed the simulation was ×3.5 off at the median and far too short: it counted agent busy time as if work ran around the clock, while most elapsed time is silence (nights, days off, quota stops, rooms waiting on Bernardo) and work not yet registered._
  - **What is left**, per ticket kind: the open tickets over that kind's throughput, tickets finished per *active hour* (time between writes no more than 1h 30m apart), counted while some ticket of the kind was under way. This effort's own rate once it has 3 finished tickets of the kind, else the median of earlier efforts'. A decision's rate includes Bernardo's answering, so his pace needs no model of its own. No rate at all: "not enough history yet".
  - **The build before it is planned:** as many build tickets as earlier finished efforts had (median), at their build rate ("build not planned yet: 14 tickets assumed").
  - **On the calendar:** the active work left is laid on the share of each hour of the day the Board is worked (learned from every effort's writes), so the finish is a time: "likely done Wed 14:00".
  - **The range is the forecast's own track record:** each finished earlier effort is replayed at 10%…90% of its span, the forecast made from what was known then and set against when it finished; the 10th and 90th percentile misses widen the likely figure into an 80% range ("between today 18:00 and Thu 10:00"). Below 20 misses a default band (0.22×–2.5×, measured 2026-10-12) stands in.
  - **Stalled:** main down, or nothing written for 3h with nothing waiting on Bernardo, while work is left: "stalled: main down for 4d 9h · then ~11h of active work", never a finish time.
  - What waits on Bernardo now is named, not predicted: "waiting on you now: 2 rooms and 1 hard stop".
  - Scored on the efforts of 2026-10: median miss ×1.65 (from ×3.5), no bias, 63% within 2×.
- **The INDEX.** It stays the orchestrators' markdown notebook for prose, decisions, carry-forwards and NEXT, and the Board never reads it. Every state change is written to both the INDEX and the Status Record.
- **Older efforts.** Only efforts charted with the updated skills appear. There is no importer. budget-app, four other projects and this chart are not shown.

## Considered options

- **Parse today's files** (INDEX, map, tickets, briefs, harness records, git). Rejected. Research 04 found that the INDEX does not parse: its states are free text and its time cells are empty or approximate. The harness is purged after 30 days and cannot tell which effort an agent belongs to.
- **The Board journals what it observes, with no skill changes.** Rejected. It records only while the Board runs, and it never sees lane states such as ready or accepted.
- **A separate effort-log format next to room Records.** Rejected in favour of one command, one storage rule and one kind of source to replay.
- **Machine files in the repo's `.scratch`, as ADR 0003 had it,** with or without a Board-side copy. Rejected. Two copies need a rule for which one wins, the Settled fact dies with the repo, and Send logs, which can hold credentials, would land in git.
- **Lanes publishing their own Record.** Rejected. Accepted and merged are the orchestrator's calls anyway, and lanes stay unchanged.
- **Retyping blockers by hand, or the Board reading headers live.** Rejected. The first invites typos. The second loses changed edges from the scrubber and surfaces parse errors only on the Board.
- **Free-text states.** Rejected: research 04's `ACCEPTED r2 (held; lands via ticket 10)` is what this rules out.
- **The ticket path as its identity.** Rejected: folders move between efforts, as `issues/`, `build-issues/`, `tickets/` and `map/` show.
- **A fixed priority between Records** (the Orch beats main). Rejected: it hides a writer bug instead of showing it.
- **Inferring main's ask flag from an idle session.** Rejected: main is idle whenever it waits on teammates.
- **Only main records the merged PR.** Rejected: Bernardo merges on GitHub, often after main is idle or dead. **Bernardo marking the effort finished** was also rejected, since it adds a Board write that ADR 0001 does not allow.
- **The Board recording observed liveness.** Rejected: it would be a source only the Board saw, which no one could rebuild (ADR 0002).
- **An importer for older efforts, or listing them without a graph.** Rejected: an importer would be heuristics over the prose research 04 found unreliable.
- **matt-status's current ETA** (a sum of `ceil(tickets / lanes) × median cycle` per stage, as one number, from this effort alone). Rejected as unrealistic: every ticket weighs the same, it ignores the critical path and review rounds, and it waits for two merges. **A second ETA written in matt-status's prose over the INDEX and git** was also rejected, because it would diverge from the Board on unreliable timestamps. **Predicting Bernardo's own time** and **estimating the build before its tickets exist** were rejected: both vary too much to be realistic.
- **Generating the INDEX tables from Records, or retiring the INDEX.** Rejected for v1. Generation breaks the one-writer rule, because main also edits the INDEX by hand.

## Consequences

- ADR 0003's "Files" point is replaced. Room Records and Send logs live in the effort's folder in the Board's directory, not in `.scratch/<effort>/rooms/`. Ticket 11's concern about credential answers in git-tracked `.scratch/` goes away.
- Ticket 12 discovers efforts by listing the Board's directory. It owns what counts as alive and where the directory sits.
- Ticket 13 lays out the ETA's range and its "your time" clause, broken nodes, and collapsing by group and stage.
- The matt skills change:
  - matt-flow opens the effort, writes `EFFORT:` into the INDEX and briefs, records tickets, agents, asks, NEXT and the PR, and records each change of main session.
  - matt-team-loop and matt-master-team-loop record their tickets, delegation, lanes, states, SHAs, stages and NEXT.
  - to-tickets gives each ticket a `size`.
  - matt-status reads Status Records and prints `matt-board eta`.
  - matt-lane does not change.
- The first effort gets no ETA until it has 3 finished tickets of a kind.
