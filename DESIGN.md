# DESIGN.md: Agent Flow's design system

Every screen of the Board takes its look from this file: its tokens, its icon set, its component rules. It holds no code; the tokens file that implements it is a Foundation build ticket. Decided in room 06 (ADR 0025) on the brand of ADR 0024. The comparison prototype is `.scratch/new-flow-plugin/ROOM-06-PROTOTYPE.html` v2, captured on branch `proto/new-flow-plugin-room-06`.

## Brand

- **Name.** "Agent Flow" in prose, page titles and the UI's text; `agent-flow` in code, commands and the wordmark.
- **Logo.** A prompt, `>agent-flow▌`: lime chevron and block cursor, the name in Geist Mono Medium, outlined SVG in `docs/design/`. The **Mark** (`>▌` on a rounded charcoal square) is also the favicon.
- **The cursor.** In the app bar it is still while nothing waits on Bernardo and blinks while something does (the Needs-you signal). With reduced motion it never blinks.
- **Palette personality.** Charcoal (#1c1f24) and lime (#b6f01c), dark first, a light theme too.
- **Type.** Geist for the UI, Geist Mono for ids, branches, commands and the wordmark.
- **Voice.** Plain and direct: the fact first, the action second. Short sentences, no jokes, no exclamation marks. English.

## Themes

- **Dark** is the default and the reference. **Light** is a full theme, not an afterthought: every token below has both values.
- The Board **follows the device's appearance**. A **System / Dark / Light** switch at the foot of the Sidebar overrides it; each device remembers its own choice. With no device preference, dark.

## Colour

### Surfaces and text

| Role | Dark | Light | Use |
|---|---|---|---|
| page | `#131518` (ink) | `#f4f5f7` | the canvas behind everything |
| rail | `#16191d` | `#eceef1` | Sidebar, app bar, bottom dock |
| card | `#1c1f24` (charcoal) | `#ffffff` | Cards, graph nodes, panels, the Status band |
| pop | `#252930` | `#ffffff` + shadow | menus, popovers, the image viewer |
| hover | white 5 % | charcoal 5 % | a hovered row or control |
| current | white 9 % | charcoal 8 % | the current Sidebar item |
| chip | white 7 % | charcoal 7 % | a neutral Chip's fill, inline code |
| raised | white 3 % | charcoal 3 % | a lane stripe, the recommendation block, an agent's thread message |
| line | white 8 % | charcoal 10 % | dividers, card edges |
| line-strong | white 14 % | charcoal 18 % | control borders, node outlines |
| fg | `#eceef1` | `#1c1f24` | body text |
| fg-soft | `#d3d7dc` | `#2f343b` | secondary body text |
| muted | `#9ba3ad` | `#59606a` | meta, labels |
| faint | `#8d95a0` | `#626973` | section labels, the dimmest readable text |
| edge | `#3a4049` | `#c9cdd3` | graph edges |
| outline | `#59606a` | `#9aa1ab` | dashed "next" outlines |

Charcoal is where content sits; the ink page is darker, so depth comes from tone, not shadows, and the Mark's charcoal square stays visible on the page.

### Lime: the brand and the pending action

- **Lime `#b6f01c`, text on it charcoal `#1c1f24`.** Never replaced by an olive or darker stand-in, in either theme.
- Lime marks only: **the logo**, **the focus ring**, **primary buttons** (Send), and **Bernardo's pending action**: the option he chose on a Card, his staged items (dock chips and the staged line), and his own thread messages. Lime is only what he has not sent: once sent, his option is working blue while the room has it and done teal once taken in, never lime (ADR 0046).
- **Never a state colour.** Never text on a light background.
- **Dark:** the pending action is a lime edge over a lime tint of the card (chosen option 10 %, staged 5 %, his messages 13 %). **Light:** lime is always a fill with a charcoal edge (chosen option 38 % lime on white, staged 16 %, his messages 34 %).
- **Selection is not a pending action.** A selected graph node has a neutral edge (fg) with a faint ring; lime on the graph only ever means the keyboard focus is there.

### States

Each state has a **text** token (passes 4.5:1 on card, on page and on its own tint) and a **fill** token (dots, counts, borders, tints).

| State | Dark text · fill | Light text · fill | Where |
|---|---|---|---|
| needs you (amber) | `#f5b83d` · `#f5b83d` | `#8a5700` · `#f0a91e` | a room waiting on Bernardo (none of his Sends to it outstanding), hard stops, the Requires-attention count, "updated", Drill late |
| error (coral) | `#f47c66` · `#f47c66` | `#b3361e` · `#d9503a` | broken, Main down, failing lanes, destructive buttons |
| done (teal) | `#5cc2b3` · `#5cc2b3` | `#08706a` · `#2f9e90` | done graph nodes (teal edge and tint), the ✓, an answered Card's dot, the ADR chip, the merged Banner |
| working (blue) | `#7eaaf5` | `#2b5fc4` | working nodes and lanes, the pulsing dot, live edges; a room with a Send of Bernardo's outstanding (a still dot, `Send queued` or `with the room`) and a Sent Card's option |
| history (violet) | `#b9a0f2` | `#6b4bc2` | the Scrubber's history Banner, profile chips, notes |
| live (green) | `#4ade80` · `#4ade80` | `#137333` · `#15803d` | a live or behind Environment's dot (ADR 0050); a hue of its own, apart from the done teal and the brand lime. Light text 5.1:1 on the rail, light fill 4.3:1 |

- Tints are the fill mixed into the card: 9–15 % for chips and node backgrounds, ~10 % into the page for Banners, 7 % for a Sent Card's option (ADR 0046).
- **A room with a Send outstanding never needs you.** From the moment Bernardo's Send to a room is logged until the room handles it, that room is working blue in every view, its words `Send queued` or `with the room`, never "needs you" (ADR 0046).
- A state always shows its **word** too (State word): colour is never the only signal, save the Sidebar's exceptions listed once under the Accessibility floor.
- **Ready to start** is a solid neutral (fg) dot and a faint outline; **next** is a dashed outline.

### Ticket types

A Ticket type has its own hue, never a state colour (ADR 0013, 0049), and its Lucide icon. It shows as an outlined Chip with a tint, its icon and its word, or, on a graph node, as the Type badge (Components):

| Type | Dark | Light | Icon |
|---|---|---|---|
| research (jade) | `#8ed4a2` | `#246b3d` | `telescope` |
| build (steel) | `#a9b8c9` | `#4b5b70` | `hammer` |
| domain (sand) | `#e2c08c` | `#7a5718` | `book-open` |
| technical (periwinkle) | `#aab3ff` | `#4450b8` | `code-xml` |
| experience (pink) | `#eaa6da` | `#9a3a84` | `palette` |

- Each hue's text passes AA in both themes on its own 11 % tint, its 14 % badge tint, the card and the done tint.
- The room's kind is not part of the type: grilling (`circle-question-mark`) and prototype (`app-window`) show only as a neutral kind chip in the node's detail.

### Project colours

A Project mark's colour is T3's, by name (ADR 0044): T3's 18 `ProjectIconColor` values, each a `--project-<colour>` token with T3's own value, Tailwind v4's 400 on dark and 600 on light (oklch, as Tailwind writes them). A Project mark is a logo: these colours are exempt from the 3:1 limit (Contrast limits).

| Colour | Dark (400) | Light (600) |
|---|---|---|
| gray | `oklch(70.7% 0.022 261.325)` | `oklch(44.6% 0.03 256.802)` |
| red | `oklch(70.4% 0.191 22.216)` | `oklch(57.7% 0.245 27.325)` |
| orange | `oklch(75% 0.183 55.934)` | `oklch(64.6% 0.222 41.116)` |
| amber | `oklch(82.8% 0.189 84.429)` | `oklch(66.6% 0.179 58.318)` |
| yellow | `oklch(85.2% 0.199 91.936)` | `oklch(68.1% 0.162 75.834)` |
| lime | `oklch(84.1% 0.238 128.85)` | `oklch(64.8% 0.2 131.684)` |
| green | `oklch(79.2% 0.209 151.711)` | `oklch(62.7% 0.194 149.214)` |
| emerald | `oklch(76.5% 0.177 163.223)` | `oklch(59.6% 0.145 163.225)` |
| teal | `oklch(77.7% 0.152 181.912)` | `oklch(60% 0.118 184.704)` |
| cyan | `oklch(78.9% 0.154 211.53)` | `oklch(60.9% 0.126 221.723)` |
| sky | `oklch(74.6% 0.16 232.661)` | `oklch(58.8% 0.158 241.966)` |
| blue | `oklch(70.7% 0.165 254.624)` | `oklch(54.6% 0.245 262.881)` |
| indigo | `oklch(67.3% 0.182 276.935)` | `oklch(51.1% 0.262 276.966)` |
| violet | `oklch(70.2% 0.183 293.541)` | `oklch(54.1% 0.281 293.009)` |
| purple | `oklch(71.4% 0.203 305.504)` | `oklch(55.8% 0.288 302.321)` |
| fuchsia | `oklch(74% 0.238 322.16)` | `oklch(59.1% 0.293 322.896)` |
| pink | `oklch(71.8% 0.202 349.761)` | `oklch(59.2% 0.249 0.584)` |
| rose | `oklch(71.2% 0.194 13.428)` | `oklch(58.6% 0.253 17.585)` |

The "lime", "green", "teal" and "amber" here are T3's names for a Project's colour, never the brand lime or a state.

## Type

- **Geist** (UI) and **Geist Mono** (ids, SHAs, branches, commands, an option's letter, the wordmark). Shipped with the Board, not loaded from the network.
- **Scale (comfortable):**

| Token | Size / weight | Use |
|---|---|---|
| display | 24 / 600, −1.5 % tracking | the phone's hero, a page's one big line |
| title | 20 / 600, −1 % | page titles |
| heading | 16 / 600 | a Card's question, section heads |
| body | 14 / 400 | the base: Card bodies, table rows, Documents |
| small | 13 / 400 | meta lines, buttons, thread messages |
| label | 12 / 500, uppercase, +6 % tracking | section labels ("Requires attention") |
| chip | 12 / 500 | Chips, node meta; 12 px is the floor |
| mono | 13 / 400 | ids and commands inline |

- **Weights:** 400, 500, 600 only.
- **Phone:** base 15, every control at least 44 × 44 px.
- Line height 1.45 for UI, 1.55 for long prose (Documents, Card bodies longer than a paragraph).

## Spacing, radius, elevation

- **Spacing:** 4 · 8 · 12 · 16 · 24 · 32 · 48. A 2 px gap only for hairlines inside a control.
- **Radius:** 4 Chips and legend swatches · 6 buttons and inputs · 10 Cards, nodes and panels · 16 the phone's hero and sheets · full for dots and counts · 25 % a Project mark. The Mark keeps its own rounded square.
- **Elevation:** surfaces are flat, separated by tone and a 1 px line. Only overlays (menus, popovers, the image viewer, the phone menu) cast a shadow: dark `0 8 32 black 50 %`, light `0 8 24 charcoal 14 %`.

## Motion

- **Durations:** 120 ms hover and press · 180 ms menus, panels, the phone menu · 240 ms large panels. Easing ease-out (`0.2, 0.8, 0.2, 1`).
- **Loops:** the working dot and a loading Project mark pulse every 1.6 s; the logo's cursor blinks every 1.1 s (stepped) while anything needs Bernardo; nothing else loops.
- **Loading:** a loading Project mark holds its space as an empty square for 200 ms (`--skeleton-delay`), so a fast load never flashes; only then does its skeleton show, every skeleton on the page pulsing on one clock. The image, Lucide icon or monogram then cross-fades in over 120 ms (ADR 0047).
- **Send:** on Send, the chosen option turns from lime to blue in 180 ms (`--duration-menu`; ADR 0046).
- **Reduced motion:** no loops, no slides; state changes are instant. A loading mark's skeleton is a still square and its handover instant; the 200 ms delay still applies.

## Focus

Every clickable element shows a **focus ring** on keyboard focus: a 2 px lime ring separated from the element by a 2 px gap of the card colour. On light, the ring gets an outer charcoal edge so it passes 3:1 against white.

## Icons

- **Lucide**, 1.75 stroke, round caps and joins. 16 px in controls and rows, 12 px in Chips, 18–20 px for standalone actions.
- Icons sit beside a word; an icon alone needs an accessible name.
- They replace today's Unicode glyphs (⚠ ✓ × → ↗ ▸ ▾): `triangle-alert`, `check`, `x`, `arrow-right`, `arrow-up-right`, `chevron-right`, `chevron-down`; plus `git-branch`, `git-pull-request`, `file-text`, `send`, `clock`, `archive` (the Settled shelf), `sun`, `moon`, `monitor`, the Ticket types' icons (`telescope`, `hammer`, `book-open`, `code-xml`, `palette`) and the room kinds' (`circle-question-mark`, `app-window`); `folder` (no Project) and `folder-code` (a Lucide name T3 does not know); the Machine kinds' `server`, `cloud`, `monitor` (Desktop) and `laptop`; `circle-check`; `thumbs-up` (recommended).
- A view draws an icon through `Icon`. Two paths lie outside it (DS-9): a Project mark's Lucide icon, resolved by name in `ProjectMark` alone (ADR 0045), and T3 Code's three machine drawings in `EnvironmentIcon` (ADR 0050).

## Components

- **Buttons.** Primary: lime fill, charcoal text, 600 (on light, a charcoal edge). Default: card fill, strong line. Ghost: no edge, muted text. Warn: amber edge and text. Danger: coral edge, text and a faint coral tint. Heights 30 (default), 24 (small), 44 on the phone. One primary button per view: Send.
- **Chip** (a fact, never a control): 20 px, radius 4, 12/500. Neutral (chip fill, muted text), SHA (mono), state Chips (state text on its tint), Ticket type (outlined, tinted, with icon and word; on a graph node, the Type badge below, with no word), the room's kind (neutral, icon and word), "recommended" (neutral, `thumbs-up` and word), "updated" (amber outline), "ADR-worthy" (neutral outline), "broken" (coral outline and icon).
- **Type badge** (ADR 0049): a Ticket type with no word, on the graph node before its id. A 20 px square, radius 4: the type's icon (12 px) in its hue on its 14 % badge tint with its 50 % edge. Its word is its accessible name and tooltip.
- **Count:** amber pill, charcoal text, 600; zero is neutral. 20 px; in a Sidebar row 16 px (`--count-h-row`) with 12 px text.
- **Dot:** 8 px; needs-you dots carry a soft amber halo; working pulses; a room with a Send outstanding is a still working-blue dot, pulsing only once the room marks itself working (ADR 0050); a folded Environment's dot is one per state (Sidebar), its amber for the clock without the halo.
- **Project mark** (ADR 0044, 0045): T3's mark for an effort's Project, beside its name. A square of 16 px in rows, the breadcrumb and home's eyebrow, 22 px in the folded strip, radius 25 %: T3's image (contained), its Lucide icon or emoji, or its monogram (its letters in its colour on a 14 % tint of it); no Project is a neutral `folder` on the chip fill. Loading, it is the chip fill pulsing (Motion).
- **Graph node:** card fill, radius 10, state by its edge plus its State word: working blue edge, waiting amber edge and tint with "needs you", ready-to-start faint edge, next dashed, done teal edge and tint with ✓, broken coral edge. A node whose room has a Send outstanding is working: the blue edge with `Send queued` or `with the room`, never "needs you". A 3 px stripe in its Ticket type's hue runs down its left edge, and its Type badge sits before its id. Id in mono.
- **Card (room):** card surface, its id in mono, the type and fact Chips, the question as heading, lettered options (letter in mono). The recommended option has a 3 px fg left edge, the neutral "recommended" Chip and the why inside it; the separate recommendation block (a raised strip with a neutral left rule) shows only for a recommendation naming no option. Bernardo's chosen option, staged line and own messages take the pending-action lime; lime never marks an answered option (ADR 0046):
  - **sent:** his option on a 7 % working-blue tint with a blue edge, `send` and "your answer · sent"; the other options and the recommendation dimmed (a sent recommended option shows both marks); a blue `sent` Chip; the Card locked; the Send's Card dots blue and underlined together until the room handles it.
  - **taken in:** his option on a 7 % done-teal tint with a teal edge and "✓ your answer"; the teal `✓ answered` Chip.
  - **asked back:** amber `open` again, his option with a quiet trace and no colour.
- **Sidebar** (ADR 0042, 0044, 0050):
  - **An effort row** is one line: its 16 px Project mark, its title across the row (truncating at its end) and, while anything waits on Bernardo, the row Count at the right. No second line, no Environment.
  - **The State badge** sits on the mark's bottom-right corner, cut out of it by a 1.5 px ring in the row's colour: working a 6 px blue dot (pulsing; still under reduced motion), merged a 9 px teal check, broken a 6 px coral dot, its Environment offline a 6 px hollow ring (over any other); waiting and every other state none. The folded strip's 22 px marks take the same badges.
  - **A folded Environment** is one line: chevron, its Machine kind's icon, its name and a dot for its state: live and behind the live green; connecting a dashed outline; offline a hollow ring; needs a Release, pair again and not an Allowed device coral; this device's clock off amber. No version.
  - **An open Environment** adds its version, "Agent Flow on <name>" and that its icon comes from T3 Code; a device's name keeps its whole word beside its icon, truncating with an ellipsis only when it cannot fit.
- **Banner:** a full-width strip under the top bar, the state's icon in its colour over a ~10 % tint of the page: Main down coral, Drill late amber, history violet, merged teal.
- **Status band, tables:** cells on card, separated by 1 px lines; rows at least 36 px (44 on the phone).
- **Links:** text-coloured, underlined (underline at 45 % until hover). Never lime.
- **Mermaid diagrams** take their colours from these tokens: nodes on card, lines in muted, text in fg; no lime.

## Imagery

- Images on Cards (screenshots, concept images) sit in a frame with radius 10 and a 1 px line, at their natural ratio; the full-size viewer shows them on black.
- No stock illustration and no decorative imagery. Exact things (the logo, icons, anything live) are drawn by hand in SVG, with two exceptions, neither drawn by hand:
  - a Project image is T3's own raster or SVG, drawn as T3 serves it;
  - T3 Code's three machine drawings (the Linux penguin, the Mac mini and the Mac Studio) are copied from T3's MIT-licensed source (ADR 0050).

## Accessibility floor

- **WCAG 2.2 AA:** text 4.5:1 (large text 3:1) and UI components 3:1, in both themes, on every surface and tint it sits on.
- Colour is never the only signal: states carry their word, Ticket types their word and icon. On the graph node alone a Ticket type is its Type badge, icon and colour with no word: the word is its accessible name and tooltip, and the node's detail says it in full (ADR 0049). The Sidebar alone shows a state without a visible word, each time with an accessible name (CHIP-17):
  - a live room row's state dot, in every state of it, its state's words as its name: amber with its halo, `needs you`; blue, `Send queued` or `with the room`;
  - an effort row's amber Count, open or folded, named `N waiting on you`;
  - a folded Environment's dot, its state's words as its name and tooltip (`live: it answers this device`; ADR 0050);
  - an effort's State badge, its state in the row's accessible name and tooltip (`Work / Basalticware / Bakery · on the box · working`; ADR 0050).
- Every clickable element is reachable with Tab, activated with Enter or Space, and shows the focus ring.
- Targets at least 24 px on the Mac, 44 px on the phone.
- `prefers-reduced-motion` turns off every loop and slide.

## Tokens the views also need

`web/src/styles/tokens.css` implements every table above. It also holds these tokens, which the tables do not list. Each comes from a decision or a prototype, never from taste.

| Token | Value (light · dark where they differ) | Source |
|---|---|---|
| `--provider-claude` | `#d97757` in both themes | ADR 0028 (Claude's own orange, after Claupit's `ProviderMark`) |
| `--provider-openai` | fg | ADR 0028 (OpenAI's mark in the text colour) |
| `--hold-fill` | charcoal 18 % over the primary button | room 12's prototype (Hold to allow) |
| `--hold-duration` | 1 s | ADR 0028 |
| `--banner-neutral-bg` | fg 5 % into the page | ADR 0028 (the missing-capability Banner is neutral, never amber) |
| `--needs-halo` | needs fill 18 % (3 px, `--dot-halo`) | room 12's prototype (the needs-you dot's soft halo) |
| `--needs-tint` · `--done-tint` · `--working-tint` · `--history-tint` | the fill 15 · 13 · 14 · 13 % into the card | room 12's prototype (state Chips); mixed into the card as "States" says, so the tint is opaque on any surface |
| `--error-tint` | coral fill 8 % into the card | room 12's prototype (the Danger button; the broken Chip is outlined) |
| `--node-needs-bg` · `--node-done-bg` | the fill 9 · 12 % into the card | room 12's prototype (graph nodes) |
| `--banner-done-bg` | teal fill 9 % into the page (the other Banners 10 %) | room 12's prototype |
| `--type-<type>-tint` · `--type-<type>-edge` | the hue 11 % into the card · the hue at 50 % | room 12's prototype (room-type Chips); research and build by ADR 0049 |
| `--type-<type>-badge` | the hue 14 % into the card | ADR 0049 (the Type badge's fill; its edge is `--type-<type>-edge`) |
| `--option-sent-bg` · `--option-taken-in-bg` | working fill · done fill 7 % into the card | ADR 0046 (a Sent Card's option, sent and taken in) |
| `--recommended-edge` | fg | ADR 0046 (the recommended option's left edge) |
| `--accent-edge` | 3 px | ADR 0049, 0046 (the graph node's type stripe; the recommended option's edge) |
| `--project-mark-tint-amount` | 14 % | ADR 0045 (the monogram's square: its colour into the card) |
| `--project-mark` · `--project-mark-strip` · `--radius-project-mark` | 16 · 22 px · 25 % | ADR 0044 (a Project mark in rows, the breadcrumb and the eyebrow; in the folded strip; its radius) |
| `--skeleton-delay` | 200 ms | ADR 0047 (a loading mark's empty square before its skeleton) |
| `--pending-mine-edge` | charcoal · lime 35 % | room 12's prototype (Bernardo's own thread messages) |
| `--selected-ring` | fg 25 % | room 12's prototype (the selected node's faint ring) |
| `--link-underline-offset` | 3 px | room 12's prototype |
| `--focus-edge-width` | 1.5 px (light only; transparent on dark) | room 12's prototype |
| `--logo-edge` | charcoal on light · transparent on dark | `web/public/icons/agent-flow-wordmark-on-light.svg` (the charcoal edge under the lime chevron and cursor) |
| `--visually-hidden-size` · `--visually-hidden-clip` | 1 px · `inset(50%)` | the ticket's hoist list (the box of text only screen readers get) |
| `--scrim` | black 55 % | room 12's prototype (behind the image viewer and the phone menu) |
| `--paper` · `--void` | white · black in both themes | the ticket's hoist list (a Prototype's own page and its full-screen surround) |
| `--count-h` | 20 px | room 12's prototype |
| `--count-h-row` | 16 px, 12 px text | ADR 0050 (the Count in a Sidebar row; the 12 px floor holds) |
| `--badge-dot` · `--badge-check` · `--badge-ring` | 6 · 9 · 1.5 px | ADR 0050 (the State badge's dot and hollow ring, its merged check, the ring that cuts it out of the mark) |
| `--appbar-h` · `--sidebar-w` · `--sidebar-folded-w` | 44 · 232 · 60 px | room 12's prototype |
| `--node-w` · `--node-h` · `--lane-label-w` | 196 · 72 · 150 px | room 12's prototype |
| `--detail-w` | 300 px | room 12's prototype (the graph's node detail beside the view, on the Mac) |
| `--media-max-h` · `--media-max-h-lg` · `--gallery-tile-min` | 320 · 480 · 160 px | the ticket's hoist list (images in Documents, ADR 0012) |
| `--doc-w` · `--measure` | 760 px · 66 ch | matt-board board-layout v8 `.doc` (a Document's reading column and its prose line length) |
| `--text-small` on the phone | 14 px (with the base at 15) | room 12's prototype |

### Contrast limits

Every text-on-fill pair above passes WCAG AA in both themes. These sit below 3:1 by design:

- **Graph edges** (`--edge`) and the **"next" outline** (`--outline`) are connectors. Every node state carries its word.
- The **Claude mark** (`--provider-claude`) is a logo.
- A **Project mark** (`--project-<colour>`, a monogram's letters on its tint, T3's image) is a logo, drawn in T3's colours: many of the 18 sit below 3:1 on light. It always sits beside the Project's name, or carries it as its accessible name.
- The **needs-you dot** on light (`#f0a91e` on white) carries its word, or in the Sidebar its accessible name (CHIP-17), and its halo.

Views never put `faint` text or state text on the current or hover overlay over the rail, or on the current overlay over a pop.
