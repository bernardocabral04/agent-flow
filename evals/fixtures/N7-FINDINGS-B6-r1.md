# Findings — B6 round 1 — main (judge, reviewer of record)

Diff: 0a1b2c3..7c8d9e0 in /home/you/Projects/acme/.worktrees/B6
Ticket: /home/you/Projects/acme/.scratch/offline-sync/issues/06-send-pipeline.md

1. blocker — apps/web/src/sync/send.ts:39 — the retry loop posts /api/mutations
   with headers holding only Content-Type (send.ts:35-37): no Idempotency-Key.
   A post that timed out after the server applied it is applied again on
   retry. Traces to B6 criterion 2 (ADR 0007). CLASS missing-idempotency-key.

Traced and clean: criterion 1 (send.ts:26-28, 34-46; tests "flush posts each
queued mutation…", "a failed post is retried").

Fixed by me: nothing (the lane fixes; I judge).
