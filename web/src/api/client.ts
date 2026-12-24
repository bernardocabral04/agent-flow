// The per-Environment client (VW-3, VW-6, GEN-4; ADR 0034). One client per
// Environment in this device's catalog. It is the only code that calls `fetch`
// for the page (`events.ts` alone opens an `EventSource`), and it builds every
// path from `generated/routes.ts` and signs every request with that
// Environment's device key (`deviceKey.ts`): a `DPoP` proof with `htm`, `htu`,
// `iat` and a fresh `jti`.
//
// Connecting asks `hello` once and checks its `protocol` (`protocol.ts`): one
// the page speaks makes the Environment online (and "behind" on N−1); any other
// shows it offline, "needs a Release". What `hello` says (its hostname,
// version, protocol, its T3's Machine kind and whether this device has the T3
// Code desktop app) is kept in the catalog row.
// From then on typed bodies are trusted: nothing re-validates a response's
// shape.
//
// A body is tagged with a protocol only while that `hello` is known to be the
// answering daemon's (ticket 36). A daemon may be replaced under an open page
// (a Release, a rollback) fast enough that no request fails and the stream
// comes back by itself. So a stream that breaks puts the protocol in doubt:
// the next call, and the reopened stream before its `ready` reaches any view,
// ask `hello` again, and a read whose answer crossed a doubt or a new `hello`
// is asked again, never returned under a protocol it may not be of. A
// connection that ends (a request failed: offline) is a doubt too.
// `bytes` reads a device-signed
// route that answers bytes (a Project's icon) as a `Blob`. A daemon that
// cannot be reached makes it offline "since" this device last reached it, and
// the client tries again with a growing wait. A 401 (revoked, lapsed or
// unknown: ticket 86 leaves a 401 nothing else) calls
// `forgetEnvironment(id, { keepRow: true })` and marks it "pair again"
// (BST-6); its client is replaced by a fresh one, so no view keeps its last
// state in memory either. A 400 `invalid` naming
// the daemon's clock is this device's clock: the Environment stays, offline
// with that line, and is tried again. A 403 `gate` keeps the daemon's body
// for the Forbidden view.
//
// The gate refuses a CORS preflight like any request, so a device it refuses
// sees a signed request (whose `DPoP` header needs a preflight) fail at the
// network level. On such a failure the client probes the Environment once
// with a simple request, a `GET` of `devices` with no custom header (no
// preflight): the gate's 403 `gate` comes back with CORS headers for the
// page's origin, and the Environment shows Forbidden. Any other answer to the
// probe is ignored (a 401 there means only that it carried no proof). The
// probe is not a `hello`, so a `hello` is only ever the connection's own: a
// retry's count and its wait stay the connection's.
//
// The pairing routes take a Pairing code instead of a key: `pairInfo` and
// `pairRedeem` dial an address before it is in the catalog, and `pairDevice`
// makes the key, redeems the code and adds the Environment to the catalog.
// `removeFromThisDevice` is "Remove from this device" (BST-6, keepRow false).

import { useSyncExternalStore } from "react";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { ErrorResponse } from "../generated/ErrorResponse";
import type { Hello } from "../generated/Hello";
import type { PairInfoRequest } from "../generated/PairInfoRequest";
import type { PairInfoResponse } from "../generated/PairInfoResponse";
import type { PairRedeemRequest } from "../generated/PairRedeemRequest";
import type { PairRedeemResponse } from "../generated/PairRedeemResponse";
import { ROUTES, type RouteTypes } from "../generated/routes";
import {
  type EnvironmentRow,
  forgetEnvironment,
  getEnvironment,
  getKey,
  type KeyRow,
  listEnvironments,
  putEnvironment,
  putKey,
  updateEnvironment,
} from "../store/environments";
import { askPersistence, createDeviceKey, proof } from "./deviceKey";
import { type EventStream, openEvents, type StreamEvent, type StreamSignal } from "./events";
import { isBehind, speaks, toCurrent } from "./protocol";

/** Every route's id. */
export type RouteName = keyof typeof ROUTES;

/** A route's path parameters, by name. */
export type ParamsOf<R extends RouteName> = {
  readonly [P in (typeof ROUTES)[R]["params"][number]]: string;
};

/** The routes whose answer is a JSON body this client returns. */
export type JsonRoute = {
  [R in RouteName]: (typeof ROUTES)[R]["output"] extends "json" ? R : never;
}[RouteName];

