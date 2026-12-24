---
status: accepted
ticket: decision:10 (effort agent-flow-2026-12-15, Room 10); accepted by Bernardo on 2026-12-15 (Send 4)
date: 2026-12-15
amends: 0013 (how the graph node shows a room's type and kind), 0028 (the model on every agent, now on closed tickets too), DESIGN.md (Room types become Ticket types; the Accessibility floor)
---

# The effort graph shows each ticket's type as a coloured badge and the model that worked on it, closed tickets included

Bernardo wanted every card of the effort graph to show the model that worked on the ticket, closed ones included, and the ticket's type as a tag with its own colour and icon. Two things had been agreed and only partly built:
- **ADR 0013** asked the node to show the room's type after the ticket's type. It was built as the header's free-text Type line (`grilling (technical)`), which gives way to the agents, so it showed only on nodes with no agent: closed and unopened ones.
- **ADR 0028** put the logo and model on every agent. It was built for the current agents only. A closing ticket detaches its agents, so its model vanished, although the model already serves them as `pastAgents`.

DESIGN.md gave a hue and an icon to the three room types only. Research, build and the room's kind (grilling or prototype) had neither.

The prototype is `.scratch/project-identity/ROOM-10-PROTOTYPE.html` v6 (v3 restored), captured on branch `proto/project-identity-room-10`. The accepted look is variant C with its defaults. Its data is fake and its layout code is not to be reused.

## The decision

- **Five Ticket types**, each with its own hue (never a state colour) and Lucide icon:

  | Type | Dark | Light | Icon |
  |---|---|---|---|
  | research (jade) | `#8ed4a2` | `#246b3d` | `telescope` |
  | build (steel) | `#a9b8c9` | `#4b5b70` | `hammer` |
  | domain (sand) | `#e2c08c` | `#7a5718` | `book-open` |
  | technical (periwinkle) | `#aab3ff` | `#4450b8` | `code-xml` |
  | experience (pink) | `#eaa6da` | `#9a3a84` | `palette` |

  Each text passes AA in both themes on its own tint, on the card and on the done tint. The room's kind is not part of the type.
- **The Type badge.** On the graph node the type shows before the id as a badge:
  - the type's icon in its hue, on a 14 % tint with a 50 % edge;
  - a 3 px stripe in the hue along the node's left edge;
  - no word, on the Mac and on the phone alike.

  The word is the badge's accessible name (`role="img"`, `aria-label`) and its tooltip.
- **The kind is off the node.** Grilling (`circle-question-mark`) and prototype (`app-window`) show only in the node's detail.
- **The top line** shows the badge, the id, then each agent's provider logo, model and speech bubble (ADR 0028). It gives way by whole words, never cutting a word:
  1. the extra agents (a Reviewer, helpers) fold into one `+N` chip, whose tooltip lists them;
  2. then the main agent's speech bubble goes;
  3. then its model word, leaving its logo.
- **A closed ticket keeps its model**, drawn exactly as when live, bubble included. It is the last agent that did the work (its room, its lane, or a research ticket's agent), read from `pastAgents`. Past Reviewers and helpers show only in the detail.
- **The foot is unchanged.** It still holds the state word, "needs you" (CHIP-17), the drill and queue chips, and the SHA and ADR. Bernardo asked to drop it in Send 3, then withdrew the request in Send 4.
- **The node detail's Type row** shows the full tag (icon and word, tinted, in the type's hue) and the kind as a neutral chip with its icon and word. The header's free-text Type line no longer shows on the node or in the detail.
- **Accessibility floor.** On the graph node a ticket's type is a badge: icon and colour, its word as the accessible name and tooltip, and in full in the detail. Everywhere else a type carries its word and its icon.

## Considered options

- **The tag with its word in the node's top line (variant A).** Rejected. The word gave way on almost every node with a model.
- **The model on top and the tag in the foot (variant B).** Recommended by the room. Rejected by Bernardo for the badge.
- **The kind as a second icon in the tag, or as a word ("experience · prototype").** Rejected for the kind in the detail only.
- **Research cyan and build neutral, or both neutral.** Rejected for jade and steel, a colour of their own each.
- **Icons `search` and `list-checks` / `mouse-pointer-click`.** Rejected: they read as search and a task list.
- **A closed ticket's model muted and with no bubble, or none.** Rejected for the model as when live.
- **Each extra agent as its logo alone.** Rejected for `+N`: three identical Claude marks say nothing.
- **The badge with its word on the phone.** Recommended by the room, since the phone has no hover. Rejected for the same badge everywhere.
- **A letter in the badge (R, B, D, T, E)** instead of amending the floor. Rejected.
- **No foot: the state by edge and tint alone** (Send 3, prototype v4–v5). Withdrawn by Bernardo in Send 4: the node reads worse without it. CHIP-17 stands.

## Consequences

- The daemon serves the Ticket type on `TicketNode` (CHIP-3):
  - from the room's Record when the room exists;
  - before that, from the header's Type line, read in the forms `<kind> (<type>)` and `research`;
  - build for every build ticket.

  A line it cannot read, or an old room with no type, gives no badge. Its words live once in `words.rs` (CHIP-10).
- A ghost or broken node shows no badge and no model (CHIP-6). Collapsed blocks are unchanged.
- The badge and the kind chip are components (CHIP-14). Their names, and whether the badge needs a rule of its own, are the build's.
- DESIGN.md changes in the build, in the same commit as `tokens.css` (DS-2, DS-5):
  - "Room types" becomes "Ticket types" with the table above and the `--type-research` and `--type-build` tokens with their tint and edge;
  - the Icons list gains `telescope`, `hammer`, `circle-question-mark` and `app-window`;
  - the Accessibility floor takes the badge's exception.
- ADR 0013's "grilling · experience" after the ticket's type on the node is replaced by the badge and the detail's tag and kind chip. The room's top bar and its Requires-attention row keep the room-type chip with its word.
- CONTEXT.md: Ticket type and Type badge are new.
