// A stand-in for the browser's push service, for Seam 2 (SW-4). Headless
// Chromium refuses every `pushManager.subscribe` ("permission denied"), and a
// real subscription would reach Google's push service anyway. So this init
// script replaces each registration's `pushManager` with a fake that:
//
// - makes a subscription with a fresh P-256 key and auth secret and an
//   endpoint naming the registration's scope, and keeps it across reloads in
//   localStorage (`seam2:push`), as a browser keeps a real one;
// - records every `subscribe` call, its scope, `userVisibleOnly` and
//   `applicationServerKey` (`seam2:push:calls`), for the spec to assert;
// - answers the notification permission the test chose (`granted` by
//   default), because headless Chromium's `Notification.permission` reads
//   `denied` even once Playwright granted it; asked while `default`, it
//   becomes the answer the test chose (`granted` by default).
//
// The registrations themselves are the browser's own: `/sw.js` really
// installs at each scope.

import type { Page } from "@playwright/test";

/** One `subscribe` call, as the fake recorded it. */
export interface SubscribeCall {
  /** The registration's scope, absolute. */
  scope: string;
  userVisibleOnly: boolean;
  /** The `applicationServerKey`, base64url. */
  key: string;
}

/** One subscription the fake holds, by scope. */
export interface FakeSubscription {
  endpoint: string;
  p256dh: string;
  auth: string;
  /** The key it was made with, base64url. */
  key: string;
}

/** The notification permission the fake answers. */
export type FakePermission = "granted" | "default" | "denied";

/** Installs the fake into every page of `page`'s context, before any script runs. */
export async function fakePushService(
  page: Page,
  permission: FakePermission = "granted",
  answer: FakePermission = "granted",
): Promise<void> {
  await page.addInitScript(install, { permission, answer });
}

/** The subscriptions the fake holds now, by scope. */
export function fakeSubscriptions(page: Page): Promise<Record<string, FakeSubscription>> {
  return page.evaluate(() => JSON.parse(localStorage.getItem("seam2:push") ?? "{}"));
}

/** Every `subscribe` call so far. */
export function subscribeCalls(page: Page): Promise<SubscribeCall[]> {
  return page.evaluate(() => JSON.parse(localStorage.getItem("seam2:push:calls") ?? "[]"));
}

/** Each registration's scope and its worker's script, as the browser lists them. */
export function registrations(page: Page): Promise<{ scope: string; script: string | null }[]> {
  return page.evaluate(async () => {
    const container = (navigator as unknown as { serviceWorker: BrowserContainer }).serviceWorker;
    const all = await container.getRegistrations();
    return all
      .map((registration) => ({
        scope: registration.scope,
        script: registration.active?.scriptURL ?? null,
      }))
      .sort((a, b) => a.scope.localeCompare(b.scope));
  });
}

// The browser side, typed by the few members it uses: the test tree compiles
// without the DOM library.
interface BrowserRegistration {
  scope: string;
  active: { scriptURL: string } | null;
}
interface BrowserContainer {
  getRegistrations(): Promise<BrowserRegistration[]>;
}
interface SubscribeOptions {
  userVisibleOnly?: boolean;
  applicationServerKey?: ArrayBuffer | ArrayBufferView | string | null;
}

/** In the page: replaces `ServiceWorkerRegistration.prototype.pushManager` and the permission. */
function install(chosen: { permission: FakePermission; answer: FakePermission }): void {
  let permission = chosen.permission;
  const scope = globalThis as unknown as {
    ServiceWorkerRegistration?: { prototype: object };
    Notification?: object;
  };
  if (scope.Notification !== undefined) {
    Object.defineProperty(scope.Notification, "permission", {
      configurable: true,
      get: () => permission,
    });
    Object.defineProperty(scope.Notification, "requestPermission", {
      configurable: true,
      value: async () => {
        if (permission === "default") permission = chosen.answer;
        return permission;
      },
    });
  }
  const prototype = scope.ServiceWorkerRegistration?.prototype;
  if (prototype === undefined) return;
  const STORE = "seam2:push";
  const CALLS = "seam2:push:calls";
  const read = (name: string, empty: string): unknown =>
    JSON.parse(localStorage.getItem(name) ?? empty);
  const b64url = (bytes: Uint8Array): string =>
    btoa(String.fromCharCode(...bytes))
      .replace(/\+/g, "-")
      .replace(/\//g, "_")
      .replace(/=+$/, "");
  const unb64url = (text: string): Uint8Array => {
    const base64 = text.replace(/-/g, "+").replace(/_/g, "/");
    const raw = atob(base64.padEnd(Math.ceil(base64.length / 4) * 4, "="));
    return Uint8Array.from(raw, (char) => char.charCodeAt(0));
  };
  const bytesOf = (key: SubscribeOptions["applicationServerKey"]): Uint8Array => {
    if (key === undefined || key === null) return new Uint8Array();
    if (typeof key === "string") return unb64url(key);
    if (key instanceof ArrayBuffer) return new Uint8Array(key);
    return new Uint8Array(key.buffer, key.byteOffset, key.byteLength);
  };
  const subscriptionOf = (
    scopeUrl: string,
    held: FakeSubscription,
    userVisibleOnly: boolean,
  ): object => ({
    endpoint: held.endpoint,
    expirationTime: null,
    options: { userVisibleOnly, applicationServerKey: unb64url(held.key).buffer },
    getKey: (name: string) => unb64url(name === "auth" ? held.auth : held.p256dh).buffer,
    toJSON: () => ({
      endpoint: held.endpoint,
      expirationTime: null,
      keys: { p256dh: held.p256dh, auth: held.auth },
    }),
    unsubscribe: async () => {
      const all = read(STORE, "{}") as Record<string, FakeSubscription>;
      delete all[scopeUrl];
      localStorage.setItem(STORE, JSON.stringify(all));
      return true;
    },
  });
  Object.defineProperty(prototype, "pushManager", {
    configurable: true,
    get(this: { scope: string }) {
      const scopeUrl = this.scope;
      return {
        getSubscription: async () => {
          const held = (read(STORE, "{}") as Record<string, FakeSubscription>)[scopeUrl];
          return held === undefined ? null : subscriptionOf(scopeUrl, held, true);
        },
        permissionState: async () => "granted",
        subscribe: async (options: SubscribeOptions = {}) => {
          const key = b64url(bytesOf(options.applicationServerKey));
          const userVisibleOnly = options.userVisibleOnly === true;
          const calls = read(CALLS, "[]") as SubscribeCall[];
          calls.push({ scope: scopeUrl, userVisibleOnly, key });
          localStorage.setItem(CALLS, JSON.stringify(calls));
          if (!userVisibleOnly)
            throw new DOMException("userVisibleOnly is required", "NotAllowedError");
          const pair = await crypto.subtle.generateKey(
            { name: "ECDH", namedCurve: "P-256" },
            true,
            ["deriveBits"],
          );
          const p256dh = b64url(
            new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey)),
          );
          const auth = b64url(crypto.getRandomValues(new Uint8Array(16)));
          const id = b64url(crypto.getRandomValues(new Uint8Array(9)));
          const path = new URL(scopeUrl).pathname.replace(/\/$/, "");
          const held: FakeSubscription = {
            endpoint: `https://push.seam2.test${path}/${id}`,
            p256dh,
            auth,
            key,
          };
          const all = read(STORE, "{}") as Record<string, FakeSubscription>;
          all[scopeUrl] = held;
          localStorage.setItem(STORE, JSON.stringify(all));
          return subscriptionOf(scopeUrl, held, true);
        },
      };
    },
  });
}
