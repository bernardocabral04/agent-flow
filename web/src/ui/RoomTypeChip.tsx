// A room's type (ADR 0013; DESIGN "Room types") as a chip: what the room
// decides, in its own hue (never a state colour), outlined and tinted, with
// its Lucide icon and its word (ROOM_TYPE_WORDS). Nothing for a room whose
// Record names no type.

import type { RoomType } from "../generated/RoomType";
import { ROOM_TYPE_WORDS } from "../generated/words";
import { Chip } from "./Chip";
import { Icon, type IconName } from "./Icon";

const ROOM_TYPE_ICONS: Readonly<Record<RoomType, IconName>> = {
  domain: "book-open",
  technical: "code-xml",
  experience: "palette",
};

const ROOM_TYPE_MEANINGS: Readonly<Record<RoomType, string>> = {
  domain: "Domain room: what the product does, its rules, terms and users",
  technical: "Technical room: how it is built",
  experience:
    "Experience room: how it looks and feels, its brand, design system, flows and wording",
};

export interface RoomTypeChipProps {
  readonly type: RoomType | null;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
}

export function RoomTypeChip({ type, node = false }: RoomTypeChipProps) {
  if (type === null) return null;
  return (
    <Chip tone={`type-${type}`} node={node} title={ROOM_TYPE_MEANINGS[type]} data-room-type={type}>
      <Icon name={ROOM_TYPE_ICONS[type]} size="chip" />
      {ROOM_TYPE_WORDS[type]}
    </Chip>
  );
}
