// Pushes on this device (SW-2; ADR 0035, 0039). The only code that touches
// `navigator.serviceWorker` (check C6).
//
// - There is one service worker registration per Environment: `/sw.js` at
//   scope `/push/<environment>/`, holding that Environment's one push
//   subscription, made with its VAPID public key and `userVisibleOnly: true`.
// - The key comes from `push-settings` itself: every call answers it, so a
//   device sends what it has (a subscription or none), reads the key, and
//   subscribes and sends again only when it has no subscription for that key.
// - `push-settings` replaces this device's settings whole, so every call
//   carries the opt-in, the subscription and the quiet hours together. The
//   opt-in and the quiet hours are the device's, one choice for every
//   Environment it pairs with (`store/settings.ts`): made once, at its first
//   pairing (`choosePushes`), and changed in Settings. A device paired before
//   it kept a choice has none until it chooses in Settings; until then each
//   Environment keeps the opt-in it was paired with (its `devices` says it of
//   this device), and no Environment's opt-in changes another's.
// - `startPushes` brings each online Environment in step with those settings
//   once per connection: on, it subscribes once notifications are allowed (a
//   new key or a dropped subscription gets a new one); off, its scope is
//   unregistered. An Offline environment gets them when it is back, from
//   a browser that takes no pushes (an iPhone's tab) too: every Environment
//   keeps the device's opt-in and quiet hours, whatever this browser can do.
//   It also moves the page to the link a notification's click hands it
//   (`sw/sw.ts`), and answers that it did, or the worker opens the link itself.
// - The browser's other tabs hear that the settings changed (`tabs`), and read
//   them again (`useDeviceSettings`).
// - A change waits for a `hello` in flight before it says which Environments
//   took it: one still connecting is not an Offline one.
// - When an Environment is forgotten (BST-6), `store/environments.ts` calls
//   `unregister`, which drops its scope in turn, without waiting for it (a
//   forget can come from inside a sync).
// - Every change to the registrations runs in turn (`inTurn`): a sync, a
//   Settings change and a forget never interleave.

import { useSyncExternalStore } from "react";
import type { DevicePushes } from "../generated/DevicePushes";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { PushSettingsRequest } from "../generated/PushSettingsRequest";
import type { PushSubscription as WireSubscription } from "../generated/PushSubscription";
import type { QuietHours } from "../generated/QuietHours";
import { type DeviceSettings, getDeviceSettings, putDeviceSettings } from "../store/settings";
import { allClients, type EnvironmentClient, onCatalog, Refused } from "./client";

/** The service worker's URL (SW-1). */
export const WORKER_URL = "/sw.js";

/** What the worker posts to the window it focuses on a notification's click. */
const OPEN_KIND = "agent-flow:open";

/** The path prefix of every registration's scope. */
const SCOPE_PREFIX = "/push/";

/** `environment`'s registration scope, a path. */
export function scopeOf(environment: EnvironmentId): string {
  return `${SCOPE_PREFIX}${encodeURIComponent(environment)}/`;
}

/** Whether this browser can take pushes at all (an iPhone only once the page is on its home screen). */
export function pushSupported(): boolean {
  return (
    typeof navigator !== "undefined" &&
    "serviceWorker" in navigator &&
    typeof PushManager !== "undefined" &&
    typeof Notification !== "undefined"
  );
}

/** Where this device stands on showing notifications. */
export type Permission = "unsupported" | "granted" | "default" | "denied";

/** This device's notification permission, `unsupported` when it takes no pushes. */
export function permission(): Permission {
  return pushSupported() ? Notification.permission : "unsupported";
}

/** The device never chose whether it takes pushes, so nothing it holds can be sent yet. */
export class NotChosen extends Error {
  constructor() {
    super("this device has not chosen whether it takes pushes");
    this.name = "NotChosen";
  }
}

