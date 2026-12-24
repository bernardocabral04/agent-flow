// The browser store's one IndexedDB database, `agent-flow` (BST-1, BST-2;
// ADR 0039). Every object store is read and written only by the typed
// functions of its own file in this folder: `environments.ts` (the catalog
// and the device keys), `snapshots.ts`, `prepared.ts`, `folds.ts` and
// `settings.ts` (this device's push opt-in and quiet hours). The theme alone
// lives in localStorage (`theme.ts`).
//
// DB_VERSION is one integer. Each bump adds one step to UPGRADES, run in
// `onupgradeneeded` from the old version up; no step is edited after it ships.
// On `versionchange` the page closes the database, so another tab can upgrade.

/** The database's name. */
export const DB_NAME = "agent-flow";

/** The schema's version: one step of UPGRADES per version. */
export const DB_VERSION = 2;

/** The object stores, by name. */
export type StoreName = "environments" | "keys" | "snapshots" | "prepared" | "folds" | "settings";

/** The index every per-Environment store carries, on its `environment` field. */
export const BY_ENVIRONMENT = "environment";

/** One upgrade step: run inside the `versionchange` transaction. */
type Upgrade = (db: IDBDatabase) => void;

/** UPGRADES[n] takes the database from version n to n + 1. */
export const UPGRADES: readonly Upgrade[] = [
  // 0 → 1: the five stores of BST-1.
  (db) => {
    db.createObjectStore("environments", { keyPath: "id" });
    db.createObjectStore("keys", { keyPath: "environment" });
    db.createObjectStore("snapshots", {
      keyPath: ["environment", "route", "params"],
    }).createIndex(BY_ENVIRONMENT, "environment");
    db.createObjectStore("prepared", {
      keyPath: ["environment", "effort", "ask"],
    }).createIndex(BY_ENVIRONMENT, "environment");
    db.createObjectStore("folds", {
      keyPath: ["environment", "effort", "banner"],
    }).createIndex(BY_ENVIRONMENT, "environment");
  },
  // 1 → 2: this device's settings (ticket 79), one row keyed "device".
  (db) => {
    db.createObjectStore("settings");
  },
];

let opening: Promise<IDBDatabase> | undefined;

/** The database, opened once and upgraded to DB_VERSION. */
export function openDb(): Promise<IDBDatabase> {
  opening ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = (event) => {
      const db = request.result;
      for (let version = event.oldVersion; version < DB_VERSION; version++) {
        UPGRADES[version]?.(db);
      }
    };
    request.onsuccess = () => {
      const db = request.result;
      db.onversionchange = () => {
        db.close();
        opening = undefined;
      };
      // The browser closed it (its storage was cleared): open it anew next time.
      db.onclose = () => {
        opening = undefined;
      };
      resolve(db);
    };
    request.onerror = () => {
      opening = undefined;
      reject(request.error ?? new Error("the browser store could not be opened"));
    };
    request.onblocked = () => {
      // Another tab holds an older version open; it closes on `versionchange`.
    };
  });
  return opening;
}

/** A request's result, as a promise. */
export function done<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("a browser store request failed"));
  });
}

/** Runs `work` in one transaction over `stores`; resolves with its value once it commits. */
export async function transact<T>(
  stores: StoreName | StoreName[],
  mode: IDBTransactionMode,
  work: (tx: IDBTransaction) => Promise<T> | T,
): Promise<T> {
  const db = await openDb();
  const tx = db.transaction(stores, mode);
  const committed = new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error("a browser store transaction was aborted"));
    tx.onerror = () => reject(tx.error ?? new Error("a browser store transaction failed"));
  });
  // A `work` that throws leaves `committed` to reject unheard otherwise.
  committed.catch(() => undefined);
  try {
    const value = await work(tx);
    await committed;
    return value;
  } catch (error) {
    try {
      tx.abort();
    } catch {
      // Already finished.
    }
    throw error;
  }
}

/** Deletes every record of `store` whose `environment` is `environment`, inside `tx`. */
export function deleteByEnvironment(
  tx: IDBTransaction,
  store: StoreName,
  environment: string,
): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = tx.objectStore(store).index(BY_ENVIRONMENT).openKeyCursor(environment);
    request.onsuccess = () => {
      const cursor = request.result;
      if (cursor === null) {
        resolve();
        return;
      }
      tx.objectStore(store).delete(cursor.primaryKey);
      cursor.continue();
    };
    request.onerror = () => reject(request.error ?? new Error("a browser store cursor failed"));
  });
}
