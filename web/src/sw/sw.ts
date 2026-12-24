// The service worker, built by Vite as /sw.js (SW-1; ADR 0035, 0039). The page
// registers it once per Environment, at scope `/push/<environment>/`
// (`api/push.ts`, SW-2), so each registration holds that Environment's one
// push subscription. It handles exactly two events:
//
// - `push`: always `showNotification`, with the `PushPayload`'s title and body
//   and its link in `data` (PSH-5). There is no silent push: WebKit drops every
//   subscription of the origin after three. A payload that does not read still
//   shows a notification, the Board's name over an empty body, linking home.
// - `notificationclick`: focuses an open Board window and hands it the link
//   (`api/push.ts` moves that window there and says so), or opens the link in
//   a new one. The Board's page is outside every push scope, so no worker
//   controls it, and a backgrounded iPhone app may not take or answer the
//   message (seen on the iPhone): a window that does not say it moved within
//   `HANDED_MS` gets the link opened instead. Only a path on the page's own
//   origin is ever opened.
//
// It never listens for requests, keeps no cache and imports no script (SW-1,
// check C6), and it loads nothing from another origin (DS-4). It imports no
// value it shares with the page: a shared chunk would put an `import` into
// /sw.js. Only types cross.

import type { PushPayload } from "../generated/PushPayload";

declare const self: ServiceWorkerGlobalScope;

/** What a notification carries in `data`. */
interface NotificationData {
  /** The page path it opens. */
  link: string;
}

/**
 * What the worker posts to the Board window it focuses (`api/push.ts` reads
 * it, and answers on the port that comes with it once it moved).
 */
interface OpenMessage {
  kind: "agent-flow:open";
  /** The page path to show. */
  link: string;
}

/** How long a Board window has to say it took a link, before the link is opened instead. */
const HANDED_MS = 1000;

/** The notification shown for a payload that does not read. */
const UNREADABLE: PushPayload = { title: "Agent Flow", body: "", link: "/" };

/** The push's payload, or UNREADABLE's fields where it lacks them. */
function payloadOf(event: PushEvent): PushPayload {
  let raw: unknown;
  try {
    raw = event.data?.json();
  } catch {
    return UNREADABLE;
  }
  if (raw === null || typeof raw !== "object") return UNREADABLE;
  const { title, body, link } = raw as Partial<Record<keyof PushPayload, unknown>>;
  return {
    title: typeof title === "string" && title !== "" ? title : UNREADABLE.title,
    body: typeof body === "string" ? body : UNREADABLE.body,
    link: typeof link === "string" ? link : UNREADABLE.link,
  };
}

/** `link` as a URL on this origin; home for anything else (`//host`, `https://…`). */
function ownUrl(link: string): URL {
  const origin = self.location.origin;
  try {
    const url = new URL(link, origin);
    if (url.origin === origin && link.startsWith("/") && !link.startsWith("//")) return url;
  } catch {
    // Not a URL at all.
  }
  return new URL("/", origin);
}

/** `url`'s path on this origin, its query and `#` kept. */
function pathOf(url: URL): string {
  return `${url.pathname}${url.search}${url.hash}`;
}

self.addEventListener("push", (event) => {
  const payload = payloadOf(event);
  const data: NotificationData = { link: pathOf(ownUrl(payload.link)) };
  event.waitUntil(
    self.registration.showNotification(payload.title, {
      body: payload.body,
      data,
      icon: "/icons/icon-192.png",
      badge: "/icons/icon-192.png",
    }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const data = event.notification.data as Partial<NotificationData> | null;
  const url = ownUrl(typeof data?.link === "string" ? data.link : "/");
  event.waitUntil(openBoard(url));
});

/**
 * Focuses a Board window on this origin and sends it to `url`; opens `url`
 * when there is none, or the one there did not say it moved.
 */
async function openBoard(url: URL): Promise<void> {
  const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
  const board =
    windows.find((client) => client.focused) ??
    windows.find((client) => client.visibilityState === "visible") ??
    windows[0];
  if (board !== undefined && (await handedTo(board, pathOf(url)))) return;
  await self.clients.openWindow(url.href);
}

/**
 * Focuses `board` and hands it `link` with a port to answer on; true once the
 * page answers that it moved there, false after `HANDED_MS` without it.
 */
async function handedTo(board: WindowClient, link: string): Promise<boolean> {
  let target = board;
  try {
    target = await board.focus();
  } catch {
    // A backgrounded window may refuse the focus: it still gets the link.
  }
  const channel = new MessageChannel();
  const answered = new Promise<boolean>((resolve) => {
    channel.port1.onmessage = () => resolve(true);
    setTimeout(() => resolve(false), HANDED_MS);
  });
  const message: OpenMessage = { kind: "agent-flow:open", link };
  try {
    target.postMessage(message, [channel.port2]);
  } catch {
    return false;
  }
  const handed = await answered;
  channel.port1.close();
  return handed;
}