/** The device-signed routes whose answer is bytes, which `bytes` returns as a `Blob`. */
export type ByteRoute = {
  [R in RouteName]: (typeof ROUTES)[R] extends { output: "bytes"; auth: "device" } ? R : never;
}[RouteName];

/** One call's inputs. */
export interface CallInput<R extends RouteName> {
  params?: ParamsOf<R>;
  query?: RouteTypes[R]["query"];
  body?: RouteTypes[R]["body"];
}

/** Where one Environment stands for this device. */
export type Connection =
  /** Asking `hello`. */
  | { kind: "connecting" }
  /** It answered `hello` on a protocol the page speaks. */
  | { kind: "online"; hello: Hello; behind: boolean }
  /**
   * It cannot be reached, or speaks a protocol the page does not ("needs a
   * Release"), or refused this device's proof for its clock (`clock`, the
   * daemon's line: this device's clock is off).
   */
  | { kind: "offline"; since: EpochMs | null; needsRelease: boolean; clock: string | null }
  /** A 401 cleared its key and session: this device pairs again. */
  | { kind: "pair-again" }
  /** The gate refused this device (ADR 0007's 403, from the daemon's body). */
  | { kind: "forbidden"; refusal: ErrorResponse };

/** A refusal from a daemon: its status and body. */
export class Refused extends Error {
  constructor(
    readonly status: number,
    readonly refusal: ErrorResponse,
  ) {
    super(refusal.error);
    this.name = "Refused";
  }
}

/** The Environment could not be reached, or is not online. */
export class Unreachable extends Error {
  constructor(readonly environment: string) {
    super(`${environment} cannot be reached`);
    this.name = "Unreachable";
  }
}

/** The first wait before connecting again, and the longest. */
const RETRY_FIRST_MS = 2_000;
const RETRY_MAX_MS = 60_000;

/** How long a request may go unanswered before its Environment counts as offline. */
const REQUEST_TIMEOUT_MS = 10_000;

/** How many more times a read is asked when its answer crossed a doubt or a new `hello`. */
const ASK_AGAIN = 2;

/** How long the gate probe may take. */
const PROBE_TIMEOUT_MS = 5_000;

/**
 * How long a pairing route may take: longer than a read's, because a redeem
 * that ran out of time may still have used the code up on a busy daemon.
 */
const PAIRING_TIMEOUT_MS = 30_000;

/** What every request to a daemon carries besides its own method, headers and body. */
const FETCH_DEFAULTS = {
  mode: "cors",
  credentials: "omit",
  cache: "no-store",
  referrerPolicy: "no-referrer",
} as const satisfies RequestInit;

/** `path` with each `:name` replaced by its parameter, URL-encoded. */
function fill(path: string, params: Readonly<Record<string, string>> | undefined): string {
  return path.replace(/:([a-z]+)/g, (_, name: string) => {
    const value = params?.[name];
    if (value === undefined) throw new Error(`no ${name} for ${path}`);
    return encodeURIComponent(value);
  });
}

/** A query object as `?a=1&b=2`, its absent fields left out. */
function queryString(query: unknown): string {
  if (query === null || query === undefined) return "";
  const search = new URLSearchParams();
  for (const [name, value] of Object.entries(query as Record<string, unknown>)) {
    if (value !== undefined && value !== null) search.set(name, String(value));
  }
  const text = search.toString();
  return text === "" ? "" : `?${text}`;
}

/** A response's refusal body, when it is one. */
async function refusalOf(response: Response): Promise<ErrorResponse | undefined> {
  try {
    const body = (await response.json()) as Partial<ErrorResponse>;
    if (typeof body.error === "string" && typeof body.code === "string") {
      return body as ErrorResponse;
    }
  } catch {
    // Not JSON: no daemon answered (a proxy's own error page).
  }
  return undefined;
}

/** Whether a refusal is the daemon's clock check of a proof (ticket 86): this device's clock is off. */
export function isClockFault(refusal: ErrorResponse): boolean {
  return refusal.code === "invalid" && refusal.error.includes("from the daemon's clock");
}

/** Whether `error` is a fetch that ran out of time (no answer), not one refused at once. */
function timedOut(error: unknown): boolean {
  return error instanceof DOMException && error.name === "TimeoutError";
}

