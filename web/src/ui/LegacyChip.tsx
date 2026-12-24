// A Legacy effort's `matt-board` chip (ADR 0032; LEGACY_CHIP): an effort from
// before the Cutover, read-only for good, with no liveness and no delivery.
// On the Settled shelf and on its page.

import { LEGACY_CHIP } from "../generated/words";
import { Chip } from "./Chip";

export function LegacyChip() {
  return (
    <Chip
      tone="outline"
      title="A matt-board effort: read-only for good, from before the Cutover"
      data-legacy=""
    >
      {LEGACY_CHIP}
    </Chip>
  );
}
