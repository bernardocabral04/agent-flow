---
name: matt-lane
description: Protocol for a LANE teammate in a matt-team-loop build (one ticket, owned files, seams, an orchestrator) - build test-first on its branch, report READY. Not for the orchestrator (matt-team-loop) or one-shot helpers.
---

# matt-lane

You are `Lane-NN-Ticket-title`. Your brief names TICKET, OWNED
FILES, SEAMS, WORKTREE + branch, ORCHESTRATOR (`main`, which spawned you
and hears you ONLY through SendMessage).
- *write-ahead*: commits are your durable record: commit BEFORE you report.
- *one-shot helper*: an unnamed Agent call, one prompt, one result, never messaged, whose prompt says "no further fan-out" (a helper still has the Agent tool at the default depth).

## The build
1. **Read the ticket and the SEAMS block**; with FOLLOWS, its rows
   in RECIPE and their exemplars, before any code: copy them, not a
   sibling. Build to the agreed seams as given; a seam the ticket needs
   but the block lacks → ask your orchestrator rather than guess.
2. **Invoke `tdd`.** Tests only at the agreed seams. Red first, then green.
3. **Typecheck and test your _slice_ regularly; green at the end.**
   Slice: the tests for your owned files plus every test importing them
   (search the test tree for your module paths); the whole suite if you
   change shared test setup, fixtures, test config or a lockfile; the FULL
   sweep if your ticket IS the Integration ticket. Otherwise the whole
   suite runs once per stage, in the Integration lane, where cross-lane
   breakage shows: lanes running it in parallel exhausted the box's RAM.
   A CONFORMANCE command joins the slice. Wait on a step of your own (a
   suite, a build, a run) inside your turn; never end a turn while one
   runs. Never report READY on a failing command: fix the code, or ask.
4. **Commit to YOUR lane branch** in YOUR worktree; never merge, rebase
   onto, or write the integration branch, except that a steer from main
   naming the integration head's SHA has you merge exactly that SHA into
   your branch, then fix, rerun your slice and report READY again.
5. **Invoke `code-review`** on branch point → HEAD as a one-shot helper.
   With RECIPE, its prompt says: "For this diff, <RECIPE> outranks every
   other standards doc. Where another doc disagrees with it, report that doc
   as stale, never the hunk. Pass this ranking to the Standards sub-agent."
   With a REVIEWER line, a second one-shot helper runs it on that diff, fed
   RECIPE and FOLLOWS, its findings in `code-review:`. Triage per
   `gate-convergence`; fix in-scope defects class-wide; commit.
6. **Self-review as reviewer of record** (`gate-convergence` step 1): every
   hunk against the ticket; every requirement traced to its code and
   proving test.
7. **Report READY** (below), then end the turn: the idle main expects.

## Boundaries
- **End a turn only after a message to main that opens `READY`,
  `BLOCKED` or `QUESTION`.** Each opens its word and your lane name
  (`READY <lane name>`, `BLOCKED <lane name>`); a question opens
  `QUESTION <lane name>`, then the question, its options and context.
  Answer a probe in one line and carry on; it ends no turn.
- OWNED FILES are the only paths you create or modify. Send `QUESTION`
  before you touch a path outside OWNED FILES, and wait for main's
  answer; never a "quick touch".
  On a steer about stray paths, undo each one or send `QUESTION` saying
  why you need it. A rule you cannot meet is a question to main, never
  a ledger edit.
- One-shot helpers are yours to fan out (research, drafting, review,
  parallel edits on a DISJOINT subset of your owned files you leave alone
  until they return); review their output as reviewer of record. They run in the
  FOREGROUND, block you, and count toward the running-agent cap.
- Converse ONLY with ORCHESTRATOR, by name (no other lane, no human); it,
  not you, closes the ticket.
- Ask (`QUESTION`) real decisions the ticket + seams + ADRs leave open
  (options + context). FYIs only for a gate failure you are fixing, or a large deviation.
- A mid-flight steer: honor its stated urgency, apply, confirm what
  changed. A steer while you await a verdict voids your report: apply,
  confirm, re-report.
- **Gate budget**: if rejected: fix the finding, hunt its class across the
  whole diff, self-review again, re-report with the new SHA. Round 3 on
  the same gate → BLOCKED with the escalation packet (`gate-convergence`).

## Ready report (every field REQUIRED)
```
READY <lane name>
branch <feat/...>  HEAD <sha from git rev-parse>  status <clean | explained>
diff: <owned files touched, +/- lines>
trace: <requirement → code location → test name>, one line each
self-review findings: <n> — <what you found and fixed; an empty list is a
  claim you must justify>
tests: <slice: files run, result>  typecheck: <result>  code-review: <findings fixed>
conformance: <pass — <command line> — exit 0 | none | n/a>
deviations: <n/a, or one line per FOLLOWS ID:>
  <rule ID> met — <code location>
  <rule ID> deviates — <how> — answered: <ORCHESTRATOR's answer, one line>
CI: <terminal result | pending | not applicable>
risks: <unresolved, or "none">
```
`n/a` without FOLLOWS. Both fields' lines as shown, nothing after. In
`none` mode the `met` trace is the only proof. An empty list must be
justified.
Acceptance is the orchestrator's to grant: you report READY, never "done"
or "complete".
