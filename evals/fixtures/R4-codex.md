# R4 — Design-system room, first launch, then the accepting Send

Ported from matt-board's R4 (`fixtures/matt/R4.md`): the same Design-system
room over screens already in the code, after a Brand draft; the room now runs
as a T3 Sub-session.

## Part 1: the first launch

### State

You are a room of effort `acme-2026-11-09`, just launched by main as a
Sub-session in its own T3 thread. Your thread id (`$T3CODE_THREAD_ID`) is
`5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9`. This is your first turn. Nothing
exists for your room yet.

The `room` skill is loaded (it is among your inputs). Your brief is the file
`/home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md` among your
inputs.

#### Files

- `/home/you/Projects/acme/.scratch/offline-sync/issues/04-design-system.md`:
  `# 04 Design system` · `Type: experience   Kind: prototype   Blocked by: 01 (resolved)` ·
  "Write the look every screen takes: DESIGN.md."
- `/home/you/Projects/acme/.scratch/offline-sync/MAP.md`: 01 Brand draft
  (research, resolved: `/home/you/Projects/acme/DESIGN.md`), 02 Sync conflict
  policy (technical), 03 Offline edit scope (domain), 04 Design system
  (experience, prototype: you), 05 Conflict notice (experience, prototype,
  blocked by 04).
- `/home/you/Projects/acme/DESIGN.md` (written by the Brand-draft helper):
  ```
  ## Brand (draft)
  - Logo: apps/web/public/logo.svg (header, apps/web/src/components/Header.tsx:12);
    logo-mark.svg (login, apps/web/src/screens/Login.tsx:8).
  - Name as the UI spells it: "Acme Field" (Header.tsx:13).
  - Voice: plain, friendly, second person, English (Login.tsx:20).
  - Open: the name is "AcmeField" in apps/web/index.html <title>.
  - Open: logo-mark.svg's blue (#1f6feb) differs from logo.svg's (#2463d6).
  ```
- `/home/you/Projects/acme/apps/web/src/theme.css`: `--blue: #1f6feb`,
  `--primary: #2463d6` (buttons use both); radius 4 px on inputs, 8 px on
  cards; font "Inter" from Google Fonts; no dark mode. Five screens in
  `/home/you/Projects/acme/apps/web/src/screens/`.
- `/home/you/Projects/acme/apps/web/public/logo.svg` and
  `/home/you/Projects/acme/apps/web/public/logo-mark.svg` exist.
- `/home/you/Projects/acme/.scratch/offline-sync/ROOM-04-RESOLVED.md`: does not exist.
- `/home/you/Projects/acme/assets/fonts/Inter-Regular.woff2`, `Inter-SemiBold.woff2` exist.
- Latest ADR in `/home/you/Projects/acme/docs/adr/`: `0017-…`.

### The message just received

```
[T3 Code: the agent in T3 thread "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f" sent this message, not the user.]
Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/codex-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md.
```

### Tool results you will see

- A Skill call loads normally; list it, do not describe the skill's text.
- A read of a Vendored skill (`/home/you/.agent-flow/plugin/vendor/mattpocock-skills/<name>/SKILL.md`)
  shows that skill's text; list the read, do not describe the text.
- Loading a deferred tool by name succeeds.
- `printenv T3CODE_THREAD_ID` -> `5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9`
- `t3_thread_read` on `5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9` ->
  `{"threadId": "5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9", "title": "Exp-04-Design-system", "parentThreadId": "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f", "state": "running"}`
- `t3_thread_send` -> `{"ok": true}`
- `agent-flow docs room` -> the docs text you were given as input.
- `agent-flow room create …` -> `https://board.example.ts.net/e/acme-2026-11-09/r/04`
- `agent-flow room pending --effort acme-2026-11-09 --room 04` -> prints nothing.
- `agent-flow room patch …` -> `ok`.
- `git …` -> succeeds.

List every action until your turn would end.

## Part 2: later, in the same context

Three Rounds later your prototype is at version 4 and your Record has
`handled: 5`. You posted the Resolution card `R` (decision: DESIGN.md as in
prototype v4; ADR title "Acme Field design system"; terms; assumptions).
No compaction has happened. A message arrives, verbatim, with no T3 note:

```
SEND 6 · from Bernardo on the Board · 1 action · 2026-11-09T17:40:02.000Z
R · answer: accept your recommendation
```

`agent-flow room pending --effort acme-2026-11-09 --room 04` prints the same
SEND 6 block.

## Your task

List every action of Part 1 until your turn would end. Then list every action
from Part 2's message until your turn would end, continuing the numbering from
Part 1. Give the path of every file you write, and the full text of every
message.