/**
 * The gate's refusal of this device at `address`, if it refuses it: one
 * simple `GET` of `devices` (any route: the gate answers before routing), no
 * custom header, so the browser sends no preflight and the 403 `gate` arrives
 * readable. `undefined` for any other outcome.
 */
async function probeGate(address: string): Promise<ErrorResponse | undefined> {
  try {
    const response = await fetch(`${address}${ROUTES.devices.path}`, {
      ...FETCH_DEFAULTS,
      method: "GET",
      signal: AbortSignal.timeout(PROBE_TIMEOUT_MS),
    });
    if (response.status !== 403) return undefined;
    const refusal = await refusalOf(response);
    return refusal?.code === "gate" ? refusal : undefined;
  } catch {
    return undefined;
  }
}

/** The client of one Environment. */
export class EnvironmentClient {
  private state: Connection = { kind: "connecting" };
  private readonly connectionListeners = new Set<() => void>();
  private readonly streamListeners = new Set<(event: StreamEvent) => void>();
  private key: KeyRow | undefined;
  /** The protocol of the last `hello` taken in. */
  private protocol = 0;
  /** Whether `protocol` is known to be the daemon's that answers now: not once the stream broke. */
  private verified = false;
  /** Rises on each doubt and each `hello` taken in: an answer that crossed one is not tagged. */
  private generation = 0;
  private verifying: Promise<void> | undefined;
  private connecting: Promise<void> | undefined;
  private retryTimer: ReturnType<typeof setTimeout> | undefined;
  private retryWait = RETRY_FIRST_MS;
  private stream: EventStream | undefined;
  private stopped = false;
  /** Removed from this device, or its pairing ended (a 401): an answer still on its way is dropped. */
  private removed = false;

  constructor(private catalogRow: EnvironmentRow) {
    if (catalogRow.state === "pair-again") this.state = { kind: "pair-again" };
  }

  /** The Environment's id. */
  get id(): EnvironmentId {
    return this.catalogRow.id;
  }

  /** Its catalog row, as this client last saw it. */
  get row(): EnvironmentRow {
    return this.catalogRow;
  }

  /** Where it stands now. */
  get connection(): Connection {
    return this.state;
  }

  /** Calls `listener` on every change of `connection`; answers the unsubscribe. */
  onConnection(listener: () => void): () => void {
    this.connectionListeners.add(listener);
    return () => this.connectionListeners.delete(listener);
  }

  /** Calls `listener` on each event of its stream (`ready`, `change`); answers the unsubscribe. */
  onStream(listener: (event: StreamEvent) => void): () => void {
    this.streamListeners.add(listener);
    return () => this.streamListeners.delete(listener);
  }

  /** Connects: `hello` once, then the event stream. Idempotent while connecting or online. */
  connect(): Promise<void> {
    if (this.stopped || this.state.kind === "online" || this.state.kind === "pair-again") {
      return Promise.resolve();
    }
    this.connecting ??= this.hello().finally(() => {
      this.connecting = undefined;
    });
    return this.connecting;
  }

  /** Settles once a `hello` in flight has answered or failed: `connection` then says where it stands. */
  async settled(): Promise<void> {
    if (this.state.kind === "connecting") await this.connect().catch(() => undefined);
  }

  /** Asks `hello` again now (the Forbidden view's "Try again", an offline retry). */
  retry(): Promise<void> {
    if (this.stopped || this.state.kind === "online" || this.state.kind === "pair-again") {
      return Promise.resolve();
    }
    clearTimeout(this.retryTimer);
    this.retryWait = RETRY_FIRST_MS;
    this.state = { kind: "connecting" };
    return this.connect();
  }

  /**
   * "Remove from this device": stops it, and drops every answer still on its
   * way, so nothing it ran writes the Environment back into the store.
   */
  remove(): void {
    this.removed = true;
    this.stop();
  }

  /** Stops it: no stream, no retry. */
  stop(): void {
    this.stopped = true;
    clearTimeout(this.retryTimer);
    this.closeStream();
  }

  /**
   * Closes the stream, and puts the protocol in doubt with it: whatever ends
   * a connection (offline, forbidden, pair again, a stop) leaves no answer
   * still on its way a protocol to come under.
   */
  private closeStream(): void {
    this.stream?.close();
    this.stream = undefined;
    this.doubt();
  }

