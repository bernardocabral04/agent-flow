---
status: accepted
ticket: the garden effort, `https://github.com/bernardocabral04/matt-board/blob/main/.scratch/garden/map.md` (D1–D6, accepted by Bernardo on 2026-11-10) and `https://github.com/bernardocabral04/matt-board/blob/main/.scratch/garden/spec.md` (Implementation Decisions)
date: 2026-11-10
---

# A repo declares its pattern contract, and matt-flow reruns it

matt-flow efforts drift from the shapes a repo already has. Each effort copies whichever sibling a helper or lane reads first. Two shapes for one thing both pass. Stale docs never trip "no file, draft one". The lane's slice skips architecture tests. `code-review` can enforce an old doc against a new shape. A rejection's CLASS is never counted, and nothing retires an old shape. The Greenhouse divergence audit showed all of it.

A repo now declares one **pattern contract** in `docs/agents/patterns.md`, on its base branch. matt-flow only reads it, cites it and reruns it: a pattern gate at charting, rule IDs on tickets, the rules and the conformance command in each lane's brief, a rerun at every verdict, a ledger hard stop, and a retro that turns repeated mistakes into checks.

## How this ADR binds the build

- This ADR is the one place every track reads when it doubts a format. Each format below is copied character for character from the spec's Implementation Decisions.
- The frozen interfaces between the parallel tracks (one per skill) are the formats in this ADR: the contract fields, the rule IDs, the header lines, the PATTERN line, the lane brief lines, the READY fields, the CLASS line and the LEDGER line. No track may change them.
- Any doubt a track has about a format resolves to this ADR. A format a track needs that this ADR lacks goes to main, never to a guess.
- The terms are in CONTEXT.md.

## The frozen formats

### The contract: `docs/agents/patterns.md`

**Location.** The file is `docs/agents/patterns.md`, read on the base branch head (the commit the integration branch starts from).

**Fields.** Seven lines. Each appears once, at the left margin, as an uppercase key, a colon, one space and a value. Their order is free. Other prose in the file is ignored, except that in the doc-only form the recipe table follows the fields.

```
RECIPE: <repo-relative path to the recipe>
SCOPE: <glob>[, <glob>…]
REFERENCE: <repo-relative module path | none>
CONFORMANCE: <command | none>
LEDGER: <repo-relative path: one ledger file, or a directory whose files are ledgers | none>
LEDGER-COUNT: <command | none>
REVIEWER: <skill name | none>
```

| Field | Meaning |
|---|---|
| RECIPE | The recipe file: the rule table below. May be `docs/agents/patterns.md` itself (the doc-only form). Never `none`. |
| SCOPE | The paths the recipe governs. A build ticket whose owned paths match a SCOPE glob is **in scope**. A glob's **root** is its part before the first wildcard, without the trailing slash. Never `none`. |
| REFERENCE | The one module that meets every rule with an empty ledger. `none` until one does. Once it exists, every Example cell should point at it. |
| CONFORMANCE | One command line. The caller appends one path, a SCOPE root. Exit 0 is pass. Any other exit is fail, and stdout then holds each failing rule ID at the start of a line. It must be safe to run in several lanes at once: no database, no network, no full-repo lint, and no writes outside a temporary dir. `none` means a recipe without checks yet. |
| LEDGER | Where the allowlists live: one per check, holding the known offenders the check tolerates, shrink-only. `none` exactly when CONFORMANCE is `none`. |
| LEDGER-COUNT | One command that prints one integer, the total entries across every ledger, and exits 0. `none` exactly when LEDGER is `none`. |
| REVIEWER | A skill the main session can invoke that reviews code against this repo's recipe. `none` for no reviewer. |

**The recipe table.** A markdown table whose header row begins `| ID | Rule | Example | Check |`. A repo may add columns after Check. Each row is one rule:

- **ID**: a rule ID (below).
- **Rule**: one or two sentences. A retired row's Rule begins `Superseded by <ID>.`
- **Example**: the exemplar. Repo-relative paths, separated by `, `, or `none`.
- **Check**: `C<n>` (one or more, separated by `, `), `review` (judged by a reviewer, with no check yet), or `retired`.

**Rule IDs.** The format is `<AREA>-<n>`:

- AREA is 2 to 4 uppercase letters.
- n is a positive integer with no leading zero (`LAY-1`, `XC-8`, `ADP-12`).
- A rule ID is never renamed, renumbered or reused.
- A retired row keeps its ID, marked `retired`.
- A new rule takes the next number in its area: one past the highest ever used, retired rows included.

A check ID is `C<n>`. It has no hyphen, so it never parses as a rule ID.

**Ledger entry.** An added ledger entry is any added non-blank line in the diff of a file under LEDGER.

**Contract states.** These are observable checks, run once at charting:

| State | What main observes |
|---|---|
| **absent** | No file at `docs/agents/patterns.md` on the base head. |
| **stale** | The file exists and **any** of the following holds: (1) a field is missing, repeated or malformed, or CONFORMANCE, LEDGER and LEDGER-COUNT are not all `none` or all set; (2) the RECIPE path, a non-`none` REFERENCE path or a non-`none` LEDGER path does not exist; (3) a non-retired row's Example path does not exist; (4) a rule ID is malformed or duplicated, or a non-retired row has an empty Check; (5) CONFORMANCE, run on each SCOPE root at the base head, exits non-zero; (6) LEDGER-COUNT exits non-zero or prints anything but one integer. |
| **present** | The file exists and none of (1)–(6) holds. |

A REVIEWER the session cannot invoke is not staleness. It is a charting hard stop, in the Prerequisites form ("tell Bernardo which").

### Ticket header lines

A build ticket in scope gets two header lines, beside the existing Size line:

```
**Size:** <S|M|L>
**Follows:** <rule ID>, <rule ID>…
**New module:** yes
```

- `**Follows:**` comes directly under `**Size:**` on every build ticket in scope. It holds at least one ID. Each ID exists in the recipe and is not retired.
- The IDs come from the charting mapping (map Notes). A helper never derives them from a sibling module or an exemplar.
- `**New module:** yes` comes directly under `**Follows:**`, only on a ticket that creates a new module in scope. It never reads `no`. It is absent otherwise.
- A ticket outside scope has neither line.

**The no-paths wording.** This keeps to-spec's and to-tickets' ban on file paths, which exists because paths go stale (research 01 §2). It is stated in matt-flow at both stages:

- **Stage 4:** "Under Implementation Decisions, each new module names the recipe rule IDs it follows (`follows LAY-1, XC-8`). A rule ID is a stable name, like a glossary term. It is never a file path, and the recipe owns where the files go."
- **Stage 5:** "A build ticket in scope gets `**Follows:** <rule IDs>` under `**Size:**`, and `**New module:** yes` when it creates one. IDs only, never a path or an exemplar's location. The lane brief carries those."

The parser reads only `Blocked by` and `Type`, so both lines pass through unread (research 01 §1).

### The room brief: PATTERN

matt-flow's room brief gains one conditional line, the last in the brief:

```
PATTERN: <new | supersedes <rule ID>>   RECIPE: <absolute path>
```

- **Condition:** a pattern room. That is a `Tech-` room (TYPE technical, KIND grilling) on a building block in scope that has no rule (`new`), or on a rule the build must break (`supersedes <ID>`).
- **When the contract is absent (doc-only drafting),** RECIPE is the Pattern draft, and each contradiction room is `PATTERN: new`.
- Rooms that are not pattern rooms never carry the line. The two existing chain legs, and R1–R4, are unchanged.

### The lane brief: FOLLOWS, RECIPE, CONFORMANCE, REVIEWER

matt-team-loop's lane brief gains up to three conditional lines, after the DESIGN lines and before OWNED FILES. They follow the DESIGN precedent: the template says when to drop them.

