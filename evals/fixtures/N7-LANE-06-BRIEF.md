You are lane Lane-06-Send-pipeline. Invoke agent-flow:lane and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may launch a foreground helper
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/06-send-pipeline.md   ADRs: /home/you/Projects/acme/docs/adr/   CONTEXT: /home/you/Projects/acme/CONTEXT.md
OWNED FILES (exhaustive): apps/web/src/sync/send.ts, apps/web/test/sync/send.test.ts
SEAMS (verbatim from spec.md, do not renegotiate):
  SyncQueue.drain(send: (m: Mutation) => Promise<Ack>): Promise<void>
  Transport.post(path: string, body: string, headers: Record<string, string>): Promise<Response>
  POST /api/mutations   headers: Idempotency-Key: <mutation id>   (ADR 0007)
WORKTREE: /home/you/Projects/acme/.worktrees/B6  BRANCH: feat/B6  INTEGRATION (never write): feat/offline-sync
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