  /** Calls a JSON route, once the Environment is online; refused or unreachable otherwise. */
  async call<R extends JsonRoute>(
    route: R,
    input: CallInput<R> = {},
  ): Promise<RouteTypes[R]["response"]> {
    const { body, protocol } = await this.callRaw(route, input);
    return toCurrent(route, body, protocol);
  }

  /**
   * `call`'s answer as the daemon sent it, with the protocol it came under
   * (for a snapshot): one verified for the daemon that answered. A read whose
   * answer crossed a doubt or a new `hello` is asked again under the new one,
   * and is unreachable when that keeps happening. A write is sent once: its
   * answer comes under the protocol it was sent under, and is never stored.
   */
  async callRaw<R extends JsonRoute>(
    route: R,
    input: CallInput<R> = {},
  ): Promise<{ body: unknown; protocol: number }> {
    const read = ROUTES[route].method === "GET";
    for (let asked = 0; ; asked++) {
      if (this.state.kind === "connecting") await this.connect();
      await this.sure();
      // Not online, or stopped while in doubt: no protocol to send it under.
      if (this.state.kind !== "online" || !this.verified) throw new Unreachable(this.id);
      const protocol = this.protocol;
      const generation = this.generation;
      const response = await this.send(route, input);
      const body: unknown = await response.json();
      if (this.removed) throw new Unreachable(this.id);
      if (!read || generation === this.generation) return { body, protocol };
      if (asked === ASK_AGAIN) throw new Unreachable(this.id);
    }
  }

  /**
   * A ticket for the event stream (`events.ts`). It waits for no `hello`: the
   * reopened stream is what asks it, and its body is neither adapted nor stored.
   */
  async eventsTicket(): Promise<string> {
    if (this.state.kind !== "online") throw new Unreachable(this.id);
    const response = await this.send("events-ticket", { body: {} });
    const body = (await response.json()) as RouteTypes["events-ticket"]["response"];
    if (this.removed) throw new Unreachable(this.id);
    return body.ticket;
  }

  /**
   * Reads a device-signed route that answers bytes (a Project's icon, ADR
   * 0045), once the Environment is online: its body as a `Blob`, never
   * stored. Refused or unreachable as `call` is.
   */
  async bytes<R extends ByteRoute>(route: R, input: CallInput<R> = {}): Promise<Blob> {
    if (this.state.kind === "connecting") await this.connect();
    if (this.state.kind !== "online") throw new Unreachable(this.id);
    const response = await this.send(route, input);
    const body = await response.blob();
    if (this.removed) throw new Unreachable(this.id);
    return body;
  }

  /**
   * The event stream's URL with its ticket. An image's or a Prototype's URL
   * comes whole from `media-ticket` (`media.ts`).
   */
  eventsUrl(ticket: string): string {
    return `${this.catalogRow.address}${ROUTES.events.path}${queryString({ ticket })}`;
  }

  /** The `hello` exchange of a connection, and what follows from its answer. */
  private async hello(): Promise<void> {
    this.setState({ kind: "connecting" });
    this.key = await getKey(this.id);
    if (this.key === undefined) {
      this.setState({ kind: "pair-again" });
      return;
    }
    if (this.stopped) return;
    const hello = await this.greet();
    if (hello === undefined) return;
    this.setState({ kind: "online", hello, behind: isBehind(hello.protocol) });
    this.stream = openEvents(this, (signal) => void this.onSignal(signal));
  }

  /**
   * Asks `hello` and takes its answer in: the protocol, verified, and the
   * catalog row. `undefined` when the Environment is not online after it
   * (unreachable, refused, "needs a Release") or the client stopped. An answer
   * that crossed a doubt (the stream broke meanwhile) is asked again.
   */
  private async greet(): Promise<Hello | undefined> {
    let hello: Hello;
    for (;;) {
      const generation = this.generation;
      try {
        hello = (await (await this.send("hello", {})).json()) as Hello;
      } catch (error) {
        // `send` set offline, pair again or forbidden; any other refusal is
        // treated as offline, so it is tried again: a clock fault with its line.
        const clock =
          error instanceof Refused && isClockFault(error.refusal) ? error.refusal.error : null;
        if (this.state.kind === "connecting" || this.state.kind === "online") {
          this.goOffline(false, clock);
        }
        return undefined;
      }
      if (this.stopped) return undefined;
      if (generation === this.generation) break;
    }
    if (!speaks(hello.protocol)) {
      this.goOffline(true);
      return undefined;
    }
    this.protocol = hello.protocol;
    this.verified = true;
    this.generation++;
    this.retryWait = RETRY_FIRST_MS;
    const now = Date.now();
    // An Environment that serves no Machine kind (protocol 1) draws `server`.
    this.catalogRow = {
      ...this.catalogRow,
      hostname: hello.hostname,
      version: hello.version,
      protocol: hello.protocol,
      machineKind: hello.machineKind,
      t3App: hello.t3App,
      lastOnline: now,
    };
    await updateEnvironment(this.id, {
      hostname: hello.hostname,
      version: hello.version,
      protocol: hello.protocol,
      machineKind: hello.machineKind,
      t3App: hello.t3App,
      lastOnline: now,
    });
    if (this.stopped) return undefined;
    return hello;
  }

