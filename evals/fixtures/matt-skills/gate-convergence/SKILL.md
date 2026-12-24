---
name: gate-convergence
description: Use at any review gate (plan, spec, diff, group done) — before consulting an independent reviewer, when a reviewer rejects, or when a gate has failed twice. Any stack: superpowers loops, matt loops, or solo work.
---

# gate-convergence (reviewer of record + a two-round budget)

**You are the reviewer of record for your own artifact.** An independent
reviewer (Codex, a code-review helper, a human) CONFIRMS a review you already
did. A defect the reviewer finds that your own review could have found is a
process failure to record, not a routine round.

## The gate function (every gate, in order)
1. **REVIEW** — read the artifact against its requirements the way the
   reviewer will. Write your findings list. Fix each finding, then hunt its
   siblings across the whole artifact: fix the CLASS, not the instance.
2. **CONSULT** — run the independent reviewer with a prompt that carries your
   findings list and what you fixed.
3. **TRIAGE** every reviewer claim against the real artifact:
   - *in-scope defect* → fix class-wide;
   - *reviewer error* → refute with evidence, record;
   - *carry-forward* → record, do not act (definition below).
4. **RESOLVE** every in-scope defect, or surface it to the human with the
   evidence and get explicit sign-off to proceed as-is.
5. **PASS** the gate. Record the round count next to the verdict — in the
   INDEX under a loop skill, otherwise in the completion report.

## Blocker vs carry-forward (any round)
A finding that traces to a requirement, test, seam, or invariant of the
artifact's spec is a **blocker**. A **carry-forward** traces to none of them;
its record names the requirement search that came up empty. "Non-blocker" is
never a label for a traced finding.

## The budget
A **round** is one consult plus one fix cycle on findings about the
ARTIFACT. A report-format correction (missing SHA, unanchored hash, missing
section) is a steer, not a round.
- **Round 1** finds defects; each is fixed class-wide, then re-consulted.
- **Round 2** consult names the round-1 findings, verifies their resolution,
  and flags only blockers beyond them. A blocker that first appears in round 2
  is fixed class-wide and self-reviewed; the gate passes on your review with
  the fix and its unconfirmed status recorded. No third consult on it.
- **Round 3 on the same gate is BLOCKED** — to the human, or to your
  orchestrator under a loop. Never a silent round 3.

## The escalation packet (a round-3 escalation is valid only with all four)
1. Your findings list per round.
2. The reviewer's findings per round.
3. Class-fix evidence per finding.
4. One diagnosis: **reviewer drift** (new unrelated findings each round),
   **spec ambiguity** (the requirement admits both readings), or **missing
   self-review** (round-1 findings were catchable in step 1 — deliver this
   diagnosis together with the completed step-1 review you should have had).
The recipient decides: waive (recorded verbatim), re-scope, or grant an
explicit new budget.

## Rejecting someone else's artifact (orchestrators)
The rejection carries each finding, its evidence, and its CLASS. Carry-forwards
go to the ledger, not into the rejection.

## Red flags — the gate is not converging
- Consulting before you have written your own findings list.
- Fixing the named instance and re-consulting without hunting the class.
- A round-2 consult prompt that does not name the round-1 findings.
- Labelling a traced finding "non-blocker".
- Starting round 3 on the same gate.
