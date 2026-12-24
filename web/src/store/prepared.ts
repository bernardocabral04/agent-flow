// Prepared answers (BST-4; ADR 0034): an answer Bernardo wrote for an ask, or
// for a room's Card, of an Offline environment, kept on the device that
// prepared it until he sends it (an ask) or stages it (a room's Card). Nothing
// leaves by itself: when the Environment is back, the Card shows the answer
// ready, and a prepared consent still needs the hold.
//
// The browser never stores a Secret Card value, a Pairing code after it is
// redeemed, an events or media ticket, or an answer being written for an
// online Environment. So `putPrepared` takes whether the Environment is
// offline and keeps nothing unless it is, and its row takes no route but an
// ask's or a room Card's answer (`PreparedRoute`); `api/useAction.ts`'s
// `prepareAnswer` is its one caller.

import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import { BY_ENVIRONMENT, done, transact } from "./db";

/**
 * The routes a prepared answer is sent on: never a Secret Card's. A room
 * Card's answer (`room-answer`) is staged through `staged` once Bernardo
 * chooses to, then goes in his next Send.
 */
export type PreparedRoute = "ask-answer" | "ask-allow" | "room-answer";

/** One prepared answer. */
export interface PreparedRow {
  /** The Environment the ask belongs to. */
  environment: EnvironmentId;
  /** Its effort. */
  effort: EffortId;
  /** The ask (its number, as the route names it); for `room-answer`, `<room>/<card id>`. */
  ask: string;
  /** The write route that sends it. */
  route: PreparedRoute;
  /** The body it will send. */
  body: unknown;
  /** When it was prepared. */
  preparedAt: EpochMs;
}

/** Keeps a prepared answer, only while its Environment is offline; answers whether it was kept. */
export async function putPrepared(row: PreparedRow, offline: boolean): Promise<boolean> {
  if (!offline) return false;
  await transact("prepared", "readwrite", (tx) => done(tx.objectStore("prepared").put(row)));
  return true;
}

/** Every answer prepared for `environment`. */
export function listPrepared(environment: EnvironmentId): Promise<PreparedRow[]> {
  return transact("prepared", "readonly", (tx) =>
    done(
      tx.objectStore("prepared").index(BY_ENVIRONMENT).getAll(environment) as IDBRequest<
        PreparedRow[]
      >,
    ),
  );
}

/** Drops one prepared answer: sent, or thrown away by Bernardo. */
export async function deletePrepared(
  environment: EnvironmentId,
  effort: EffortId,
  ask: string,
): Promise<void> {
  await transact("prepared", "readwrite", (tx) =>
    done(tx.objectStore("prepared").delete([environment, effort, ask])),
  );
}
