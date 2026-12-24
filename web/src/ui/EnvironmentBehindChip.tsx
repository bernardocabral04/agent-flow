// "behind" (ADR 0034 "Versions"; main's ruling on ticket 78's Q2), beside a
// live Environment's word in the Sidebar's Environments, the Environment list
// and its devices page (CHIP-14): it works, on the protocol before the page's
// or on an older Release than another paired Environment answering now.

import { Chip } from "./Chip";

export function EnvironmentBehindChip() {
  return (
    <Chip
      tone="outline"
      title="it works, on the protocol before the page's or an older Release than another paired Environment: run a Release there"
      data-environment-behind=""
    >
      behind
    </Chip>
  );
}
