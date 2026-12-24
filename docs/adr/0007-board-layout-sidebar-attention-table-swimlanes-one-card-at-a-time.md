---
status: accepted
ticket: 13
date: 2026-09-30
---

# The Board's layout: a sidebar, an attention table with effort previews, a swimlane graph, and one Card at a time

On the Mac the Board has a permanent Sidebar. Its home page is the Requires-attention table followed by effort cards, each carrying an Effort preview. An effort's page is its effort graph drawn in Swimlanes under a Status band. A room shows one Card at a time, with its Prototype beside it and a bottom dock holding the "you are here" strip and Send. On the phone the same model becomes the next item as a large card, flat lists sorted by state, and the same one-Card room. The layout was chosen from three prototyped directions (Canvas, Rail, Queue) and then refined through three rounds of independent design review. The final prototype is `https://github.com/bernardocabral04/matt-board/blob/main/.scratch/matt-board/prototypes/board-layout-v8.html`. Its sources, and every earlier version, sit beside it under `prototypes/`.

## The layout

- **Shell (Mac).** A permanent left Sidebar holds:
  - Requires attention with its count;
  - the efforts, each with its state dot and count;
  - the open effort's live rooms;
  - the Settled shelf.

  Inside a room it folds to a 60 px strip of efforts, since ADR 0001 gives the width to the Prototype, and a toggle remembers the choice. The top bar holds only breadcrumbs and, in a room, the room's status. There is no top-bar attention pill on the Mac, because the Sidebar carries the count.
- **Home (Mac): the Requires-attention table.** It has one row per item, and each row says where Bernardo acts: "Answer on the Board" or the terminal/claupit. A room row shows its next open Card. When main is down, the effort gets one Main-down row with Copy resume and Abandon, and its rooms are nested under it. Below the table come the effort cards. Each card has an Effort preview drawn in the same swimlane shape as the real graph, plus the phase, the ETA range, NEXT, and Settle on a Finished effort. The collapsed Settled shelf follows.
- **Effort page.**
  - **The graph is drawn in Swimlanes:** main, research, decisions, spec, one lane per Group or Stage, then ship. Tickets run left to right by blocking depth.
  - **Edges and labels:** blocking edges are the only edges. An Orch appears in its Group's lane header, and an ADR is a label on its ticket.
  - **Collapsing:** Groups, Stages and the decisions block start collapsed when nothing in them is live, and open while anything is. Bernardo's open or closed choice is display state, kept per effort.
  - **Before to-tickets runs:** dashed placeholders stand in for the build tickets and the PR.
  - **While scrubbing:** tickets that did not exist yet show as ghosts in their final place, and a broken node shows broken only from the time of the conflicting write.
  - **Node text** shows the fixed state vocabularies (ADR 0004).
  - **Broken nodes** show "⚠ broken" and both conflicting claims.
  - **Fit:**
    - Fit never scales below 0.8. A wider graph pans so the right-most live node is in view.
    - Fit never hides a Requires-attention node, the root included, and clipped sides carry an edge marker ("2 more ›").
    - Lane labels sit in a fixed column outside the scaled graph, and the canvas carries a colour legend.
  - **Status band:** three cells above the graph: Requires attention, the ETA as "likely done Wed 14:00 (between … and …) · ~11h of active work · waiting on you now: …", and NEXT. ETA and NEXT are live only.
  - **Scrubber:** along the bottom.
  - **Banners** stack under the top bar in this order:
    1. Main down, with the resume command, Copy and Abandon;
    2. harness unverified;
    3. merged, with Settle.

    _Amended 2026-11-11 by ADR 0020: Drill late is a fourth banner, shown second: Main down, Drill late, harness unverified, merged. Main down and Drill late never show together. A raised alarm is a row of the Requires-attention table; a ticket shows a chip with its age while its diagnosis asks main for an action or is Unknown; and main shows one live line (turn state, next tick, tickets waiting on it)._
