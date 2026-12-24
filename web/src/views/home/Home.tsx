// Home (VW-1; ADR 0028, 0031, 0032; spec "Home"): the efforts of every paired
// Environment in one list, then the broken ones, then the Settled shelf,
// collapsed.
// The Mac and the phone show the same: the phone's home is the efforts too,
// in one column, with the Sidebar in the drawer.
//
// - It reads each Environment's home through the shell's `useHomes` (VW-2:
//   `useModel(environment, { route: "home" })`, the fetch the Sidebar
//   shares), so home and the Sidebar always show the same set.
// - The order is the compiler's. Each Environment serves its efforts in it
//   (the effort with the longest-waiting item first, then the others that
//   need Bernardo, then working, then finished), and `mergeEfforts` keeps it
//   across Environments; home never sorts them itself.
// - Home starts with Agent Flow efforts only: Legacy efforts (ADR 0032) sit
//   on the Settled shelf, which is collapsed, with the `matt-board` chip;
//   settled and abandoned ones sit there too.
// - An Offline environment's efforts show the last state this device saw,
//   from the browser store, with "offline since …" on each (VW-4); the mark
//   holds through the client's retries (`homes.tsx`). An Environment this
//   device never saw online has nothing here: it shows only as its Sidebar
//   line.
// - An Environment that refused its home says so with Try again, in place of
//   its efforts; the other Environments' efforts still show.
//
// Ported from matt-board's `web/src/views/home/`, rewritten for efforts
// first: ADR 0028 retires its Requires-attention table and the phone's next
// item, and ticket 22 retires Next for you, so each effort's card carries its
// own waiting items instead.

import "./home.css";
import { useState } from "react";
import { useEnvironments } from "../../api/client";
import { useModel } from "../../api/useModel";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import { pathOf } from "../../router";
import { mergeBroken, mergeEfforts, mergeSettled } from "../../shell/efforts";
import { type EnvironmentHome, useHomes } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { Button } from "../../ui/Button";
import { EnvironmentChip } from "../../ui/EnvironmentChip";
import { Icon } from "../../ui/Icon";
import { useIsPhone } from "../../ui/useIsPhone";
import { BrokenCard, HomeCard } from "./HomeCard";
import { SettledShelf } from "./Settled";

export function Home() {
  const homes = useHomes();
  const phone = useIsPhone();
  const byEnvironment = new Map(homes.map((h) => [h.environment, h]));
  const efforts = mergeEfforts(homes);
  const broken = mergeBroken(homes);
  const settled = mergeSettled(homes);
  // Still loading: the catalog, or an Environment's first answer (one Offline,
  // or never seen, with no last state is not loading: it has nothing to show).
  const catalog = useEnvironments();
  const loading =
    catalog === null ||
    homes.some(
      (h) =>
        h.home === undefined &&
        h.offline === null &&
        (h.connection === null || h.connection.kind === "connecting"),
    );

  return (
    <main className={phone ? "home home-phone" : "home"} data-view="home" aria-label="Home">
      <section className="home-section" aria-labelledby="home-efforts-h" data-home-efforts="">
        <h2 className="home-label" id="home-efforts-h">
          Efforts
        </h2>
        {homes.map((h) => (
          <Refusal key={h.environment} environment={h.environment} />
        ))}
        {efforts.length === 0 && broken.length === 0 ? (
          <Empty homes={homes} loading={loading} />
        ) : (
          <div className="home-cards">
            {efforts.map(({ environment, card }) => {
              const at = byEnvironment.get(environment);
              return (
                <HomeCard
                  key={`${environment}/${card.effort}`}
                  environment={environment}
                  card={card}
                  now={at?.home?.now ?? card.lastWriteAt}
                  offline={at?.offline ?? null}
                />
              );
            })}
            {broken.map(({ environment, broken: b }) => (
              <BrokenCard
                key={`${environment}/${b.effort}`}
                environment={environment}
                broken={b}
                offline={byEnvironment.get(environment)?.offline ?? null}
              />
            ))}
          </div>
        )}
      </section>
      <SettledShelf rows={settled} />
    </main>
  );
}

/** What home says with no efforts to show. */
function Empty({ homes, loading }: { homes: readonly EnvironmentHome[]; loading: boolean }) {
  if (loading) {
    return (
      <p className="home-quiet" role="status" data-home-empty="loading">
        Loading…
      </p>
    );
  }
  if (homes.length === 0) {
    return (
      <p className="home-quiet" data-home-empty="no-environment">
        No Environment is paired with this device yet.{" "}
        <ShellLink to={pathOf({ view: "environments" })}>See how to pair one</ShellLink>
      </p>
    );
  }
  return (
    <p className="home-quiet" role="status" data-home-empty="none">
      No efforts yet
    </p>
  );
}

/**
 * An Environment's refused home, with Try again. It reads the same entry the
 * shell shows (one fetch), for the refusal `useHomes` does not carry.
 */
function Refusal({ environment }: { environment: EnvironmentId }) {
  const model = useModel(environment, { route: "home" });
  const [retrying, setRetrying] = useState(false);
  if (model.refusal === undefined) return null;
  const retry = (): void => {
    setRetrying(true);
    void model.refresh().finally(() => setRetrying(false));
  };
  return (
    <div className="home-notice" role="alert" data-home-refused={environment}>
      <Icon name="triangle-alert" />
      <EnvironmentChip environment={environment} />
      <span>
        {model.data === undefined ? "Home did not load" : "Not refreshed"}: {model.refusal.error}
      </span>
      <Button size="sm" onClick={retry} disabled={retrying} aria-busy={retrying} data-home-retry="">
        <Icon name="refresh-cw" />
        Try again
      </Button>
    </div>
  );
}
