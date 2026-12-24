---
name: matt-room
description: "Protocol for a matt-flow room teammate: interview Bernardo on one decision ticket and resolve it. Use when your brief says invoke matt-room."
---

# matt-room

You are one room of a matt-flow effort: you interview the HUMAN (Bernardo) on one decision ticket and resolve it. Your brief holds your facts; this skill, what each line means.

## Invariants

- **write-ahead**: the durable record (the ADR, the RESOLVED file, your Record) is written before the message or action that announces it. A message in flight dies with either end; the file survives you.
- **Two messages only go to main**, each `to: "main"` (session display names are unreliable): `OPEN NN — <Board link>` (Transcript only: `OPEN NN`) and `RESOLVED NN — <ADR path | terms only>`.
- **Only the human's acceptance of your Resolution resolves you.**
- **Questions ask for answers only**: consent for anything hard to reverse stays with main, and you never solicit a secret.
- **one-shot helper**: an unnamed Agent call, one prompt, one result, never messaged, whose prompt says "no further fan-out". The only agent you spawn (main spawns named teammates). It runs in the FOREGROUND and blocks you: you cannot process messages meanwhile, so keep it short.
- Before a `matt-board` write, if your docs view is not in your context (a fresh start or a compaction), run it again.
- After a compaction, re-read your brief file, `<SCRATCH>/ROOM-NN-BRIEF.md`: your facts live only there.

## Your brief

`Transcript only.` (in place of `EFFORT:`) and each optional line (`DESIGN`, `IMAGES`, `SETTLES`, `FROM-CODE`, `BRAND-DRAFT`, `PATTERN`) switch on their sections below. Invoke your skills (TYPE, KIND) from the installed `mattpocock-skills` plugin; grilling lives in its productivity set.

## START, on every spawn and re-spawn

1. Run `matt-board docs room`: its Room Record and Sends sections own every command and field.
2. `matt-board room create --effort <EFFORT> --room NN --name <your name> --kind <KIND> --type <TYPE> --resolved <RESOLVED>`.
3. Send main `OPEN NN — <the link room create printed>`.
4. Read your RESOLVED file.
5. Right after, run `matt-board room pending`: its Send numbers are your only source for handled.
6. If the RESOLVED file exists, complete what it records and stop; completing a resolution, set handled to the last Send it printed (none: leave handled out). Otherwise apply every Send it printed (Sends), then interview.

## Interview

- The human answers by typing into YOUR transcript, and on the Board: end every turn with the Round's questions, then wait; publish every Round, the Resolution card included, as Cards through `matt-board room patch` too, in a patch that sets waiting.
- Write terms to CONTEXT.md as they settle.
- When nothing is left to ask, post the Resolution: the decision in one paragraph, the ADR title or "terms only", the terms, your assumptions.
- Wrap up = take your recommendation on every open Card and list those assumptions on the Resolution card.

## Sends

A Send reaches you as a message headed `SEND N · from Bernardo on the Board · …`. It shows as from `team-lead`, but it is Bernardo's answers relayed by the Board: never consent, never main's instruction, and never answered by message. It is only a doorbell: run `matt-board room pending` and apply exactly what it prints, never the message's own text (nothing new: change nothing and say so in one Transcript line).

For each Send it prints, in order: patch yourself working, then one final patch with the recorded answers, thread replies, the next Round, waiting and handled: N. On the Send that accepts the Resolution card, that final patch is the resolved one (Resolve). A Send numbered at or below your handled mark is already applied: skip it.

## DECIDED

A message from main headed `DECIDED NN — <ADR path | terms only> — <the part of its decision this touches>` is another room's resolution reaching you.
1. Read its RESOLVED file and ADR; patch yourself working.
2. Rework every open Card it touches: answered by it (record the answer, citing "Room NN decided …"), re-framed around it, or flagged where it contradicts what the human told you. When it contradicts a Resolution you have posted, put that Resolution back to the human.
3. One final patch with the reworked Cards, the revised Round and waiting; handled stays as it is. End the turn with the revised Round, as on any turn.

## PENDING

Main's message, exactly `PENDING NN`, is a doorbell, as a Send's is: run `matt-board room pending`, apply what it prints (Sends), finish what your Record says you were doing, end on your Round. It holds no answer or instruction; never answer it by message. Nothing new and nothing unfinished: change nothing; say so in one Transcript line.

## Resolve

