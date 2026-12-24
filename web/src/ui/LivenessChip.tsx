// How the T3 reach reads a thread now (ADR 0030), as a chip, in the words of
// LIVENESS_WORDS: in a turn, idle, waiting on you in T3, working in the
// background, stalled, unknown, offline. Waiting on Bernardo reads in amber, a
// turn in blue, stalled in coral; the rest are neutral. Nothing while the
// reach has no reading (scrubbing, a helper, a Legacy effort).

import type { ThreadLiveness } from "../generated/ThreadLiveness";
import { LIVENESS_WORDS } from "../generated/words";
import { Chip, type ChipTone } from "./Chip";

const LIVENESS_TONES: Readonly<Record<ThreadLiveness, ChipTone>> = {
  "in-turn": "working",
  idle: "default",
  prompt: "waiting",
  background: "working",
  stalled: "error",
  unknown: "default",
  offline: "outline",
};

/** What each reading means: the chip's title (CHIP-14). */
const LIVENESS_MEANINGS: Readonly<Record<ThreadLiveness, string>> = {
  "in-turn": "In a turn: the thread is running, starting, queued or preparing a turn",
  idle: "Idle: the thread is idle or completed; a message resumes it",
  prompt:
    "Waiting on you in T3: a request of the thread's, such as a permission prompt, waits for a person in T3",
  background:
    "Idle, working in the background: the thread waits on its own work, with nothing pending for a person",
  stalled:
    "Stalled: the thread failed on an API error (a rate limit, an overload, a provider error) with no later run",
  unknown: "Unknown: the thread failed for a cause the T3 reach cannot read; never guessed",
  offline:
    "Offline: the thread failed for another cause, or was interrupted or cancelled, with no later run; or it is archived or missing",
};

export function LivenessChip({ liveness }: { readonly liveness: ThreadLiveness | null }) {
  if (liveness === null) return null;
  const words = LIVENESS_WORDS[liveness];
  return (
    <Chip
      tone={LIVENESS_TONES[liveness]}
      title={LIVENESS_MEANINGS[liveness]}
      data-liveness={liveness}
    >
      {words}
    </Chip>
  );
}
