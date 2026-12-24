// The router (VW-1; ADR 0034 "Addresses"): each view is one folder under
// `views/`, routed here on its path.
//
//   /                                              home
//   /e/<effort>                                    the box's effort (config.ts)
//   /e/<environment>/<effort>                      an effort
//   /e/<environment>/<effort>/rooms/<room>         a room
//   /e/<environment>/<effort>/documents/<ticket>/<document>   a Document
//   /environments                                  the Environment list
//   /environments/add                              pairing (the link's `#` holds address and code)
//   /environments/<environment>/devices            the devices paired with one
//   /settings                                      settings
//
// Any other path shows home. An Environment this device has not paired with
// (or the box, when it has not paired with it), or whose pairing ended (a
// 401: pair again), shows the Environment list, where a device sees how to
// pair, and no view keeps that Environment's last state (BST-6); one whose
// gate refused this device shows the Forbidden view with the daemon's 403.

import { type MouseEvent, type ReactNode, useSyncExternalStore } from "react";
import { useConnection, useEnvironments } from "./api/client";
import { BOX_ADDRESS } from "./config";
import type { EffortId } from "./generated/EffortId";
import type { EnvironmentId } from "./generated/EnvironmentId";
import { Document } from "./views/document/Document";
import { Effort } from "./views/effort/Effort";
import { EnvironmentList } from "./views/environments/EnvironmentList";
import { PairedDevices } from "./views/environments/PairedDevices";
import { Forbidden } from "./views/forbidden/Forbidden";
import { Home } from "./views/home/Home";
import { Pair } from "./views/pair/Pair";
import { RoomPage } from "./views/room/RoomPage";
import { Settings } from "./views/settings/Settings";

/** A path, parsed. `environment: null` is the default Environment, the box. */
export type Route =
  | { view: "home" }
  | { view: "effort"; environment: EnvironmentId | null; effort: EffortId }
  | { view: "room"; environment: EnvironmentId; effort: EffortId; room: string }
  | {
      view: "document";
      environment: EnvironmentId;
      effort: EffortId;
      ticket: string;
      document: string;
    }
  | { view: "environments" }
  | { view: "pair" }
  | { view: "devices"; environment: EnvironmentId }
  | { view: "settings" };

/** `pathname` as a route. */
export function parseRoute(pathname: string): Route {
  let segments: string[];
  try {
    segments = pathname
      .split("/")
      .filter((part) => part !== "")
      .map(decodeURIComponent);
  } catch {
    return { view: "home" };
  }
  const [first, ...rest] = segments;
  if (first === "e") {
    const [a = "", b = "", kind, c = "", d = ""] = rest;
    if (rest.length === 1) return { view: "effort", environment: null, effort: a };
    if (rest.length === 2) return { view: "effort", environment: a, effort: b };
    if (rest.length === 4 && kind === "rooms") {
      return { view: "room", environment: a, effort: b, room: c };
    }
    if (rest.length === 5 && kind === "documents") {
      return { view: "document", environment: a, effort: b, ticket: c, document: d };
    }
    return { view: "home" };
  }
  if (first === "environments") {
    const [a, b] = rest;
    if (a === undefined) return { view: "environments" };
    if (a === "add" && b === undefined) return { view: "pair" };
    if (b === "devices" && rest.length === 2) return { view: "devices", environment: a };
    return { view: "home" };
  }
  if (first === "settings" && rest.length === 0) return { view: "settings" };
  return { view: "home" };
}

/** The path of `route`. */
export function pathOf(route: Route): string {
  const part = encodeURIComponent;
  switch (route.view) {
    case "home":
      return "/";
    case "effort":
      return route.environment === null
        ? `/e/${part(route.effort)}`
        : `/e/${part(route.environment)}/${part(route.effort)}`;
    case "room":
      return `/e/${part(route.environment)}/${part(route.effort)}/rooms/${part(route.room)}`;
    case "document":
      return `/e/${part(route.environment)}/${part(route.effort)}/documents/${part(route.ticket)}/${part(route.document)}`;
    case "environments":
      return "/environments";
    case "pair":
      return "/environments/add";
    case "devices":
      return `/environments/${part(route.environment)}/devices`;
    case "settings":
      return "/settings";
  }
}

// --- The location, as a store --------------------------------------------

const locationListeners = new Set<() => void>();

/** Calls `listener` on each move of the location (`navigate`, back and forward); answers its stop. */
export function subscribeLocation(listener: () => void): () => void {
  locationListeners.add(listener);
  window.addEventListener("popstate", listener);
  return () => {
    locationListeners.delete(listener);
    window.removeEventListener("popstate", listener);
  };
}

/** Goes to `path` (a path of `pathOf`, a `#` allowed), adding one history entry. */
export function navigate(path: string): void {
  if (path === `${location.pathname}${location.hash}`) return;
  history.pushState(null, "", path);
  for (const listener of locationListeners) listener();
}

/** The route of the current location; re-renders on each change. */
export function useRoute(): Route {
  const pathname = useSyncExternalStore(
    subscribeLocation,
    () => location.pathname,
    () => "/",
  );
  return parseRoute(pathname);
}

/** A link to `route`: a real `<a>`, followed in the page. */
export function Link({ route, children }: { route: Route; children: ReactNode }) {
  const href = pathOf(route);
  const onClick = (event: MouseEvent<HTMLAnchorElement>): void => {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    navigate(href);
  };
  return (
    <a href={href} onClick={onClick}>
      {children}
    </a>
  );
}

/** The Environment a route names; the box for `null`; `undefined` when not in the catalog. */
export function useRouteEnvironment(route: Route): EnvironmentId | undefined | null {
  const rows = useEnvironments();
  if (!("environment" in route)) return undefined;
  if (rows === null) return null;
  const wanted =
    route.environment === null
      ? rows.find((row) => row.address === BOX_ADDRESS)
      : rows.find((row) => row.id === route.environment);
  return wanted?.id;
}

/** The view of the current route. */
export function Routed() {
  const route = useRoute();
  const environment = useRouteEnvironment(route);
  const connection = useConnection(environment ?? null);
  // The catalog is still loading.
  if ("environment" in route && environment === null) return null;
  if ("environment" in route && (environment === undefined || connection?.kind === "pair-again")) {
    return <EnvironmentList />;
  }
  if (environment && connection?.kind === "forbidden") {
    return <Forbidden environment={environment} refusal={connection.refusal} />;
  }
  switch (route.view) {
    case "home":
      return <Home />;
    case "effort":
      return environment ? <Effort environment={environment} effort={route.effort} /> : null;
    case "room":
      return environment ? (
        <RoomPage environment={environment} effort={route.effort} room={route.room} />
      ) : null;
    case "document":
      return environment ? (
        <Document
          environment={environment}
          effort={route.effort}
          ticket={route.ticket}
          document={route.document}
        />
      ) : null;
    case "environments":
      return <EnvironmentList />;
    case "pair":
      return <Pair />;
    case "devices":
      return environment ? <PairedDevices environment={environment} /> : null;
    case "settings":
      return <Settings />;
  }
}
