# Patterns: the pattern gate at charting

Read at charting, once you have checked `docs/agents/patterns.md` on the base head. The base head is the commit the integration branch starts from. The formats here are ADR 0015's.

## Classify the contract

| State | What you observe |
|---|---|
| **absent** | No file. |
| **stale** | The file exists, and any of these holds: a field is missing, repeated or malformed, or CONFORMANCE, LEDGER and LEDGER-COUNT are not all `none` or all set; a RECIPE, REFERENCE or LEDGER path that names something is missing; a live row's Example path is missing; a rule ID is malformed or repeated, or a live row's Check is empty; CONFORMANCE is red on a SCOPE root; LEDGER-COUNT fails or prints anything but one integer. |
| **present** | None of the above. |

A SCOPE root is a glob's part before its first wildcard, without the trailing `/`.

Write the state in the notebook header as `PATTERNS: <present | stale | absent>`, and in the map's Notes as `- Patterns <present | stale | absent>`.

## Present or stale

Before the map:
1. Read the contract and its RECIPE.
2. Run CONFORMANCE on each SCOPE root, then LEDGER-COUNT. Write the header line `LEDGER: <start> → <now>`, both numbers from LEDGER-COUNT. When CONFORMANCE is `none`, write `LEDGER: review <start> → <now>` instead, counting the live rows whose Check is `review`.
3. For each building block in scope the build adds, write one Notes line, `- <building block> → <rule ID>, <rule ID>…`. Never use a retired ID.
4. A building block in scope with no rule, or one whose rule the build must break, becomes a `Tech-` pattern room ticket. Its brief carries `PATTERN: new` or `PATTERN: supersedes <rule ID>`, with `RECIPE: <absolute path>`. A covered building block gets no room. Building blocks outside SCOPE are not the contract's, so chart nothing for them.
5. **The REVIEWER, when the contract names one.** One one-shot helper invokes it. Its prompt holds the RECIPE path, the idea and your mapping, and ends "No further fan-out." Triage its disputes as reviewer of record:
   - an upheld dispute becomes a pattern room ticket;
   - the rest go to Notes.

   This is not a gate and has no rounds. A REVIEWER you cannot invoke is a hard stop at charting that names it.

## Stale, in addition

- Write `- Contract stale: <the failed checks, failing rule IDs or missing paths> → Contract repair, the first Foundation ticket` in Notes. It is not a map ticket.
- At the tickets step, the **Contract repair** is the first Foundation build ticket. It blocks every ticket in scope, and no ticket outside scope.
- The repair is done when CONFORMANCE is green on every SCOPE root and every path check passes, with no ledger entry added. A repair that can only go green by growing a ledger meets the ledger hard stop, at `build`'s verdict.

## Absent

**The build adds no building block:** write `PATTERNS: absent` and no LEDGER line. No lane gets the contract lines.

**The build adds building blocks:** doc-only mode.
1. Chart one **Pattern draft** research ticket. It needs no room and none of Bernardo's time. One one-shot helper, which reads the Vendored skill `research`, gets this prompt:

   > Read `<abs path of vendor/mattpocock-skills/research/SKILL.md>` whole and follow it. Read the repo; write `<SCRATCH>/PATTERNS-DRAFT.md` in the form of `docs/agents/patterns.md` with `CONFORMANCE: none`, its SCOPE covering only <the building blocks this build adds>, and below the fields the recipe table: one row per rule those building blocks need (a rule ID, the rule, an existing file as Example, Check `review`). Cite the file behind every rule; list as open every place the code shows two shapes for one building block. No further fan-out.

2. It resolves with the research file `<SCRATCH>/PATTERNS-DRAFT.md`, as `agent-flow docs main` says.
3. Each open contradiction becomes a `Tech-` pattern room, `PATTERN: new   RECIPE: <the draft>`.
4. At the tickets step, a **Contract change** Foundation ticket lands the resolved draft as the repo's `docs/agents/patterns.md`, inside the effort PR. It holds the fields and the recipe table: `RECIPE: docs/agents/patterns.md`, with LEDGER and LEDGER-COUNT `none`.
5. Write `LEDGER: review 0 → <n>` in the header.

## After charting

- **A new rule.** A pattern room on a present or stale contract that resolves `PATTERN: new` gives the build a **Contract change** Foundation ticket, inside the effort PR (ADR 0015, flow 3): the new row, its exemplar, and its check's first ledger when it has one, in one commit. It blocks every ticket that follows the new rule.
- **A supersede.** A pattern room that resolves `PATTERN: supersedes <ID>` gives the build a contract ticket. That ticket runs first, in its own PR, before the integration branch is cut. `build` runs it.
- **Ledgers and contract tickets** are Foundation files and tickets. Only a contract ticket's diff may touch a ledger. `build` judges that, and opens the ledger hard stop.
