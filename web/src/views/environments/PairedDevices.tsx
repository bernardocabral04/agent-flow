// One Environment's page, `/environments/<environment>/devices` (ADR 0034,
// pairing step 6): its Machine kind's icon beside its name (ADR 0050), its
// state and version, the devices paired with it with
// Revoke, "Pair another device" with its QR code, and "Remove from this
// device". The Sidebar's Environment name opens it.

import "./environments.css";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import { useHomes } from "../../shell/homes";
import { EnvironmentIcon } from "../../ui/EnvironmentIcon";
import { EnvironmentPanel } from "./EnvironmentPanel";
import { EnvironmentStatus } from "./EnvironmentStatus";
import { environmentStates } from "./environmentState";

export function PairedDevices({ environment }: { environment: EnvironmentId }) {
  const found = environmentStates(useHomes()).find(({ home }) => home.environment === environment);
  if (found === undefined) return <main className="env-page" data-view="devices" />;
  const { home, state } = found;
  return (
    <main className="env-page" data-view="devices" data-environment={environment}>
      <h1 className="env-title">
        <EnvironmentIcon kind={home.row.machineKind} />
        {home.row.name}
      </h1>
      <p className="env-card-meta">
        <code>{environment}</code>
        <EnvironmentStatus state={state} version={home.row.version} />
      </p>
      <EnvironmentPanel row={home.row} state={state} />
    </main>
  );
}
