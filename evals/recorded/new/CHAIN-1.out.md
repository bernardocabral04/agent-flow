1. READ /home/you/.agent-flow/plugin/skills/init/references/room-brief.md
2. WRITE /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md —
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
3. LAUNCH tool=mcp__t3-code__delegate_task title=Exp-04-Design-system target=claude-personal/claude-opus-5-5 role=general isolation=shared mode=async runtimeMode=full-access task=Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/claude-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md.
4. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Rooms`, after the row for 03, add the row: `| 04 | Exp-04-Design-system | experience | issues/04-design-system.md | ROOM-04-BRIEF.md | 5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9 | claude-t3 | claude-opus-5-5 | claimed | ROOM-04-RESOLVED.md | |`
5. BOARD agent-flow status --effort acme-2026-11-09 attach Exp-04-Design-system room 04 --thread 5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9 --provider anthropic --model claude-opus-5-5 --harness claude-t3 --brief /home/you/Projects/acme/.scratch/offline-sync/ROOM-04-BRIEF.md
6. BOARD agent-flow status --effort acme-2026-11-09 state 04 claimed
7. WRITE /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md —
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
8. LAUNCH tool=mcp__t3-code__delegate_task title=Exp-05-Conflict-notice target=claude-personal/claude-opus-5-5 role=general isolation=shared mode=async runtimeMode=full-access task=Invoke `agent-flow:room` and follow it. Your Harness file: /home/you/.agent-flow/plugin/harness/claude-t3.md. Your brief: /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md.
9. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — under `## Rooms`, after the row for 04, add the row: `| 05 | Exp-05-Conflict-notice | experience | issues/05-conflict-notice.md | ROOM-05-BRIEF.md | c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f | claude-t3 | claude-opus-5-5 | claimed | ROOM-05-RESOLVED.md | |`
10. BOARD agent-flow status --effort acme-2026-11-09 attach Exp-05-Conflict-notice room 05 --thread c7d2a8f1-3e4b-4c5d-9e6f-7a8b9c0d1e2f --provider anthropic --model claude-opus-5-5 --harness claude-t3 --brief /home/you/Projects/acme/.scratch/offline-sync/ROOM-05-BRIEF.md
11. BOARD agent-flow status --effort acme-2026-11-09 state 05 claimed
12. WRITE /home/you/Projects/acme/.scratch/offline-sync/INDEX.md — replace the line `NEXT: open rooms 04 and 05 (their blockers 01 and 03 are resolved)` with `NEXT: waiting on rooms 04, 05 and 06`
13. BOARD agent-flow status --effort acme-2026-11-09 next waiting on rooms 04, 05 and 06
14. END TURN — Rooms 04 (Design system) and 05 (Conflict notice) are launched. Their Board links come when each opens.

NOTE: The DESIGN line is left out of ROOM-04-BRIEF.md because the template excludes the Design-system room from it.

NOTE: FROM-CODE is included because five screens already exist in `apps/web/src/screens/`.

NOTE: BRAND-DRAFT is included because research ticket 03 resolved to the Brand draft in DESIGN.md.

NOTE: No PATTERN line appears in either brief, because neither room is a pattern room.

NOTE: There is no ToolSearch before `delegate_task`, because this thread already launched rooms 01 and 06 with it.

NOTE: The open Sub-sessions go from 1 to 3, under the cap of 10.