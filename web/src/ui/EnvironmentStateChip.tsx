// An Environment's state as a chip, where it is not the Offline mark
// (OfflineChip) or a plain live / connecting word (ADR 0005, 0007, 0034;
// ticket 78): a fixed mark three views show, the Sidebar's Environments, the
// Environment list and an Environment's devices page (CHIP-14).
//
// - "pair again" (coral, outlined): a 401 ended this device's pairing,
//   revoked or 30 days unused.
// - "not an Allowed device" (coral, outlined): its gate refused this device.
// - "this device's clock is off" (amber, outlined): it refused this device's
//   proof for its clock; the Environment stays paired. `line` is the daemon's.
//
// "behind" is its own chip (EnvironmentBehindChip).

import type { ChipTone } from "./Chip";
import { Chip } from "./Chip";
import { Icon, type IconName } from "./Icon";

/** The states this chip draws. */
export type EnvironmentChipState = "pair-again" | "forbidden" | "clock";

const WORDS: Readonly<Record<EnvironmentChipState, string>> = {
  "pair-again": "pair again",
  forbidden: "not an Allowed device",
  clock: "this device's clock is off",
};

const MEANINGS: Readonly<Record<EnvironmentChipState, string>> = {
  "pair-again": "its pairing with this device ended (revoked, or 30 days unused): pair again",
  forbidden: "its gate does not know this device as an Allowed device",
  clock: "it refused this device's signature for its clock; set this device's clock",
};

const TONES: Readonly<Record<EnvironmentChipState, ChipTone>> = {
  "pair-again": "error-outline",
  forbidden: "error-outline",
  clock: "waiting-outline",
};

const ICONS: Readonly<Record<EnvironmentChipState, IconName>> = {
  "pair-again": "key-round",
  forbidden: "ban",
  clock: "clock",
};

export interface EnvironmentStateChipProps {
  readonly state: EnvironmentChipState;
  /** The daemon's line, for a clock fault: added to the title. */
  readonly line?: string;
}

export function EnvironmentStateChip({ state, line }: EnvironmentStateChipProps) {
  return (
    <Chip
      tone={TONES[state]}
      title={line === undefined ? MEANINGS[state] : `${MEANINGS[state]}: ${line}`}
      data-environment-state={state}
    >
      <Icon name={ICONS[state]} size="chip" />
      {WORDS[state]}
    </Chip>
  );
}
