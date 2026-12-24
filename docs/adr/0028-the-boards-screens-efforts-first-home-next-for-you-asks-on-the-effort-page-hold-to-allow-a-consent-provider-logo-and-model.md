---
status: accepted
ticket: decision:12 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 4)
date: 2026-12-11
amends: 0007 (home, the Requires-attention table, the phone home, the room header); carries out 0026's ticket-12 parts (main's Cards, the Secret Card, the extra step before a consent)
---

# The Board's screens: efforts-first home, Next for you, main's asks on the effort page, hold to allow a consent, provider logo and model on every agent

ADR 0026 moved main's asks to the Board, added the Secret Card and Sub-sessions, and left ticket 12 to draw them. ADR 0027 then put every main and Sub-session in a T3 thread. This ADR settles what the reworked Board shows and how Bernardo moves through it, on DESIGN.md (ADR 0025). The prototype is `.scratch/new-flow-plugin/ROOM-12-PROTOTYPE.html` v5 (section R holds every answer together), captured on branch `proto/new-flow-plugin-room-12`. Its data is fake and its layout code is not to be reused.

## What stays from ADR 0007

The Sidebar, the effort page (Banners, Status band with Requires attention, ETA and NEXT, the swimlane graph, the Scrubber), a room's one Card at a time with the Prototype beside it and the bottom dock, the phone's drawer, flat effort list and one-Card room, links, keyboard and the 403 page. All of it takes its look from DESIGN.md.

## The decision

- **Home is the efforts first.** Each effort's card holds its Effort preview, phase, ETA and NEXT, and its own items that need Bernardo (rooms, main's asks, the PR), each with how long it has waited. Cards are ordered by the item that has waited longest, then the other efforts that need him, then working, then finished. The cross-effort Requires-attention table is retired.
- **Next for you.** The Sidebar's Requires-attention entry becomes "Next for you" with the count: it jumps to the item that has waited longest, from any page (the room strip's jump, everywhere).
- **Phone home** is the efforts only, as on the Mac. Next for you is in the drawer, and the header's count jumps to it.
- **Main's asks sit at the top of their effort's page**, above the Status band, under the label "Main asks you" with the count. The oldest open ask is expanded, the rest fold to a line, answered asks fold under them. A push and a home item open the ask there. The graph below shows what an ask stops.
- **Each ask has its own Send** ("Send answer", lime once an answer is chosen). It reaches main at once, as Bernardo's own message (ADR 0026); nothing is staged across asks.
- **A Consent ask is allowed by holding.** Main marks an ask consent when the yes lets it do something hard to undo. The answer that allows it is sent by holding its button for 1 s ("Hold to allow"); letting go early cancels. Every other answer, on that Card and on every other, sends on a tap.
- **Every Card takes Bernardo's own words.** On main's asks and rooms' Cards alike, the last lettered option is itself the text box ("✎ Your own answer…"): he types in place, it grows with the text, and in use it takes the pending-action lime like any chosen option. The Secret Card is already one field and has none.
- **The Secret Card.** A masked field with show, a note that the value is kept in a file only Bernardo can read, never in the Send log and never shown again, and its own "Send secret". It sends alone and at once and is never staged, so the value never sits in the Board's display state. Once sent, the Card names only where the value is kept, with Replace.
- **Every agent shows its provider's logo and its model** on its graph node and in the Orch's Group header: Claude's mark and OpenAI's knot, then the model ("Opus 5.5", "gpt-6.2-sol"). A speech-bubble icon marks an agent with a conversation (a Sub-session). The node detail adds the agent kind, the harness ("Claude in T3", "Codex in T3"), who launched it, its branch, and "Open in T3", read only for a lane or an Orch.
- **A missing optional capability** is a neutral Banner on the effort page, never amber, naming each capability and what is lost without it ("steering a running Sub-session: a message to a room waits for its next turn"). It folds to one line, per device. The list and its words come from the Harness file (ADR 0027). Harness unverified stays its own Banner. Order: Main down, Drill late, Harness unverified, missing capabilities, merged.
- **A room** keeps one Card at a time. Its header shows the room's status, its logo and model, and "Open in T3" (its thread, where Bernardo can answer too). An answer typed there shows on the Card as "via conversation".

## Considered options

- **Home as ADR 0007's Requires-attention table, then the effort cards.** Recommended by the room, rejected by Bernardo for efforts first.
- **Home as a queue of Cards answered in place.** Rejected: it mixes independent asks with a room's Round.
- **Main's own page, like a room, or asks inline in a home row.** Rejected for the effort page, where the ask's context (the ticket it stops) is in view.
- **Asks staged and sent together, like a room.** Rejected: a forgotten staged answer leaves main stopped.
- **No extra step before a consent, or a sheet restating the command.** Rejected by Bernardo for hold to allow.
- **Harness and model only where they differ from main's, or only in the node detail.** Rejected for logo and model on every agent.
- **A short harness word after the model.** Dropped: since ADR 0027 the harness follows the provider, so the logo already says it.
- **A free-text box always open under the options, or a dashed "+" that opens one.** Rejected for the option that is the box.
- **"Next for you" as the phone's first card.** Rejected by Bernardo: the phone home is the efforts.
- **A Chip on main's node, or a fourth Status band cell, for a missing capability.** Rejected for the Banner, which says in words what is lost.
- **The whole Round in one scroll in a room.** Rejected: one Card at a time stays.

## Consequences

- ADR 0007 is amended: its home table and its phone "next item as a large card" are retired; the Sidebar's Requires-attention entry is Next for you; the room header gains the model and "Open in T3"; a fifth Banner joins the order.
- The Status Record and the Card schema need: an ask's kind (FYI, hard stop, consent, secret, PR) and the ticket it stops; an agent's provider, model and harness; an answer's "via conversation". The spec owns their shapes; ticket 09 owns how an ask answer reaches main and where a secret is kept (the path drawn is illustrative).
- The hold works with Enter or Space held for 1 s too; with reduced motion its fill shows without animating.
- Provider marks follow Claupit's `ProviderMark`: Claude's in its own orange, OpenAI's in the text colour; another provider adds its own mark.
- How the Sub-session cap (8, ADR 0027) shows on the Board is the spec's.
- CONTEXT.md: Next for you and Consent ask are new; Ask and Requires attention are adjusted.

## Amendment, 2026-12-23: "Open in T3" prefers the T3 Code desktop app

Bernardo asked that opening T3 Code know whether the desktop app is installed and prefer it. A web page cannot ask its browser which apps are there, but the daemon on that same machine can see. Where the text above says "Open in T3" (a room's header, a node's detail, a Banner), read:

- **`hello` says whether the asking device has the app.** It is true only when the device asking is the daemon's own machine and an app there declares the scheme `t3code`. The field is optional (API-7), and a look that fails or takes over 1 s means no. The page keeps the last answer, so it still knows while that Environment is offline.
- **With the app, a plain click opens the thread in it** (`t3code://threads/<environment>/<thread>`), and no tab is left behind. The link's address stays T3's web page, so a click with a modifier, a middle click and Copy link still give the web. The title says where a click goes; the label is unchanged.
- **Everywhere else nothing changes:** phones, other computers and older Environments open T3's web page in a new tab.

Rejected: trying the scheme and falling back when nothing opens (a browser does not say whether an app took the link, and iOS shows an error), and a setting per device (Bernardo asked for it to know by itself).
