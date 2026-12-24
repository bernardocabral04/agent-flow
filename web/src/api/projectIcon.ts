// A Project's icon bytes (VW-7, VW-3, VW-6, BST-1, BST-4, DS-8; ADR 0043,
// 0045): the only fetcher of the Project icon route. It reads the route
// through the Environment's client's byte method and makes one `blob:` URL
// per Environment and hash, kept in memory for the session and never revoked,
// so the Sidebar, the breadcrumb and a home card showing the same icon make
// one request between them. Nothing is stored in the browser.
//
// A fetch that fails (refused, unreachable, the Environment offline) or bytes
// that do not decode (the mark's `onError`) are kept as failed for the
// session, and the mark draws the monogram. So an Environment offline after a
// reload shows its Projects' monograms (VW-4): its last known state has no
// icon bytes.
//
// `ProjectMark` alone reads it, through `useProjectIcon`.

import { useEffect, useSyncExternalStore } from "react";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { IconHash } from "../generated/IconHash";
import type { ProjectId } from "../generated/ProjectId";
import { clientOf } from "./client";

/** An icon's bytes for this session: a `blob:` URL, or failed. */
export type ProjectIcon =
  | { readonly kind: "url"; readonly url: string }
  | { readonly kind: "failed" };

/** What the session holds, by Environment and hash. */
const icons = new Map<string, ProjectIcon>();
/** The fetches under way, by Environment and hash. */
const fetching = new Set<string>();
const listeners = new Set<() => void>();

const FAILED: ProjectIcon = { kind: "failed" };

function keyOf(environment: EnvironmentId, hash: IconHash): string {
  return `${environment}\u0000${hash}`;
}

function settle(key: string, icon: ProjectIcon): void {
  icons.set(key, icon);
  for (const listener of listeners) listener();
}

/** The icon's bytes in memory: `undefined` until they arrive or fail. */
export function projectIconOf(environment: EnvironmentId, hash: IconHash): ProjectIcon | undefined {
  return icons.get(keyOf(environment, hash));
}

/** Fetches the icon once per Environment and hash for the session; a second call does nothing. */
export function loadProjectIcon(
  environment: EnvironmentId,
  project: ProjectId,
  hash: IconHash,
): void {
  const key = keyOf(environment, hash);
  if (icons.has(key) || fetching.has(key)) return;
  const client = clientOf(environment);
  if (client === undefined) {
    settle(key, FAILED);
    return;
  }
  fetching.add(key);
  client
    .bytes("project-icon", { params: { project, hash } })
    .then(
      (blob) => settle(key, { kind: "url", url: URL.createObjectURL(blob) }),
      () => settle(key, FAILED),
    )
    .finally(() => fetching.delete(key));
}

/** The bytes did not decode: the icon is failed for the session (its URL is never revoked). */
export function projectIconFailed(environment: EnvironmentId, hash: IconHash): void {
  const key = keyOf(environment, hash);
  if (icons.get(key)?.kind === "failed") return;
  settle(key, FAILED);
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * The icon of `project` by `hash` on `environment`, fetched on first use;
 * `undefined` while it loads, and for `hash` `null` (no image). Without an
 * Environment or a Project there is no route to ask: failed.
 */
export function useProjectIcon(
  environment: EnvironmentId | null,
  project: ProjectId | null,
  hash: IconHash | null,
): ProjectIcon | undefined {
  const icon = useSyncExternalStore(
    subscribe,
    () => (environment === null || hash === null ? undefined : projectIconOf(environment, hash)),
    () => undefined,
  );
  useEffect(() => {
    if (environment === null || project === null || hash === null) return;
    loadProjectIcon(environment, project, hash);
  }, [environment, project, hash]);
  if (hash === null) return undefined;
  if (environment === null || project === null) return FAILED;
  return icon;
}