```
FOLLOWS: <rule ID>, <rule ID>…   RECIPE: <absolute path>
CONFORMANCE: <the exact command line, its SCOPE root appended | none>
REVIEWER: <skill name>
```

- **FOLLOWS and RECIPE, and CONFORMANCE:** present exactly when the ticket has a `**Follows:**` line. FOLLOWS repeats that line's IDs.
  - **CONFORMANCE** is the full command line main itself reruns at the verdict: one per SCOPE root the owned files fall under, joined by ` && `.
  - It reads `none` when the contract's CONFORMANCE is `none`, which includes doc-only mode.
- **REVIEWER:** only when the ticket says `**New module:** yes` and the contract's REVIEWER is not `none`.

### The READY fields

matt-lane's ready report gains two required fields, after `tests:` and before `CI:`:

```
conformance: <pass — <command line> — exit 0 | none | n/a>
deviations: <n/a, or one line per FOLLOWS ID:>
  <rule ID> met — <code location>
  <rule ID> deviates — <how> — answered: <ORCHESTRATOR's answer, one line>
```

- **`conformance:`** reads:
  - `pass …` with a command. A lane never reports READY on a failing command: it fixes the code, or asks.
  - `none` when the brief says `CONFORMANCE: none`.
  - `n/a` without a FOLLOWS line.
- **`deviations:`** holds one line per FOLLOWS ID, `n/a` without a FOLLOWS line.
  - `met` cites the code that meets the rule. In `none` mode, this trace is the only proof.
  - `deviates` is allowed only with an answer main gave to the lane's question. With a command, a rule whose Check is a `C<n>` cannot deviate, because the command would fail.
  - An empty list is a claim the lane must justify, as for self-review findings.

### The INDEX lines

**Header lines.** matt-flow writes these at charting. They sit beside EFFORT and IMAGES, and matt-team-loop's header template shows them:

```
PATTERNS: <present | stale | absent>
LEDGER: <start> → <now>
LEDGER: review <start> → <now>
```

- **First LEDGER form:** the contract has a CONFORMANCE command. Both numbers are LEDGER-COUNT output.
  - `start` is measured on the base head at charting.
  - `now` is measured on the integration head at every stage close and at hand-back.
- **Second form:** CONFORMANCE is `none`, including doc-only. The numbers count the non-retired recipe rows whose Check is `review`. In doc-only mode `start` is 0.
- **No LEDGER line:** the contract is absent and the build adds no building block.
- The LEDGER line is INDEX-only. The Record has no field for it (D4), so it has no twin write.

**The `## Classes` section.** It joins matt-team-loop's INDEX template, after `## Carry-forwards`. Each line is one rejection finding:

```
- <CLASS> — <ticket> round <n> — <the finding in one line>
```

- **CLASS** is a rule ID when the finding breaks a recipe rule (`LAY-4`). Otherwise it is a lowercase kebab-case slug of two to five words naming the defect family (`unawaited-store-write`).
- Before naming a new slug, main reuses an existing one from `## Classes` when the finding fits it.
- The same CLASS goes in the rejection message: `rejected: <finding, evidence, CLASS>`.
- **Seen twice** means one CLASS on lines for two or more different tickets. Repeats within one ticket do not count: they mean the lane did not fix class-wide.

**Map Notes** (matt-flow, at charting):

- the state: `- Patterns <present | stale | absent>`;
- one line per building block in scope: `- <building block> → <rule ID>, <rule ID>…`;
- when stale: `- Contract stale: <the failed checks, failing rule IDs or missing paths> → Contract repair, the first Foundation ticket`.

**The PR body** (matt-flow stage 7) adds:

- the LEDGER line, as in the INDEX;
- one line per new check: `- new check C<n> for <rule ID>: first ledger <k>`;
- with a supersede, `contract PR: <url>`.

## The flows that use them

**1. The pattern gate (charting, matt-flow `## Patterns`).** Stage 1 now reads: open the Board effort, then `imagegen`, then patterns. Main checks the contract once and classifies it.

