// The Swimlane layout (ADR 0007): where each unit sits, computed by the view
// from the model's shape and never stored. The model hands every node its
// Swimlane and its blocking depth, both taken from the whole effort, so a
// replayed moment (ghosts included) lays out exactly as the live graph does
// and no node moves under the Scrubber. Nothing here re-derives a state.
//
// - Swimlanes run top to bottom in the model's order (main, research,
//   decisions, spec, each Group, each Stage, build, ship); a lane with no
//   unit is not drawn.
// - Columns are blocking depth, left to right, the same in every lane; nodes
//   of one lane at one depth stack in rows, in the model's node order.
// - A collapsed block (the decisions block, a Group or a Stage) draws as one
//   unit, `block:<key>`, at the smallest depth of its tickets in its own lane
//   (a CollapseKey is also its LaneKey). Its tickets in other lanes stay
//   drawn. Edges into and out of it are redrawn to the block, once each, and
//   edges inside it vanish.
// - Every size comes from the tokens (DS-2): a node is `--node-w` by
//   `--node-h`, and the gaps are spacing tokens, read once by `geometry()`.
//
// Ported from matt-board's `web/src/graph/layout.ts`.

import type { CollapseKey } from "../generated/CollapseKey";
import type { EffortModel } from "../generated/EffortModel";
import type { Lane } from "../generated/Lane";
import type { LaneKey } from "../generated/LaneKey";
import type { ModelNode } from "../generated/ModelNode";
import type { NodeId } from "../generated/NodeId";

/** The sizes the layout places by, in CSS px, from the tokens. */
export interface Geometry {
  /** A node's width (`--node-w`). */
  readonly nodeW: number;
  /** A node's height (`--node-h`). */
  readonly nodeH: number;
  /** The gap an edge crosses between two columns (`--space-6`). */
  readonly colGap: number;
  /** The gap between two rows of one lane (`--space-3`). */
  readonly rowGap: number;
  /** Space above and below a lane's rows (`--space-2`). */
  readonly lanePad: number;
  /** Space before the first column and after the last (`--space-3`). */
  readonly edgePad: number;
}

/** The tokens each geometry size reads. */
const TOKENS: Readonly<Record<keyof Geometry, string>> = {
  nodeW: "--node-w",
  nodeH: "--node-h",
  colGap: "--space-6",
  rowGap: "--space-3",
  lanePad: "--space-2",
  edgePad: "--space-3",
};

/** The geometry, read from the page's tokens (`tokens.css`). */
export function geometry(): Geometry {
  const style = getComputedStyle(document.documentElement);
  const read = (token: string): number => Number.parseFloat(style.getPropertyValue(token)) || 0;
  return {
    nodeW: read(TOKENS.nodeW),
    nodeH: read(TOKENS.nodeH),
    colGap: read(TOKENS.colGap),
    rowGap: read(TOKENS.rowGap),
    lanePad: read(TOKENS.lanePad),
    edgePad: read(TOKENS.edgePad),
  };
}

/** A node's id: `main`, `spec`, `pr`, a placeholder's or a ticket's (NodeId). */
export function nodeId(node: ModelNode): NodeId {
  switch (node.type) {
    case "main":
    case "spec":
    case "pr":
      return node.type;
    case "placeholder":
    case "ticket":
      return node.id;
  }
}

/** One node as the layout reads it. */
export interface LayoutNodeInput {
  readonly id: string;
  readonly lane: LaneKey;
  readonly depth: number;
}

/** A block drawn collapsed: its key (also its lane) and every ticket it holds. */
export interface CollapsedBlock {
  readonly key: CollapseKey;
  readonly tickets: readonly string[];
}

/** What the layout reads. */
export interface LayoutInput {
  readonly lanes: readonly Lane[];
  /** In the model's order (the stacking order within a lane and depth). */
  readonly nodes: readonly LayoutNodeInput[];
  readonly edges: readonly { readonly from: string; readonly to: string }[];
  readonly collapsed?: readonly CollapsedBlock[];
}