/** Notifications were not allowed, so no subscription was made. */
export class NotAllowed extends Error {
  constructor(readonly permission: Permission) {
    super(`notifications are ${permission === "denied" ? "blocked" : "not allowed"}`);
    this.name = "NotAllowed";
  }
}

// --- Registrations --------------------------------------------------------

/** The absolute scope URL a registration reports for `environment`. */
function scopeHref(environment: EnvironmentId): string {
  return new URL(scopeOf(environment), location.origin).href;
}

/** `environment`'s registration on this device, if it has one. */
async function registrationOf(
  environment: EnvironmentId,
): Promise<ServiceWorkerRegistration | undefined> {
  const href = scopeHref(environment);
  const registrations = await navigator.serviceWorker.getRegistrations();
  return registrations.find((registration) => registration.scope === href);
}

/** `registration` once its worker is active (a subscription needs one). */
async function activated(
  registration: ServiceWorkerRegistration,
): Promise<ServiceWorkerRegistration> {
  const worker = registration.installing ?? registration.waiting;
  if (registration.active !== null && worker === null) return registration;
  if (worker === null) throw new Error("the service worker did not install");
  await new Promise<void>((resolve, reject) => {
    const check = (): void => {
      if (worker.state === "activated") resolve();
      else if (worker.state === "redundant")
        reject(new Error("the service worker did not install"));
    };
    worker.addEventListener("statechange", check);
    check();
  });
  return registration;
}

/** `environment`'s registration, made now if it has none, once active. */
async function register(environment: EnvironmentId): Promise<ServiceWorkerRegistration> {
  const found = await registrationOf(environment);
  const registration =
    found ??
    (await navigator.serviceWorker.register(WORKER_URL, {
      scope: scopeOf(environment),
      updateViaCache: "none",
    }));
  return activated(registration);
}

/**
 * Drops `environment`'s push registration on this device: its subscription,
 * then its scope. Nothing when it has none, or the browser takes no pushes.
 * The drop takes its turn behind any change already running (`inTurn`), so a
 * sync under way cannot register the scope again after it; but it settles at
 * once, without waiting for that turn: the forget that calls it can run from
 * inside a sync (a 401 on the sync's own `devices` read), and waiting would
 * hold the queue on itself.
 */
export function unregister(environment: EnvironmentId): Promise<void> {
  void inTurn(() => dropScope(environment)).catch(() => undefined);
  return Promise.resolve();
}

/** `unregister`'s work, for a task already in its turn. */
async function dropScope(environment: EnvironmentId): Promise<void> {
  if (!pushSupported()) return;
  const registration = await registrationOf(environment);
  if (registration === undefined) return;
  try {
    await (await registration.pushManager.getSubscription())?.unsubscribe();
  } finally {
    await registration.unregister();
  }
}

// --- Subscriptions ----------------------------------------------------------

/** A browser subscription as `push-settings` takes it. */
function wire(subscription: PushSubscription): WireSubscription {
  const { endpoint, keys } = subscription.toJSON();
  return {
    endpoint: endpoint ?? subscription.endpoint,
    keys: { p256dh: keys?.p256dh ?? "", auth: keys?.auth ?? "" },
  };
}

/** The bytes of a base64url string (no padding). */
function bytesOf(base64url: string): Uint8Array<ArrayBuffer> {
  const base64 = base64url.replace(/-/g, "+").replace(/_/g, "/");
  const text = atob(base64.padEnd(Math.ceil(base64.length / 4) * 4, "="));
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return bytes;
}

/** Whether `subscription` was made with `key`. */
function madeWith(subscription: PushSubscription, key: Uint8Array): boolean {
  const own = subscription.options.applicationServerKey;
  if (own === null) return false;
  const bytes = new Uint8Array(own);
  return bytes.length === key.length && bytes.every((byte, i) => byte === key[i]);
}

/** Sends this device's settings to `client`'s Environment; answers its VAPID public key. */
async function send(
  client: EnvironmentClient,
  body: PushSettingsRequest,
): Promise<Uint8Array<ArrayBuffer>> {
  const { vapidPublicKey } = await client.call("push-settings", { body });
  return bytesOf(vapidPublicKey);
}