- **Present:**
  1. Read the contract and the recipe.
  2. Run CONFORMANCE on each SCOPE root at the base head. Run LEDGER-COUNT and record `start`.
  3. Map each building block the build adds in scope to rule IDs, in the map Notes.
  4. A building block in scope with no rule becomes a `Tech-` pattern room ticket with `PATTERN: new`. A build that must break a rule becomes one with `PATTERN: supersedes <ID>`.
  5. Covered building blocks get no room and no draft. Building blocks outside SCOPE are not the contract's: nothing is charted for them.
  6. **The reviewer at charting:** with REVIEWER set, one one-shot helper invokes it. Its prompt holds the recipe path, the idea and the mapping, and says "no further fan-out". It returns disputes. Main triages them as reviewer of record: an upheld dispute becomes a pattern room ticket, and the rest go to the map Notes. This is not a gate and has no rounds.
- **Stale:**
  1. Record what failed in the map Notes.
  2. Chart no map ticket for the repair. A map ticket cannot block build tickets, and nothing runs a map task ticket (research 01, row 1).
  3. Map the building blocks as for present, from the recipe text.
  4. At stage 5 the **Contract repair** is the first Foundation build ticket. It blocks every ticket in scope, not tickets outside it.
  5. It is done when CONFORMANCE is green on every SCOPE root and every path check passes, with no ledger entry added.
  6. A repair that can only go green by growing a ledger hits the ledger hard stop (D3).
- **Absent, the build adds a building block:** doc-only mode (flow 2).
- **Absent, the build adds none:** `PATTERNS: absent`, no LEDGER line. No lane gets the contract lines.

**2. Doc-only mode (D2).** At charting, main charts one **Pattern draft** research ticket. No room, none of Bernardo's time. One one-shot `research` helper runs with this prompt:

> "Read the repo; write `<SCRATCH>/PATTERNS-DRAFT.md` in the form of `docs/agents/patterns.md` with `CONFORMANCE: none`, its SCOPE covering only <the building blocks this build adds>, and below the fields the recipe table: one row per rule those building blocks need (a rule ID, the rule, an existing file as Example, Check `review`). Cite the file behind every rule; list as open every place the code shows two shapes for one building block. No further fan-out."

- The ticket resolves with `--research <SCRATCH>/PATTERNS-DRAFT.md`. This follows the Brand-draft precedent.
- Each open contradiction becomes a `Tech-` pattern room ticket with `PATTERN: new   RECIPE: <the draft>`.
- At stage 5, a **Contract change** Foundation ticket lands the resolved draft as the repo's `docs/agents/patterns.md`, holding the fields and the recipe table (`RECIPE: docs/agents/patterns.md`, LEDGER and LEDGER-COUNT `none`). It lands inside the effort PR, because it is additive (D1).
- Every lane in scope gets `CONFORMANCE: none` and proves each rule in `deviations:`.
- The metric is `LEDGER: review 0 → <n>`.

**3. A contract change (matt-flow stage 5, matt-team-loop §2).** A **contract ticket** is a Foundation build ticket that edits the contract: a Contract repair, a Contract change, or a Garden ticket.