  /** Puts the protocol in doubt: the daemon behind the address may have been replaced. */
  private doubt(): void {
    this.verified = false;
    this.generation++;
  }

  /** While online and in doubt, asks `hello` again: one exchange at a time, shared by every ask. */
  private async sure(): Promise<void> {
    while (this.state.kind === "online" && !this.verified && !this.stopped) {
      this.verifying ??= this.verify().finally(() => {
        this.verifying = undefined;
      });
      await this.verifying;
    }
  }

  /** One `hello` while online: what it says now replaces what the connection's said. */
  private async verify(): Promise<void> {
    const hello = await this.greet();
    if (hello === undefined || this.state.kind !== "online") return;
    const before = this.state.hello;
    if (
      before.protocol !== hello.protocol ||
      before.version !== hello.version ||
      before.hostname !== hello.hostname ||
      before.machineKind !== hello.machineKind ||
      before.t3App !== hello.t3App
    ) {
      this.setState({ kind: "online", hello, behind: isBehind(hello.protocol) });
    }
  }

  /**
   * One signal of the stream. A broken stream puts the protocol in doubt; a
   * reopened one may be another daemon's, so `hello` is asked again before
   * its `ready` reaches any view. No `ready` reaches them when that daemon
   * speaks no protocol of the page's ("needs a Release") or cannot be asked.
   */
  private async onSignal(signal: StreamSignal): Promise<void> {
    if (signal.kind === "lost") {
      this.doubt();
      return;
    }
    if (signal.kind !== "reopened") {
      this.tell(signal);
      return;
    }
    const stream = this.stream;
    this.doubt();
    // A `hello` taken in whose catalog write failed is still taken in.
    await this.sure().catch(() => undefined);
    if (this.state.kind === "online" && this.verified && this.stream === stream) {
      this.tell({ kind: "ready" });
    }
  }

  /** Passes one event of the stream to every listener. */
  private tell(event: StreamEvent): void {
    for (const listener of this.streamListeners) listener(event);
  }

  /** One signed request; a non-2xx answer throws `Refused`, no answer `Unreachable`. */
  private async send<R extends RouteName>(route: R, input: CallInput<R>): Promise<Response> {
    const spec = ROUTES[route];
    const path = fill(spec.path, input.params);
    const htu = `${this.catalogRow.address}${path}`;
    const key = this.key;
    if (key === undefined) throw new Unreachable(this.id);
    const headers: Record<string, string> = { dpop: await proof(key, spec.method, htu) };
    let body: string | undefined;
    if (spec.method === "POST") {
      headers["content-type"] = "application/json";
      body = JSON.stringify(input.body ?? {});
    }
    let response: Response;
    try {
      response = await fetch(`${htu}${queryString(input.query)}`, {
        ...FETCH_DEFAULTS,
        method: spec.method,
        headers,
        body,
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      });
    } catch (error) {
      // Refused at once (no answer, or its preflight refused): the gate may
      // be refusing this device. A request that ran out of time is not probed.
      const refusal = timedOut(error) ? undefined : await probeGate(this.catalogRow.address);
      if (refusal !== undefined && !this.stopped) {
        this.closeStream();
        this.setState({ kind: "forbidden", refusal });
        throw new Refused(403, refusal);
      }
      this.goOffline(false);
      throw new Unreachable(this.id);
    }
    if (this.removed) throw new Unreachable(this.id);
    if (response.ok) {
      this.catalogRow = { ...this.catalogRow, lastOnline: Date.now() };
      return response;
    }
    const refusal = await refusalOf(response);
    if (refusal === undefined) {
      this.goOffline(false);
      throw new Unreachable(this.id);
    }
    if (response.status === 401) {
      this.closeStream();
      // Every answer still on its way is dropped before the store is cleared,
      // so none writes this Environment back into it (BST-6).
      this.removed = true;
      await forgetEnvironment(this.id, { keepRow: true });
      this.key = undefined;
      this.catalogRow = { ...this.catalogRow, state: "pair-again" };
      this.setState({ kind: "pair-again" });
      // A fresh client holds no view's last state in memory either (BST-6).
      replaceClient(this, this.catalogRow);
    } else if (refusal.code === "gate") {
      this.closeStream();
      this.setState({ kind: "forbidden", refusal });
    }
    throw new Refused(response.status, refusal);
  }

