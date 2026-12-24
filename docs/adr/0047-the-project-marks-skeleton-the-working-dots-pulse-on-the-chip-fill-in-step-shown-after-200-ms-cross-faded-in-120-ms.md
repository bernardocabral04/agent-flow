---
status: accepted
ticket: decision:08 (effort agent-flow-2026-12-15, Room 08); accepted by Bernardo on 2026-12-15 (Send 2)
date: 2026-12-15
amends: 0045 (the skeleton shows only after 200 ms), DESIGN.md "Motion"
---

# The Project mark's skeleton: the working dot's pulse on the chip fill, in step, shown after 200 ms, cross-faded in 120 ms

ADR 0045 makes `ProjectMark` a skeleton loop in its own square while a Project's image bytes or the Lucide chunk load, still under reduced motion. It left the loop's look to Room 03, and Room 03 (ADR 0044) resolved without it. Bernardo asked to see the options moving before choosing. The prototype is `.scratch/project-identity/ROOM-08-PROTOTYPE.html` v1, captured on branch `proto/project-identity-room-08`. The accepted look is its section 0, at the recommended picks. Its data and its load are simulated, and its layout code is not to be reused.

## The decision

- **Form.** The skeleton is the mark's square, pulsing on the working dot's keyframe (50 % at 35 % opacity, ease-in-out) every `--loop-pulse`, 1.6 s. There is no shimmer.
- **Fill and shape.** The square is `--chip`, in both themes, at the mark's 25 % radius (ADR 0044), in the mark's own box, so nothing shifts.
- **When it shows.** For its first 200 ms (`--skeleton-delay`) a loading mark is an empty square, with its space held. Only after that does the skeleton show, so a fast load never flashes it. The mark is `data-project-mark="loading"` from the start.
- **In step.** Every skeleton on the page pulses on one clock: when it shows, its animation starts at a negative delay taken from the page's time, so the same Project's marks in the Sidebar, the breadcrumb, the home card and the folded strip beat together.
- **Handover.** When the image, the Lucide icon, or the monogram after a failed image arrives, the skeleton and the mark cross-fade in 120 ms (`--duration-press`).
- **Reduced motion.** The skeleton is a still `--chip` square (`global.css` stops every loop), and the handover is instant. The 200 ms delay still applies.
- **No skeleton** where nothing loads: a mark whose bytes are already in memory (VW-7) draws at once, and the folder and `folder-code` are in `ICONS` (ADR 0045).

## Considered options

- **A gradient shimmer, T3's own `Skeleton`** (a 120° highlight band that sweeps and holds every 2 s). Rejected. At 16 px the band is about 5 px wide and reads as a flicker, and it needs two new tokens. The pulse keeps one rhythm for "in progress" on the Board. T3's `ProjectFavicon` itself shows no skeleton: it shows its fallback icon until the image loads.
- **`--line-strong` as the fill,** or **the Project's colour at 14 %.** Rejected for the neutral chip fill. The stronger tone is heavy beside text. The colour would promise a hue an image does not have.
- **An instant swap,** or **the mark fading in over 180 ms.** Rejected for the 120 ms cross-fade. From a 35 % pulse, an instant swap makes the logo pop in.
- **The skeleton at once.** Rejected. A load faster than a frame or two would flash it in three surfaces at once.
- **Each skeleton from its own render.** Rejected. Neighbours drift out of step and read as several waits instead of one.

## Consequences

- **DESIGN.md "Motion"**, in one commit with `tokens.css` (DS-2):
  - the Loops line reads: the working dot and a loading Project mark pulse every 1.6 s; the logo's cursor blinks every 1.1 s (stepped) while anything needs Bernardo; nothing else loops;
  - a new line: a loading Project mark shows nothing for 200 ms, then its skeleton, and cross-fades to the mark in 120 ms.
- **`tokens.css`** gains `--skeleton-delay: 200ms`. The pulse reuses `--loop-pulse` and the dot's keyframe; the fill is `--chip`; the cross-fade is `--duration-press`.
- **DS-7** keeps its wording: "while the bytes or the chunk load, the mark is a skeleton loop (DESIGN "Motion")". DESIGN.md carries the delay.
- **Seam 2** (VW-5) can read `data-project-mark="loading"` from the first render.
