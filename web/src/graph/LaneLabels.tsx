// The Swimlane labels (ADR 0007, 0028): a fixed column outside the scaled
// graph, each label kept level with its lane as the graph pans and zooms. A
// Group's label names its Orch with its provider's logo and model ("not
// spawned" while it is not attached: an Orch is never an edge or a node). The
// decisions block, a Group and a Stage carry their open/closed toggle here.
//
// Ported from matt-board's `web/src/graph/LaneLabels.tsx`.

import type { EffortModel } from "../generated/EffortModel";
import { AgentModelMark } from "../ui/AgentModelMark";
import { Icon } from "../ui/Icon";
import type { View } from "./fit";
import type { PlacedLane } from "./layout";
import { type Block, blockKind, blockTitle } from "./Node";

export interface LaneLabelsProps {
  readonly lanes: readonly PlacedLane[];
  readonly view: View;
  readonly model: EffortModel;
  /** Whether a block is drawn collapsed now (this device's choice on its way included). */
  readonly collapsed: (block: Block) => boolean;
  readonly onToggle: (block: Block) => void;
}

/** The block a lane is the home of: the decisions block, a Group or a Stage. */
export function blockOfLane(model: EffortModel, key: string): Block | null {
  const blocks: Block[] = [model.decisions, ...model.groups, ...model.stages];
  return blocks.find((b) => b.key === key) ?? null;
}

export function LaneLabels({ lanes, view, model, collapsed, onToggle }: LaneLabelsProps) {
  return (
    <ul className="graph-lanes" aria-label="Swimlanes" data-graph-lanes="">
      {lanes.map((lane) => {
        const block = blockOfLane(model, lane.key);
        const group = model.groups.find((g) => g.key === lane.key) ?? null;
        // A Group's or a Stage's lane names its kind; the decisions block's needs none.
        const kind =
          block === null || block.key === model.decisions.key ? undefined : blockKind(block);
        const closed = block === null ? false : collapsed(block);
        return (
          <li
            key={lane.key}
            className="lane-label"
            data-lane={lane.key}
            style={{ top: view.y + lane.y * view.k, height: lane.h * view.k }}
          >
            <span className="lane-head">
              {kind === undefined ? null : <span className="lane-kind">{kind}</span>}
              <span className="lane-title" title={lane.title}>
                {lane.title}
              </span>
              {block === null ? null : (
                <button
                  type="button"
                  className="lane-toggle"
                  aria-expanded={!closed}
                  aria-label={`${closed ? "Expand" : "Collapse"} ${blockTitle(block)}`}
                  title={closed ? "Expand" : "Collapse"}
                  onClick={() => onToggle(block)}
                  data-lane-toggle={block.key}
                >
                  <Icon name={closed ? "chevron-right" : "chevron-down"} />
                </button>
              )}
            </span>
            {group === null ? null : (
              <span className="lane-orch" data-lane-orch={group.orch}>
                {lane.orch === null ? (
                  <span>{group.orch} not spawned</span>
                ) : (
                  <>
                    <span className="lane-orch-name">{lane.orch.name}</span>
                    {lane.orch.agent === null ? null : (
                      <AgentModelMark
                        agent={lane.orch.agent}
                        subSession={lane.orch.subSession}
                        node
                      />
                    )}
                  </>
                )}
              </span>
            )}
          </li>
        );
      })}
    </ul>
  );
}
