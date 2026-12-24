// Why a ticket is QUEUED, as a chip (User Story 55; ADR 0033): the Sub-session
// cap, the OpenAI lane slot, an overlapping lane or an ask, in the words of
// QUEUED_REASON_WORDS ("waiting for a free Sub-session"). It reads the drill
// row's `queued` reason and shows nothing for a row that is not queued.

import type { QueuedReason } from "../generated/QueuedReason";
import { QUEUED_REASON_WORDS } from "../generated/words";
import { Chip } from "./Chip";

/** What each reason means: the chip's title (CHIP-14). */
const QUEUED_MEANINGS: Readonly<Record<QueuedReason, string>> = {
  overlap:
    "Queued: its owned files overlap a ticket that has a lane, and two such tickets never have lanes at once",
  cap: "Queued: the effort has as many Sub-sessions open as its cap allows, so it waits for a free one",
  "openai-slot": "Queued: it is pinned to OpenAI and another OpenAI lane runs in its Environment",
  ask: "Queued: an open ask stops every dispatch",
};

export interface QueuedChipProps {
  readonly reason: QueuedReason | null;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
}

export function QueuedChip({ reason, node = false }: QueuedChipProps) {
  if (reason === null) return null;
  const words = QUEUED_REASON_WORDS[reason];
  return (
    <Chip node={node} title={QUEUED_MEANINGS[reason]} data-queued={reason}>
      {words}
    </Chip>
  );
}
