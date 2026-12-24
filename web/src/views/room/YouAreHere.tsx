// The "you are here" strip (ADR 0007, 0028; CONTEXT "You are here"; User
// Story 23), at the head of the room's dock: the room's ticket between its
// blockers (each done one with a check; "main" when it has none) and what it
// unblocks, then how many other items Require attention in this Environment
// and the jump to the next one. The daemon counts every item and picks the
// jump: the longest-waiting item Bernardo answers on the Board, this effort
// first (ADR 0007); when every other item is answered in T3 there is no
// jump, and the strip says "none on the Board". The strip only draws what is served; the jump
// opens where he acts on the item (`itemPath`, `shell/attentionItems.ts`).
//
// On the phone it is one compact line above the staged items: the ticket
// labels only, and the jump without the next item's words. Ported from
// matt-board's `web/src/views/room/Strip.tsx`.

import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { Strip } from "../../generated/Strip";
import type { StripTicket } from "../../generated/StripTicket";
import { JOIN, PHASE_WORDS } from "../../generated/words";
import { itemPath, itemText } from "../../shell/attentionItems";
import { ShellLink } from "../../shell/ShellLink";
import { Icon } from "../../ui/Icon";
import { useIsPhone } from "../../ui/useIsPhone";

export interface YouAreHereProps {
  readonly environment: EnvironmentId;
  /** The room view's strip. */
  readonly strip: Strip;
}

/** "1 more requires attention", "3 more require attention", or that nothing else does. */
export function countText(count: number): string {
  if (count === 0) return "Nothing else requires attention";
  return `${count} more require${count === 1 ? "s" : ""} attention`;
}

/** Tickets as their labels, each titled with its ticket's title and phase; a done one checked. */
function Tickets({
  tickets,
  empty,
  data,
}: {
  tickets: readonly StripTicket[];
  empty: string;
  data: "data-strip-blocker" | "data-strip-unblock";
}) {
  if (tickets.length === 0) return <span className="strip-none">{empty}</span>;
  return (
    <span className="strip-tickets">
      {tickets.map((t) => (
        <span
          key={t.id}
          className="strip-ticket"
          title={`${t.label} ${t.title}${JOIN}${PHASE_WORDS[t.phase]}`}
          data-phase={t.phase}
          {...{ [data]: t.id }}
        >
          {t.label}
          {t.phase === "done" ? (
            <Icon name="check" size="chip" label={PHASE_WORDS.done} className="strip-done" />
          ) : null}
        </span>
      ))}
    </span>
  );
}

export function YouAreHere({ environment, strip }: YouAreHereProps) {
  const phone = useIsPhone();
  const { ticket, jump } = strip;
  const next = jump === null ? null : ({ environment, item: jump } as const);
  const where = next === null ? "" : itemText(next.item);
  return (
    <nav className={phone ? "strip strip-phone" : "strip"} aria-label="You are here" data-strip="">
      {phone ? null : <span className="strip-where">You are here</span>}
      <span className="strip-line">
        <Tickets tickets={strip.blockers} empty="main" data="data-strip-blocker" />
        <Icon name="arrow-right" size="chip" className="strip-arrow" />
        <span className="strip-here" title={`${ticket.label} ${ticket.title}`} data-strip-here="">
          <span className="strip-here-label">{ticket.label}</span>
          {phone ? null : <span className="strip-here-title">{ticket.title}</span>}
        </span>
        <Icon name="arrow-right" size="chip" className="strip-arrow" />
        {phone ? null : <span className="strip-unblocks-word">unblocks</span>}
        <Tickets tickets={strip.unblocks} empty="nothing" data="data-strip-unblock" />
      </span>
      <span className="strip-attention">
        <span className="strip-count" data-strip-count="">
          {countText(strip.attentionCount)}
          {next === null && strip.attentionCount > 0 ? `${JOIN}none on the Board` : null}
        </span>
        {next === null ? null : (
          <ShellLink
            className="strip-jump"
            to={itemPath(next)}
            aria-label={`Next${JOIN}${where}`}
            title={`Next${JOIN}${where}`}
            data-strip-jump=""
          >
            {phone ? (
              "Next"
            ) : (
              <span className="strip-jump-text">
                Next{JOIN}
                {where}
              </span>
            )}
            <Icon name="chevron-right" />
          </ShellLink>
        )}
      </span>
    </nav>
  );
}
