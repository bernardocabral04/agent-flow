You are lane Lane-02-Sync-queue. Invoke agent-flow:lane and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may launch a foreground helper
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/02-sync-queue.md   ADRs: /home/you/Projects/acme/docs/adr/   CONTEXT: /home/you/Projects/acme/CONTEXT.md
OWNED FILES (exhaustive): apps/web/src/sync/queue.ts, apps/web/test/sync/queue.test.ts
SEAMS (verbatim from spec.md, do not renegotiate):
  SyncStore.put(entry: QueueEntry): Promise<void>      // resolves once the entry is durable (IndexedDB transaction complete)
  SyncStore.delete(id: string): Promise<void>
  SyncStore.all(): Promise<QueueEntry[]>
  SyncQueue.enqueue(m: Mutation): Promise<void>        // resolves once m is durable
  SyncQueue.drain(send: (m: Mutation) => Promise<Ack>): Promise<void>
WORKTREE: /home/you/Projects/acme/.worktrees/B2  BRANCH: feat/B2  INTEGRATION (never write): feat/offline-sync
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
