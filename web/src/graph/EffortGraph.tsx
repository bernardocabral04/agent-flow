// The swimlane graph and the node detail (ADR 0007, 0028, 0033, 0036; spec
// "The effort page"): the effort model drawn in Swimlanes on the Mac, with
// the fixed label column, the legend, Fit and its edge markers, and the
// selected node's detail beside it; on the phone, the same nodes as a list.
//
// It reads `useModel(environment, { route: "effort", effort, at })` itself
// (VW-2): the same cache entry the effort page reads, one fetch. Live while
// `at` is absent; under the Scrubber the daemon replays the moment, with its
// drill records and no live chips (no liveness, no "Open in T3", no ages).
// While a new moment loads, the model before it stays on screen.
//
// - Positions come from ./layout (the whole effort's shape), so a replayed
//   moment draws every node, ghosts included, exactly where the live graph
//   does.
// - The view follows Fit (./fit) until Bernardo pans or zooms, and again
//   after he presses Fit; it is as tall as the graph at its scale, so the
//   page scrolls and only the width ever clips. Dragging the canvas or a
//   sideways wheel pans; focusing an off-screen node (Tab) pans just enough
//   to show it.
// - A block toggles open or closed from its lane label (or by pressing the
//   collapsed block): this device's display choice (`display`), drawn at
//   once; a choice equal to the block's default is sent as null.
// - Main's NEXT is never drawn here: the Status band draws it, once.
//
// Ported from matt-board's `web/src/graph/EffortGraph.tsx`.

import "./graph.css";
import {
  type PointerEvent,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useAction } from "../api/useAction";
import { useModel } from "../api/useModel";
import type { CollapseKey } from "../generated/CollapseKey";
import type { EffortId } from "../generated/EffortId";
import type { EffortModel } from "../generated/EffortModel";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { NodeId } from "../generated/NodeId";
import type { NodePhase } from "../generated/NodePhase";
import { effortName } from "../shell/efforts";
import { Button } from "../ui/Button";
import { Chip } from "../ui/Chip";
import { Icon } from "../ui/Icon";
import { useIsPhone } from "../ui/useIsPhone";
import { Edges, type UnitLook } from "./Edges";
import {
  type Area,
  clampView,
  edgeCounts,
  fitTargets,
  fitView,
  revealUnit,
  type View,
  zoomView,
} from "./fit";
import { LaneLabels } from "./LaneLabels";
import { Legend } from "./Legend";
import { geometry, layoutModel, nodeId } from "./layout";
import { type Block, BlockNode, GraphNode } from "./Node";
import { NodeDetail } from "./NodeDetail";
import { PhoneList } from "./PhoneList";

export interface EffortGraphProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  /** The Scrubber's moment; absent for live. */
  readonly at?: EpochMs;
}

/** The phases Fit counts as live. */
const LIVE_PHASES: ReadonlySet<NodePhase> = new Set(["waiting", "working", "ready-to-start"]);

/** How much one press of zoom changes the scale. */
const ZOOM_STEP = 1.2;

/** The effort model at `at`, the one before it kept while it loads. */
function useShownModel(
  environment: EnvironmentId,
  effort: EffortId,
  at: EpochMs | undefined,
): EffortModel | undefined {
  const shown = useModel(environment, { route: "effort", effort, at });
  const previous = useRef<EffortModel | undefined>(undefined);
  if (shown.data !== undefined) previous.current = shown.data;
  return shown.data ?? previous.current;
}

/**
 * This device's collapse choices: drawn at once, sent through `display`, and
 * dropped once the model serves the same.
 */
function useCollapse(
  environment: EnvironmentId,
  effort: EffortId,
  model: EffortModel | undefined,
): {
  collapsed: (block: Block) => boolean;
  toggle: (block: Block) => void;
  choices: ReadonlyMap<CollapseKey, boolean>;
} {
  const display = useAction(environment, "display");
  const [choices, setChoices] = useState<ReadonlyMap<CollapseKey, boolean>>(new Map());
  useEffect(() => {
    if (model === undefined) return;
    const blocks: Block[] = [model.decisions, ...model.groups, ...model.stages];
    setChoices((now) => {
      const left = new Map(now);
      for (const block of blocks) {
        if (left.get(block.key) === block.collapsed) left.delete(block.key);
      }
      return left.size === now.size ? now : left;
    });
  }, [model]);
  const collapsed = useCallback(
    (block: Block): boolean => choices.get(block.key) ?? block.collapsed,
    [choices],
  );
  const toggle = useCallback(
    (block: Block): void => {
      const next = !(choices.get(block.key) ?? block.collapsed);
      setChoices((now) => new Map(now).set(block.key, next));
      void display.send({
        body: {
          kind: "collapse",
          effort,
          key: block.key,
          collapsed: next === block.collapsedByDefault ? null : next,
        },
      });
    },
    [choices, display, effort],
  );
  return { collapsed, toggle, choices };
}