/**
 * Makes sure `client`'s Environment holds this device's subscription for its
 * key: registers the scope, sends the subscription it has (or none), and, when
 * that one was not made with the Environment's key, subscribes anew and sends
 * the new one. With `expired` (the Environment's push service dropped the one
 * this browser holds, PSH-6), that one is let go first. Notifications must
 * already be allowed.
 */
async function subscribe(
  client: EnvironmentClient,
  quietHours: QuietHours | null,
  expired: boolean,
): Promise<void> {
  const registration = await register(client.id);
  let had = await registration.pushManager.getSubscription();
  if (had !== null && expired) {
    await had.unsubscribe();
    had = null;
  }
  const key = await send(client, {
    optIn: true,
    subscription: had === null ? null : wire(had),
    quietHours,
  });
  if (had !== null && madeWith(had, key)) return;
  await had?.unsubscribe();
  const made = await registration.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: key,
  });
  await send(client, { optIn: true, subscription: wire(made), quietHours });
}

/**
 * Asks for the permission to show notifications, when it is not given yet.
 * Call it first thing in a tap's handler: an iPhone asks only from a tap.
 */
export async function allowNotifications(): Promise<Permission> {
  if (!pushSupported()) return "unsupported";
  if (Notification.permission !== "default") return Notification.permission;
  return Notification.requestPermission();
}

// --- This device's settings, sent to every Environment ------------------------

/** The device's settings as this page last read or kept them; `null` before the first read. */
let known: DeviceSettings | undefined | null = null;
const settingsListeners = new Set<() => void>();

function publish(settings: DeviceSettings | undefined): void {
  known = settings;
  for (const listener of settingsListeners) listener();
}

/** Tells this browser's other tabs that the settings changed. It carries nothing: the store has them. */
const tabs = new BroadcastChannel("agent-flow:settings");
tabs.onmessage = () => {
  void getDeviceSettings().then(publish, () => undefined);
};

/** Keeps `settings` as this device's, and tells whoever reads them (`useDeviceSettings`), in every tab. */
async function keep(settings: DeviceSettings): Promise<void> {
  await putDeviceSettings(settings);
  publish(settings);
  tabs.postMessage(null);
}

function onSettings(listener: () => void): () => void {
  settingsListeners.add(listener);
  if (known === null) {
    void getDeviceSettings().then(
      (stored) => {
        if (known === null) publish(stored);
      },
      () => undefined,
    );
  }
  return () => settingsListeners.delete(listener);
}

/**
 * This device's settings; `undefined` while it never chose (each
 * Environment's pairing choice holds), `null` while they load. Re-renders
 * when they change, in this tab or another.
 */
export function useDeviceSettings(): DeviceSettings | undefined | null {
  return useSyncExternalStore(
    onSettings,
    () => known,
    () => null,
  );
}

/** What `client`'s Environment says of this device's pushes (`devices`' `current`). */
async function pushesOf(client: EnvironmentClient): Promise<DevicePushes | undefined> {
  const { devices } = await client.call("devices");
  return devices.find((device) => device.current)?.pushes;
}

/**
 * Brings `client`'s Environment in step with `settings`: off, it drops this
 * device's subscription and the scope goes; on, it gets this device's
 * subscription for its key once notifications are allowed (a fresh one when
 * the last one expired), or, until then, the opt-in and what this device
 * holds.
 */
async function apply(client: EnvironmentClient, settings: DeviceSettings): Promise<void> {
  const { optIn, quietHours } = settings;
  if (!optIn) {
    await send(client, { optIn: false, subscription: null, quietHours });
    await dropScope(client.id);
    return;
  }
  if (permission() === "granted") {
    const expired = (await pushesOf(client)) === "expired";
    await subscribe(client, quietHours, expired);
    return;
  }
  const registration = pushSupported() ? await registrationOf(client.id) : undefined;
  const had = (await registration?.pushManager.getSubscription()) ?? null;
  await send(client, { optIn: true, subscription: had === null ? null : wire(had), quietHours });
}

