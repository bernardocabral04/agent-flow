You are lane Lane-03-Sync-endpoint, an in-session teammate. ORCHESTRATOR =
"main"; converse ONLY with it, by SendMessage — every
ready / blocked / applied is a message to it (your turn ending does not
wake it). SKILLS: invoke matt-lane, then follow it.
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/03-sync-endpoint.md   ADRs: /home/you/Projects/acme/docs/adr   CONTEXT: /home/you/Projects/acme/CONTEXT.md
DESIGN: /home/you/Projects/acme/DESIGN.md Every screen takes
its look from DESIGN: its tokens, its icon set; ask ORCHESTRATOR where it is silent.
OWNED FILES (exhaustive): apps/api/src/sync/route.ts, apps/api/test/sync/route.test.ts
SEAMS (verbatim from spec.md, do not renegotiate):
  - `POST /api/sync` takes `{ ops: Op[] }` (Op from `@acme/sync`) and replies
    `{ applied: string[], lost: { opId, field, winner }[] }` (ADR 0020).
  - `Op` and `isOp(value): value is Op` are exported by `packages/sync/src/ops.ts` (B1, merged).
WORKTREE: /home/you/Projects/acme/.worktrees/B3  BRANCH: feat/B3  INTEGRATION (never write): feat/offline-sync