/** The view area's width, kept current as it resizes. */
function useWidth(): [(el: HTMLDivElement | null) => void, number] {
  const [width, setWidth] = useState(0);
  const observer = useRef<ResizeObserver | null>(null);
  const ref = useCallback((el: HTMLDivElement | null) => {
    observer.current?.disconnect();
    observer.current = null;
    if (el === null) return;
    setWidth(el.clientWidth);
    const watch = new ResizeObserver(() => setWidth(el.clientWidth));
    watch.observe(el);
    observer.current = watch;
  }, []);
  return [ref, width];
}

export function EffortGraph({ environment, effort, at }: EffortGraphProps) {
  const model = useShownModel(environment, effort, at);
  const phone = useIsPhone();
  const [selected, setSelected] = useState<NodeId | null>(null);
  const collapse = useCollapse(environment, effort, model);
  // Escape closes the node detail, wherever focus is (a pressed blocker's button is gone).
  useEffect(() => {
    if (selected === null) return;
    const close = (e: KeyboardEvent): void => {
      if (e.key === "Escape" && !e.defaultPrevented) setSelected(null);
    };
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [selected]);

  if (model === undefined) return <section className="graph" data-graph="" aria-busy="true" />;
  if (phone) {
    return (
      <section className="graph" aria-label="Effort graph" data-graph="" data-live={model.live}>
        <PhoneList
          environment={environment}
          effort={effort}
          model={model}
          selected={selected}
          onSelect={setSelected}
        />
      </section>
    );
  }
  return (
    <GraphCanvas
      environment={environment}
      effort={effort}
      model={model}
      selected={selected}
      onSelect={setSelected}
      collapse={collapse}
    />
  );
}

interface GraphCanvasProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly model: EffortModel;
  readonly selected: NodeId | null;
  readonly onSelect: (id: NodeId | null) => void;
  readonly collapse: ReturnType<typeof useCollapse>;
}

