// "broken" as one chip, wherever a node or an effort is broken (ADR 0002): the
// graph node (CHIP-4's shape), the node detail, the phone's list, an effort
// card and the Sidebar. Coral, outlined, with the `triangle-alert` icon before
// the word; its title adds the error when the view has it.

import { Chip } from "./Chip";
import { Icon } from "./Icon";

const MEANING = "Broken: its sources disagree or cannot be read";

export interface BrokenChipProps {
  /** Why it is broken, when the view has it: the title adds it. */
  readonly error?: string;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
}

export function BrokenChip({ error, node = false }: BrokenChipProps) {
  return (
    <Chip
      tone="error-outline"
      node={node}
      title={error === undefined ? MEANING : `${MEANING}: ${error}`}
      data-broken=""
    >
      <Icon name="triangle-alert" size="chip" />
      broken
    </Chip>
  );
}
