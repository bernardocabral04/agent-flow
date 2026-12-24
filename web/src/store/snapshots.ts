// Snapshots: each Environment's last known state (BST-3; ADR 0034). A snapshot
// is the last body of one read route this device fetched from one
// Environment, keyed by Environment, route id and params, and stored with the
// `protocol` it came under; a newer body replaces it. It is what an Offline
// environment's views render, "offline since …" (VW-4).
//
// A snapshot under a protocol the page no longer speaks is deleted, never
// migrated (`api/useModel.ts` fetches it again once its Environment is
// online). So is one that cannot be read: its adapter or its view throws on
// it, because its body is not of the protocol it is stored under (ticket 36).
// No snapshot holds a secret: the read routes carry none (BST-4).

import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { RouteId } from "../generated/RouteId";
import { BY_ENVIRONMENT, done, transact } from "./db";

/** One read route's last body from one Environment. */
export interface SnapshotRow {
  /** The Environment it came from. */
  environment: EnvironmentId;
  /** The read route. */
  route: RouteId;
  /** Its path parameters and query, as one canonical string (`api/useModel.ts`'s key). */
  params: string;
  /** The protocol it came under. */
  protocol: number;
  /** The body, as the route answered it. */
  body: unknown;
  /** When this device fetched it. */
  at: EpochMs;
}

/** The snapshot of `route` with `params` from `environment`, if this device has one. */
export function getSnapshot(
  environment: EnvironmentId,
  route: RouteId,
  params: string,
): Promise<SnapshotRow | undefined> {
  return transact("snapshots", "readonly", (tx) =>
    done(
      tx.objectStore("snapshots").get([environment, route, params]) as IDBRequest<
        SnapshotRow | undefined
      >,
    ),
  );
}

/** Every snapshot this device holds of `environment`. */
export function listSnapshots(environment: EnvironmentId): Promise<SnapshotRow[]> {
  return transact("snapshots", "readonly", (tx) =>
    done(
      tx.objectStore("snapshots").index(BY_ENVIRONMENT).getAll(environment) as IDBRequest<
        SnapshotRow[]
      >,
    ),
  );
}

/** Keeps a newer body, replacing the one before. */
export async function putSnapshot(row: SnapshotRow): Promise<void> {
  await transact("snapshots", "readwrite", (tx) => done(tx.objectStore("snapshots").put(row)));
}

/** Deletes one snapshot (one under a protocol the page no longer speaks, or one that cannot be read). */
export async function deleteSnapshot(
  environment: EnvironmentId,
  route: RouteId,
  params: string,
): Promise<void> {
  await transact("snapshots", "readwrite", (tx) =>
    done(tx.objectStore("snapshots").delete([environment, route, params])),
  );
}