function GraphCanvas({
  environment,
  effort,
  model,
  selected,
  onSelect,
  collapse,
}: GraphCanvasProps) {
  const g = useMemo(geometry, []);
  const layout = useMemo(
    () => layoutModel(model, g, collapse.choices),
    [model, g, collapse.choices],
  );
  const [areaRef, width] = useWidth();
  const area: Area = { width, pad: g.edgePad };
  /** Bernardo's own view once he pans or zooms; null follows Fit. */
  const [manual, setManual] = useState<View | null>(null);
  const drag = useRef<{ id: number; x: number; from: View } | null>(null);

  const targets = useMemo(
    () =>
      fitTargets(
        layout,
        model.nodes.map((n) => ({
          id: nodeId(n),
          attention: n.attention,
          live: !n.ghost && (LIVE_PHASES.has(n.phase) || n.broken !== null),
        })),
      ),
    [layout, model],
  );
  const selectedUnit = selected === null ? undefined : layout.unitOf.get(selected);
  const view =
    manual !== null
      ? clampView(layout, area, manual)
      : fitView(layout, area, { ...targets, selected: selectedUnit });
  const counts = edgeCounts(layout, area, view);

  const nodeById = useMemo(() => new Map(model.nodes.map((n) => [nodeId(n), n])), [model]);
  const blockByKey = useMemo(() => {
    const blocks: Block[] = [model.decisions, ...model.groups, ...model.stages];
    return new Map(blocks.map((b) => [b.key, b]));
  }, [model]);

  const look = useCallback(
    (unitId: string): UnitLook => {
      const unit = layout.units.find((u) => u.id === unitId);
      if (unit?.block != null) {
        return { phase: blockByKey.get(unit.block)?.state ?? null, ghost: false };
      }
      const n = nodeById.get(unitId);
      return { phase: n === undefined || n.ghost ? null : n.phase, ghost: n?.ghost ?? false };
    },
    [layout, nodeById, blockByKey],
  );

  // Keep what has focus in view: pan just enough.
  const show = (unitId: string): void => {
    const next = revealUnit(layout, area, view, unitId);
    if (next.x !== view.x) setManual(next);
  };

  // Panned by hand, a newly selected node (or one the opened detail narrowed out of view) is
  // brought back into view, just enough.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new selection or width is the trigger
  useLayoutEffect(() => {
    if (manual === null || selectedUnit === undefined) return;
    const next = revealUnit(layout, area, view, selectedUnit);
    if (next.x !== view.x) setManual(next);
  }, [selectedUnit, width]);

  // The selected node gone from the model (a moment before it): no detail.
  const selectedNode = selected === null ? undefined : nodeById.get(selected);
  useLayoutEffect(() => {
    if (selected !== null && selectedNode === undefined) onSelect(null);
  }, [selected, selectedNode, onSelect]);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>): void => {
    if (e.button !== 0 || (e.target as Element).closest("button, a") !== null) return;
    drag.current = { id: e.pointerId, x: e.clientX, from: view };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>): void => {
    const d = drag.current;
    if (d === null || d.id !== e.pointerId) return;
    setManual(clampView(layout, area, { ...d.from, x: d.from.x + e.clientX - d.x }));
  };
  const endDrag = (e: PointerEvent<HTMLDivElement>): void => {
    if (drag.current?.id === e.pointerId) drag.current = null;
  };

  return (
    <section className="graph" aria-label="Effort graph" data-graph="" data-live={model.live}>
      <div className="graph-canvas" data-scale={view.k.toFixed(3)}>
        <LaneLabels
          lanes={layout.lanes}
          view={view}
          model={model}
          collapsed={collapse.collapsed}
          onToggle={collapse.toggle}
        />
        <div
          ref={areaRef}
          className="graph-view"
          data-graph-view=""
          style={{ height: layout.height * view.k + 2 * area.pad }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          onWheel={(e) => {
            // A sideways wheel (or Shift) pans; an upright one scrolls the page.
            const dx = e.shiftKey ? e.deltaY : e.deltaX;
            if (dx === 0) return;
            setManual(clampView(layout, area, { ...view, x: view.x - dx }));
          }}
        >
          <div
            className="graph-world"
            data-graph-world=""
            style={{
              width: layout.width,
              height: layout.height,
              transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})`,
            }}
          >
            <Edges layout={layout} look={look} />
            {layout.units.map((unit) => {
              if (unit.block !== null) {
                const block = blockByKey.get(unit.block);
                if (block === undefined) return null;
                return (
                  <BlockNode
                    key={unit.id}
                    block={block}
                    unit={unit}
                    attention={unit.members.some((id) => nodeById.get(id)?.attention === true)}
                    onExpand={() => collapse.toggle(block)}
                    onFocus={() => show(unit.id)}
                  />
                );
              }
              const node = nodeById.get(unit.id);
              if (node === undefined) return null;
              const id = nodeId(node);
              return (
                <GraphNode
                  key={unit.id}
                  node={node}
                  unit={unit}
                  effortTitle={effortName(model)}
                  now={model.at}
                  selected={selected === id}
                  onSelect={() => onSelect(selected === id ? null : id)}
                  onFocus={() => show(unit.id)}
                />
              );
            })}
          </div>
          {counts.left > 0 ? (
            <Chip className="edge-marker edge-marker-left" data-edge-marker="left">
              <Icon name="chevron-left" size="chip" />
              {counts.left} more
            </Chip>
          ) : null}
          {counts.right > 0 ? (
            <Chip className="edge-marker edge-marker-right" data-edge-marker="right">
              {counts.right} more
              <Icon name="chevron-right" size="chip" />
            </Chip>
          ) : null}
        </div>
        {selectedNode === undefined ? null : (
          <NodeDetail
            environment={environment}
            effort={effort}
            model={model}
            node={selectedNode}
            onSelect={onSelect}
            onClose={() => onSelect(null)}
          />
        )}
      </div>
      <div className="graph-foot">
        <Legend replay={!model.live} />
        <span className="graph-foot-gap" />
        <Button
          size="sm"
          onClick={() => setManual(zoomView(layout, area, view, view.k / ZOOM_STEP))}
          data-graph-zoom="out"
        >
          Zoom out
        </Button>
        <Button
          size="sm"
          onClick={() => setManual(zoomView(layout, area, view, view.k * ZOOM_STEP))}
          data-graph-zoom="in"
        >
          Zoom in
        </Button>
        <Button
          size="sm"
          pressed={manual === null}
          onClick={() => setManual(null)}
          data-graph-fit=""
        >
          Fit
        </Button>
      </div>
    </section>
  );
}