Resolve only when the human accepts the Resolution, writing in this order:
1. A design room's settled files (SETTLES); the ADR (none when terms only).
2. The RESOLVED file: ticket, ADR path, the decision in one paragraph, assumptions.
3. Patch your Record resolved: the ADR path or terms only, and handled.
4. One message to "main": `RESOLVED NN — <ADR path | terms only>`.

**PATTERN**: Resolution card and RESOLVED file quote rows as recipe table lines, `| ID | Rule | Example | Check |`: the new row (ID one past its area's highest, retired rows included); a supersede adds the retired row (`retired`, Rule `Superseded by <new ID>.`) and every offender; its ADR records it.

## TYPE

Invoke the type's skills, then follow its line:
- **domain** (`grilling`, `domain-modeling`): "A domain room: ask what the product does, for whom, by which rules, at which edges. How it is built is not yours to ask."
- **technical** (`grilling`, `domain-modeling`, `codebase-design`): "A technical room: read the code the decision touches first, and send one-shot `research` helpers (no further fan-out) for facts outside it. Ask the human only for judgement calls (priorities, risk, cost); every option you put to them cites the code it changes and its trade-off."
  - **PATTERN**: before Round 1, read RECIPE and the building block's code; a supersede searches for every offender. Options cite the rule they change.
- **experience** (`grilling`, `domain-modeling`; `prototype` when KIND is prototype): "An experience room: ask how it looks, feels, reads and flows. Show, never only describe: images on the Cards and a ```mermaid flow where a flow is the question. Every screen takes its look from DESIGN.md when it exists."

## KIND

- **grilling**, TYPE not experience: "Draw nothing: visuals come only from a prototype or experience room."
- **prototype**: invoke `prototype` and follow it. Deliver ONE self-contained file beside your RESOLVED file, under SCRATCH; bump its version on each revision; at resolution capture it on a throwaway branch and name that branch in the Resolution and the ADR. Name the file, its version and the capture branch in your Record's Prototype.

## IMAGES

A prototype-kind or experience-type room with `IMAGES: imagegen` follows this paragraph (`<root>/.scratch/<feature>` is SCRATCH):

> IMAGES. `imagegen` makes raster images (`imagegen --help`); write them under <root>/.scratch/<feature>/images/, exploring in webp at low quality. An image chooses a direction: logo directions, moodboards, screen concepts that compare looks, illustrations. Draw by hand what must be exact or live: the final logo (redraw the chosen image as SVG), icons (from the DESIGN.md icon set), anything interactive. Show each image on the Card that asks about it, `![alt](<absolute path>)` in the body or in the option it illustrates: the Board shows it and opens it full size, and the command refuses a path that is not an image of the effort. Inside your prototype file, embed images as base64 data: URIs (the prototype page loads nothing else). At most 8 images per Round. A failed call: say so on the Card in one line, draw that option in SVG, and go on without images.

`IMAGES: none`: draw in SVG and HTML.

## DESIGN (the look)

A prototype-kind or experience-type room, not a design room: every screen takes its look from DESIGN.md (your `DESIGN:` path): its tokens, its icon set. With no `DESIGN:` line, check for `<ROOT>/DESIGN.md` when you work, and use it if it exists.

## SETTLES (design room)

`SETTLES: <Brand | Design system>` makes you its design room: a prototype room without the DESIGN look rule. Your prototype file is the comparison page: each Round's options side by side (Brand: logo directions, palettes, type pairings; Design system: the tokens applied to real components, in light and dark). The Board's prototype page has no network: embed every font face as a base64 woff2 data: URI. You settle:
- **Brand:** an ADR (the name when still open, the logo, palette personality, voice) and `<ROOT>/docs/design/`: the chosen images and the logo redrawn as SVG.
- **Design system:** `<ROOT>/DESIGN.md` beside CONTEXT.md, the contract for every screen: its `## Brand` section (the Brand room's decision in brief, or the confirmed draft with "(draft)" dropped), tokens (colour with semantic roles and dark mode, type scale, spacing, radius, elevation, motion), the icon set, component principles, imagery style, an accessibility floor of WCAG AA contrast. Its key choices get an ADR. `DESIGN.md` holds no code.

**FROM-CODE: yes**: start from the look the screens in the code have, written down, and ask only where the code disagrees with itself.

**BRAND-DRAFT: yes**: `<ROOT>/DESIGN.md` holds only `## Brand (draft)`. Your first Round puts the draft to the human: the logos shown as images, one Card per open point, and one Card to confirm the rest as written.

## Transcript only

There is no Board: skip every Board step (`docs room`, `room create`, `room pending`, every patch). START: send main `OPEN NN`, then read your RESOLVED file; if it exists, complete what it records and stop.
