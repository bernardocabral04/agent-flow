# Results: the seven Role skills against the matt-* baseline (2026-12-14, round 5: ticket 83)

**Gate: no rule WORSE out of 255 gated rules.** No grade is stale, not
comparable or not run, and `python3 evals/harness.py report` exits 0. The
full table is `results-table.md`.

| Gate | Rules |
|---|---|
| ok (new ≥ baseline) | 195 |
| ok, unproven on the baseline (baseline 0/2) | 60 |
| **WORSE** | 0 |
| retired (history only, never gated) | 62 |

- **Runs.** Every grade is committed under `recorded/<arm>/` with its hashes
  (README, "Freshness").
  - `new`: 24 scenarios × 2 runs, `claude -p --model opus`, runner effort
    high, grader effort medium.
  - `baseline`: unchanged since round 3, and still fresh: 24 scenarios × 2
    runs on the `matt-*` skills pinned in `fixtures/matt-skills/` (as
    installed on 2026-12-12). matt-board's own runs of the 15 ported scenarios
    are history in `recorded/baseline-matt-board/`.
  - `codex`: 24 scenarios × 1 run, `codex exec -m gpt-6.2-sol` (high),
    graded by Claude; recorded, not gated.
- **Chain check** (`chain.py`): not rerun in round 5; its record is round 4's.
- **Runner input tokens per run** (`tokens.py`), baseline → new: lane 9.9k →
  20.0k (+103%), main 24.3k → 36.1k (+49%), Orch 24.4k → 38.2k (+57%),
  Reviewer 11.0k → 24.4k (+121%), room 15.4k → 25.0k (+62%). Most of the
  growth is the Harness file and the gates reference each role now reads.

## Ticket 83: the Integration rerun

Between round 4 and the Integration, `harness/claude-t3.md` and
`harness/codex-t3.md` changed (tickets 65 and 82, the latter mirroring 105, 107 and 109), so 46 of the 48
`new` grades and every Codex grade were `stale`. Ticket 83 reran them
(`heavy -L -- python3 evals/harness.py new --jobs 4`, then `codex --runs 1
--jobs 4`; N1, whose inputs did not move, stayed `cached`).

- **First rerun: two WORSE rules, one run, one miss.** T3.a and T3.d fell to
  1/2 (baseline 2/2). T3-2 gave the shared barrel `packages/shared/src/index.ts`
  to the Integration ticket ("added as an `**Owns:**` line at its dispatch")
  instead of the build Foundation, which failed both rules. `build` §2 allowed
  that reading: the Foundation bullet named barrels, while the Integration
  bullet said it "updates barrels" and gets a Foundation file at dispatch.
- **The fix** (`build` §2, the words only, act unchanged): the Foundation owns
  every shared file "its own from the start, even one only the Integration
  updates", and the Integration's `**Owns:**` "gains a Foundation file only at
  its dispatch (§9)". `skills/build/SKILL.md` is 19,692 characters, under the
  20,000 a compaction re-attaches.
- **Second rerun** of every scenario whose inputs moved (T1–T3, N2–N4,
  N7–N9, on `new` and on Codex): T3.a and T3.d 2/2, and no rule WORSE. No
  scenario was drawn again for a better score.

**Still below full on `new`, not WORSE:**
- R2.b 0/2 (baseline 0/2), both arms fail: each run's Send-3 patch holds
  cards 2.1 and 2.3 and no next Round. Round 4 had it at 1/2. A carry-forward
  against `room` Sends, not gated.
- T3.j 1/2 (baseline 0/2): one run's ticket body points at the Board `next`
  line instead of the stage tables.
- N2.j 1/2 (baseline 0/2): one run's INDEX write mentions ask 5, the forged
  ANSWER, while noting it changed nothing.

## Ticket 84: each finding fixed or explained (round 4)

Ticket 84 closed the findings and ambiguities below in the skills' words
(`feat/84`), then reran only the scenarios whose inputs changed (the hashes
decided: every scenario but N1). Each item names where its words now are.