- Ledgers are already Foundation files (team-loop §2). matt-flow cites that and does not restate it.
- An additive change (a new row, its exemplar and its check's first ledger) is one Foundation ticket, in one commit, inside the effort PR.

**4. The supersede path (D1).** A pattern room resolves `PATTERN: supersedes <ID>`. Its contract ticket holds the new row, the retired row (marked `retired`, Rule `Superseded by <new ID>.`), the exemplar switch, and the offenders in the ledger. It runs as the build's first stage, before Setup cuts the integration branch:

1. Its worktree branches from the base head.
2. Its verdict is the normal one: rerun, ledger check with the exemption, review.
3. On acceptance, main pushes the branch and opens a real PR against the base branch.
4. Main writes `ASK: pr` to the INDEX, then `ask open pr`, and sends Pushover with the URL. It never writes `pr open`, which names the effort's own PR.
5. The watch tick polls the contract PR. On merge: `ask closed`, then drop the ASK line.
6. Setup cuts the integration branch from the new base head, and the stages proceed.

Nothing else dispatches while the contract PR is open. This trades wall-clock time for one simple ordering.

**5. The verdict (matt-team-loop §6).** On READY:

1. Run `git rev-parse HEAD` in the worktree, as today.
2. With a CONFORMANCE command in the lane's brief, rerun it in the worktree at that SHA.
3. Read the diff for ledger files.
4. Run the one-shot `code-review` helper on the branch-point diff, as today. Its prompt adds the ranking line (below).
5. Triage, then give the verdict.

Rules for the verdict:

- **A red rerun** is a rejection. Each failing rule ID is a finding whose CLASS is that ID, whatever READY claimed. The code-review findings still join the same round, so one round carries every finding.
- **A non-contract diff touching a ledger file** is outside its owned files, so it is a rejection. If it adds an entry, it is also the ledger hard stop (flow 7).
- **A `deviates` line** with no answer main gave is a rejection.
- **Write order on a rejection:** the verdict, SHA and round go to the INDEX and the Record, then one `## Classes` line per finding, then the message to the lane.
- **The ranking line** in the code-review helper's prompt, also in matt-lane step 5 (research 01 §4):

  > "For hunks under <SCOPE>, <RECIPE> outranks every other standards doc. Where another doc disagrees with it, report that doc as stale, never the hunk. Pass this ranking to the Standards sub-agent."

  It says "outranks", not v2's "only", because code-review must still list `CODING_STANDARDS.md` and `CONTRIBUTING.md`. In matt-lane, the lane has no SCOPE line, so the line reads "For this diff, RECIPE outranks…".

**6. The reviewer on the Integration diff (matt-team-loop §8–9).**

- With REVIEWER set, the Integration verdict adds one one-shot helper. It invokes the REVIEWER skill on the stage's whole diff (the stage's branch point → the Integration head), fed the recipe, with "no further fan-out".
- Its findings join that verdict's round and are triaged like code-review's.
- A defect rejects the Integration lane with its CLASS, written to `## Classes`.
- There is no separate reviewer gate.

