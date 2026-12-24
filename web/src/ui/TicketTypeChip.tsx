// A ticket's Ticket type (ADR 0049; DESIGN "Ticket types", "Type badge"): in
// its own hue (never a state colour), with its Lucide icon. Two looks:
//
// - the Type badge, on a graph node before its id and on the phone's row: the
//   icon alone, in its hue on the 14 % badge tint with the 50 % edge, a
//   `role="img"` whose accessible name and tooltip are its word (the
//   Accessibility floor's exception);
// - the full tag, in the node detail: an outlined, tinted Chip with its icon
//   and its word (TICKET_TYPE_WORDS), its tooltip the type's meaning.
//
// Nothing for a ticket the daemon serves no type for (CHIP-3), nor for a body
// from a Release before the field (API-7: an added field).

import type { TicketType } from "../generated/TicketType";
import { TICKET_TYPE_WORDS } from "../generated/words";
import { Chip } from "./Chip";
import { Icon, type IconName } from "./Icon";

const TICKET_TYPE_ICONS: Readonly<Record<TicketType, IconName>> = {
  research: "telescope",
  build: "hammer",
  domain: "book-open",
  technical: "code-xml",
  experience: "palette",
};

const TICKET_TYPE_MEANINGS: Readonly<Record<TicketType, string>> = {
  research: "Research ticket: facts gathered before a decision",
  build: "Build ticket: code a lane writes",
  domain: "Domain decision: what the product does, its rules, terms and users",
  technical: "Technical decision: how it is built",
  experience:
    "Experience decision: how it looks and feels, its brand, design system, flows and wording",
};

export interface TicketTypeChipProps {
  readonly type: TicketType | null;
  /** The Type badge (icon, no word) instead of the full tag. */
  readonly badge?: boolean;
}

export function TicketTypeChip({ type, badge = false }: TicketTypeChipProps) {
  // `== null`: a body from an older Release carries no type at all (API-7).
  if (type == null) return null;
  const word = TICKET_TYPE_WORDS[type];
  const icon = <Icon name={TICKET_TYPE_ICONS[type]} size="chip" />;
  return badge ? (
    <span
      className={`type-badge type-badge-${type}`}
      role="img"
      aria-label={word}
      title={word}
      data-ticket-type={type}
      data-type-badge=""
    >
      {icon}
    </span>
  ) : (
    <Chip tone={`type-${type}`} title={TICKET_TYPE_MEANINGS[type]} data-ticket-type={type}>
      {icon}
      {word}
    </Chip>
  );
}
