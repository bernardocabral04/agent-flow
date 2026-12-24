You are lane Lane-03-Sync-endpoint. Invoke agent-flow:lane and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may launch a foreground helper
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/03-sync-endpoint.md   ADRs: /home/you/Projects/acme/docs/adr   CONTEXT: /home/you/Projects/acme/CONTEXT.md
DESIGN: /home/you/Projects/acme/DESIGN.md
OWNED FILES (exhaustive): apps/api/src/sync/route.ts, apps/api/test/sync/route.test.ts
SEAMS (verbatim from spec.md, do not renegotiate):
  - `POST /api/sync` takes `{ ops: Op[] }` (Op from `@acme/sync`) and replies
    `{ applied: string[], lost: { opId, field, winner }[] }` (ADR 0020).
  - `Op` and `isOp(value): value is Op` are exported by `packages/sync/src/ops.ts` (B1, merged).
WORKTREE: /home/you/Projects/acme/.worktrees/B3  BRANCH: feat/B3  INTEGRATION (never write): feat/offline-sync
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
