export const DB_VERSION = 1;

const UPGRADES: ((db: IDBDatabase) => void)[] = [
  (db) => {
    for (const store of ["environments", "keys", "snapshots", "prepared", "folds"]) {
      db.createObjectStore(store);
    }
  },
];

export function open(): IDBOpenDBRequest {
  const request = indexedDB.open("agent-flow", DB_VERSION);
  request.onupgradeneeded = (event) => {
    for (const step of UPGRADES.slice(event.oldVersion)) step(request.result);
  };
  request.onsuccess = () => {
    request.result.onversionchange = () => request.result.close();
  };
  return request;
}
