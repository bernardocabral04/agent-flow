# Environments in the Sidebar: one line folded, and no letter wrap open

Status: accepted (2026-12-15, effort agent-flow-2026-12-15, decision ticket 06; Bernardo in main's conversation)

## Context

On release 0.1.0-27abb9a the Sidebar's Environments section reads badly at the Sidebar's width (`--sidebar-w`, DESIGN.md). A folded Environment takes three lines: its name, a "live" dot with the word, and the version chip. Open, a paired device's row gives its name almost no width, so "Mac" and "iPhone" wrap one letter per line beside the device's chips ("pushes off", "this device", "Revoke"). Bernardo, from a screenshot: "esta responsividade está péssima … podemos resolver tanto em aberto como fechado. Quando colapsado quero que seja apenas uma única linha sem a versão e o live a verde só círculo sem 'live'."

## Decision

- **Folded**, an Environment is **one line**: the chevron, the server icon, its name, and its status as a dot alone, with no word: green (the live tone, DESIGN.md) when live, the matching tone of each other state (offline, behind, needs a Release). The version is not shown folded. The state's word stays available to assistive tech (`aria-label`, CHIP-7) and as the dot's tooltip.
- **Open**, nothing wraps letter by letter. A device's name keeps its whole word on the first line beside its icon, truncating with an ellipsis only when it cannot fit (the full name as its tooltip). Its chips and its Revoke button go after the name when they fit, and wrap together onto the next line under the name when they do not. The version and the "Agent Flow on <name>" line show only open.
- The same rules hold in the phone drawer.

## Consequences

- A build ticket changes the Sidebar's Environments section and `web/src/views/environments/EnvironmentPanel.tsx` within DESIGN.md's tokens (DS-1, DS-2), with a Seam 2 assertion in both colour schemes (VW-5) that a folded Environment is one line, and that a device name never breaks inside a word at the Sidebar's width.
- DESIGN.md's Sidebar section gets the folded and open rules above.
