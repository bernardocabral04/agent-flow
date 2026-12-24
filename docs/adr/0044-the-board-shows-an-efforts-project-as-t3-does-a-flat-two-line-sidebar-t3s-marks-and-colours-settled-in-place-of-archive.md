---
status: accepted
ticket: decision:03 (effort agent-flow-2026-12-15, Room 03); accepted by Bernardo on 2026-12-15 (Send 8)
date: 2026-12-15
amends: 0007 and 0028 (the Sidebar's rows, the Archive), DESIGN.md (project tokens, a state word's exception), CHIP-12 (room rows in the Sidebar)
---

# The Board shows an effort's Project as T3 does: a flat two-line Sidebar, T3's marks and colours, Settled in place of Archive

ADR 0043 gives every effort a **Project** (T3's title and icon) or, without one, a **Repo name**. This ADR settles how the Sidebar, the home cards and the breadcrumb show it, on DESIGN.md. Bernardo asked for T3 Code's own sidebar as the model (Sends 1 to 4). The prototype is `.scratch/project-identity/ROOM-03-PROTOTYPE.html` v6, captured on branch `proto/project-identity-room-03`. The accepted look is section 2.1 E and 2.3 C, with the accepted option in every other section. Its data is fake, and its layout code is not to be reused.

## The decision

- **The Sidebar is one flat list**, in today's order: the effort with the item that has waited longest first, then the compiler's order. It has no groups and no Next for you (room 05).
- **Each effort is a two-line row**, after T3's thread rows:
  - **Line 1:** the 16 px **Project mark**, then the effort's `open` title. The title runs the row's whole width and truncates at the end. While anything waits on Bernardo, a 16 px amber count (Count, 11 px text) sits at the right of the title.
  - **Line 2,** in 12 px muted text and indented under the title: the Environment running the effort, as a 12 px device icon and its name. At the right comes the state dot and word for working and merged; merged uses `circle-check` in the done tone. No "needs you" word: the count says it.
  - The Project's name is the row's tooltip and the mark's accessible name.
- **Rooms.** The open effort's live rooms nest under its row. Each room row shows only its state dot and its title, with no ticket state ("claimed") and no words. A room waiting for Bernardo's Send shows the amber dot with its halo, and its accessible name is "needs you".
- **The Settled shelf.** It sits at the Sidebar's foot and uses the same two-line rows.
- **The folded strip** inside a room shows one entry per effort: a 22 px Project mark, the state dot on its corner, the two letters under it, and the count as a superscript.
- **A home card** opens with an eyebrow line, the 16 px mark and the Project's name in muted text, above the title heading. Home stays ordered by the longest wait (ADR 0028) and is never grouped.
- **The breadcrumb** is one crumb: `Home › [mark] <Project> · <title> › Room NN`. The phone header and the tab title read the same, and truncate at the end.
- **The name.**
  - **Project:** T3's title as T3 shows it, path included ("Work / Basalticware / Bakery").
  - **Repo name:** used when there is no Project (ADR 0043).
  - **Titles:** shown as main wrote them, never trimmed.
- **The mark is T3's own** (ADR 0043 sends its data):
  - **Image:** drawn at 25 % corner radius, contained.
  - **Explicit icon:** a Lucide icon, an emoji or a monogram, in its colour.
  - **Derived monogram:** used for a missing or failed image, with T3's letters on a 14 % tint of its colour.
  - **Colours:** T3's 18 colour names map onto 18 tokens, `--project-<colour>`, with T3's values: Tailwind 400 on dark, 600 on light.
  - **No Project** (a Legacy effort): a neutral Lucide `folder` on the chip fill.
- **"Archive" becomes "Settled" everywhere**, as T3 settles a thread:
  - **On the Board:** the shelf, the actions Settle and Un-settle.
  - **In the repo:** the CONTEXT term (Settled effort), the stored fact and the code.

## Considered options

- **Sidebar grouped by project**, with a header per project, or **grouped from two efforts on**. Both were rejected for a flat list like T3's own (Send 1).
- **Rows of one line, two lines with the project's name on line 1, three lines with an Environment chip, or T3's three-line row** (2.1 A to D). Rejected for E (Send 3). The project's name leaves the row, and the title takes its line.
- **The state word and count on line 1.** Dropped: they cut every title short. Then **the count on line 2** was dropped too (Send 4): it moved beside the title and got smaller.
- **The project's last path segment ("Bakery").** Rejected for T3's title as T3 shows it.
- **Dropping a leading project word from the title** ("Bakery Backend" → "Backend"). Rejected. Bernardo wants no hard rule; the skills should keep main from repeating the Project in the title (Send 2).
- **Neutral marks**, with every colour name on one token. Rejected: the mark would no longer match T3's.
- **A monogram of the Repo name, or an empty slot, for no Project.** Rejected for the folder, which says "no project".
- **Room rows with "needs you" in words, or with a count of open questions.** Rejected for the dot alone (Send 7). The count would have shown two different numbers side by side.
- **Settled only in the Board's words**, with the stored fact and the code keeping "archive". Rejected: one word for one thing.

## Consequences

- **DESIGN.md** gains:
  - the 18 project tokens, in both themes;
  - the mark's sizes: 16 px in rows, the breadcrumb and the eyebrow; 22 px in the strip;
  - the mark as a logo exempt from 3:1, like the Claude mark, because its name and state sit beside it;
  - two exceptions to "a state always shows its word", both with an accessible name: the effort row's count, and the room row's amber dot.
- **CHIP-12** no longer asks for "needs you" in words on a Sidebar room row. The graph node and the room's page keep the words. Main plans the rule change in the pattern contract (`docs/agents/patterns.md`).
- **Project-icon images** follow ticket 04's pattern rule.
- **The rename to Settled** is build work: code, the stored fact, CLI words and the wording of past ADRs. CONTEXT.md already has Settled effort, and Archive is on its Avoid line.
- **The skills that write an effort's title** tell main not to repeat the Project's name. The Board shows the Project beside every title.
- **The device icon** comes from the Environment's machine: `server` for a Linux box, `laptop` for a Mac, `server` when unknown. ADR 0042's Environments section already uses `server`.
- **The Environment line shows on every row,** even with one Environment paired.
- **A Project with one name on two Environments** is two Projects. The Environment line tells them apart.
- **The phone drawer** uses the same rows, with 44 px targets.
