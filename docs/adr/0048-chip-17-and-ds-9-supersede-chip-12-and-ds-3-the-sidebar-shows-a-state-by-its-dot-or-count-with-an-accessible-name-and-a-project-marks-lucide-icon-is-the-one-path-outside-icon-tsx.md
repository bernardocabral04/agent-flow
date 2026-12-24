---
status: accepted
ticket: decision:09 (effort agent-flow-2026-12-15, Room 09); accepted by Bernardo on 2026-12-15 (Send 2)
date: 2026-12-15
supersedes: CHIP-12 (by CHIP-17) and DS-3 (by DS-9) in `docs/agents/patterns.md`
amends: DESIGN.md (the Accessibility floor's exceptions, the States line)
---

# CHIP-17 and DS-9 supersede CHIP-12 and DS-3: the Sidebar shows a state by its dot or Count with an accessible name, and a Project mark's Lucide icon is the one path outside Icon.tsx

ADR 0044 makes the Sidebar break two rules of the pattern contract. CHIP-12 asks every view that shows a waiting room's state to add "needs you" in words, and the Sidebar's room rows now show only their dot, its effort rows only an amber Count. DS-3 says icons go only through `web/src/ui/Icon.tsx`, and ADR 0045's DS-7 opens `web/src/ui/lucideByName.ts` as a second path for a Project mark's Lucide icon. ADR 0046 (Room 07) then settles that no view says "needs you" of a room while Bernardo's Send to it is outstanding. ADR 0015 (D1, flow 4) says a rule the build must break is superseded first, in its own contract PR.

## The rules

| ID | Rule | Example | Check | Planned |
|---|---|---|---|---|
| CHIP-17 | While a ticket's room waits for Bernardo and no Send of his to it is outstanding, every view that shows its state adds "needs you" in words: after the recorded state (`claimed · needs you`), or alone while that is open or none; while a Send is outstanding (queued, or with the room until it handles it), no view says "needs you" of that room, and the graph node and the room's page say `Send queued` or `with the room` (ADR 0046). The Sidebar alone shows a state without a visible word, each time with an accessible name: a live room row shows only its state dot, its state's words as its name (amber with its halo: `needs you`; blue: `Send queued` or `with the room`), and an effort row, open or folded, shows its amber Count (`N waiting on you`), which never counts a room with an outstanding Send; outside these, waiting is never shown by colour alone, and Seam 2 asserts each name. | web/src/graph/Node.tsx | review | web/src/graph/Node.tsx, web/src/shell/Sidebar.tsx |
| CHIP-12 | Superseded by CHIP-17. | none | retired | |
| DS-9 | Icons are Lucide only, at stroke 1.75. A view draws one through `web/src/ui/Icon.tsx` (`<Icon name=…/>`), whose `ICONS` lists every name the views use; the one other path is a Project mark's Lucide icon, which `ProjectMark` resolves by name through `web/src/ui/lucideByName.ts` (ADR 0045). | web/src/ui/Icon.tsx | review | web/src/ui/Icon.tsx |
| DS-3 | Superseded by DS-9. | none | retired | |

- **One rule for waiting.** CHIP-17 names both Sidebar exceptions, the room row and the effort row, so the Sidebar ticket's reviewer reads one row for what is allowed. CHIP-12's letter covered only a ticket's state, and left the effort's Count with no rule.
- **The room row's exception covers every state of its dot**, since ADR 0044 takes the words off every room row. Each state's words are the dot's accessible name.
- **DS-9 writes the exception into the icon rule itself.** Marks and images (`ProviderMark`, `ProjectMark`) were never DS-3's icons, so the only clash was the Lucide path outside `Icon.tsx`. A reviewer following DS-3 would otherwise reject `lucideByName.ts`.
- **Numbering.** CHIP-17 is one past CHIP-16. DS-7 and DS-8 are reserved by ADR 0045, so the next DS rule is DS-9. It lands before DS-7 and DS-8, which leaves a gap in the numbers until they land; ADR 0015 allows that.

## DESIGN.md

The Accessibility floor holds the rule and its exceptions. Its "Colour is never the only signal" bullet gains a sub-list with the two Sidebar exceptions (the room row's dot and the effort row's Count, open or folded), each with its accessible name and citing CHIP-17. The States line ("A state always shows its word too") points there, so the rule is said in one place.

## The contract PR

It runs first, in its own PR against `main`, before Setup cuts the integration branch (ADR 0015 D1, flow 4). It holds documents only:

- `docs/agents/patterns.md`:
  - CHIP-17 and DS-9 added;
  - CHIP-12 and DS-3 marked `retired`;
  - BAN-4's "(DS-3)" changed to "(DS-9)";
  - the header line naming room 09, decision:09 and this ADR.
- `DESIGN.md`: the Accessibility floor and States edits above.

Both rules are `review`, so there is no ledger and LEDGER-COUNT is unchanged. **CHIP-17's offenders** are code the Sidebar ticket changes:

- `web/src/shell/Sidebar.tsx`: the comments at lines 12 and 58, and the room rows (lines 261-270);
- `web/src/shell/shell.css:132-142`;
- `test/seam2/shell.spec.ts:357`.

DS-9 has none.

## Considered options

- **CHIP-17 lifting only the room row** (CHIP-12's letter), with the effort's Count only in DESIGN.md. Rejected: the recipe would have no rule for the Count.
- **A general rule** that a dot or a Count with an accessible name is enough in any navigation list. Rejected: any future view could drop the word.
- **Keeping DS-3** and leaving the exception to DS-7. Rejected: DS-3 would still say "only through `Icon.tsx`". The contract PR opens anyway for CHIP-12, so DS-9 costs two rows.
- **The exceptions in a "Word limits" list** beside DESIGN.md's Contrast limits, or **in the Dot and Count components.** Rejected: both put the rule in one place and its exceptions in another.
- **Repointing every CHIP-12 and DS-3 citation** in code comments (about 20, with regenerated bindings) in the contract PR. Rejected: a heavy job for comments that the retired row already redirects.
- **Landing DS-7, VW-7, DS-8 and C12 in the same PR.** Rejected: ADR 0015 D1 lands an additive row inside the effort PR.

## Consequences

- DS-7 lands in the effort PR citing DS-9 in place of DS-3. ADR 0045 stays as written, as the record.
- The Sidebar ticket follows CHIP-17. Its Integration adds `web/src/shell/Sidebar.tsx` to CHIP-17's Example.
- Counting an outstanding Send in the Count and in the node's state word is daemon work in the build (ADR 0046), not the contract PR's.
- Comments citing CHIP-12 or DS-3 that stay true are left; the retired rows redirect to CHIP-17 and DS-9.
- No new CONTEXT.md term. State word still holds for the graph node.
