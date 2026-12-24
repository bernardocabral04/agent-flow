// The Harness an agent runs in (ADR 0027), as a chip: "Claude in T3" or
// "Codex in T3" (HARNESS_WORDS). Nothing on a Legacy line.

import type { Harness } from "../generated/Harness";
import { HARNESS_WORDS } from "../generated/words";
import { Chip } from "./Chip";

/** What each Harness means: the chip's title (CHIP-14). */
const HARNESS_MEANINGS: Readonly<Record<Harness, string>> = {
  "claude-t3": "Claude in T3: the thread is a T3 Code thread on Claude",
  "codex-t3": "Codex in T3: the thread is a T3 Code thread on Codex",
};

export function HarnessChip({ harness }: { readonly harness: Harness | null }) {
  if (harness === null) return null;
  const words = HARNESS_WORDS[harness];
  return (
    <Chip title={HARNESS_MEANINGS[harness]} data-harness={harness}>
      {words}
    </Chip>
  );
}
