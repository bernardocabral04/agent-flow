// Banner folds (BST-1): which Banners this device folded, per Environment and
// effort, in the `folds` object store.
//
// Carry-forward 24, decided by ticket 69: the theme and the Banner folds are
// owned by the browser store, not the daemon's `display` route. Both are a
// device's own display choices, both must hold while an Environment is
// offline, and the theme must be known before the first paint, before any
// Environment answers. The theme is `theme.ts`'s; the folds are this file's.
// The page sends `display` no `banner` choice.

import type { BannerKind } from "../generated/BannerKind";
import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import { done, transact } from "./db";

/** One Banner's fold on this device. */
export interface FoldRow {
  environment: EnvironmentId;
  effort: EffortId;
  banner: BannerKind;
  folded: boolean;
}

/** Whether this device folded `banner` on `effort` (unfolded by default). */
export async function isFolded(
  environment: EnvironmentId,
  effort: EffortId,
  banner: BannerKind,
): Promise<boolean> {
  const row = await transact("folds", "readonly", (tx) =>
    done(
      tx.objectStore("folds").get([environment, effort, banner]) as IDBRequest<FoldRow | undefined>,
    ),
  );
  return row?.folded ?? false;
}

/** Folds or unfolds `banner` on `effort`, on this device. */
export async function setFolded(
  environment: EnvironmentId,
  effort: EffortId,
  banner: BannerKind,
  folded: boolean,
): Promise<void> {
  const row: FoldRow = { environment, effort, banner, folded };
  await transact("folds", "readwrite", (tx) => done(tx.objectStore("folds").put(row)));
}
