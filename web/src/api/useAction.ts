// `useAction(environment, route)`: how a view sends a write (VW-3, VW-4; BST-4).
// Every send goes through the Environment's client, signed. While the
// Environment is not online the action is disabled: for an ask, a view offers
// `prepareAnswer` instead, which keeps the answer in the browser
// (store/prepared.ts) only while the Environment is offline; it leaves only
// when Bernardo sends it.

import { useCallback, useState } from "react";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { ErrorResponse } from "../generated/ErrorResponse";
import type { ROUTES, RouteTypes } from "../generated/routes";
import { type PreparedRoute, type PreparedRow, putPrepared } from "../store/prepared";
import {
  type CallInput,
  clientOf,
  type JsonRoute,
  Refused,
  Unreachable,
  useConnection,
} from "./client";

/** The write routes a view sends: every `write` route but pairing's. */
export type WriteRoute = {
  [R in JsonRoute]: (typeof ROUTES)[R]["kind"] extends "write"
    ? (typeof ROUTES)[R]["skipsSession"] extends true
      ? never
      : R
    : never;
}[JsonRoute];

/** What `useAction` gives a view. */
export interface Action<R extends WriteRoute> {
  /** Sends it; the answer, or `undefined` when refused or unreachable (see `refusal`). */
  send(input: CallInput<R>): Promise<RouteTypes[R]["response"] | undefined>;
  /** A send is in flight. */
  pending: boolean;
  /** The last send's refusal, if refused. */
  refusal: ErrorResponse | undefined;
  /** The last send found the Environment unreachable. */
  unreachable: boolean;
  /** The Environment is not online: every send is disabled (VW-4). */
  disabled: boolean;
}

/** `route` on `environment`, for a view's send button. */
export function useAction<R extends WriteRoute>(environment: EnvironmentId, route: R): Action<R> {
  const connection = useConnection(environment);
  const [pending, setPending] = useState(false);
  const [refusal, setRefusal] = useState<ErrorResponse | undefined>(undefined);
  const [unreachable, setUnreachable] = useState(false);

  const send = useCallback(
    async (input: CallInput<R>): Promise<RouteTypes[R]["response"] | undefined> => {
      const client = clientOf(environment);
      if (client === undefined) return undefined;
      setPending(true);
      setRefusal(undefined);
      setUnreachable(false);
      try {
        return await client.call(route, input);
      } catch (error) {
        if (error instanceof Refused) setRefusal(error.refusal);
        else if (error instanceof Unreachable) setUnreachable(true);
        else throw error;
        return undefined;
      } finally {
        setPending(false);
      }
    },
    [environment, route],
  );

  return {
    send,
    pending,
    refusal,
    unreachable,
    disabled: connection?.kind !== "online",
  };
}

/**
 * Keeps an answer to one of main's asks, prepared while its Environment is
 * offline (BST-4): kept only while it is offline; whether it was kept. A
 * Secret Card's value is never prepared: only `ask-answer` and `ask-allow` are.
 */
export async function prepareAnswer(
  environment: EnvironmentId,
  route: PreparedRoute,
  row: Omit<PreparedRow, "environment" | "route" | "preparedAt">,
): Promise<boolean> {
  const client = clientOf(environment);
  // During a retry, whether it is still offline is known once `hello` answers.
  await client?.settled();
  // Removed from this device or paired again meanwhile, nothing is kept (BST-6).
  const offline = client?.connection.kind === "offline" && clientOf(environment) === client;
  return putPrepared({ ...row, environment, route, preparedAt: Date.now() }, offline);
}