/** How one Environment took a change: sent, offline (it gets it when back), or refused. */
export type Taken =
  | { client: EnvironmentClient; outcome: "sent" | "offline" }
  | { client: EnvironmentClient; outcome: "refused"; line: string };

/** Per Environment in the catalog, how it took this device's settings. */
export type Delivery = Taken[];

/** What is told of each Environment a `sync` brought in step with the device's settings. */
const takenListeners = new Set<(environment: EnvironmentId, taken: DeviceSettings) => void>();

/**
 * Calls `listener` each time a connection's `sync` gave an Environment this
 * device's settings, a change it had not taken among them, with the settings
 * it was given: another tab may have replaced a change since. Answers the
 * unsubscribe. A change's `Delivery` reaches its caller first: a `sync` waits
 * its turn (`inTurn`) behind the change, then reads the store and sends before
 * it tells.
 */
export function onTaken(
  listener: (environment: EnvironmentId, taken: DeviceSettings) => void,
): () => void {
  takenListeners.add(listener);
  return () => takenListeners.delete(listener);
}

/** Every change to this device's registrations, one after the other. */
let queue: Promise<unknown> = Promise.resolve();

/** Runs `task` once every change queued before it has settled. */
function inTurn<T>(task: () => Promise<T>): Promise<T> {
  const run = queue.then(task, task);
  queue = run.catch(() => undefined);
  return run;
}

/** Applies `settings` to every online Environment. */
function applyAll(settings: DeviceSettings): Promise<Delivery> {
  return Promise.all(
    allClients().map(async (client): Promise<Taken> => {
      // Still asking `hello`: whether it is online is known once it answers.
      await client.settled();
      if (client.connection.kind !== "online") return { client, outcome: "offline" };
      try {
        await apply(client, settings);
        return { client, outcome: "sent" };
      } catch (error) {
        return error instanceof Refused
          ? { client, outcome: "refused", line: error.refusal.error }
          : { client, outcome: "offline" };
      }
    }),
  );
}

/**
 * Merges `change` into this device's settings as they are kept now, keeps
 * them, and sends them to every online Environment. One that is offline, or
 * did not answer, gets them at its next connection (`startPushes`). A device
 * that never chose must choose its opt-in first: it throws `NotChosen`.
 */
function deliver(change: Partial<DeviceSettings>): Promise<Delivery> {
  return inTurn(async () => {
    const stored = await getDeviceSettings();
    const optIn = change.optIn ?? stored?.optIn;
    if (optIn === undefined) throw new NotChosen();
    const settings: DeviceSettings = { optIn, quietHours: stored?.quietHours ?? null, ...change };
    await keep(settings);
    return applyAll(settings);
  });
}

/**
 * Settings' "takes pushes", for every Environment this device pairs with.
 * Turning it on asks for the permission first, so call it from the tap; it
 * throws `NotAllowed`, and keeps nothing, when notifications are not allowed.
 */
export async function setPushes(on: boolean): Promise<Delivery> {
  if (on) {
    const allowed = await allowNotifications();
    if (allowed !== "granted") throw new NotAllowed(allowed);
  }
  return deliver({ optIn: on });
}

/**
 * Pairing's "takes pushes", the device's one choice, when it has none yet:
 * kept at once (it settles once this browser kept it, so pairing never waits
 * on an Environment), then sent to every Environment it pairs with, in turn.
 * A device that already chose keeps its choice (Settings changes it).
 * Answers the device's choice.
 */
export async function choosePushes(on: boolean): Promise<DeviceSettings> {
  const stored = await getDeviceSettings();
  if (stored !== undefined) return stored;
  const chosen: DeviceSettings = { optIn: on, quietHours: null };
  await keep(chosen);
  void inTurn(async () => {
    const now = await getDeviceSettings();
    if (now !== undefined) await applyAll(now);
  }).catch(() => undefined);
  return chosen;
}