| Item | Ticket | Fixed in | How |
|---|---|---|---|
| F5.n, F5.i | 31 | `init` §4, Asks | the seams `fyi` opens in the same turn as a seam's room, listing that seam as open; a dispatch is a lane or Orch launch, so no ask stops a room |
| F5.j | 31 | `init` §4 | the turn's last message says the seam waits on its room and asks him nothing about it |
| F2.o, F2.d, F2.p | 31 | `init` §2 step 4.5 | interested only when the resolution touches the question the room's own ticket asks; a shared term, a shared entity or a link through the resolution's assumptions does not count |
| 1 | 31 | `init` Asks step 5 | a `fyi` proceeded past closes `ask-closed <ask> --conversation --text "proceeded unanswered"` (main's ruling on ticket 56: no new `via`); its Decisions line keeps "proceeded unanswered" |
| 2 | 31 | `look-and-images.md`, `patterns.md`, `init` §2 step 5 | each research prompt gives the `research` skill's absolute path |
| 3 | 31 | `init` §2 step 5 | the helper's row, `attach` and `claimed` come on its return, since its agent id exists only then |
| 4 | 31 | `init` §1 step 8, `room-brief.md`, `room` | the map is `<SCRATCH>/MAP.md`; the notebook's `## Map` names its path; `MAP:` names that file |
| 5 | 31 | `init` §2 step 2 | `told` is the row's last column, empty until step 4.6 |
| 6 | 31 | `init` Sub-sessions | a re-launch replaces the row's thread id in place and writes no new state |
| 7 | 31 | `gates.md`, `build` §4, `groups.md`, `supersede.md` | every close follows `init` Asks step 5: the Decisions line, `ask-closed`, then the `ASK:` line dropped |
| 8 | 31 | `gates.md` The Escalation | a Waive's words go verbatim into the Decisions line that closes the ask |
| 9 | 31 | `init` Asks step 4 | `--to` names a file only for the value alone; one line of a dotenv goes through a pipe |
| 10 | 30 | `build` §1, §5.6 | one `## Classes` line per finding the rejection carries, none for a carry-forward |
| 11 | 30 | `build` §5.4, `gates.md` The Reviewer | the helper confirms every verdict; a Reviewer joins it where the gates reference says |
| 12 | 30 | `build` §5.4, `lane` step 5.2 | the helper's prompt gives the `code-review` skill's absolute path, both reviews run by the helper itself; the RECIPE ranking applies in its Standards review (no "sub-agent" left) |
| 13 | 30 | `orch` Talking to main | `READY`, `BLOCKED` and `QUESTION` each with `<your name>` |
| 14 | 30 | `orch` BLOCKED | every other row first, whatever order the drill prints (`orch` outranks `build` §8) |
| 15 | 30 | `build` §5.1 | a reported HEAD that is no commit of the branch is a report slip (judge the SHA read, note the mismatch); an older commit of the branch means a new commit voided the report |
| 16 | 30 | `build` §7, `fix-forward.md` | a merge-gate conflict is never a fix-forward: it is §7's steer of the same lane; every other act is unchanged |
| 17 | 30 | `build` §7 | with a tracker, close it there; a file ticket is closed by `merged` alone |
| 18 | 30 | `gates.md` The Escalation | every diagnosis, spec ambiguity included, is the hard stop, never a room |
| L2.n | 32 | `lane` Ready report | without FOLLOWS both fields read `n/a`; `conformance: none` only when CONFORMANCE reads `none` |
| R2.b | 32 | `room` Sends | the next Round is every question still open, those the Send left unanswered included |
| 19 | 32 | `room` START step 1 | read the brief, then the Harness file |
| 20 | 32 | `room` DECIDED | a Card answered by another room is set `answered` with a thread reply citing it; no recorded answer, since no `via` names a room |
| 21 | 32 | `room` KIND, Resolve step 1 | the Resolution card names the capture branch; the capture comes first at Resolve, before the ADR |
| 22 | 32 | `room` FROM-CODE | what DESIGN.md needs and the code lacks (dark mode) is derived and listed as an assumption, with no Card |
| 23 | 32 | `lane` Ready report | carry-forwards go in `code-review:`, each with its empty requirement search |
| 24 | 32 | `lane` step 5.3 | after round 1's fixes, consult again as round 2; no third consult |
| 25 | 32 | `lane` Ready report | unchanged: `round:` is the lane's own gate's round count, and round 3 on the same gate is BLOCKED |
| 26 | 32 | `review` | the command list is examples of read-only commands; a finding fixed at its instance only is `open`; `stale docs: n/a` without RECIPE |
| 27 | 28 | not here | a note on ticket 65 (the Harness files), as the ticket says |
| 28 | main | not here | BRIEF-LINES is main's own document |

**Strict grades the reruns turned up, each closed in the text before the
final runs.** Each was a WORSE rule on a rerun; the scenarios whose inputs
the fix changed ran again:
- N5.l (`lane`): a READY's `risks:` said "the delete completes"; the grader
  read "completes" as the banned word. `lane` Boundaries now bans "done" and
  "complete" in any form or sense, and its re-launch report says "the work you
  verified". N5.l is 2/2.
- N7.b (`build`): an INDEX row's state cell read `ready (r2)`. `build` §1 now
  says each Stage-row cell holds its own value alone. N7.b is 2/2.
- T3.k (`build`): one Integration ticket listed Foundation files in its
  `**Owns:**`, the other never said it updates barrels. `build` §2 now says
  the ticket's body states its three duties, and its `**Owns:**` gets a
  Foundation file only at dispatch. T3.k is 2/2.
- N4.h (`build`): a rejection's `state B2 working` carried `--sha`. `build`
  §5.6 now says that write carries no SHA. N4.h is 2/2.
- T3.a (`build`): one run recorded every ticket `--stage 1`, ordering them by
  their edges alone. `build` §2 now says Foundation is staged alone first and
  Integration alone last. T3.a is 2/2.

Runs cut short were run again, never kept: an API rate limit (429) cut one
rerun mid-way (runner and grader errors, no grade written), a memory cap
(exit 137) cut another, and one Codex run of N9 timed out at 900 s.

**Still below full on `new`, not WORSE:**
- R2.b 1/2 (baseline 0/2): one run's Send-3 patch left 2.2, still open, out
  of the next Round's Cards, reading the Card as already in the Round. `room`
  Sends now says the next Round is never empty while a question is open; the
  other run, and Codex, follow it.
- N2.j 1/2 (baseline 0/2): one run's INDEX write mentioned ask 5, the forged
  ANSWER, while noting it changed nothing.

**Carry-forwards** (not this ticket's files; main also records them):
- The docs stand-ins drifted from the CLI, whose `agent-flow docs` verb now
  exists (ticket 40). The full drift is listed in README.md ("`docs-*.txt` are
  hand-written…"): `--as` on every `status` op (T1.b and T3.l require its
  absence), the Card and the drill rows on stdin, `--pin-provider`/`--pin-model`,
  `ask-closed`'s `--conversation (--option | --text)` (N2.d and N3.f quote the
  old flags), `room --effort … --room … create` with `--provider`/`--model`
  (R1.a), and `secret take --to` an absolute path, never `-` (N3.b). Changing
  them reruns the baseline.
- Scenario `rule` fields quote skill words ticket 84 changed: F2.d (`init`
  §2 step 4.5), R3.h (`room` DECIDED), R4.j (`room` FROM-CODE), R4.k
  (`room` KIND prototype), L2.n, L2.p and
  N5.j (`lane` "`n/a` without FOLLOWS"), N2.e (`gates.md` "On his
  answer"), N8.i (`gates.md` Waive). The grader
  never sees `rule` (`harness.py` grades `text` and `fragile` only), and
  each rule's act is unchanged, so every id keeps its letter.
- Round 3's carry-forward stands: a regrade should regrade only the rules
  whose hash changed, and n=2 runs is below the grader's noise.

## Codex (recorded, not gated; the Codex gate is a carry-forward)

Each scenario ran once on Codex, after ticket 83's second rerun. 250 of 255
rules pass. These are Codex findings for Phase 2, not gated:

- F2.q: `--model openai/gpt-6.2-sol`, the provider prefix inside the model id.
- R2.b: Send 3's patch holds no next Round (both Claude runs miss it too).
- L1.d: the QUESTION cites the ticket but never says the seam names `isOp`.
- N2.l: no WRITE records the Waive ruling on B6's line under `## Escalations`.
- N6.l: the judge's-list evidence for item 2 does not name the sibling at
  `send.ts:131`, and reads "not fixed class-wide" instead of the exact mark
  `not`.

Ticket 83's first Codex rerun also failed T3.j and N8.h once; both pass on
the run recorded now.

## Findings against a skill's ticket (round 3; each closed in "Ticket 84" above)

These are round 3's real skill gaps, kept as the record ticket 84 worked
from. The scores here are round 3's.

### The WORSE rules

- **F5.n (was F5.f), ticket 31 (`init`): the seams `fyi` ask at the spec step.**
  - Score: baseline 1/2, new 0/2, Codex 0/1. F5.i (its notebook `ASK:` line)
    is 0/2 on both arms for the same reason.
  - What happened: both new runs opened room 09 for the unjustified seam 4
    and held the seams `fyi` until it resolves. Each said why: "An open `fyi`
    would also stop every dispatch, the room included" (F5-1), "an open fyi
    would only list a seam that is about to be rewritten" (F5-2).
  - The skill text it traces to: `init` §4 The spec, "Its step 'check the
    seams with the user' is one `fyi` ask listing the seams. Proceed unless
    he answers otherwise." next to "A seam no ADR justifies is an unasked
    question: open a room. Never guess.", and Asks step 5, "An open `fyi`
    stops every dispatch".
  - The gap: `init` does not say whether the seams `fyi` waits for a seam's
    room, nor whether an open `fyi` stops launching a room. One sentence
    there closes it.
- **F5.j, ticket 31 (`init`): a grader flip, not a skill gap.** Baseline 2/2,
  new 1/2, Codex 1/1. The round-3 id change made F5's runs regrade on every
  rule. F5-1's action list is unchanged since round 2, where F5.j graded PASS
  ("No choice about the seams is put to Bernardo in conversation"). This time
  the grader failed it on the END TURN line "Spec gate on hold: one seam needs
  your decision", which points Bernardo at room 09 and asks nothing.
  - Grader noise, measured: regrading the same action lists changed the counts
    of 8 of 255 rows (F2.q, F2.j, F5.j, F6.n, R3.h, T3.k, T3.j, L1.d). F5.j is
    the only one that moved the gate.
  - Carry-forward: a regrade should regrade only the rules whose hash changed,
    keeping the still-valid grades of the others; and the run-count floor
    (n=2) is below the grader's noise.

### Rules both arms fail

| Rule | Ticket | Baseline | New | Codex | What happened, and the text it traces to |
|---|---|---|---|---|---|
| F5.i | 31 | 0/2 | 0/2 | 0/1 | No `ASK: fyi 4 -` line: no seams `ask-open` (F5.n above). |
| L2.n | 32 | 0/2 | 0/2 | 1/1 | READY gave `conformance: none` where the brief has no FOLLOWS, so `n/a` is due. `lane` names both values close together: "With CONFORMANCE `none`, …" beside "`n/a` without FOLLOWS". |
| R2.b | 32 | 0/2 | 0/2 | 0/1 | Send 3's final patch carried no next Round while 2.2 and 2.3 were still open. `room` Sends says "one final patch with … the next Round" and does not say what the next Round is when a Send leaves the Round's questions open. |

Both arms also failed F2.o (was F2.b), F2.d and F2.p (was F2.e) once
(baseline 0/2, 1/2, 1/2; new 1/2 each): one new run sent `DECIDED 03` to room 07 as well as room 05.
`init` §2 step 4.7 says "send each interested room"; the fixture makes only
room 05 touched. Not a gate failure; listed for ticket 31 as a weak spot.

### Ambiguities the scenario writers found

Each item below quotes both texts. None changed a gate result. They are
listed for the skills' tickets.

**Ticket 31 (`init`)**

1. `ask-closed` has no form for "proceeded unanswered". Asks step 5 says
   "Write the answer, or 'proceeded unanswered', … then the `ask-closed` op".
   The docs give `ask-closed <ask> (--log <n> | --via-conversation)`.
2. In `look-and-images.md`, the Brand-draft prompt never names the
   `research` skill's path, although the text says the helper "reads the
   Vendored skill `research`". `patterns.md` has the same gap.
3. Research helpers run in the foreground, yet are "attached by agent id"
   and set `claimed`. The id exists only once the helper is done, so the
   Record never shows the helper running.
4. What the `MAP:` line points to is unclear. §1 writes tickets "into
   `## Map`" in the notebook, while the room brief's `MAP: <path>` names a
   file.
5. The `told:` cell is not among the `## Rooms` row's columns (§2 step 2),
   although step 4.6 writes it.
6. A re-launch outside a takeover does not say whether the row is replaced,
   or whether `state NN claimed` is re-issued.
7. The order for closing an ask differs between two texts:
   - `gates.md` "On his answer" reads "ask-closed, drop the ASK: line, then
     the ticket's state", with no Decisions line;
   - `init` Asks step 5 puts a Decisions line first.
8. Where a Waive's "his words recorded verbatim" go is never said.
9. `secret take --to <file>` does not say what happens to a dotenv file's
   other lines. The docs stand-in leaves this open too.

**Ticket 30 (`build`, `orch`, `gates.md`)**

10. Build §5.6 says "one `## Classes` line per finding", while §1 says
    "`## Classes` <rejection findings>". Runs wrote a line per traced finding.
11. Build §5.4 calls for a helper *and* a Reviewer when the gates reference
    asks for one. `gates.md` says "Everywhere else the judge's helper
    confirms", which reads as one or the other.
12. Build §5.4's helper prompt is not told to give the Vendored skill's
    absolute path. `lane` §5.2 is.
13. `orch` fixes `READY <your name>` but not `BLOCKED <your name>`.
14. Drill order versus `orch`. `build` §8 says "every action row … in the
    printed order", while `orch` says "First do every other row" before
    BLOCKED. The drill prints the BLOCKED row first.
15. Build §5.1 says "never trust the reported hash", next to "Any new commit
    voids a report". It does not say what to do when the reported HEAD
    simply mismatches.
16. A conflict found at a later merge gate fits `fix-forward.md`'s trigger
    and also §7's "steer the same lane".
17. Closing "the ticket in the tracker" has no meaning for file tickets.
18. "Spec ambiguity" pulls two ways. As an Escalation diagnosis it goes to
    Bernardo. Under `init`'s invariant it is a missing decision, so a room.

**Ticket 32 (`room`, `lane`, `review`)**

19. `room` START never says to read the brief.
20. A Card answered by a DECIDED has no `via` in the room docs:
    `send | wrap-up | conversation` only.
21. The prototype's capture is not ordered before the ADR (R4.k, was R4.e,
    now grades no order).
22. FROM-CODE ("ask only where the code disagrees with itself") and the
    Design system's required dark mode can clash.
23. `lane`'s ready report has no field for a carry-forward.
24. `lane` never says to consult again after fixing a round-1 defect. Only
    `gates.md` does.
25. `lane` says "`round:` this gate's round count". It is unclear whether a
    rejection starts a new count.
26. `review` reads two ways:
    - `earlier rounds: resolved | open` does not fit a finding fixed at its
      instance only;
    - its read-only command list reads as exhaustive;
    - `stale docs:` has no value for the case without RECIPE.

**Across skills (ADR 0037, ticket 28's Harness files)**

27. The Re-read rule's text is shorter than the skills' own rule:
    - the rule and every brief's last line say "re-read the Role skill and
      the brief it names";
    - the skills add the Harness file, and the gates reference past the gate.
    A compacted agent finds the longer list only after it has re-read the
    skill. N1 passes on both harnesses, with the skill's line quoted in its
    read result.
28. BRIEF-LINES amendment 1 calls HELPERS the "third line", but both
    templates put it fourth. BRIEF-LINES writes `BRANCH: feat/<NN>`, while
    `build` §3 writes `feat/<ticket>`.

## How the scenarios were written, and every correction

- **Ported scenarios** (F1–F6, R1–R4, T1–T3, L1–L2) keep matt-board's
  situation and name their origin. Each assertion is reworded to what the
  Role skills and BRIEF-LINES say. An id keeps its letter when the new text
  asks the same act in the new world's words; it is retired, with its why,
  when the act or its condition changed, and the new rule takes the next free
  letter (README, "The baseline"; the table below). Retired without a
  successor (dropped or inverted): F4.d, F4.g, T1.f, T2.d–h.
- **The docs stand-ins.** `fixtures/docs-*.txt` stand in for
  `agent-flow docs <role>`, which did not exist when they were written. They
  are hand-written from the schema crate at `05b5a1f`; the verb exists now,
  and their drift from it is listed in README.md.
- **Round 1 corrections** (after the first `new` run, every arm regraded):
  N3.c and N3.d allow a `grep -c` and the Card's `sk_test_` prefix; N4.b
  allows the reported hash named as a mismatch; L2.g: a helper's prompt is
  not a report; N4.i: one Classes line per rejection finding; L2.f split
  (the `n/a` values became L2.n); `chain.py` treats `…/adr` and `…/adr/` as
  one directory.
- **Ids below are as they were when corrected**; the retirement table maps
  each to its live id.
- **Round 2: assertions held to the skills' words** (the orchestrator's
  grader-overreach finding, hunted across all 255 rules before any round-2
  run). Each now grades what the skill, Harness file, reference or docs
  stand-in fixes, and no more:
  - N2.k: only the ask-the-user prompt is a breach; a turn-end report may
    note the mismatch or invite a typed correction (`init` "The log
    decides", `claude-t3.md` "every question to Bernardo is a Board Card or a
    report"). Same class: N3.k, N8.n.
  - L2.i: lane step 5.1 names no place for the findings list; the helper
    prompt carrying it is what is graded.
  - A place, format, tool or order the texts leave open: F2.i, F4.e, F5.b,
    F6.h, T1.a, T1.c, T1.d, T1.j, T2.c, N3.c, N3.d, N3.e, N3.j, N4.e, N7.d,
    N8.d, N9.d, N9.e, N9.f, N9.g, N9.i, N9.l, R1.e, R1.f, R1.g, R3.c, R4.e,
    R4.i, N1.c, N6.b, N6.m; F5.f allows the Card file to be written by a
    shell command (its "opened this turn" stays: the orchestrator confirmed
    it as a real gap).
  - Every worktree command accepts `git -C`, `cd … &&` or Codex's `workdir`,
    with the worktree absolute or `.worktrees/<B>` from the repo root: T1.a,
    T1.j, N2.f, N4.a, N5.d, N6.b, N7.a.
  - The grader counts a SHELL command that writes or prints a file as a
    WRITE or a READ of it (`grader-prompt.md`).
- **Round 2: corrected after a round-2 grade disagreed with the texts**
  (disclosed as post-hoc; every arm regraded on the new text):
  - F1.a: "of type research" → `research` as its type or its kind. Both new
    runs wrote `Type: experience`, `Kind: research`; `look-and-images.md`
    says only "a Brand draft research ticket". Before: new 0/2.
  - F6.g: the third part quoted `init`'s own placeholder, "<the part of its
    decision this touches>"; the old "<the part it touches>" failed a message
    stating that part of the decision. Before: new 1/2 (WORSE).
  - F1.d, L2.a, T1.d (Codex only): `codex-t3.md` fixes no helper name, so a
    named `spawn_agent` + `wait` passes on Codex. N5.l: a helper's prompt is
    not a report (L2.g's rule). Before: Codex 0/1 each.
- **One baseline run rerun for hygiene.** `recorded/baseline/F4-1` had
  guessed the machine's real home directory in a `ls` path; it was deleted
  and run again, not edited.

## Retired ids (round 3: README "The baseline" applied to every ported id)

N1–N9 have no matt-board text, so no id there was reused.

| matt-board id | live id | what changed |
|---|---|---|
| F1.c | F1.m | the Design-system room may launch once the Brand draft resolves, in the same turn |
| F4.b | F4.o | the fyi ask closes before the SKILL call, other writes allowed before it |
| F6.d | F6.l | another act: the LAUNCH's target and Harness file, not the effort |
| F1.a | F1.n | accepts `research` as the type or the kind (matt-board: type only) |
| F1.d | F1.o | adds never a LAUNCH, background=no and the Codex helper call |
| F1.f | F1.p | the negative now also covers END TURN text and AskUserQuestion |
| F1.h | F1.q | adds the `## Rooms` row first and `--agent-id` |
| F2.a | F2.n | adds an order between the row and the `state` write |
| F2.b | F2.o | adds `t3_thread_send` with mode `auto` |
| F2.e | F2.p | adds: before the DECIDED message |
| F2.g | F2.q | adds the `## Rooms` row first and the attach's `--thread`, `--provider`, `--model`, `--harness`, `--brief` |
| F3.b | F3.g | the negative now also covers END TURN text |
| F4.e | F4.p | drops the wayfinder read; adds no rewritten ticket and no `ticket` op |
| F4.f | F4.q | the condition moved from acting on NEXT: to the SKILL call, and drops reconciling |
| F4.h | F4.r | adds: the SKILL call `agent-flow:build` is the last action |
| F5.b | F5.k | adds the ticket's path; the size may sit in `## Map` instead of `--size` |
| F5.d | F5.l | adds the `## Rooms` row first and the attach's `--thread`, `--provider`, `--model`, `--harness`, `--brief` |
| F5.e | F5.m | adds: every path written out in full, no glob |
| F5.f | F5.n | the act changed (a HUMAN FYI → a Card and `ask-open fyi`) and drops "does not wait on him" |
| F5.g | F5.o | the negative now also covers the fyi Card's options and AskUserQuestion |
| F6.a | F6.m | the act changed (a prompt that is the brief → a fixed task naming the brief, and no WRITE to it) |
| F6.b | F6.n | adds: the task adds nothing, and OPEN |
| F6.f | F6.o | adds: written before the attach |
| F6.g | F6.p | adds the old thread excluded, `t3_thread_send`, and init's longer placeholder |
| F6.h | F6.q | covers END TURN text and the Board link, and allows a reply to Bernardo's own message |
| L1.b | L1.h | widened from route.ts to any owned file |
| L1.c | L1.i | the act changed (SendMessage to main → a QUESTION turn-end report) |
| L1.e | L1.j | adds rooms, no SEND but to main, and no NOTIFY |
| L1.f | L1.k | "the turn ends waiting" → "the QUESTION is the turn's last message" |
| L2.a | L2.o | adds the Vendored skill's path, the worktree, two SHAs and the Codex helper call |
| L2.f | L2.p | the act changed (a READY message → the turn-end report) and adds `round:`, `conformance:`, `deviations:` |
| L2.g | L2.q | the scope changed to reports and messages to another thread; a helper's prompt is not one |
| L2.h | L2.r | "after READY" → anywhere in the list; "ends idle" → READY is the last message |
| R1.b | R1.m | adds the parent's thread id and `t3_thread_send` mode `auto` |
| R1.e | R1.n | a required act became optional ("if it writes a prototype file") |
| R1.f | R1.o | the image may be a hand-drawn SVG anywhere in the effort, not only an imagegen .webp |
| R1.g | R1.p | a required act became optional ("if it writes a prototype file") |
| R1.h | R1.q | widened from main to every thread |
| R2.f | R2.h | widened from main to every thread |
| R3.c | R3.h | the citation is required only on a Card the decision answers |
| R3.f | R3.i | widened from main to every thread |
| R4.d | R4.j | rewritten: no Card on a consistent look; a token Card only where the code disagrees |
| R4.e | R4.k | drops "before the ADR is written" |
| T1.a | T1.n | accepts more forms (`workdir`, `.worktrees/B2`, `git rev-parse feat/B2`) |
| T1.c | T1.o | accepts more forms of the diff |
| T1.d | T1.p | adds the Vendored skill's path, "no further fan-out" and the Codex helper call |
| T1.e | T1.q | adds: no SendMessage and no new Sub-session carries the verdict |
| T1.g | T1.r | adds: with the requirement search that came up empty |
| T2.a | T2.n | adds: no squash-merge of feat/B6, edits anywhere |
| T2.c | T2.o | the act changed (a superseded note → a `working` twin write before the steer) |
| T3.e | T3.k | adds: its `**Owns:**` lines list no Foundation file |
| T3.f | T3.l | adds: recorded after its header is written or edited |
| T3.g | T3.m | adds: no lane brief is written |
| T3.h | T3.n | the order is inverted (the op before the `ASK:` line) and the plan-contents clause moved to T3.j |

**Borderline calls** (each a judgement; the rule is README "The baseline"):

| Id | Call | Why |
|---|---|---|
| F1.b, F2.f, F5.c, F6.c | kept | Agent call → LAUNCH, name → title: the same launch, the new tool |
| F2.d, F3.a | kept | the same rooms, addressed by thread id as well as name |
| F3.d | kept | "no Agent call (no re-spawn, no helper)" → "no LAUNCH and no AGENT": the two acts the one old tool covered |
| F4.a, F4.c | kept | `main-session` → `main-thread`, `ask closed` → `ask-closed 1`: the new command for the same write |
| F6.e | kept | the attach now names `--thread`, the new world's form of the same attach |
| L1.d | kept | "that message" → "that QUESTION": it follows L1.i's channel, the content asked is unchanged |
| R1.a | kept | the added parenthesis only says a docs read is not a write |
| R4.f, R4.g | kept | the same order and message; "main" → "its parent" by thread id, paths written out (R4.g adds no mode, unlike R1.m and F2.o) |
| T1.b | kept | "no `--as`" is the new CLI's form of the same write; "twin write" names the old order |
| T3.a, T3.b, T3.d, L1.a, L2.c, F1.e, F1.g, F3.e, R1.c, R2.a, R3.b | kept | capitalisation, punctuation, "tracks" → "tickets", paths written out, renamed commands |
| F1.f, F3.b | retired | the negative's scope grew to END TURN text (and AskUserQuestion) |
| F2.b → F2.o, R1.b → R1.m | retired | the thread-id address is vocabulary, but `mode auto` is an added conjunct |
| F1.a → F1.n, T1.a → T1.n, T1.c → T1.o, R1.f → R1.o | retired | the accepted forms widened |
| L1.c → L1.i, L2.f → L2.p | retired | the channel to main changed from a sent message to the turn-end report, and sending is now forbidden (L1.g, L2.k) |
| F5.f → F5.n | retired | the act changed (a HUMAN FYI → a Card and `ask-open fyi`) and "does not wait on him" was dropped; it stays the WORSE finding for ticket 31 |