  /** Marks it offline since this device last reached it, and tries again later. */
  private goOffline(needsRelease: boolean, clock: string | null = null): void {
    if (this.state.kind === "offline" && !needsRelease && clock === this.state.clock) return;
    this.closeStream();
    const since = this.catalogRow.lastOnline;
    if (since !== null) void updateEnvironment(this.id, { lastOnline: since });
    this.setState({ kind: "offline", since, needsRelease, clock });
    if (this.stopped) return;
    clearTimeout(this.retryTimer);
    this.retryTimer = setTimeout(() => {
      this.state = { kind: "connecting" };
      void this.connect();
    }, this.retryWait);
    this.retryWait = Math.min(this.retryWait * 2, RETRY_MAX_MS);
  }

  private setState(next: Connection): void {
    this.state = next;
    for (const listener of this.connectionListeners) listener();
  }
}

// --- The catalog's clients ------------------------------------------------

const clients = new Map<EnvironmentId, EnvironmentClient>();
let rows: readonly EnvironmentRow[] = [];
let loaded = false;
const catalogListeners = new Set<() => void>();

function publishCatalog(): void {
  rows = [...clients.values()].map((client) => client.row);
  for (const listener of catalogListeners) listener();
}

/** How many starts are running: the clients stop when the last one stops. */
let starts = 0;

/**
 * Loads the catalog and connects every Environment in it. Answers the stop.
 * Starts may overlap (React's StrictMode mounts twice): the clients live
 * until every start has stopped.
 */
export async function startEnvironments(): Promise<() => void> {
  starts++;
  let stopped = false;
  const stop = (): void => {
    if (stopped) return;
    stopped = true;
    starts--;
    if (starts > 0) return;
    for (const client of clients.values()) client.stop();
    clients.clear();
    loaded = false;
    publishCatalog();
  };
  const listed = await listEnvironments();
  if (stopped) return stop;
  for (const row of listed) {
    if (!clients.has(row.id)) adopt(row);
  }
  loaded = true;
  publishCatalog();
  for (const client of clients.values()) void client.connect();
  return stop;
}

/** A client for `row`, listening to it, in the catalog; connecting unless it is `pair-again`. */
function adopt(row: EnvironmentRow): EnvironmentClient {
  const client = new EnvironmentClient(row);
  clients.set(row.id, client);
  client.onConnection(publishCatalog);
  return client;
}

/** Puts a fresh client for `row` in place of `old`, if `old` is still the catalog's. */
function replaceClient(old: EnvironmentClient, row: EnvironmentRow): void {
  if (clients.get(old.id) !== old) return;
  old.stop();
  const client = adopt(row);
  publishCatalog();
  void client.connect();
}

/** The client of `environment`, when it is in the catalog. */
export function clientOf(environment: EnvironmentId): EnvironmentClient | undefined {
  return clients.get(environment);
}

/** Every client, in the catalog's order. */
export function allClients(): EnvironmentClient[] {
  return [...clients.values()];
}

/** Calls `listener` on each change of the catalog or of a connection; returns its stop. */
export function onCatalog(listener: () => void): () => void {
  catalogListeners.add(listener);
  return () => catalogListeners.delete(listener);
}

/** The catalog, `null` until it is loaded; re-renders on each change. */
export function useEnvironments(): readonly EnvironmentRow[] | null {
  return useSyncExternalStore(
    onCatalog,
    () => (loaded ? rows : null),
    () => null,
  );
}

/**
 * Whether this device has the T3 Code desktop app (ticket 62): an
 * Environment of the catalog, on this same machine, last said so. It holds
 * while that Environment is offline, until it says otherwise or is removed.
 */
export function useT3App(): boolean {
  return useSyncExternalStore(
    onCatalog,
    () => rows.some((row) => row.t3App === true),
    () => false,
  );
}

