// One of main's asks, by kind (ADR 0026, 0028), as a chip: FYI, hard stop,
// Consent ask, Secret Card or PR (ASK_KIND_WORDS). A hard stop reads in amber;
// a Consent ask is outlined in amber, the hold it needs; the others are
// neutral.

import type { AskKind } from "../generated/AskKind";
import { ASK_KIND_WORDS } from "../generated/words";
import { Chip, type ChipTone } from "./Chip";

const ASK_KIND_TONES: Readonly<Record<AskKind, ChipTone>> = {
  fyi: "default",
  "hard-stop": "waiting",
  consent: "waiting-outline",
  secret: "default",
  pr: "default",
};

const ASK_KIND_MEANINGS: Readonly<Record<AskKind, string>> = {
  fyi: "FYI: main tells you something and goes on",
  "hard-stop": "Hard stop: the ticket it names waits for your answer",
  consent: "Consent ask: the yes lets main do something hard to undo; hold to allow",
  secret: "Secret Card: a value kept in a file only you can read",
  pr: "PR: the pull request is yours to merge",
};

export function AskKindChip({ kind }: { readonly kind: AskKind }) {
  return (
    <Chip tone={ASK_KIND_TONES[kind]} title={ASK_KIND_MEANINGS[kind]} data-ask-kind={kind}>
      {ASK_KIND_WORDS[kind]}
    </Chip>
  );
}
