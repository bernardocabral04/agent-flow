// Seam 2 helpers shared by push.spec.ts and settings.spec.ts (ticket 79): what
// each test daemon keeps of this browser's push settings, the requests it
// answered, each Environment's VAPID key, Settings' controls, and the choice
// this device keeps.

import { createECDH } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, type TestEnvironment } from "../../fixture.ts";
import { fakeSubscriptions } from "./fake-push.ts";

/** The zone the browser runs in, which its quiet hours name. */
export const ZONE = "Europe/Lisbon";

/** An Environment's VAPID public key, derived from the private key its daemon made (PSH-4). */
export function vapidKey(environment: TestEnvironment): string {
  const file = JSON.parse(readFileSync(join(environment.configDir, "vapid.json"), "utf8")) as {
    privateKey: string;
  };
  const ecdh = createECDH("prime256v1");
  ecdh.setPrivateKey(Buffer.from(file.privateKey, "base64url"));
  return ecdh.getPublicKey().toString("base64url");
}

/** What `environment`'s daemon keeps of this browser's push settings. */
export interface Kept {
  optIn: boolean;
  subscription: { endpoint: string; keys: { p256dh: string; auth: string } } | null;
  quietHours: { from: string; to: string; zone: string } | null;
}

/** This browser's push settings as `environment` keeps them; `undefined` before any. */
export function kept(environment: TestEnvironment): Kept | undefined {
  try {
    const file = JSON.parse(
      readFileSync(join(environment.stateDir, "push-settings.json"), "utf8"),
    ) as { devices: Record<string, { settings: Kept }> };
    return file.devices[environment.device.id]?.settings;
  } catch {
    return undefined;
  }
}

/**
 * What `environment` keeps of the one device whose push settings it holds: a
 * browser that paired through the page, under a key the page made.
 */
export function keptOnly(environment: TestEnvironment): Kept | undefined {
  try {
    const file = JSON.parse(
      readFileSync(join(environment.stateDir, "push-settings.json"), "utf8"),
    ) as { devices: Record<string, { settings: Kept }> };
    const all = Object.values(file.devices);
    return all.length === 1 ? all[0]?.settings : undefined;
  } catch {
    return undefined;
  }
}

/** Writes what `environment` keeps of this browser's push settings, as its daemon would. */
export function keepOn(environment: TestEnvironment, settings: Kept, expired = false): void {
  writeFileSync(
    join(environment.stateDir, "push-settings.json"),
    JSON.stringify({ devices: { [environment.device.id]: { settings, expired } } }),
    { mode: 0o600 },
  );
}

/** The `push-settings` requests `environment`'s daemon answered. */
export function sent(environment: TestEnvironment): Kept[] {
  return environment
    .passed()
    .filter((entry) => entry.method === "POST" && entry.url === "/api/push-settings")
    .filter((entry) => entry.status === 200)
    .map((entry) => JSON.parse(entry.body) as Kept);
}

/** An Environment's registration scope on `site`. */
export const scope = (site: string, environment: TestEnvironment): string =>
  `${site}/push/${environment.id}/`;

export const toggle = (page: Page) => page.locator("[data-settings-pushes]");
export const envLine = (page: Page, environment: TestEnvironment) =>
  page.locator(`[data-settings-environment="${environment.id}"]`);
export const quietForm = (page: Page) => page.locator("[data-settings-quiet]");

/** One of the two choices Settings offers a device that never chose. */
export const choice = (page: Page, on: boolean) =>
  page.locator(`[data-settings-choose="${on ? "on" : "off"}"]`);

/**
 * Turns this device's pushes on or off in Settings (one of its two choices
 * while it never chose), and waits until every Environment took it.
 */
export async function setPushes(page: Page, on: boolean): Promise<void> {
  await expect(toggle(page).or(choice(page, on))).toBeEnabled();
  if (await choice(page, on).isVisible()) {
    await choice(page, on).click();
  } else {
    await toggle(page).setChecked(on);
  }
  await expect(page.locator('[data-settings-pushes-sent="all"]')).toBeVisible();
  await expect(toggle(page)).toBeChecked({ checked: on });
}

/** Sets this device's quiet hours in Settings (`null` for none) and saves them. */
export async function saveQuietHours(
  page: Page,
  span: { from: string; to: string } | null,
): Promise<void> {
  const form = quietForm(page);
  await form.locator("[data-settings-quiet-on]").setChecked(span !== null);
  if (span !== null) {
    await form.locator("[data-settings-quiet-from]").fill(span.from);
    await form.locator("[data-settings-quiet-to]").fill(span.to);
  }
  await form.locator("[data-settings-quiet-save]").click();
}

/** What this device's subscription for `environment` is, as the fake push service holds it. */
export async function heldFor(page: Page, site: string, environment: TestEnvironment) {
  const held = (await fakeSubscriptions(page))[scope(site, environment)];
  return held === undefined
    ? undefined
    : { endpoint: held.endpoint, keys: { p256dh: held.p256dh, auth: held.auth } };
}

/** This device's settings as the page keeps them (`store/settings.ts`). */
export interface DeviceChoice {
  optIn: boolean;
  quietHours: { from: string; to: string; zone: string } | null;
}

/**
 * Keeps `settings` as this device's in the page's store, as a device that
 * chose them (at pairing, or in Settings) holds them, then opens `path` anew.
 * Call it once the page made its store (after `openPaired`).
 */
export async function chooseOn(
  page: Page,
  site: string,
  path: string,
  settings: DeviceChoice,
): Promise<void> {
  await page.evaluate(async (row) => {
    const { indexedDB } = globalThis as unknown as {
      indexedDB: {
        open(name: string): {
          result: {
            transaction(
              names: string[],
              mode: "readwrite",
            ): {
              objectStore(name: string): { put(value: unknown, key: string): unknown };
              oncomplete: (() => void) | null;
              onerror: (() => void) | null;
            };
            close(): void;
          };
          onsuccess: (() => void) | null;
          onerror: (() => void) | null;
        };
      };
    };
    await new Promise<void>((resolve, reject) => {
      const request = indexedDB.open("agent-flow");
      request.onsuccess = () => {
        const db = request.result;
        const transaction = db.transaction(["settings"], "readwrite");
        transaction.objectStore("settings").put(row, "device");
        transaction.oncomplete = () => {
          db.close();
          resolve();
        };
        transaction.onerror = () => reject(new Error("the settings were not kept"));
      };
      request.onerror = () => reject(new Error("the store did not open"));
    });
  }, settings);
  await page.goto(`${site}${path}`);
}

/** The chip an Environment's line in Settings shows of this device's pushes. */
export const envChip = (page: Page, environment: TestEnvironment) =>
  envLine(page, environment).locator("[data-device-pushes]");
