// A Card's shown state (ADR 0003, 0046; CHIP-14), as a chip: its status, or
// `sent` while a Send the room has not handled carries it (no Card status: the
// daemon serves it from the Send log). Open and reopened wait on Bernardo
// (amber), sent is working blue, answered is teal with its check, deferred is
// neutral.

import type { CardStatus } from "../generated/CardStatus";
import { CARD_SENT } from "../generated/words";
import { Chip, type ChipTone } from "./Chip";
import { Icon } from "./Icon";

/** What a Card's chip shows: its status, or sent. */
export type CardShownState = CardStatus | "sent";

const CARD_STATE_WORDS: Readonly<Record<CardShownState, string>> = {
  open: "open",
  answered: "answered",
  deferred: "deferred",
  reopened: "reopened",
  sent: CARD_SENT,
};

const CARD_STATE_TONES: Readonly<Record<CardShownState, ChipTone>> = {
  open: "waiting",
  answered: "done",
  deferred: "default",
  reopened: "waiting",
  sent: "working",
};

const CARD_STATE_MEANINGS: Readonly<Record<CardShownState, string>> = {
  open: "Open: waits for your answer",
  answered: "Answered",
  deferred: "Deferred: you put it off for later",
  reopened: "Reopened: asked again",
  sent: "Sent: your answer is on its way to the room, or with it, and it has not handled it yet",
};

export function CardStatusChip({ status }: { readonly status: CardShownState }) {
  return (
    <Chip
      tone={CARD_STATE_TONES[status]}
      title={CARD_STATE_MEANINGS[status]}
      data-card-status={status}
    >
      {status === "answered" ? <Icon name="check" /> : null}
      {CARD_STATE_WORDS[status]}
    </Chip>
  );
}
