// Home's Settled shelf (ADR 0028, 0031, 0032, 0044): every Environment's
// efforts put away (settled, abandoned, or Legacy), in each Environment's
// served order, collapsed until Bernardo opens it. Its toggle carries the
// count. Each row opens its effort; a Legacy effort carries the `matt-board`
// chip and no Environment chip (it belongs to none), an abandoned one the
// abandoned chip. It keeps the glyph the Archive used.

import { useState } from "react";
import { SETTLED_SHELF } from "../../generated/words";
import { pathOf } from "../../router";
import { effortName, type SettledRow } from "../../shell/efforts";
import { ShellLink } from "../../shell/ShellLink";
import { AbandonedChip } from "../../ui/AbandonedChip";
import { Button } from "../../ui/Button";
import { Count } from "../../ui/Count";
import { EnvironmentChip } from "../../ui/EnvironmentChip";
import { Icon } from "../../ui/Icon";
import { LegacyChip } from "../../ui/LegacyChip";

export function SettledShelf({ rows }: { rows: readonly SettledRow[] }) {
  const [open, setOpen] = useState(false);
  return (
    <section
      className="home-section home-settled"
      aria-label={SETTLED_SHELF}
      data-home-settled-shelf=""
    >
      <h2 className="home-settled-h">
        <Button
          variant="ghost"
          className="home-settled-toggle"
          aria-expanded={open}
          aria-controls="home-settled-list"
          onClick={() => setOpen((was) => !was)}
          data-home-settled-toggle=""
        >
          <Icon name={open ? "chevron-down" : "chevron-right"} />
          <Icon name="archive" />
          <span>{SETTLED_SHELF}</span>
          <Count n={rows.length} />
        </Button>
      </h2>
      {open ? (
        <ul className="home-settled-list" id="home-settled-list">
          {rows.length === 0 ? <li className="home-quiet">Nothing is settled</li> : null}
          {rows.map(({ environment, settled }) => (
            <li key={`${environment}/${settled.effort}`}>
              <ShellLink
                className="home-settled-row"
                to={pathOf({ view: "effort", environment, effort: settled.effort })}
                data-home-settled={`${environment}/${settled.effort}`}
              >
                <span className="home-settled-name">{effortName(settled)}</span>
                {settled.flags.legacy ? <LegacyChip /> : null}
                {settled.flags.abandoned === null ? null : (
                  <AbandonedChip abandoned={settled.flags.abandoned} />
                )}
                {settled.environment === null ? null : (
                  <EnvironmentChip environment={settled.environment} />
                )}
              </ShellLink>
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}
