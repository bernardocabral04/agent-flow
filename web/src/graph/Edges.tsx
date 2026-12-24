// The blocking edges (ADR 0007: the only edges), as SVG paths in graph
// coordinates under the nodes, over the lanes' stripes. Each comes from the
// model's edge list as the layout redrew it (a collapsed block takes its
// tickets' edges); its look follows the states at its ends: into a waiting
// node (hot), into a working one (live), out of a done one (done), touching a
// ghost (faint), else open. An edge is a connector: every node state carries
// its word (DESIGN "Contrast limits").
//
// Ported from matt-board's `web/src/graph/Edges.tsx`.

import type { NodePhase } from "../generated/NodePhase";
import type { GraphLayout } from "./layout";

/** What an edge reads of the unit at one end. */
export interface UnitLook {
  readonly phase: NodePhase | null;
  readonly ghost: boolean;
}

export interface EdgesProps {
  readonly layout: GraphLayout;
  readonly look: (unitId: string) => UnitLook;
}

function edgeClass(a: UnitLook, b: UnitLook): string {
  if (a.ghost || b.ghost) return "edge edge-ghost";
  if (b.phase === "waiting") return "edge edge-hot";
  if (b.phase === "working") return "edge edge-live";
  if (a.phase === "done") return "edge edge-done";
  return "edge edge-open";
}

export function Edges({ layout, look }: EdgesProps) {
  return (
    <svg
      className="graph-edges"
      width={layout.width}
      height={layout.height}
      aria-hidden="true"
      focusable="false"
    >
      {layout.lanes.map((lane, i) => (
        <rect
          key={lane.key}
          className={i % 2 === 0 ? "lane-bg" : "lane-bg lane-bg-alt"}
          x={0}
          y={lane.y}
          width={layout.width}
          height={lane.h}
        />
      ))}
      {layout.edges.map((e) => (
        <path
          key={`${e.from}>${e.to}`}
          className={edgeClass(look(e.from), look(e.to))}
          d={e.path}
          data-edge={`${e.from}>${e.to}`}
        />
      ))}
    </svg>
  );
}
