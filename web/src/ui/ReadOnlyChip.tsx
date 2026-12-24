// Why a room's Cards are read-only, as an outlined chip with a lock: resolved,
// dropped, the effort is finished, or a matt-board effort (READ_ONLY_WORDS);
// and a thread that answers to its launcher, opened in T3 (ThreadReadOnlyChip).

import type { ReadOnlyReason } from "../generated/ReadOnlyReason";
import { READ_ONLY_WORDS } from "../generated/words";
import { Chip } from "./Chip";
import { Icon } from "./Icon";

/** What each reason means: the chip's title (CHIP-14). */
const READ_ONLY_MEANINGS: Readonly<Record<ReadOnlyReason, string>> = {
  resolved: "Read-only: the room's Record resolved its decision",
  dropped: "Read-only: its ticket was dropped",
  finished:
    "Read-only: the effort is Finished, its pull request merged; it stays readable and replayable",
  legacy:
    "Read-only: a matt-board effort, read on this Board after the Cutover, read-only for good",
};

export function ReadOnlyChip({ reason }: { readonly reason: ReadOnlyReason | null }) {
  if (reason === null) return null;
  const words = READ_ONLY_WORDS[reason];
  return (
    <Chip tone="outline" title={READ_ONLY_MEANINGS[reason]} data-read-only={reason}>
      <Icon name="lock" size="chip" />
      {words}
    </Chip>
  );
}

/** What the T3 lock means: the chip's title (CHIP-14). */
const THREAD_READ_ONLY_MEANING = "Read-only: this thread answers to its launcher, not to you";

/**
 * A thread that answers to its launcher (a lane's, an Orch's, a Reviewer's),
 * opened in T3: the same outlined chip with a lock, "read-only".
 */
export function ThreadReadOnlyChip() {
  return (
    <Chip tone="outline" title={THREAD_READ_ONLY_MEANING} data-t3-lock="">
      <Icon name="lock" size="chip" />
      read-only
    </Chip>
  );
}
