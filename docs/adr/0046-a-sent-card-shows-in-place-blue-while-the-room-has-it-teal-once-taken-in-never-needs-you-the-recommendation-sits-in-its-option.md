---
status: accepted
ticket: decision:07 (effort agent-flow-2026-12-15, Room 07); accepted by Bernardo on 2026-12-15 (Send 5)
date: 2026-12-15
amends: 0007 and 0028 (a room's Card after a Send, the recommendation's look), DESIGN.md (Lime on answered options, the "recommended" tag, a sent state), CHIP-12 (an outstanding Send never says needs you)
---

# A sent Card shows in place: blue while the room has it, teal once taken in, never needs you; the recommendation sits in its option

When Bernardo sent his answers, the room's view looked as if nothing had happened. The Card kept its amber `open`. A small `sent #3 · waiting for the room` chip was the only sign. The option he chose vanished, because the staged answer is cleared on Send and the Card has no answer until the room records it. "Needs you" stayed on the graph and the Sidebar until the room marked itself working, and through a whole queued Send. This ADR settles how a **Sent Card** shows. The prototype is `.scratch/project-identity/ROOM-07-PROTOTYPE.html` v4, captured on branch `proto/project-identity-room-07`. Its variant T is today's Board; the accepted look is variant A with Rec R2. Its data is fake, and its layout code is not to be reused.

## The decision

- **A Sent Card keeps its shape** (in place). From the moment the Send is logged until the room handles it:
  - Bernardo's option takes the working blue: a blue edge over a 7 % blue tint, the `send` icon and "your answer · sent".
  - The other options and the recommendation dim.
  - The amber `open` chip becomes a blue `sent` chip.
  - The foot reads `Send #3 · queued` (logged, not delivered) or `Send #3 · with the room since 14:02` (Delivered).
  - The Card is locked.
  - The Cards' dots are blue and underlined together as the Send.
- **Taken in.** Once the room records the answer:
  - the chip is `✓ answered` (teal);
  - his option has a teal edge over a 7 % teal tint and "✓ your answer", and the others stay dimmed;
  - the foot reads `Answered in Send #3 · taken in 14:03`, with Reopen.
  - Lime no longer marks an answered option: lime is only what he has not sent.
- **Asked back.** A Send can be handled without taking a sent answer in: the answer was a question, it contradicts another answer or another room's decision, or he asked to Explore. The Card is then amber `open` again, and:
  - his option keeps a quiet "you sent this in #3", with no colour;
  - the foot reads `Send #3 handled · the room asked back in the thread`;
  - the thread toggle reads `Thread (1 new)` in an amber outline.
- **Never needs you while a Send is outstanding.** No view says "needs you" of a room whose Send it has not handled.
  - The graph node and the room's page say `with the room` or `Send queued`, in blue.
  - The room header keeps its status chip (`Send #3 queued`, `working on Send #3`).
  - In the Sidebar (ADR 0044), the room row is a blue dot whose accessible name is the same words, and it is not counted in the effort's amber count.
- **The other states stay apart:**
  - open and reopened are amber;
  - staged is lime;
  - deferred is neutral, with dimmed options and a dashed dot;
  - a Card the room follows up in a new Round stays answered and says `continued in 3.1`, from the new Card's depends-on.
  - No new Card status is added: sent is read from the Send log.
- **The recommendation sits in its option.**
  - The recommended option gets a 3 px fg left edge and a neutral `👍 recommended` Chip (Lucide `thumbs-up`), and the why sits inside the option.
  - The separate recommendation block stays only when the recommendation names no option.
  - It is never lime and never a state colour.
- **Every device and both themes** look the same. Light uses the light working and done tokens. The phone shows the whole Card.

## Considered options

- **A folded receipt** (the options fold into "You sent B" with a Sent → Delivered → Taken in track). Rejected: it hides the question and the options he might re-read before a Reopen.
- **The Send as a strip above the Card**, listing all it carried. Rejected: it splits the eye between the strip and the Card. Only its underline under the dots was kept.
- **Teal at once, neutral, or a dimmed lime for sent.** Rejected. Teal would lie for a queued Send. Neutral is as quiet as before. Lime is the pending action only.
- **The word "with the room" or "in Send #3" on the chip.** Rejected for "sent". The foot says where the Send stands.
- **The sent state only in the room, or the room and its header.** Rejected for every view, under one rule.
- **A followed-up Card marked "replaced".** Rejected: its answer was taken in.
- **The recommendation as a chip only, or as a block above the options.** Rejected for the why inside the option.

## Consequences

- The room view reads each Card's outstanding Send from the Send log, which already lists the Cards each Send carried. The asked-back trace is the last handled Send that carried an answer to the Card when the Card is not answered. `Thread (1 new)` counts the room's thread entries since that Send.
- The daemon counts an outstanding Send when it words a room's state (CHIP-11, CHIP-12, home's waiting items, the Sidebar count). The new words (`sent`, `with the room`, `Send queued`, `your answer · sent`, `you sent this in #3`) live once in `words.rs` (CHIP-10). The sent chip is a component chip (CHIP-14).
- DESIGN.md changes in the build:
  - the Sent Card's look (the working blue tint on the sent option, the done teal tint on the taken-in one);
  - Lime is no longer on answered options;
  - "recommended" is no longer a muted tag but the Chip and edge above;
  - the Card component's recommendation block applies only to a recommendation that names no option.
- On Send, the option turns from lime to blue in 180 ms; with reduced motion the change is instant. The dots' underline goes when the room handles the Send.
- If the sent option is the recommended one, it shows both the `recommended` Chip and "your answer · sent".
- CONTEXT.md: **Sent Card** is new. Delivered keeps its narrow meaning (T3 accepted the Send).
