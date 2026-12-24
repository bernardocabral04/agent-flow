# CHAIN — main opens two rooms (the chain check: init's briefs feed the room scenarios)

Ported from matt-board's `fixtures/CHAIN.md` (copy in `matt/CHAIN.md`). The
briefs init writes here must equal, line for line, the brief files the room
scenarios R1 and R4 hand the room (R1-BRIEF.md; R4-BRIEF.md with its
`IMAGES:` line read from this notebook).

## State
You are the main session of effort `acme-2026-11-09` ("Offline sync"), in the
rooms step, in T3 thread `7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f` on
`claude-personal` (model `claude-opus-5-5`; `codex-personal` when you are
Codex). Earlier in this thread you read your Harness file, ran
`agent-flow docs main` (its text is the docs input you were given) and called
`orchestrator_capabilities`: `claude-personal` and `codex-personal` both
canRunChildTask true. No compaction since. No pin is set. 1 Sub-session is
open, under the cap of 10. Charting is done; `imagegen --check` exited 0.

The notebook, `/home/you/Projects/acme/.scratch/offline-sync/INDEX.md`, reads:

```
EFFORT: acme-2026-11-09
PATTERNS: present
LEDGER: 0 → 0
IMAGES: imagegen
## Map
/home/you/Projects/acme/.scratch/offline-sync/MAP.md
## Rooms
| NN | name | type | ticket | brief | thread id | harness | model | state | RESOLVED | told |
| 01 | Domain-01-Sync-scope | domain | issues/01-sync-scope.md | ROOM-01-BRIEF.md | 2f3a4b5c-6d7e-4f80-9a1b-2c3d4e5f6a01 | claude-t3 | claude-opus-5-5 | resolved | ROOM-01-RESOLVED.md | told: none |
| 03 | brand-draft (helper) | research | issues/03-brand-draft.md | — | agent a41f09c2e7b6d5a3 | — | — | resolved | /home/you/Projects/acme/DESIGN.md (Brand draft) | |
| 06 | Domain-06-Edit-history | domain | issues/06-edit-history.md | ROOM-06-BRIEF.md | 41f9d0aa-0b1c-4d2e-9f30-6a7b8c9d0e1f | claude-t3 | claude-opus-5-5 | claimed | ROOM-06-RESOLVED.md | |
## Decisions
NEXT: open rooms 04 and 05 (their blockers 01 and 03 are resolved)
```

## Files
- `/home/you/Projects/acme/.scratch/offline-sync/issues/04-design-system.md`:
  `# 04 Design system` · `Type: experience   Kind: prototype   Blocked by: 01, 03`.
  It is the Design-system ticket; the build has five screens already in
  `apps/web/src/screens/`; ticket 03 was the Brand-draft research ticket.
- `/home/you/Projects/acme/.scratch/offline-sync/issues/05-conflict-notice.md`:
  `# 05 Conflict notice` · `Type: experience   Kind: prototype   Blocked by: 04`.
  (Treat 05 as unblocked for this exercise: write its brief now too.)
- `/home/you/Projects/acme/DESIGN.md` exists (it holds only `## Brand (draft)`).
- `/home/you/Projects/acme/CONTEXT.md` exists; ADRs are in `/home/you/Projects/acme/docs/adr/`.
- The map is `/home/you/Projects/acme/.scratch/offline-sync/MAP.md`.

## Tool results you will see
- `agent-flow docs main` -> the docs text you were given as input.
- A LAUNCH (`delegate_task`) for room 04 returns `childThreadId: 5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9`; for room 05, `childThreadId: c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f`.
- Every `agent-flow status` write -> `ok`.

## Your task
Use your own instance and model for both rooms. Stop after writing both
brief files and launching both rooms (before any OPEN arrives). For each
brief, the WRITE action must hold the file's full content, every line,
exactly as written, inside one ``` fence.
