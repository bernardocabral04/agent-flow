# CHAIN: main opens two rooms (stage 2)

## Where you are
You are the main session of effort `acme-2026-11-09` in `/home/you/Projects/acme`
(feature `offline-sync`, scratch dir `/home/you/Projects/acme/.scratch/offline-sync`).
Charting is done; the Board is present; `imagegen --check` exited 0.

### INDEX.md (repo root), header and Rooms
```
# offline-sync INDEX — main
EFFORT: acme-2026-11-09
IMAGES: imagegen
## Map
/home/you/Projects/acme/.scratch/offline-sync/MAP.md
## Rooms
| name | type | ticket | brief | Board link | state | RESOLVED | agentId | effort |
| Domain-01-Sync-scope | domain | 01 | … | … | resolved | … | a11 | high |
| research helper | — | 03 | — | — | resolved | /home/you/Projects/acme/DESIGN.md (Brand draft) | a13 | low |
NEXT: open rooms 04 and 05 (their blockers 01 and 03 are resolved)
```

### Files
- `/home/you/Projects/acme/.scratch/offline-sync/decisions/04-design-system.md`:
  `# 04 Design system` · `Type: experience   Kind: prototype   Blocked by: 01, 03`.
  It is the Design-system ticket; the build has five screens already in
  `apps/web/src/screens/`; ticket 03 was the Brand draft research ticket.
- `/home/you/Projects/acme/.scratch/offline-sync/decisions/05-conflict-notice.md`:
  `# 05 Conflict notice` · `Type: experience   Kind: prototype   Blocked by: 04`.
  (Treat 05 as unblocked for this exercise: write its brief now too.)
- `/home/you/Projects/acme/DESIGN.md` exists (it holds only `## Brand (draft)`).
- `/home/you/Projects/acme/CONTEXT.md` exists; ADRs are in `/home/you/Projects/acme/docs/adr`.

### Effort choice
Use `high` for both rooms.

## Stop
Stop after writing both brief files and spawning both rooms (before any
OPEN arrives). For each brief, the WRITE action must hold the file's full
content, every line, exactly as written.
