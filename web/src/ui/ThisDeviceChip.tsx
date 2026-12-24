// "this device" (ADR 0034, pairing step 6): the device in use, among the
// devices paired with an Environment, in the Sidebar's Environments, the
// Environment list and its devices page (CHIP-14). It has no Revoke: "Remove
// from this device" is its way out.

import { Chip } from "./Chip";

export function ThisDeviceChip() {
  return (
    <Chip tone="outline" title="the device you are using" data-device-current="">
      this device
    </Chip>
  );
}