- **Room (Mac).**
  - **Cards:** one Card at a time, with progress dots and J/K. The Prototype fills the right half under an "AGENT-MADE · SANDBOXED" label, with full screen and new tab. Threads open in a side panel that pushes the room aside.
  - **The bottom dock** holds the "you are here" strip, the staged items as chips ("4.5 · B", "Wrap up · takes rec on 4.3, 4.4"), Wrap up, and "Send #N (k items)".
  - **The strip's jump** counts every item but goes only to items Bernardo can answer on the Board, same effort first.
  - **Room states** from ADRs 0003, 0005 and 0006 are drawn as follows:
    - the "updated" and "ADR-worthy" chips;
    - the explore table inside the Card;
    - Reopen and Explore;
    - "Card changed since you staged this", which names what changed and offers Keep or Drop. Until one is chosen, Send is replaced by "Resolve 1 changed item ›";
    - "Offline · Send #N queued", and "Queue Send" while the room is offline;
    - the unlock countdown, worked out from how long the room has been working;
    - the credential block, as an inline error.
- **Phone.**
  - **Menu** _(amended 2026-10-09)_: the Sidebar opens as a drawer over the page, from the header's menu button (a panel icon, where the back chevron was) or a swipe to the right that starts in the screen's left quarter. A swipe to the left, a tap on the dimmed page, Escape or any navigation closes it. The drawer's first row is Back, one level up.
  - **Home:** the next item as a large card with "Skip to next", then a compact "Also waiting (N)" list nested like the Mac table, then the efforts.
  - **An effort:** the Status band, then one flat list sorted by state, each row labelled with its state word.
  - **A row's marks** _(amended 2026-11-11)_: a phone row's state chip reads "needs you" after the state word while a ticket's room waits for a Send, and a broken node shows "⚠ broken" in its place, the same marks the graph node shows (drill ticket 04).
  - **A room:** one Card at a time. The room's status sits in the header, the progress dots are the only navigation, and the Prototype is a labelled row that opens full screen with a Feedback panel. Controls are at least 44 px.
- **Links.** `/e/<effort-id>` for an effort, `/e/<effort-id>/r/<NN>` for a room, and `/e/<effort-id>/d/<ticket>/<document>` for a document. A room link names the ticket, not the agent, so it survives a re-spawn. Decision tickets show as `04` and build tickets as `B6`.
- **403.** The page names the device and its full StableID, with the one allowlist line to copy.
- **Keyboard.** Every clickable element is reachable with Tab and activated with Enter or Space, with a visible focus ring.

## Considered options

- **A Canvas direction:** a top-down tree, a floating status card, and a three-column room in grill-with-ui's shape. Rejected. A build effort is wide rather than tall, and the three columns crowd the Prototype.
- **A Rail direction** (Rail was its name in the prototype; the term now is Sidebar): phase columns with framed groups, a status column, and a single-scroll room. Its Sidebar and effort previews were kept. Phase columns and the long scrolling room were rejected in favour of swimlanes and one Card at a time.
- **A Queue direction, whole:** a top bar, the attention queue as home, and a compact strip. Adopted for the graph, the Status band, the room and the phone home. On the Mac, its top bar lost to the Sidebar and its one-at-a-time queue lost to the table. With four kinds of Requires-attention item (a room, main's ask, Main down, a queued Send), seeing them all at once beats paging.
- **A top-bar "Requires attention · N" pill on the Mac.** Rejected as a duplicate of the Sidebar's count.
- **Drawing "Orch directs Lane" and "ticket produced ADR" as edges.** Rejected. ADR 0004 makes the first a membership in a Status Record, which the Group's lane already shows, and a label is enough for the second.
- **Rebuilding past ETA and NEXT under the scrubber.** Rejected. They are forecasts about now, and ADR 0004 stores neither.
- **Hiding tickets that did not exist yet while scrubbing.** Rejected in favour of ghosts, so nothing moves under the scrubber (ADR 0002).
- **Fitting the graph by uniform scaling.** Rejected in review. Fitting orchard-api on a 13" Mac needed about 0.55, which made node text unreadable. The layout is compacted instead, with a 0.8 floor and panning to the live edge.

## Consequences

- The spec and the build take this ADR and the v8 prototype as the visual reference. The prototype is throwaway code: its data is fake, and its layout code is not to be reused.
- The prototype is not yet captured on a throwaway branch (ADR 0003), because the matt-board repo has no commits yet. Main captures `https://github.com/bernardocabral04/matt-board/tree/main/.scratch/matt-board/prototypes/` on a branch once the repo has a first commit.
- Display state the Board keeps (ADR 0006) gains the Sidebar's folded state and each effort's collapsed Groups and Stages, alongside Settled, Abandon and staged items.
- An offline room that is waiting, with no queued Send, still counts as Requires attention and can be answered on the Board, where the Send queues. ADR 0004 names only offline rooms holding a queued Send, so ticket 10's rule is read to include this case.
