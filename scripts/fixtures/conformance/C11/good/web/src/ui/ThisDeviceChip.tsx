// "this device", a fixed mark three views show (CHIP-14).
import { Chip } from "./Chip";

export const ThisDeviceChip = () => (
  <Chip tone="outline" title="the device this page runs on" data-this-device="">
    this device
  </Chip>
);
