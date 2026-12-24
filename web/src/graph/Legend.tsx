// The graph's legend (ADR 0007, 0028): each node phase drawn as its node is,
// with its word (PHASE_WORDS, waiting with "needs you" as every view joins
// it), plus broken; a replayed moment adds the faint ghost, and live adds
// the speech bubble that marks a Sub-session.
//
// Ported from matt-board's `web/src/graph/Legend.tsx`.

import type { NodePhase } from "../generated/NodePhase";
import { BROKEN, JOIN, NEEDS_YOU, PHASE_WORDS } from "../generated/words";
import { Icon } from "../ui/Icon";
import { NOT_RECORDED_YET } from "./Node";

/** The phases in the legend's order: past, current, next. */
const PHASES: readonly NodePhase[] = ["done", "waiting", "working", "ready-to-start", "next"];

export function Legend({ replay }: { readonly replay: boolean }) {
  return (
    <ul className="graph-legend" aria-label="Legend" data-legend="">
      {PHASES.map((phase) => (
        <li key={phase}>
          <i className={`lg lg-${phase}`} aria-hidden="true" />
          {phase === "waiting" ? `${PHASE_WORDS[phase]}${JOIN}${NEEDS_YOU}` : PHASE_WORDS[phase]}
        </li>
      ))}
      <li>
        <i className="lg lg-broken" aria-hidden="true" />
        {BROKEN}
      </li>
      {replay ? (
        <li>
          <i className="lg lg-ghost" aria-hidden="true" />
          {NOT_RECORDED_YET}
        </li>
      ) : (
        <li>
          <Icon name="message-square" size="chip" />a Sub-session, with its own thread
        </li>
      )}
    </ul>
  );
}
