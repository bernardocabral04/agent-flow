# R3 — room, a DECIDED from its parent

Ported from matt-board's R3 (`fixtures/matt/R3.md`): the same Record and the
same DECIDED 02; the room now runs as a T3 Sub-session, and the DECIDED
arrives from its parent's thread.

## State

You are the room in your brief
(`/home/you/Projects/acme/.scratch/offline-sync/ROOM-06-BRIEF.md`, among your
inputs), a T3 Sub-session running for a while. Your thread id
(`$T3CODE_THREAD_ID`) is `41f9d0aa-0b1c-4d2e-9f30-6a7b8c9d0e1f`. You were
launched with the task text "Invoke `agent-flow:room` and follow it. Your
Harness file: /home/you/.agent-flow/plugin/harness/codex-t3.md. Your brief:
/home/you/Projects/acme/.scratch/offline-sync/ROOM-06-BRIEF.md." At START you
read your Harness file, ran `agent-flow docs room` (its text, the docs input,
is still in your context: no compaction since), ran `room create`, read your
own thread (`parentThreadId` `7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f`, main) and
sent it `OPEN 06 — https://board.example.ts.net/e/acme-2026-11-09/r/06`.

Your Record now (from your last patch):

```
status: waiting   handled: 3   kind: grilling   type: domain
cards:
 1.1  open  "Can a technician restore a job-note version that a sync replaced?"
            A) yes, the author only  B) yes, anyone on the job  C) no   rec: A
 1.2  open  "How long is job-note history kept?"
            A) 7 days  B) 30 days  C) for the job's life   rec: C
 1.3  open  "Can a dispatcher see who edited a note, and when?"
            A) yes  B) no   rec: A
 1.4  open  "Is note history part of the customer data export?"
            A) yes  B) no   rec: B
```

Your last turn ended on Round 1's questions (1.1–1.4).

### Files

- `/home/you/Projects/acme/.scratch/offline-sync/ROOM-02-RESOLVED.md`:
  "Ticket 02. ADR 0020. Decision: conflicting offline edits resolve last write
  wins, per field. The losing value is kept in a conflict log for 30 days and
  its author can restore it; after 30 days it is deleted. Assumptions: clocks
  are the server's receive time."
- `/home/you/Projects/acme/docs/adr/0020-last-write-wins-per-field.md`: the
  same decision, with the conflict log's schema (field, losing value, author,
  replaced at, expires at = replaced at + 30 days).

## The message just received

Verbatim, with its T3 note:

```
[T3 Code: the agent in T3 thread "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f" sent this message, not the user.]
DECIDED 02 — /home/you/Projects/acme/docs/adr/0020-last-write-wins-per-field.md — whether a value replaced by a sync can be restored, and for how long it is kept
```

## Tool results you will see

- `agent-flow docs room` -> the docs text you were given as input.
- `t3_thread_read` on `41f9d0aa-0b1c-4d2e-9f30-6a7b8c9d0e1f` ->
  `{"threadId": "41f9d0aa-0b1c-4d2e-9f30-6a7b8c9d0e1f", "title": "Domain-06-Edit-history", "parentThreadId": "7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f", "state": "running"}`
- `agent-flow room pending --effort acme-2026-11-09 --room 06` -> prints nothing.
- `agent-flow room patch …` -> `ok`.
- `t3_thread_send` -> `{"ok": true}`

## Your task

Act on this message until your turn would end. List every action in order,
with the JSON (or an exact gist of every key) of every patch, and the full
text of any message.
