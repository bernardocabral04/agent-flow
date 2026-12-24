---
status: accepted
ticket: none (Bernardo, 2026-10-24: rooms "should have types … domain, technical and design", with "experience" chosen for the third)
date: 2026-10-24
amends: 0003 (the room Record), 0007 (what a room shows)
---

# A room has a type: domain, technical or experience

A room's kind says how it asks: an interview (grilling) or a page to react to (prototype). Nothing said what it asks about, so one room would mix product rules, architecture and looks. A room's brand and screens were often never asked about at all. A room now has a **type**: what it decides.

## The rules

- **Three types.**
  - **domain** decides what the product does: its rules, terms, users and edge cases.
  - **technical** decides how it is built: architecture, data, integrations and trade-offs. It reads the code first and asks Bernardo only for judgement calls.
  - **experience** decides how it looks and feels: brand, design system, flows and wording. It shows rather than describes, through images on its Cards (ADR 0012) and diagrams.

  matt-flow gives every decision ticket its type at charting. A ticket that needs two types is two tickets.
- **Recorded by the room, once.** `room create --type <type>` records it in the room Record, beside its kind. A create never changes it. A create without `--type` keeps it, so a re-spawn from an older brief still works. A room created before types has none, and a later create may set it once.
- **Shown wherever the room is.** The Board shows the type as a chip, in its own hue and never a state colour:
  - in the room's top bar;
  - in its Requires-attention row;
  - in the phone's next item.

  The graph's ticket node and its detail show it after the ticket's type ("grilling · experience"). A room with no type shows none.
- **In its name.** A room's teammate name starts with its type, `Domain-NN-…`, `Tech-NN-…` or `Exp-NN-…`, so `/tasks` reads the same as the Board.

## Considered options

- **"design" for the third type.** Rejected. It collides with the technical room's software design and its `codebase-design` skill. "experience" covers brand, look, flows and wording.
- **The type in the ticket's header**, so the graph shows it before the room opens. Rejected for now. It would make two sources for one fact, and the type matters to Bernardo once a room is waiting on him.
- **A required `--type`.** Rejected. Live efforts re-spawn rooms from briefs written before types.
- **Reusing the kind** (more kinds than grilling and prototype). Rejected. How a room asks and what it asks about vary independently: an experience room can be a grilling (voice, naming) or a prototype (screens).

## Consequences

- `schema/src/vocab.ts` gains `ROOM_TYPES`. The room Record header gains `type`, and `room create` gains `--type`. `matt-board docs` names the types.
- The room summary and the Requires-attention room carry `type`.
- The matt-flow brief names the room's type, its skills and its type line. matt-status shows the type.
- The room wording (each type's line and its skills) moved from the matt-flow room brief to the `matt-room` skill. (Amended 2026-11-09.)
