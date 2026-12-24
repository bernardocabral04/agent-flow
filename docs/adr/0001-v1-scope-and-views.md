---
status: accepted
ticket: 06
date: 2026-09-25
---

# v1 scope and views: rooms and the effort graph, never the main session's asks

matt-board v1 is a place to answer rooms and watch efforts, not a second claupit: the only thing it writes to an agent or an effort is a room Send, and the main session's asks (FYIs, hard stops, escalations, the final PR) stay in the terminal and claupit, with ntfy/Pushover as today. Everything else in v1 is read-only, covers every effort on this box across all clausona profiles from charting to the merged PR, and works from the phone wherever there is something to act on.

_Amended 2026-11-11 by ADR 0020: the Board also rings main (one fixed line, through the Mod, asking it to drill), and it pushes its own alarms (Main down, Drill late) over Pushover. Main's asks and their pushes stay main's._

## What v1 ships

- **Rooms.** Answered as cards with Send, fully on the Mac and the phone. Prototype rooms embed their prototype in the card, sandboxed per research 05; it can be viewed inline, expanded to full screen, or opened in a new tab, on every device.
- **The effort page is the effort graph.** Tickets joined by blocking edges, rooted at the main session, with past, current and next nodes, each live agent attached to its ticket; groups collapse; Requires attention, ETA and NEXT stay pinned outside the graph. The graph is the landing page and is always live. Inside a room the canvas gives way to a "you are here" strip (this ticket, its blockers, what it unblocks, the Requires-attention count with a jump to the next item), so some graph is on screen at all times while the room gets the width its prototype needs.
- **The main session's node** carries only a "Requires attention" flag, pointing to the terminal or claupit, when an ask is stopping the effort, and links the PR once it is open. The ask's content is never shown.
- **The scrubber.** Replays the graph as it stood at any earlier moment: node states, agents attached, edges, what required attention. Documents opened from a scrubbed node show their current version; room cards and answers are not replayed.
- **Documents.** A node opens its ticket, RESOLVED file, ADR, lane merge SHA, and the effort's `CONTEXT.md` and spec, rendered read-only.
- **Home.** Every effort on this box, one cross-effort Requires-attention list, and a collapsed Settled shelf. A finished effort stays in view, with a banner at the top of its page suggesting it be settled, until Bernardo settles it; Settle is offered only when nothing in the effort requires attention, and can be undone. Settling changes only the Board's own display.
- **The phone.** Everything actionable, the Requires-attention list, an effort as a list ordered by state, prototypes and documents. The graph canvas and the scrubber are Mac-only in v1.

## Considered options

- **Asks on the Board, answerable or display-only.** Rejected for v1: the main session stays out of the Board. Its root node still flags Requires attention, because a build stalled on a hard stop otherwise looks the same as one that is working.
- **Prototypes as a link-out to a separate page, or left in the transcript.** Rejected in favour of embedding; research 05 gives a sandbox recipe that makes embedding, full screen and a new tab all safe.
- **A persistent graph pane beside the room.** Rejected: an embedded prototype needs the width, and the context that matters while answering is the ticket's neighbourhood, not the whole effort.
- **An unprompted "tell main" box, or controls (stop a lane, reopen a room, merge the PR).** Rejected: claupit (desktop and its phone shell) already reaches any session, and GitHub merges the PR. The Board never spawns, stops, steers or merges.
- **One effort per Board, or one at a time with a switcher.** Rejected for one Board and one Requires-attention list across repos and profiles. Efforts running on the Mac are out of v1.
- **The decision phase only.** Rejected: the graph covers the build, where lanes, orchestrators and merge SHAs live.
- **Dropping an effort at merge.** Rejected: replay is most useful after the end.

## Consequences

- Ticket 09 (the main session's asks) leaves v1; only the Requires-attention flag and the PR link on main's node remain.
- Ticket 10 must record a durable, timestamped history from the effort's start that outlives the main session and its worktrees, or the scrubber and the Settled shelf have nothing to show. Research 04 found only harness spawn times and git merge times reliable today.
- Ticket 11 must enforce research 05's sandbox recipe before v1 ships, since embedded agent HTML is in scope.
- Ticket 12 owns what counts as live, and efforts whose main session died.
- Ticket 13 lays out the landing graph, the "you are here" strip, the pinned status, the scrubber, the finished-effort banner and the phone list.
