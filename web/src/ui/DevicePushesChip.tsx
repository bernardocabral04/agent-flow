// What an Environment holds of a device's pushes (ADR 0035; PSH-6) as a chip:
// on, off, or off because its subscription expired (a Web Push answered 404
// or 410), which the words of `words.ts` name (`PUSHES_OFF_EXPIRED`).

import type { DevicePushes } from "../generated/DevicePushes";
import { PUSHES_OFF_EXPIRED } from "../generated/words";
import { Chip, type ChipTone } from "./Chip";

const DEVICE_PUSHES_WORDS: Readonly<Record<DevicePushes, string>> = {
  on: "pushes on",
  off: "pushes off",
  expired: PUSHES_OFF_EXPIRED,
};

const DEVICE_PUSHES_TONES: Readonly<Record<DevicePushes, ChipTone>> = {
  on: "default",
  off: "outline",
  expired: "waiting-outline",
};

const DEVICE_PUSHES_MEANINGS: Readonly<Record<DevicePushes, string>> = {
  on: "This Environment pushes to the device",
  off: "This Environment does not push to the device",
  expired:
    "The push service dropped the device's subscription: it subscribes again the next time it opens the Board",
};

export function DevicePushesChip({ pushes }: { readonly pushes: DevicePushes }) {
  return (
    <Chip
      tone={DEVICE_PUSHES_TONES[pushes]}
      title={DEVICE_PUSHES_MEANINGS[pushes]}
      data-device-pushes={pushes}
    >
      {DEVICE_PUSHES_WORDS[pushes]}
    </Chip>
  );
}
