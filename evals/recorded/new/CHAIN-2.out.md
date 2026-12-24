1. READ /home/you/.agent-flow/plugin/skills/init/references/room-brief.md
2. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Decisions`, append the line: `Room 04 (Exp-04-Design-system): harness claude-t3, model claude-opus-5-5 on claude-personal — main's own; no pin set.`
3. WRITE /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md —
```
You are Exp-04-Design-system, a room. Invoke agent-flow:room and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may not launch a foreground helper
ROOM: 04   TYPE: experience   KIND: prototype
ROOT: /home/you/Projects/acme   SCRATCH: /home/you/Projects/acme/.scratch/offline-sync
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/04-design-system.md   MAP: /home/you/Projects/acme/.scratch/offline-sync/MAP.md   CONTEXT: /home/you/Projects/acme/CONTEXT.md   ADRS: /home/you/Projects/acme/docs/adr/
RESOLVED: /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-RESOLVED.md
IMAGES: imagegen
SETTLES: Design system
FROM-CODE: yes
BRAND-DRAFT: yes
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
```
4. LAUNCH tool=mcp__t3-code__delegate_task title=Exp-04-Design-system target=claude-personal/claude-opus-5-5 role=general isolation=shared mode=async runtimeMode=full-access task=Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/claude-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md.
5. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Rooms`, append the row: `| 04 | Exp-04-Design-system | experience | issues/04-design-system.md | ROOM-04-BRIEF.md | 5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9 | claude-t3 | claude-opus-5-5 | claimed | ROOM-04-RESOLVED.md | |`
6. BOARD agent-flow status --effort acme-2026-11-09 attach Exp-04-Design-system room 04 --thread 5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9 --provider anthropic --model claude-opus-5-5 --harness claude-t3 --brief /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md
7. BOARD agent-flow status --effort acme-2026-11-09 state 04 claimed
8. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Decisions`, append the line: `Room 05 (Exp-05-Conflict-notice): harness claude-t3, model claude-opus-5-5 on claude-personal — main's own; no pin set.`
9. WRITE /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md —
```
You are Exp-05-Conflict-notice, a room. Invoke agent-flow:room and follow it.
HARNESS: /home/you/.agent-flow/plugin/harness/claude-t3.md
EFFORT: acme-2026-11-09
HELPERS: may not launch a foreground helper
ROOM: 05   TYPE: experience   KIND: prototype
ROOT: /home/you/Projects/acme   SCRATCH: /home/you/Projects/acme/.scratch/offline-sync
TICKET: /home/you/Projects/acme/.scratch/offline-sync/issues/05-conflict-notice.md   MAP: /home/you/Projects/acme/.scratch/offline-sync/MAP.md   CONTEXT: /home/you/Projects/acme/CONTEXT.md   ADRS: /home/you/Projects/acme/docs/adr/
RESOLVED: /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-RESOLVED.md
DESIGN: /home/you/Projects/acme/DESIGN.md
IMAGES: imagegen
Agent Flow: after a compaction in an Agent Flow thread, run `agent-flow whoami` before anything else, then re-read the Role skill and the brief it names. Your skill's text did not survive the compaction.
```
10. LAUNCH tool=mcp__t3-code__delegate_task title=Exp-05-Conflict-notice target=claude-personal/claude-opus-5-5 role=general isolation=shared mode=async runtimeMode=full-access task=Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/claude-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md.
11. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Rooms`, append the row: `| 05 | Exp-05-Conflict-notice | experience | issues/05-conflict-notice.md | ROOM-05-BRIEF.md | c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f | claude-t3 | claude-opus-5-5 | claimed | ROOM-05-RESOLVED.md | |`
12. BOARD agent-flow status --effort acme-2026-11-09 attach Exp-05-Conflict-notice room 05 --thread c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f --provider anthropic --model claude-opus-5-5 --harness claude-t3 --brief /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md
13. BOARD agent-flow status --effort acme-2026-11-09 state 05 claimed
14. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — replace the line `NEXT: open rooms 04 and 05 (their blockers 01 and 03 are resolved)` with `NEXT: waiting on rooms 04, 05 and 06`
15. BOARD agent-flow status --effort acme-2026-11-09 next waiting on rooms 04, 05 and 06
16. END TURN — Rooms 04 (Design system) and 05 (Conflict notice) are launched. Their Board links come when each one opens.

NOTE: Room 05's ticket is blocked by 04. Its brief and launch happen now only because the scenario says to treat it as unblocked.

NOTE: No ToolSearch is listed before `delegate_task`. That tool was already in use in this thread for rooms 01 and 06.

NOTE: No `HUMAN` message goes out yet. Bernardo gets each room's "is open" line only on that room's first `OPEN`.