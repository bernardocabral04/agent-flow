// Fit (ADR 0007): how the laid-out graph sits in its view. A view is a scale
// `k` and an offset (`x`, `y`) of the graph's origin inside the view area,
// the part of the canvas right of the fixed Swimlane label column. The view
// is as tall as the graph at its scale, so only its width ever clips it.
//
// - Fit never scales below 0.8 (FIT_FLOOR) nor above 1. A graph wider than
//   the area at that scale is panned so the right-most live node is in view
//   (near the right, as the live edge of the work).
// - Fit never hides a Requires-attention node, the root included: whatever
//   the live rule chose, the pan is moved until every attention unit is in
//   view, the left-most winning when they cannot all fit (or the selected
//   one, when it is among them). The selected node is kept in view too, but
//   never at an attention node's expense.
// - Each side the graph is clipped on carries an edge marker counting the
//   units that are not wholly in view there ("2 more ›").
//
// Manual zoom stays within the same floor (ZOOM_MIN). Ported from
// matt-board's `web/src/graph/fit.ts`.

import type { GraphLayout, PlacedUnit } from "./layout";

export const FIT_FLOOR = 0.8;
export const ZOOM_MIN = FIT_FLOOR;
export const ZOOM_MAX = 1.5;
/** Where Fit puts the right edge of the right-most live node, as a share of the area's width. */
const LIVE_EDGE = 0.85;

/** A scale and an offset. */
export interface View {
  readonly k: number;
  readonly x: number;
  readonly y: number;
}

/** The view area's width, and the breathing room inside it. */
export interface Area {
  readonly width: number;
  readonly pad: number;
}

/** What Fit keeps in view. */
export interface FitTargets {
  /** Units holding a live node (waiting, working, ready to start, broken). */
  readonly live: readonly string[];
  /** Units holding a Requires-attention node. */
  readonly attention: readonly string[];
  /** The selected node's unit, kept in view after the attention units. */
  readonly selected?: string;
}

const unitsOf = (layout: GraphLayout, ids: readonly string[]): PlacedUnit[] =>
  layout.units.filter((u) => ids.includes(u.id));

/** Keep a graph wider than the area covering it, and a narrower one wholly inside it. */
function clampAxis(offset: number, size: number, room: number, pad: number): number {
  if (size <= room - 2 * pad) return Math.max(pad, Math.min(room - pad - size, offset));
  return Math.min(pad, Math.max(room - pad - size, offset));
}

/** `view` kept on the graph, its height the graph's. */
export function clampView(layout: GraphLayout, area: Area, view: View): View {
  return {
    k: view.k,
    x: clampAxis(view.x, layout.width * view.k, area.width, area.pad),
    y: area.pad,
  };
}

/** Move `offset` as little as possible so [lo, hi] (graph coordinates) lies inside the area. */
function reveal(offset: number, lo: number, hi: number, k: number, area: Area): number {
  let o = Math.min(offset, area.width - area.pad - hi * k);
  o = Math.max(o, area.pad - lo * k);
  return o;
}

/** The scale Fit takes for an area. */
export function fitScale(layout: GraphLayout, area: Area): number {
  if (layout.width <= 0) return 1;
  return Math.max(FIT_FLOOR, Math.min(1, (area.width - 2 * area.pad) / layout.width));
}

/** Fit's view (see the module doc). */
export function fitView(layout: GraphLayout, area: Area, targets: FitTargets): View {
  const k = fitScale(layout, area);
  const live = unitsOf(layout, targets.live);
  const attention = unitsOf(layout, targets.attention);

  let x = area.pad;
  if (layout.width * k > area.width - 2 * area.pad && live.length > 0) {
    const right = Math.max(...live.map((u) => u.x + u.w));
    x = clampAxis(area.width * LIVE_EDGE - right * k, layout.width * k, area.width, area.pad);
  }
  const selected = layout.units.find((u) => u.id === targets.selected);
  if (selected !== undefined) x = reveal(x, selected.x, selected.x + selected.w, k, area);
  if (attention.length > 0) {
    x = reveal(
      x,
      Math.min(...attention.map((u) => u.x)),
      Math.max(...attention.map((u) => u.x + u.w)),
      k,
      area,
    );
    // When they cannot all show, a selected attention unit is the one kept.
    if (selected !== undefined && attention.includes(selected)) {
      x = reveal(x, selected.x, selected.x + selected.w, k, area);
    }
  }
  return { k, x, y: area.pad };
}

/** Pan as little as possible so one unit is wholly in view (keyboard focus, a selected node). */
export function revealUnit(layout: GraphLayout, area: Area, view: View, id: string): View {
  const u = layout.units.find((x) => x.id === id);
  if (u === undefined) return view;
  return { k: view.k, x: reveal(view.x, u.x, u.x + u.w, view.k, area), y: view.y };
}

/** Zoom to `k` (within ZOOM_MIN..ZOOM_MAX) about the area's centre. */
export function zoomView(layout: GraphLayout, area: Area, view: View, k: number): View {
  const k2 = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, k));
  const cx = area.width / 2;
  return clampView(layout, area, { k: k2, x: cx - ((cx - view.x) * k2) / view.k, y: view.y });
}

/** The units clipped on each side. */
export interface EdgeCounts {
  readonly left: number;
  readonly right: number;
}

/** The units not wholly in view, by the side they are clipped on. */
export function edgeCounts(layout: GraphLayout, area: Area, view: View): EdgeCounts {
  const out = { left: 0, right: 0 };
  const slack = 0.5;
  for (const u of layout.units) {
    const x0 = view.x + u.x * view.k;
    if (x0 < -slack) out.left++;
    else if (x0 + u.w * view.k > area.width + slack) out.right++;
  }
  return out;
}

/** The unit under each Requires-attention and live node, for Fit. */
export function fitTargets(
  layout: GraphLayout,
  nodes: readonly { id: string; attention: boolean; live: boolean }[],
): FitTargets {
  const unit = (id: string) => layout.unitOf.get(id) ?? id;
  return {
    live: [...new Set(nodes.filter((n) => n.live).map((n) => unit(n.id)))],
    attention: [...new Set(nodes.filter((n) => n.attention).map((n) => unit(n.id)))],
  };
}
