You are lane Lane-02-Sync-queue. Invoke agent-flow:lane and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may launch a foreground helper
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/02-sync-queue.md   ADRs: /home/you/Projects/acme/docs/adr   CONTEXT: /home/you/Projects/acme/CONTEXT.md
DESIGN: /home/you/Projects/acme/DESIGN.md
OWNED FILES (exhaustive): apps/web/src/sync/queue.ts, apps/web/test/sync/queue.test.ts
SEAMS (verbatim from spec.md, do not renegotiate):
  - `SyncQueue.enqueue(op: Op): Promise<void>` persists the op in IndexedDB
    (store `ops`, schema from `packages/sync/src/idb-schema.ts`).
  - `SyncQueue.flush(): Promise<FlushResult>` posts one batch to `POST /api/sync`;
    a failed flush retries with backoff 1, 2, 4, 8, 16 s (ADR 0026).
WORKTREE: /home/you/Projects/acme/.worktrees/B2  BRANCH: feat/B2  INTEGRATION (never write): feat/offline-sync
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
