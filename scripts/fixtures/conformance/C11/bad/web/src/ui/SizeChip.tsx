import { Chip } from "./Chip";

export function SizeChip({ size }: { readonly size: string }) {
  return <Chip tone="outline">{size}</Chip>;
}
