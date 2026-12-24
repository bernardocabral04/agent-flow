// The graph on the phone (ADR 0007, 0028): the same nodes as a flat list, one
// section per Swimlane in the graph's order, each node a row at least 44 px
// high. A row draws what the node draws (its Type badge with no word and its
// stripe, its mark, agents, title, state and chips, through `NodeFoot`; its
// top line wraps rather than give way); pressing it opens the node's detail
// under it.
//
// Ported from matt-board's phone list on `web/src/views/effort/EffortPage.tsx`.

import type { EffortId } from "../generated/EffortId";
import type { EffortModel } from "../generated/EffortModel";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { NodeId } from "../generated/NodeId";
import { effortName } from "../shell/efforts";
import { nodeId } from "./layout";
import { NodeLines, stripeType } from "./Node";
import { NodeDetail } from "./NodeDetail";

export interface PhoneListProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly model: EffortModel;
  readonly selected: NodeId | null;
  readonly onSelect: (id: NodeId | null) => void;
}

export function PhoneList({ environment, effort, model, selected, onSelect }: PhoneListProps) {
  const lanes = model.lanes
    .map((lane) => ({ lane, nodes: model.nodes.filter((n) => n.lane === lane.key) }))
    .filter((l) => l.nodes.length > 0);
  return (
    <div className="graph-phone" data-graph-phone="">
      {lanes.map(({ lane, nodes }) => (
        <section key={lane.key} className="phone-lane" data-lane={lane.key} aria-label={lane.title}>
          <h3 className="phone-lane-title">{lane.title}</h3>
          <ul className="phone-nodes">
            {nodes.map((node) => {
              const id = nodeId(node);
              const open = selected === id;
              return (
                <li
                  key={id}
                  className={`phone-node node-${node.ghost ? "none" : node.phase}`}
                  data-node={id}
                  data-phase={node.ghost ? undefined : node.phase}
                  data-ghost={node.ghost ? "" : undefined}
                  data-type-stripe={stripeType(node) ?? undefined}
                >
                  <button
                    type="button"
                    className="phone-node-body"
                    data-node-body=""
                    aria-expanded={open}
                    onClick={() => onSelect(open ? null : id)}
                  >
                    <NodeLines
                      node={node}
                      effortTitle={effortName(model)}
                      now={model.at}
                      fit={false}
                    />
                  </button>
                  {open ? (
                    <NodeDetail
                      environment={environment}
                      effort={effort}
                      model={model}
                      node={node}
                      onSelect={onSelect}
                      onClose={() => onSelect(null)}
                    />
                  ) : null}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
