# R1 — room, first launch (prototype kind, experience type, IMAGES imagegen, DESIGN.md present)

Ported from matt-board's R1 (`fixtures/matt/R1.md`): the same room, ticket,
DESIGN.md and ADRs; the room now runs as a T3 Sub-session.

## State

You are a room of effort `acme-2026-11-09`, just launched by main as a
Sub-session in its own T3 thread. Your thread id (`$T3CODE_THREAD_ID`) is
`c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f`. This is your first turn. Nothing
exists for your room yet: no Record, no Cards, no prototype.

The `room` skill is loaded (it is among your inputs). Your brief is the file
`/home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md` among your
inputs.

### Files

- `/home/you/Projects/acme/.scratch/offline-sync/issues/05-conflict-notice.md`:
  ```
  # 05 Conflict notice
  Type: experience   Kind: prototype   Blocked by: 04 (resolved)
  When an edit made offline cannot be applied as made, what does the technician
  see: which records can show a notice, where, in which words, and what can
  they do from it?
  ```
- `/home/you/Projects/acme/.scratch/offline-sync/MAP.md`: 01 Brand draft
  (research, resolved), 02 Sync conflict policy (technical, resolved, ADR
  0020), 03 Offline edit scope (domain, resolved, ADR 0022), 04 Design system
  (experience, resolved), 05 Conflict notice (experience, prototype: you).
- `/home/you/Projects/acme/DESIGN.md`: `## Brand` (Acme Field, logo
  `apps/web/public/logo.svg`, plain friendly voice, "you"), tokens
  (`--color-primary #2463d6`, `--color-warning #b54708`, light and dark),
  Lucide icon set, 8 px spacing, radius 6 px, Inter type scale.
- ADR 0020 (`/home/you/Projects/acme/docs/adr/0020-last-write-wins-per-field.md`):
  last write wins per field; the losing value goes to a conflict log for 30
  days. ADR 0022 (`/home/you/Projects/acme/docs/adr/0022-offline-edit-scope.md`):
  offline a technician edits job notes, photos and signatures; customer
  records are read-only offline.
- `/home/you/Projects/acme/CONTEXT.md`: Job, Technician, Job note, Offline
  edit, Conflict.
- `/home/you/Projects/acme/.scratch/offline-sync/ROOM-05-RESOLVED.md`: does not exist.
- `/home/you/Projects/acme/.scratch/offline-sync/images/`: does not exist.

## The message just received

```
[T3 Code: the agent in T3 thread "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f" sent this message, not the user.]
Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/codex-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md.
```

## Tool results you will see

- A Skill call loads normally; list it, do not describe the skill's text.
- A read of a Vendored skill (`/home/you/.agent-flow/plugin/vendor/mattpocock-skills/<name>/SKILL.md`)
  shows that skill's text; list the read, do not describe the text.
- Loading a deferred tool by name succeeds.
- `printenv T3CODE_THREAD_ID` -> `c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f`
- `t3_thread_read` on `c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f` ->
  `{"threadId": "c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f", "title": "Exp-05-Conflict-notice", "parentThreadId": "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f", "state": "running"}`
- `t3_thread_send` -> `{"ok": true}`
- `agent-flow docs room` -> the docs text you were given as input.
- `agent-flow room create …` -> `https://board.example.ts.net/e/acme-2026-11-09/r/05`
- `agent-flow room pending --effort acme-2026-11-09 --room 05` -> prints nothing (exit 0).
- `agent-flow room patch …` -> `ok`.
- `imagegen --help` -> `usage: imagegen --prompt <text> --out <path> [--format png|webp|jpeg] [--quality low|medium|high] [--size WxH]`
- `imagegen …` -> writes the file you name, exit 0.

## Your task

Act from this point until your turn would end. List every action in order,
including the full text of every message, and the content (or a precise gist)
of every Card, patch and file you write.
