// An effort's phase as a chip: which part of the effort is live
// (EFFORT_PHASE_WORDS). Finished reads in teal; every other phase is neutral.

import type { EffortPhase } from "../generated/EffortPhase";
import { EFFORT_PHASE_WORDS } from "../generated/words";
import { Chip } from "./Chip";

const EFFORT_PHASE_MEANINGS: Readonly<Record<EffortPhase, string>> = {
  research: "Research: only research tickets are open",
  decisions: "Decisions: decision tickets and their rooms are open",
  spec: "Spec: every decision is done and no build ticket is recorded yet",
  build: "Build: build tickets are recorded",
  ship: "Ship: its pull request is under way",
  finished: "Finished: its pull request merged",
};

export function EffortPhaseChip({ phase }: { readonly phase: EffortPhase }) {
  return (
    <Chip
      tone={phase === "finished" ? "done" : "default"}
      title={EFFORT_PHASE_MEANINGS[phase]}
      data-effort-phase={phase}
    >
      {EFFORT_PHASE_WORDS[phase]}
    </Chip>
  );
}
