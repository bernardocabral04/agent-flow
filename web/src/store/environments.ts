// The Environment catalog and the device keys (BST-1, BST-5, BST-6; ADR 0031,
// 0034): the `environments` and `keys` object stores.
//
// - A catalog row is one Environment this device paired with: its id, the name
//   Bernardo gave it, its API address (an origin), and what it last said in
//   `hello` (its Machine kind among it, ticket 27, and whether this device
//   has the T3 Code desktop app, ticket 62). Its `state` is
//   `paired`, or `pair-again` once a 401 cleared it.
// - A key row is that Environment's device key, an ECDSA P-256 `CryptoKey`
//   made with `extractable: false` (`api/deviceKey.ts`), with its public JWK
//   and the session it signs for (the device id the Environment knows it by).
//
// `forgetEnvironment` is the only way an Environment's data leaves (BST-6): a
// 401 calls it with `keepRow: true`, "Remove from this device" with
// `keepRow: false`. Either way it deletes the key and session, the snapshots
// and the prepared answers, and tells `api/push.ts` to unregister.

import { unregister } from "../api/push";
import type { DeviceId } from "../generated/DeviceId";
import type { DeviceJwk } from "../generated/DeviceJwk";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { MachineKind } from "../generated/MachineKind";
import { deleteByEnvironment, done, transact } from "./db";

/** One Environment in this device's catalog. */
export interface EnvironmentRow {
  /** The Environment's id (ADR 0031): the `<environment>` of `/e/<environment>/<effort>`. */
  id: EnvironmentId;
  /** The name Bernardo gave it (the hostname by default). */
  name: string;
  /** Its API address, an origin with no trailing slash (`https://host:port`). */
  address: string;
  /** The daemon's hostname, as `hello` last said. */
  hostname: string;
  /** Its Release version, as `hello` last said. */
  version: string;
  /** Its protocol, as `hello` last said. */
  protocol: number;
  /**
   * The Machine kind of its T3, as `hello` last said (ADR 0050): kept here so
   * an Environment offline after a reload keeps its icon (VW-4). Absent
   * before its first `hello`, or when it serves none (protocol 1): `server`.
   */
  machineKind?: MachineKind;
  /**
   * Whether this device is its machine, with the T3 Code desktop app
   * installed, as `hello` last said (ticket 62): kept here so "Open in T3"
   * still opens the app while it is offline. Absent when it serves none.
   */
  t3App?: boolean;
  /** `paired`, or `pair-again` once a 401 cleared its key and session. */
  state: "paired" | "pair-again";
  /** When this device paired with it. */
  pairedAt: EpochMs;
  /** When this device last reached it; `null` before it ever did. */
  lastOnline: EpochMs | null;
}

/** One Environment's device key and session. */
export interface KeyRow {
  /** The Environment. */
  environment: EnvironmentId;
  /** The session it signs for: the device id the Environment knows this device by. */
  device: DeviceId;
  /** The private key: non-extractable, it never leaves the browser. */
  privateKey: CryptoKey;
  /** Its public half, sent in every proof's header. */
  publicJwk: DeviceJwk;
}

/** Every Environment in the catalog, in the order they paired. */
export async function listEnvironments(): Promise<EnvironmentRow[]> {
  const rows = await transact("environments", "readonly", (tx) =>
    done(tx.objectStore("environments").getAll() as IDBRequest<EnvironmentRow[]>),
  );
  return rows.sort((a, b) => a.pairedAt - b.pairedAt);
}

/** One catalog row, if this device has it. */
export function getEnvironment(id: EnvironmentId): Promise<EnvironmentRow | undefined> {
  return transact("environments", "readonly", (tx) =>
    done(tx.objectStore("environments").get(id) as IDBRequest<EnvironmentRow | undefined>),
  );
}

/** Adds or replaces a catalog row. */
export async function putEnvironment(row: EnvironmentRow): Promise<void> {
  await transact("environments", "readwrite", (tx) =>
    done(tx.objectStore("environments").put(row)),
  );
}

/** Merges `change` into the row `id`, if it is still in the catalog. */
export async function updateEnvironment(
  id: EnvironmentId,
  change: Partial<Omit<EnvironmentRow, "id">>,
): Promise<void> {
  await transact("environments", "readwrite", async (tx) => {
    const store = tx.objectStore("environments");
    const row = (await done(store.get(id))) as EnvironmentRow | undefined;
    if (row !== undefined) await done(store.put({ ...row, ...change }));
  });
}

/** An Environment's device key and session, if this device holds them. */
export function getKey(environment: EnvironmentId): Promise<KeyRow | undefined> {
  return transact("keys", "readonly", (tx) =>
    done(tx.objectStore("keys").get(environment) as IDBRequest<KeyRow | undefined>),
  );
}

/** Keeps an Environment's device key and session (at pairing). */
export async function putKey(row: KeyRow): Promise<void> {
  await transact("keys", "readwrite", (tx) => done(tx.objectStore("keys").put(row)));
}

/**
 * Deletes an Environment's key, session, snapshots and prepared answers
 * (BST-6). With `keepRow` its catalog row stays, marked `pair-again` (a 401);
 * without, the row goes too ("Remove from this device"). Its push
 * registration is dropped either way.
 */
export async function forgetEnvironment(
  id: EnvironmentId,
  options: { keepRow: boolean },
): Promise<void> {
  await transact(["environments", "keys", "snapshots", "prepared"], "readwrite", async (tx) => {
    await done(tx.objectStore("keys").delete(id));
    await deleteByEnvironment(tx, "snapshots", id);
    await deleteByEnvironment(tx, "prepared", id);
    const environments = tx.objectStore("environments");
    if (options.keepRow) {
      const row = (await done(environments.get(id))) as EnvironmentRow | undefined;
      if (row !== undefined) await done(environments.put({ ...row, state: "pair-again" }));
    } else {
      await done(environments.delete(id));
    }
  });
  await unregister(id);
}
