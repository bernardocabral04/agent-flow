---
status: accepted
ticket: decision:06 (Design system); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
---

# The Board's design system: ink and charcoal, lime for the pending action, teal done, Lucide

The Board had tokens (`web/src/styles/tokens.css`) but no design system. Its one accent, terracotta `#d97757`, did seven jobs: the primary button, the focus ring and the logo, but also the chosen option, staged items, Bernardo's thread messages, the "updated" chip, the selected graph node and links. ADR 0024 gave the Board a brand that keeps lime for the logo, the focus ring and primary buttons. Room 06 wrote down the look the code has and asked only where the code disagreed with itself or with the brand. Its prototype, `ROOM-06-PROTOTYPE.html` v2, compared every option on components copied from `web/`, in dark and light. It is captured on branch `proto/new-flow-plugin-room-06`. The result is `DESIGN.md` at the repo root, the contract for every screen.

## The decision

- **Surfaces.** In dark, an ink page (`#131518`) sits under charcoal cards (`#1c1f24`). The brand's charcoal is where content sits, and depth comes from tone, not shadows.
- **Themes.** Dark is the default. The light theme is complete (page `#f4f5f7`, white cards, charcoal text). The Board follows the device's appearance, and a System / Dark / Light switch in the Sidebar overrides it per device.
- **Lime marks the pending action too.** Lime marks:
  - the logo, the focus ring and primary buttons;
  - Bernardo's **pending action**: the option he chose on a Card, his staged items and his own thread messages.

  On light, lime is always a fill with a charcoal edge. A selected graph node stays neutral, so lime on the graph only ever means keyboard focus. This amends ADR 0024.
- **"Updated" is amber.** It asks Bernardo to look again. Links are text-coloured and underlined.
- **Done is teal everywhere.** That covers done graph nodes (a teal edge and tint), the ✓, an answered Card's dot, the ADR chip and the merged Banner. Done nodes no longer recede to grey.
- **States.** Amber for what needs Bernardo, coral for errors, teal for done, blue for working, violet for history. Each has a text token and a fill token, and each passes WCAG AA in both themes.
- **Room types keep their own hue** (ADR 0013), with new values: sand for domain, periwinkle for technical, pink for experience. Each is an outlined, tinted Chip with its Lucide icon. The old technical yellow-green clashed with lime, and the old domain cyan clashed with the done teal.
- **Type.** Geist and Geist Mono at a comfortable scale: 12 · 13 · 14 · 16 · 20 · 24, base 14, 15 on the phone, weights 400–600. Today's base is 13, half the text is 12 and the floor is 10.5.
- **Icons.** Lucide, stroke 1.75, replacing the Unicode glyphs.
- **Taken from the code and normalised:**
  - spacing 4–48;
  - radius 4 · 6 · 10 · 16 · full, down from thirteen values;
  - flat surfaces, with shadows only on overlays;
  - motion at 120 and 180 ms, ease-out, with reduced motion honoured;
  - 44 px phone targets;
  - Mermaid colours taken from the tokens.

## Considered options

- **Charcoal as the page**, with cards a step lighter. Rejected: it gives less depth, and the Mark's charcoal square disappears into the page.
- **Keeping today's near-black.** Rejected: it ignores the brand's charcoal.
- **Neutral for the pending action** (a white edge, a dashed outline, a grey bubble). This was the room's recommendation. Bernardo chose lime, so what he has chosen and not yet sent reads with the Send button that will deliver it.
- **Lime for the selected graph node.** Rejected: selected and focused would look the same.
- **Done receding to grey, with teal only on the mark.** This was the room's recommendation, because live work would stay loudest. Bernardo chose teal everywhere.
- **Neutral room-type chips with an icon only.** This was the room's recommendation, and it would have amended ADR 0013. Bernardo kept the hues. The cost is that sand sits near amber and periwinkle near blue; the word and the icon keep them apart.
- **Compact density** (13/12/11). Rejected: today's 12 px text is what makes the Board look cramped.
- **Phosphor icons, or keeping the glyphs.** Rejected. Lucide's 1.75 stroke matches Geist and covers git and room-type needs. Glyphs vary by font.

## Consequences

- `DESIGN.md` is the contract for every screen and every look prototype (decision 12). The tokens file that implements it is a Foundation build ticket, which replaces `web/src/styles/tokens.css`.
- Every use of `--primary` in `web/` splits three ways:
  - the brand (primary button, focus ring, logo);
  - the pending action (`.card-option-chosen`, `.card-staged`, `.thread-msg-user`, staged chips, `.room-dot-staged`);
  - neutral (the selected node, links, `.detail-doc`).

  `.chip-updated` becomes amber. `--done` and `--done-fill` become teal.
- `markdown/diagram.ts` stops hard-coding colours.
- The Board ships Geist, Geist Mono and Lucide with itself. It loads nothing from the network.
- The light theme needs `color-scheme` to follow the theme, and the theme switch needs a per-device stored choice.
