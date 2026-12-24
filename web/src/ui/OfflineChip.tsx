// An Offline environment's mark (ADR 0031, 0034; CONTEXT "Offline
// environment"): "offline since …", the last time this device reached it, on
// its efforts, its Sidebar line and its items; "offline, not yet seen on this
// device" when it never was. With `needsRelease`, the reason:
// its Agent Flow is too old to talk to the Board.

import type { EpochMs } from "../generated/EpochMs";
import { Chip } from "./Chip";
import { Icon } from "./Icon";
import { timeText } from "./time";

export interface OfflineChipProps {
  /** When this device last reached it; `null` when it never did. */
  readonly since: EpochMs | null;
  /** Offline because it needs a Release. */
  readonly needsRelease?: boolean;
}

/** The chip's words. */
export function offlineText(since: EpochMs | null, needsRelease = false): string {
  if (needsRelease) return "offline: needs a Release";
  return since === null
    ? "offline, not yet seen on this device"
    : `offline since ${timeText(since)}`;
}

export function OfflineChip({ since, needsRelease = false }: OfflineChipProps) {
  const text = offlineText(since, needsRelease);
  return (
    <Chip
      tone="outline"
      title={`${text}: nothing is sent until it is back`}
      data-offline={needsRelease ? "needs-release" : "unreachable"}
    >
      <Icon name="wifi-off" size="chip" />
      {text}
    </Chip>
  );
}
