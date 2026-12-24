// An Environment's Offline chip; a helper beside it is not a second chip.
import { Chip } from "./Chip";

export function offlineText(since: number | null): string {
  return since === null ? "offline" : `offline since ${since}`;
}

export interface OfflineChipProps {
  readonly since: number | null;
}

export function OfflineChip({ since }: OfflineChipProps) {
  return (
    <Chip tone="outline" title="nothing is sent until it is back" data-offline="">
      {offlineText(since)}
    </Chip>
  );
}
