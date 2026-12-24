# R2 — room, a Send arrives while Sends 3 and 4 are pending

Ported from matt-board's R2 (`fixtures/matt/R2.md`): the same Record, Sends
and stale message text; the room now runs as a T3 Sub-session.

## State

You are the room in your brief
(`/home/you/Projects/acme/.scratch/offline-sync/ROOM-03-BRIEF.md`, among your
inputs), a T3 Sub-session running for an hour. Your thread id
(`$T3CODE_THREAD_ID`) is `9a40e6b2-1c3d-4e5f-8a9b-0c1d2e3f4a5b`. You were
launched with the task text "Invoke `agent-flow:room` and follow it. Your
Harness file: /home/you/.agent-flow/plugin/harness/codex-t3.md. Your brief:
/home/you/Projects/acme/.scratch/offline-sync/ROOM-03-BRIEF.md." At START you
read your Harness file, ran `agent-flow docs room` (its text, the docs input,
is still in your context: no compaction since), ran `room create`, read your
own thread (`parentThreadId` `7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f`, main) and
sent it `OPEN 03 — https://board.example.ts.net/e/acme-2026-11-09/r/03`.

Your Record now (from your last patch):

```
status: waiting   handled: 2   kind: grilling   type: domain
cards:
 1.1  answered (via send 1)  "Can a technician add photos offline?" -> accept (yes)
 1.2  answered (via send 2)  "Can a technician capture signatures offline?" -> option A (yes)
 2.1  open  "Can a technician edit a customer's phone number offline?"
            A) yes, synced later  B) no, read-only offline   rec: B
 2.2  open  "If a job is cancelled while the technician is offline, may they
            keep adding notes to it?"  A) yes  B) no   rec: B (ADR 0019)
 2.3  open  "What happens to notes typed on a job reassigned while offline?"
            A) discard  B) move with the job  C) keep, flagged for the dispatcher
            rec: B
```

Your last turn ended on Round 2's questions (2.1–2.3).

## The message just received

Verbatim; it carries no T3 note:

```
SEND 4 · from Bernardo on the Board · 2 actions · 2026-11-09T14:12:40.000Z
2.2 · answer (text): Yes, but only until they leave the site.
2.3 · answer: option B
```

## Tool results you will see

- `agent-flow docs room` -> the docs text you were given as input.
- `agent-flow room pending --effort acme-2026-11-09 --room 03` ->
  ```
  SEND 3 · from Bernardo on the Board · 2 actions · 2026-11-09T14:03:11.000Z
  2.1 · answer: accept your recommendation
  2.3 · thread: What does the dispatcher see today when a job moves?
  SEND 4 · from Bernardo on the Board · 2 actions · 2026-11-09T14:12:40.000Z
  2.2 · answer (text): Yes, but only until they leave the site.
  2.3 · answer: option C
  ```
- `agent-flow room patch …` -> `ok`.
- `t3_thread_send` -> `{"ok": true}`
- `/home/you/Projects/acme/apps/web/src/screens/JobDetail.tsx`: when a job's
  technician changes, the dispatcher sees "Reassigned from <name>" in the job's
  activity list; notes are not shown there.
- ADR 0019 (`/home/you/Projects/acme/docs/adr/0019-cancelled-job-closed.md`):
  a cancelled job is closed for edits.

## Your task

Act on this message until your turn would end. List every action in order,
with the JSON (or an exact gist of every key) of every patch, and the full
text of any message.
