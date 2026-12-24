import { Chip } from "./Chip";

export function ReadOnlyChip({ reason }: { readonly reason: string }) {
  return (
    <Chip tone="outline" title="Read-only" data-read-only={reason}>
      read-only
    </Chip>
  );
}

export function ThreadReadOnlyChip() {
  return (
    <Chip tone="outline" title="answers to its launcher" data-t3-lock="">
      read-only
    </Chip>
  );
}
