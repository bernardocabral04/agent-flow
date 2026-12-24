// A build ticket's size, S, M or L, as a mono chip. A ticket with none counts
// as M and shows no chip.

import type { Size } from "../generated/Size";
import { Chip } from "./Chip";

const SIZE_MEANINGS: Readonly<Record<Size, string>> = {
  S: "Size S: small",
  M: "Size M: medium",
  L: "Size L: large",
};

export interface SizeChipProps {
  readonly size: Size | null;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
}

export function SizeChip({ size, node = false }: SizeChipProps) {
  if (size === null) return null;
  return (
    <Chip tone="sha" node={node} title={SIZE_MEANINGS[size]} data-size={size}>
      {size}
    </Chip>
  );
}
