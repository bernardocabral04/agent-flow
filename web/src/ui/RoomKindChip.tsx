// What a room runs (ADR 0049): grilling, an interview, or prototype, an
// interview around a Prototype. A neutral Chip with its Lucide icon and its
// word (ROOM_KIND_WORDS), in the node detail only: the kind is not part of
// the Ticket type and never shows on the node. Nothing when the daemon serves
// no kind (CHIP-3).

import type { RoomKind } from "../generated/RoomKind";
import { ROOM_KIND_WORDS } from "../generated/words";
import { Chip } from "./Chip";
import { Icon, type IconName } from "./Icon";

const ROOM_KIND_ICONS: Readonly<Record<RoomKind, IconName>> = {
  grilling: "circle-question-mark",
  prototype: "app-window",
};

const ROOM_KIND_MEANINGS: Readonly<Record<RoomKind, string>> = {
  grilling: "Grilling: the room interviews you, one decision at a time",
  prototype: "Prototype: the room interviews you around a Prototype you try",
};

export interface RoomKindChipProps {
  readonly kind: RoomKind | null;
}

export function RoomKindChip({ kind }: RoomKindChipProps) {
  // `== null`: a body from an older Release carries no kind at all (API-7).
  if (kind == null) return null;
  return (
    <Chip title={ROOM_KIND_MEANINGS[kind]} data-room-kind={kind}>
      <Icon name={ROOM_KIND_ICONS[kind]} size="chip" />
      {ROOM_KIND_WORDS[kind]}
    </Chip>
  );
}
