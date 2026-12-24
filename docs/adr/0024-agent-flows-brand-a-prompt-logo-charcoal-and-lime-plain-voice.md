---
status: accepted
ticket: decision:05 (Brand); accepted by Bernardo on 2026-12-11 (Sends 1 to 4)
date: 2026-12-11
---

# Agent Flow's brand: a prompt logo, charcoal and lime, plain voice

Bernardo named the product **agent-flow** (the repo, the plugin, and `agent-flow:init` in place of `/matt-flow`). The Board had no brand and no `DESIGN.md`; its UI is to be reworked heavily. The Design system (decision 06) and every look prototype (decision 12) build on this ADR.

Room 05 compared four logo directions (merging lanes, ticket graph, a flowing "a", prompt + cursor), three spellings, four palettes, three type pairings and three voices. Its prototype was captured on branch `proto/new-flow-plugin-room-05`.

## The decision

### Name

- **Agent Flow** in prose, page titles and the UI's text (for example "Room 05 · Agent Flow").
- **`agent-flow`** in code, commands, the repo, the plugin and the wordmark.

### Logo

- The logo is a prompt: **`>agent-flow▌`**. A lime chevron, the name in Geist Mono Medium, a lime block cursor. The name is in its code form because a prompt holds a command.
- The **mark** is the chevron and the cursor (`>▌`) on a rounded charcoal square. It is also the favicon, at every size down to 16 px.
- In the app bar the cursor is still while nothing waits on Bernardo, and blinks while something does. With reduced motion it never blinks.
- The final logo is hand-drawn SVG, with the glyphs converted to outlines, in `docs/design/`:
  - `agent-flow-wordmark-dark.svg`: on its own charcoal plate.
  - `agent-flow-wordmark-on-dark.svg`: transparent, for dark surfaces.
  - `agent-flow-wordmark-on-light.svg`: transparent, for light surfaces.
  - `agent-flow-mark.svg` and `favicon.svg`: the mark.
  - `concept-d-prompt-cursor.webp` is the chosen concept image, kept as the record of the direction.

### Palette personality

- **Charcoal (#1c1f24) and lime (#b6f01c).** Dark is the default theme. A light theme exists too.
- Lime is never replaced, in either theme: no olive or darker stand-in.
- Lime is never text on a light background, because it would fail contrast. On light it appears only as a fill with a charcoal edge, and text on lime is charcoal.
- **Lime belongs to the brand alone:** the logo, the focus ring and primary buttons. It is never a state colour.
  _Amended 2026-12-11 by ADR 0025: lime also marks Bernardo's pending action (the option he chose, his staged items, his own thread messages). It is still never a state colour, and a selected graph node stays neutral._
- States take other hues: amber for what needs Bernardo, coral for errors, a quiet teal for done. Decision 06 sets their exact tokens.

### Type

- **Geist** for the UI. **Geist Mono** for ids, branches, commands and the wordmark.

### Voice

- **Plain and direct.** The fact first, the action second. Short sentences, no jokes, no exclamation marks.
- For example: "Room 05 is waiting for you · 3 questions", "Lane B6 is blocked: tests fail on web/".
- The UI's text is English. Rooms still grill in European Portuguese.

## Considered options

- **Merging lanes logo** (recommended by the room): the flow's own picture. Bernardo chose the prompt instead.
- **"Agent Flow" in the wordmark:** a capitalised phrase with a space reads oddly after a prompt.
- **Olive for accent text on light:** safe contrast, but Bernardo wants the lime always.
- **Lime as "needs you" or success:** the loudest colour would land on states. It stays the brand's and the primary action's.

## Consequences

- Decision 06 (Design system) takes this ADR as its `## Brand`. It must give amber, coral and teal tokens that pass WCAG AA against charcoal, and a light theme in which lime never carries text.
- Lime cannot serve as a status hue anywhere, including notifications and the Claupit block.
