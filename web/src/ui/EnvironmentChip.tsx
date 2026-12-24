// An effort's Environment (ADR 0031) as a chip: its Machine kind's icon
// (`EnvironmentIcon`, ADR 0050; decorative beside the name) and the name
// Bernardo gave it on this device, from the catalog, on its card, its page and
// its rooms; its id, with `server`, while the catalog has no row for it.
// `data-environment-chip` carries the id.

import { useEnvironments } from "../api/client";
import type { EnvironmentId } from "../generated/EnvironmentId";
import { Chip } from "./Chip";
import { EnvironmentIcon } from "./EnvironmentIcon";

export function EnvironmentChip({ environment }: { readonly environment: EnvironmentId }) {
  const row = useEnvironments()?.find((known) => known.id === environment);
  const name = row?.name ?? environment;
  return (
    <Chip title={`Environment: ${name}`} data-environment-chip={environment}>
      <EnvironmentIcon kind={row?.machineKind} size="chip" />
      {name}
    </Chip>
  );
}
