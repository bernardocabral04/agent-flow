// A node's state as a chip (CHIP-13, CHIP-11, CHIP-12): in the node detail and
// the phone's list. Its text is the state the model serves (`stateText`:
// `claimed · needs you`, `needs you` alone, or the state word), its
// `data-node-state` the state word (`stateWord`); the page derives neither.
// A broken node shows its broken chip instead.
//
// Its tone has one rule (`nodeStateTone`): `error` when broken, `waiting` when
// the node requires attention or its phase is waiting, `working` when its
// phase is working, and default otherwise.

import type { TicketNode } from "../generated/TicketNode";
import { BrokenChip } from "./BrokenChip";
import { Chip, type ChipTone } from "./Chip";

/** What the chip reads of a node: every node kind carries these. */
export type NodeState = Pick<
  TicketNode,
  "phase" | "attention" | "broken" | "stateWord" | "stateText" | "needsYou"
>;

/** The state chip's one tone rule (CHIP-13). */
export function nodeStateTone(node: NodeState): ChipTone {
  if (node.broken !== null) return "error";
  if (node.attention || node.phase === "waiting") return "waiting";
  if (node.phase === "working") return "working";
  return "default";
}

export interface NodeStateChipProps {
  readonly node: NodeState;
}

export function NodeStateChip({ node }: NodeStateChipProps) {
  if (node.broken !== null) return <BrokenChip error={node.broken.error} />;
  const title = node.attention
    ? `State: ${node.stateText} · requires attention`
    : `State: ${node.stateText}`;
  return (
    <Chip tone={nodeStateTone(node)} title={title} data-node-state={node.stateWord}>
      {node.stateText}
    </Chip>
  );
}
