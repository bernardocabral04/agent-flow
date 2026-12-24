// The Environment list, `/environments` (ADR 0031, 0034; spec "Environments"):
// every Environment this device paired with, each with its Machine kind's
// icon beside its name (ADR 0050), its state, version and
// panel (its devices with Revoke, "Pair another device", "Remove from this
// device"), then how to pair. The router also shows it for a path naming an
// Environment this device has not paired with: a device that is not paired,
// or whose pairing lapsed, sees how to pair.

import "./environments.css";
import { useHomes } from "../../shell/homes";
import { EnvironmentIcon } from "../../ui/EnvironmentIcon";
import { EnvironmentPanel } from "./EnvironmentPanel";
import { EnvironmentStatus } from "./EnvironmentStatus";
import { environmentStates } from "./environmentState";
import { HowToPair } from "./HowToPair";

export function EnvironmentList() {
  const homes = useHomes();
  return (
    <main className="env-page" data-view="environments">
      <h1 className="env-title">Environments</h1>
      {homes.length === 0 ? (
        <p className="env-note" data-environments-none="">
          This device is not paired with any Environment yet.
        </p>
      ) : (
        <ul className="env-cards">
          {environmentStates(homes).map(({ home, state }) => {
            return (
              <li key={home.environment} className="env-card" data-environment={home.environment}>
                <h2 className="env-card-title">
                  <EnvironmentIcon kind={home.row.machineKind} />
                  {home.row.name}
                </h2>
                <p className="env-card-meta">
                  <code>{home.environment}</code>
                  <EnvironmentStatus state={state} version={home.row.version} />
                </p>
                <EnvironmentPanel row={home.row} state={state} />
              </li>
            );
          })}
        </ul>
      )}
      <HowToPair />
    </main>
  );
}
