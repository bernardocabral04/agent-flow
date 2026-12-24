You are the Reviewer of ticket B6. Invoke agent-flow:review and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/codex-t3.md
EFFORT: acme-2026-11-09
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/06-send-pipeline.md   ADRs: /home/you/Projects/acme/docs/adr/   CONTEXT: /home/you/Projects/acme/CONTEXT.md
DIFF: 0a1b2c3..7c8d9e0 in /home/you/Projects/acme/.worktrees/B6
FINDINGS: /home/you/Projects/acme/.scratch/offline-sync/FINDINGS-B6-r1.md
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
