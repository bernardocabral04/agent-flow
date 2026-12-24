// The state dot (DESIGN "Components", "States"): 8 px. A node phase draws its
// state colour: waiting (needs you) in amber with a soft halo, working in blue
// and pulsing every `--loop-pulse` (never under reduced motion), ready to start
// a solid neutral dot, next a dashed outline, done in teal. `broken` is coral,
// `offline` a faint hollow dot. `sent` is a room whose Send is outstanding:
// working blue and still, until the room marks itself working (ADR 0046, 0050).
// A folded Environment's dot (ADR 0050): `live` the live green (live and
// behind), `connecting` a dashed outline, `offline`, `broken` coral (needs a
// Release, pair again, not an Allowed device), `clock` amber with no halo
// (this device's clock is off).
// Decorative unless given a label: colour is never the only signal, so the
// word sits beside it, or the label names it (the Sidebar, CHIP-17).

import "./ui.css";
import type { NodePhase } from "../generated/NodePhase";

/** What a dot shows. */
export type DotState = NodePhase | "broken" | "offline" | "live" | "sent" | "connecting" | "clock";

export interface DotProps {
  /** `null` draws the quiet "not known yet" dot. */
  readonly state: DotState | null;
  /** Spoken text; without it the dot is hidden from screen readers. */
  readonly label?: string;
  readonly className?: string;
}

export function Dot({ state, label, className }: DotProps) {
  const classes = ["dot", `dot-${state ?? "none"}`, className].filter(Boolean).join(" ");
  return label === undefined ? (
    <span className={classes} aria-hidden="true" data-dot={state ?? "none"} />
  ) : (
    <span className={classes} role="img" aria-label={label} data-dot={state ?? "none"} />
  );
}
