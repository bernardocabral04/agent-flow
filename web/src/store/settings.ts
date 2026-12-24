// This device's own settings (ADR 0035; spec "Settings"; BST-1): whether it
// takes pushes, and its quiet hours, in the `settings` object store, one row
// keyed "device". They are the device's, not an Environment's: `api/push.ts`
// sends both to every Environment this device pairs with, because
// `push-settings` replaces a device's settings whole and no route reads the
// quiet hours back. No row yet means this device never chose in Settings:
// each Environment's own opt-in (set at pairing) holds until it does.
// The theme stays in localStorage (`theme.ts`), read before the first paint.

import type { QuietHours } from "../generated/QuietHours";
import { done, transact } from "./db";

/** This device's settings. */
export interface DeviceSettings {
  /** It takes pushes, from every Environment it pairs with. */
  optIn: boolean;
  /** Its quiet hours, in its own zone; `null` for none. */
  quietHours: QuietHours | null;
}

/** The one row's key. */
const DEVICE = "device";

/** This device's settings; `undefined` before it ever chose. */
export function getDeviceSettings(): Promise<DeviceSettings | undefined> {
  return transact("settings", "readonly", (tx) =>
    done(tx.objectStore("settings").get(DEVICE) as IDBRequest<DeviceSettings | undefined>),
  );
}

/** Keeps this device's settings. */
export async function putDeviceSettings(settings: DeviceSettings): Promise<void> {
  const row: DeviceSettings = { optIn: settings.optIn, quietHours: settings.quietHours };
  await transact("settings", "readwrite", (tx) =>
    done(tx.objectStore("settings").put(row, DEVICE)),
  );
}