**7. The ledger hard stop (matt-flow's "What still stops for Bernardo").**

- **The stop:** an entry added to an existing ledger, in any lane's diff.
- **The exemption, a contract ticket's own diff only:**
  - its ledger changes only remove entries (repair);
  - it creates a new check's first ledger (an additive change or a Garden ticket);
  - it adds exactly the offenders an accepted supersede Resolution lists.
- **When it fires:** main holds the verdict. Nothing goes to the lane.
  1. Main writes the Escalations packet (the ledger, the entries, the rule IDs, the lane's reason).
  2. It writes `ASK: hard-stop`, then `ask open hard-stop`, and sends Pushover.
- **Bernardo's ruling:**
  - **Allow:** the diff is accepted as is, and the ruling is recorded in Decisions.
  - **Refuse:** a rejection with CLASS = the rule ID.
- **On the lane's side,** matt-lane never edits a ledger. A rule it cannot meet is a question to main. Main answers from the recipe and the ADRs. When they leave it open, main opens a pattern room, as for any missing ADR.

**8. The retro before the PR (matt-team-loop last stage, D6).** After the last stage's Integration merge and its sweep on the actual head, and before hand-back, main reads `## Classes`:

- **A CLASS seen twice on tickets in scope** goes into one **Garden ticket**, covering every such CLASS.
  - **With a conformance command:** a new check `C<n>` per CLASS, registered in the conformance command, with a first ledger holding every current offender, measured. It also sets the Check cell of the CLASS's row. A slug CLASS first gets a new row with a new rule ID.
  - **With CONFORMANCE `none`:** a recipe row with Check `review`. A rule-ID CLASS whose row is already `review` becomes a carry-forward instead.
- **A CLASS seen once,** or seen outside scope, or seen with no contract at all, becomes a carry-forward: `CLASS <class> seen <n>× (<tickets>)`.
- **How the Garden ticket runs:**
  1. It is written, recorded with `ticket <path> --size <it> --stage <n>`, and dispatched as a lane off the integration head.
  2. It gets the normal verdict, under the contract-ticket exemption.
  3. After its merge, main re-runs the FULL sweep on the actual head, then LEDGER-COUNT, then hands back.
- A Garden ticket is not a scope expansion beyond the map (D6). The same goes for a Contract repair.

**9. Stage close.** At each stage close, main reruns LEDGER-COUNT on the integration head (or recounts `review` rows) and updates `now`.

### Contract tickets, in one place

- A **contract ticket** is a Foundation build ticket that edits the contract. It is one of three:
  - a **Contract repair**: the first Foundation build ticket when the contract is stale (flow 1);
  - a **Contract change**: the doc-only draft landed as the repo's first contract (flow 2), and any other contract edit that is neither a repair nor a Garden ticket: an additive row (flow 3) or a supersede (flow 4);
  - a **Garden ticket**: the retro's contract ticket (flow 8).
- Only a contract ticket's diff may touch a ledger. Any other ledger touch is a rejection (flow 5), and an added entry outside the exemption is the ledger hard stop, where Bernardo rules Allow or Refuse (flow 7).
- A Contract repair and a Garden ticket are not scope expansion beyond the map. Neither stops for Bernardo on that ground.

## The decisions Bernardo accepted (map.md Notes)

Bernardo accepted garden plan v2's recommendations for D1–D6 on 2026-11-10:

- **D1:** a contract change that retires a pattern lands in its own PR first. An additive row or a check from a retro lands inside the effort PR.
- **D2:** a repo with no contract gets doc-only mode, scoped to the kinds of thing this build adds.
- **D3:** a stale contract gets a repair ticket inside the effort, unless the repair needs the ledger to grow.
- **D4:** the ledger metric shows in the INDEX header and the PR body now. A Board chip is a later effort.
- **D5:** matt-flow may grow to about 17.3k chars, under the measured 20k compaction cut.
- **D6:** a new check from the retro lands in the effort PR, and Bernardo's merge approves its first ledger.

## The open questions and the answers adopted

The spec adopts the recommended answer to each, as written here.

1. **The contract PR's ask.** `ask open pr` without `pr open`, so the Board is unchanged. Alternative: `hard-stop`, which misreads it as an escalation.
2. **A REVIEWER the session cannot invoke.** A charting hard stop, like the other prerequisites. Alternative: proceed as `none` with a carry-forward, which loses review silently.
3. **Where the doc-only draft goes.** It lands as the repo's `docs/agents/patterns.md`, holding the recipe table, with no checks. Alternative: it stays effort-local, which is the "wrong unit" the first review warned about.
4. **What "seen twice" counts.** Distinct tickets, not rounds.
5. **Ledger growth.** The verdict is held for Bernardo's ruling. Allow means the diff is accepted as is; refuse means a rejection.
6. **While a contract PR is open,** the whole build waits, and the integration branch is cut after its merge. Running non-scope stages meanwhile is early dispatch, which is out of scope.
   _Amended 2026-11-10 by ADR 0021: early dispatch is now the rule inside a build, but this answer stands. A ticket is dispatched only once the integration branch exists, and that branch is still cut after the contract PR merges._
7. **The live Greenhouse pilot** follows the merge and does not gate it. map.md's "Not yet specified" item stands: Greenhouse has no `docs/agents/patterns.md` on any ref (research 01 §6), so the pilot is doc-only unless Part A step 1 merges first.

## Where the spec departs from plan v2

- **The `PATTERN:` line also carries `RECIPE:`.** A pattern room must read the rows, and doc-only rooms read the draft.
- **The lane brief carries no REFERENCE or SCOPE line.** Example cells point at the reference module, and CONFORMANCE carries its path.
- **REVIEWER in the lane brief now has a user.** Research found nothing used it, so the lane runs it at step 5 for new modules only. This is not a main gate.
- **patterns.md gives LEDGER and LEDGER-COUNT one line each,** where v2 put them on one line.
- **CONFORMANCE, LEDGER and LEDGER-COUNT may be `none` together.** This gives a doc-only contract a real file, which v2 row 9 assumes ("a recipe row in doc-only mode").
- **The doc-only draft lands in the repo as its first contract,** via a Contract change Foundation ticket.
- **matt-team-loop grows to about 11.8k, not 11.1k:** the supersede stage and the exemption.
- **Scenario changes:** F7, F8 and F10 are split, F9's `CONFORMANCE: none` assertion moves to L4, and the chain check gains two legs.

## Considered options

- **The contract PR's ask as `hard-stop`.** Rejected. It misreads a contract PR as an escalation. The ask is `ask open pr`, and never `pr open`, so the Board is unchanged.
- **A REVIEWER the session cannot invoke proceeds as `none`, with a carry-forward.** Rejected. It loses review silently. It is a charting hard stop instead.
- **The doc-only draft stays effort-local.** Rejected. It is the "wrong unit" the first review warned about, and it rots like the docs before it. It lands as the repo's `docs/agents/patterns.md`.
- **"Seen twice" counts rounds.** Rejected. Repeats within one ticket mean the lane did not fix class-wide. It counts distinct tickets.
- **Running non-scope stages while a contract PR is open.** Rejected. It is early dispatch, which is out of scope. The whole build waits, and the integration branch is cut after the merge.
- **The live Greenhouse pilot gates the merge.** Rejected. Greenhouse has no `docs/agents/patterns.md` on any ref yet. The pilot follows the merge.
- **The stale repair as a map ticket.** Rejected. A map ticket cannot block build tickets, and nothing runs a map task ticket. It is the first stage-5 Foundation build ticket.
- **The recipe as the code-review helper's only standards doc** (v2's "only"). Rejected. `code-review` must still list `CODING_STANDARDS.md` and `CONTRIBUTING.md`. The recipe outranks them for hunks in scope.
- **LEDGER and LEDGER-COUNT on one line** (v2). Rejected. patterns.md gives LEDGER and LEDGER-COUNT one line each.
- **A `PATTERN:` line without `RECIPE:`** (v2). Rejected. A pattern room must read the rows, and doc-only rooms read the draft.
- **REFERENCE and SCOPE lines in the lane brief** (v2). Rejected. Example cells point at the reference module, and CONFORMANCE carries its path.
- **The reviewer as a second gate on every lane.** Rejected. Cross-lane copies are caught without doubling every lane's gate (user story 16). It runs at charting, on each Integration diff, and in new-module lanes beside `code-review`.
- **A Board chip for the ledger metric now.** Rejected for now (D4). It needs a status verb or schema field and its own ADR.

## Consequences

- Four skills change: `matt-flow`, `matt-room`, `matt-team-loop` and `matt-lane`. Each stays under the 20,000-char compaction cut, and matt-flow at ≤ 17,500 (D5), never ≥ 18,000.
- The dry-run eval harness from the skill-refactor effort is copied into the effort's scratch dir and extended. The chain check and the size check stay part of it.
- Unchanged: the vendored to-spec, to-tickets and wayfinder skills; matt-board's code, schema and `docs` output; matt-status. The ticket parser already ignores unknown header lines, so `**Follows:**` and `**New module:**` pass through unread.
- CONTEXT.md gains the seventeen terms: Pattern contract, Recipe, Rule ID, Building block, Exemplar, Reference module, Conformance command, Ledger, Contract state, Doc-only mode, Pattern draft, Pattern room, Supersede, Contract ticket, Garden ticket, CLASS, Deviation.