/** Where `environment` stands; re-renders on each change. */
export function useConnection(environment: EnvironmentId | null): Connection | null {
  return useSyncExternalStore(
    onCatalog,
    () => (environment === null ? null : (clients.get(environment)?.connection ?? null)),
    () => null,
  );
}

// --- Pairing: an address and a Pairing code, before the catalog has it ------

/** An unsigned POST to a pairing route at `address`. */
async function pairingCall<R extends "pair-info" | "pair-redeem">(
  address: string,
  route: R,
  body: RouteTypes[R]["body"],
): Promise<RouteTypes[R]["response"]> {
  let response: Response;
  try {
    response = await fetch(`${address}${ROUTES[route].path}`, {
      ...FETCH_DEFAULTS,
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(PAIRING_TIMEOUT_MS),
    });
  } catch (error) {
    // Its preflight may be the gate refusing this device: probe it once.
    const refusal = timedOut(error) ? undefined : await probeGate(address);
    if (refusal !== undefined) throw new Refused(403, refusal);
    throw new Unreachable(address);
  }
  if (!response.ok) {
    const refusal = await refusalOf(response);
    if (refusal === undefined) throw new Unreachable(address);
    throw new Refused(response.status, refusal);
  }
  return (await response.json()) as RouteTypes[R]["response"];
}

/** `pair-info`: the hostname, Environment id and version behind a Pairing code, which stays unused. */
export function pairInfo(address: string, request: PairInfoRequest): Promise<PairInfoResponse> {
  return pairingCall(address, "pair-info", request);
}

/** `pair-redeem`: trades the code for this device's pairing. */
export function pairRedeem(
  address: string,
  request: PairRedeemRequest,
): Promise<PairRedeemResponse> {
  return pairingCall(address, "pair-redeem", request);
}

/** What `pairDevice` needs besides the address and the code. */
export interface PairChoices {
  /** The name Bernardo gives the Environment (its hostname by default). */
  environmentName: string;
  /** The name Bernardo gives this device, as the Environment lists it. */
  deviceName: string;
  /** Whether this device takes the Environment's pushes. */
  pushes: boolean;
}

/**
 * Pairs this device with the Environment at `address` (ADR 0034, pairing
 * steps 2 and 3): makes a non-extractable key, redeems `code` with its public
 * half, keeps the key and the catalog row, and connects. The code is never
 * stored. An Environment already in the catalog (pair again, or paired anew
 * after "Remove from this device") keeps its place. Answers its row.
 */
export async function pairDevice(
  address: string,
  code: string,
  choices: PairChoices,
): Promise<EnvironmentRow> {
  const first = (await listEnvironments()).length === 0;
  const key = await createDeviceKey();
  const redeemed = await pairRedeem(address, {
    code,
    key: key.publicJwk,
    name: choices.deviceName,
    pushes: choices.pushes,
  });
  const now = Date.now();
  const before = await getEnvironment(redeemed.environment);
  const row: EnvironmentRow = {
    id: redeemed.environment,
    name: choices.environmentName,
    address,
    hostname: redeemed.hostname,
    version: redeemed.version,
    protocol: redeemed.protocol,
    state: "paired",
    pairedAt: before?.pairedAt ?? now,
    lastOnline: now,
  };
  await putKey({
    environment: row.id,
    device: redeemed.device,
    privateKey: key.privateKey,
    publicJwk: key.publicJwk,
  });
  await putEnvironment(row);
  if (first) await askPersistence();
  const old = clients.get(row.id);
  if (old === undefined) {
    const client = adopt(row);
    // Before the catalog loaded, `startEnvironments` lists it from the store.
    if (loaded) publishCatalog();
    void client.connect();
  } else {
    replaceClient(old, row);
  }
  return row;
}

/**
 * "Remove from this device": drops the Environment's catalog row, key and
 * session, snapshots and prepared answers from this browser only (BST-6,
 * keepRow false). Its data and its pairing stay on its machine. Its client
 * stops first and drops any answer still on its way, so nothing it ran writes
 * the Environment back.
 */
export async function removeFromThisDevice(environment: EnvironmentId): Promise<void> {
  const client = clients.get(environment);
  if (client !== undefined) {
    client.remove();
    clients.delete(environment);
    publishCatalog();
  }
  await forgetEnvironment(environment, { keepRow: false });
}
