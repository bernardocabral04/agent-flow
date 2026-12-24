// `presence` (ADR 0035): each online Environment hears whether this page is
// visible and which of its efforts it shows (`null` for any other page, and for
// every other Environment). It is renewed on every visibility change and every
// 30 s while the page is visible, and when the page shows another effort.
// A refusal or a lost renewal changes nothing: the next one carries the state.

import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import { allClients, type EnvironmentClient, onCatalog } from "./client";

/** How often presence is renewed while the page is visible. */
export const PRESENCE_EVERY_MS = 30_000;

/** The effort the page shows, with its Environment. */
export interface Shown {
  environment: EnvironmentId;
  effort: EffortId;
}

/** Running presence: `shownChanged` after the page shows another effort, `stop` at the end. */
export interface Presence {
  shownChanged(): void;
  stop(): void;
}

/** Starts presence; `shown` answers what the page shows now. */
export function startPresence(shown: () => Shown | null): Presence {
  let timer: ReturnType<typeof setInterval> | undefined;
  let last = "";

  const renew = (clients: EnvironmentClient[] = allClients()): void => {
    const visible = document.visibilityState === "visible";
    const now = shown();
    last = JSON.stringify(now);
    for (const client of clients) {
      if (client.connection.kind !== "online") continue;
      const effort = now !== null && now.environment === client.id ? now.effort : null;
      client.call("presence", { body: { effort, visible } }).catch(() => undefined);
    }
  };

  const schedule = (): void => {
    clearInterval(timer);
    timer = undefined;
    if (document.visibilityState === "visible") {
      timer = setInterval(() => renew(), PRESENCE_EVERY_MS);
    }
  };

  const onVisibility = (): void => {
    renew();
    schedule();
  };

  // An Environment that comes online hears it at once (and only it), one
  // paired after the start too: the catalog changes on each connection change.
  const online = new Set(allClients().filter((client) => client.connection.kind === "online"));
  const stopCatalog = onCatalog(() => {
    for (const client of allClients()) {
      const now = client.connection.kind === "online";
      if (now && !online.has(client)) renew([client]);
      if (now) online.add(client);
      else online.delete(client);
    }
  });
  document.addEventListener("visibilitychange", onVisibility);
  schedule();
  renew();

  return {
    shownChanged() {
      if (JSON.stringify(shown()) !== last) renew();
    },
    stop() {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
      stopCatalog();
    },
  };
}
