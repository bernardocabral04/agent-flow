// "abandoned" as one chip, on home's Settled shelf and the Sidebar's. An
// Abandoned effort (CONTEXT "Abandoned effort"): put on the Settled shelf by
// Abandon while its main was down, and back on its own if a main registers
// for it again; or a Legacy one (`at` null), abandoned for good. The title
// says which.

import type { Abandoned } from "../generated/Abandoned";
import { ABANDONED } from "../generated/words";
import { Chip } from "./Chip";

/** What the chip means for `abandoned`: the chip's title (CHIP-14). */
export function abandonedMeaning(abandoned: Abandoned): string {
  return abandoned.at === null
    ? "Abandoned for good: a matt-board effort whose main was never a T3 thread, so it never comes back"
    : "Abandoned: put on the Settled shelf while its main was down; it comes back if a main registers for it again";
}

export function AbandonedChip({ abandoned }: { readonly abandoned: Abandoned }) {
  return (
    <Chip
      tone="outline"
      title={abandonedMeaning(abandoned)}
      data-abandoned={abandoned.at === null ? "for-good" : "returns"}
    >
      {ABANDONED}
    </Chip>
  );
}
