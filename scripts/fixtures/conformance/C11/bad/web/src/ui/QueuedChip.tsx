import { Chip } from "./Chip";

/** Named after nothing: the file says QueuedChip. */
export function Queued({ reason }: { readonly reason: string }) {
  return (
    <Chip tone="outline" data-title={reason} data-queued={reason}>
      queued
    </Chip>
  );
}