/** A unit placed on the canvas: a node, or a collapsed block. */
export interface PlacedUnit {
  /** A node id, or `block:<key>` for a collapsed block. */
  readonly id: string;
  readonly block: CollapseKey | null;
  /** The node ids it stands for: itself, or the block's tickets in its lane. */
  readonly members: readonly string[];
  readonly lane: LaneKey;
  readonly depth: number;
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** A lane placed on the canvas. */
export interface PlacedLane extends Lane {
  readonly y: number;
  readonly h: number;
}

/** An edge placed on the canvas. */
export interface PlacedEdge {
  readonly from: string;
  readonly to: string;
  /** The SVG path, in graph coordinates. */
  readonly path: string;
}

/** The whole laid-out graph. */
export interface GraphLayout {
  readonly units: readonly PlacedUnit[];
  readonly lanes: readonly PlacedLane[];
  readonly edges: readonly PlacedEdge[];
  readonly width: number;
  readonly height: number;
  /** The unit drawing each node id. */
  readonly unitOf: ReadonlyMap<string, string>;
}

/** A collapsed block's unit id. */
export const blockUnitId = (key: CollapseKey): string => `block:${key}`;

/** The SVG path of an edge from `a`'s right side to `b`'s left side. */
function edgePath(a: PlacedUnit, b: PlacedUnit, bend: number): string {
  const x1 = a.x + a.w;
  const y1 = a.y + a.h / 2;
  const x2 = b.x;
  const y2 = b.y + b.h / 2;
  const k = Math.max(bend, Math.abs(x2 - x1) / 2);
  return `M${x1},${y1} C${x1 + k},${y1} ${x2 - k},${y2} ${x2},${y2}`;
}

interface Unit {
  id: string;
  block: CollapseKey | null;
  members: string[];
  lane: LaneKey;
  depth: number;
}

/** Lays out `input` by `g`. */
export function layoutGraph(input: LayoutInput, g: Geometry): GraphLayout {
  const colW = g.nodeW + g.colGap;
  const rowH = g.nodeH + g.rowGap;
  const laneOfNode = new Map(input.nodes.map((n) => [n.id, n.lane]));
  const unitOf = new Map<string, string>();
  const blockMembers = new Map<string, string[]>();
  for (const block of input.collapsed ?? []) {
    const members = block.tickets.filter((id) => laneOfNode.get(id) === block.key);
    if (members.length === 0) continue;
    const unit = blockUnitId(block.key);
    blockMembers.set(unit, members);
    for (const id of members) unitOf.set(id, unit);
  }

  // Units in the model's order; a block takes the place of its first member.
  const units: Unit[] = [];
  const byId = new Map<string, Unit>();
  for (const n of input.nodes) {
    const id = unitOf.get(n.id) ?? n.id;
    unitOf.set(n.id, id);
    const known = byId.get(id);
    if (known !== undefined) {
      known.depth = Math.min(known.depth, n.depth);
      continue;
    }
    const members = blockMembers.get(id);
    const unit: Unit =
      members === undefined
        ? { id, block: null, members: [n.id], lane: n.lane, depth: n.depth }
        : { id, block: n.lane, members, lane: n.lane, depth: n.depth };
    units.push(unit);
    byId.set(id, unit);
  }

  const placed = new Map<string, PlacedUnit>();
  const lanes: PlacedLane[] = [];
  let y = 0;
  for (const lane of input.lanes) {
    const inLane = units.filter((u) => u.lane === lane.key);
    if (inLane.length === 0) continue;
    const stack = new Map<number, number>();
    let rows = 1;
    for (const u of inLane) {
      const row = stack.get(u.depth) ?? 0;
      stack.set(u.depth, row + 1);
      rows = Math.max(rows, row + 1);
      placed.set(u.id, {
        ...u,
        x: g.edgePad + u.depth * colW,
        y: y + g.lanePad + row * rowH + g.rowGap / 2,
        w: g.nodeW,
        h: g.nodeH,
      });
    }
    const h = rows * rowH + 2 * g.lanePad;
    lanes.push({ ...lane, y, h });
    y += h;
  }

  const edges: PlacedEdge[] = [];
  const seen = new Set<string>();
  for (const edge of input.edges) {
    const from = unitOf.get(edge.from);
    const to = unitOf.get(edge.to);
    if (from === undefined || to === undefined || from === to) continue;
    const key = `${from}>${to}`;
    const a = placed.get(from);
    const b = placed.get(to);
    if (seen.has(key) || a === undefined || b === undefined) continue;
    seen.add(key);
    edges.push({ from, to, path: edgePath(a, b, g.colGap) });
  }

  const all = [...placed.values()];
  const maxDepth = Math.max(0, ...all.map((u) => u.depth));
  return {
    units: all,
    lanes,
    edges,
    width: g.edgePad * 2 + maxDepth * colW + g.nodeW,
    height: y,
    unitOf,
  };
}

/**
 * The layout of an effort model, its collapsed blocks drawn as one unit each,
 * exactly as served: a replayed model serves each block's collapse as of the
 * end of the effort (with this device's choice on top), so a lane is as tall
 * replayed as live. `collapsed` overrides a block's served state while this
 * device's choice is on its way to the daemon.
 */
export function layoutModel(
  model: EffortModel,
  g: Geometry,
  collapsed: ReadonlyMap<CollapseKey, boolean> = new Map(),
): GraphLayout {
  const blocks = [model.decisions, ...model.groups, ...model.stages];
  return layoutGraph(
    {
      lanes: model.lanes,
      nodes: model.nodes.map((n) => ({ id: nodeId(n), lane: n.lane, depth: n.depth })),
      edges: model.edges,
      collapsed: blocks
        .filter((b) => collapsed.get(b.key) ?? b.collapsed)
        .map((b) => ({ key: b.key, tickets: b.tickets })),
    },
    g,
  );
}