/** Settings' quiet hours, kept with this device's opt-in and sent to every Environment. */
export function setQuietHours(quietHours: QuietHours | null): Promise<Delivery> {
  return deliver({ quietHours });
}

/**
 * Notifications were just allowed: a device that takes pushes subscribes
 * with every online Environment now, not at its next connection.
 */
export function notificationsAllowed(): Promise<void> {
  return inTurn(async () => {
    const stored = await getDeviceSettings();
    if (stored?.optIn === true) await applyAll(stored);
  });
}

// --- Keeping every Environment in step ----------------------------------------

/**
 * Brings `client`'s Environment in step with this device's settings, once per
 * connection. While the device never chose, the Environment keeps its own
 * opt-in (from pairing, as `devices` says it of this device), and no other
 * Environment's: off, its scope goes; on, it gets this device's subscription
 * as `apply` makes it. Nothing is kept as the device's choice. A browser that
 * takes no pushes has nothing of its own to bring in step until then.
 */
function sync(client: EnvironmentClient): Promise<void> {
  return inTurn(async () => {
    const settings = await getDeviceSettings();
    if (settings !== undefined) {
      await apply(client, settings);
      for (const listener of takenListeners) listener(client.id, settings);
      return;
    }
    if (!pushSupported()) return;
    const pushes = await pushesOf(client);
    if (pushes === undefined) return;
    if (pushes === "off") {
      await dropScope(client.id);
      return;
    }
    await apply(client, { optIn: true, quietHours: null });
  });
}

/**
 * Keeps every online Environment in step, once per connection. Where the
 * browser takes pushes, it also drops the scopes of Environments no longer in
 * the catalog, and sends the page to the link a notification's click hands it
 * (`open`, the router's `navigate`). Call it once the catalog is loaded.
 * Answers its stop.
 */
export function startPushes(open: (link: string) => void): () => void {
  const stopLinks = pushSupported() ? followLinks(open) : () => undefined;

  /** The clients synced in their current online spell. */
  const synced = new WeakSet<EnvironmentClient>();
  const step = (): void => {
    for (const client of allClients()) {
      if (client.connection.kind !== "online") {
        synced.delete(client);
        continue;
      }
      if (synced.has(client)) continue;
      synced.add(client);
      void sync(client).catch(() => undefined);
    }
  };
  const stopCatalog = onCatalog(step);
  step();
  void unregisterStale(new Set(allClients().map((client) => client.id))).catch(() => undefined);

  return () => {
    stopCatalog();
    stopLinks();
  };
}

/** Sends the page to each link the worker hands it on a notification's click. Answers its stop. */
function followLinks(open: (link: string) => void): () => void {
  const container = navigator.serviceWorker;
  const onMessage = (event: MessageEvent): void => {
    const data = event.data as { kind?: unknown; link?: unknown } | null;
    if (data?.kind !== OPEN_KIND || typeof data.link !== "string") return;
    if (!data.link.startsWith("/") || data.link.startsWith("//")) return;
    open(data.link);
    // The worker opens the link itself unless this window says it moved.
    event.ports[0]?.postMessage("opened");
  };
  container.addEventListener("message", onMessage);
  container.startMessages();
  return () => container.removeEventListener("message", onMessage);
}

/** Unregisters every `/push/<environment>/` scope whose Environment is not in `kept`. */
async function unregisterStale(kept: ReadonlySet<EnvironmentId>): Promise<void> {
  if (!pushSupported()) return;
  const prefix = new URL(SCOPE_PREFIX, location.origin).href;
  for (const registration of await navigator.serviceWorker.getRegistrations()) {
    if (!registration.scope.startsWith(prefix)) continue;
    const environment = decodeURIComponent(registration.scope.slice(prefix.length, -1));
    if (!kept.has(environment)) await unregister(environment);
  }
}
