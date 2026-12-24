// `useModel(environment, key)`: how a view gets its data (VW-2, VW-4; BST-3).
//
// One cache per Environment, one entry per key (a read route and its params).
// An entry a view shows is fetched through the Environment's client when it
// is first shown, again on each `ready` of the Environment's event stream, and
// again on each `change` whose topic names it, one fetch in flight per key
// (asked again meanwhile, one more runs after it). Each live body replaces the
// entry's snapshot in the browser store, as the daemon sent it and under the
// protocol it came under (`protocol.ts` maps it to N's shape when read), so
// while the Environment is offline the view renders its last known state.
//
// A snapshot under a protocol the page no longer speaks is deleted, never
// migrated, and fetched again when its Environment is online: `startModels`
// sweeps every snapshot at start, and an entry checks its own when first shown.
//
// A snapshot that cannot be read is deleted too, and fetched again (ticket
// 36): one whose body is not of the protocol it is stored under, as a page
// before that ticket could store one when its daemon was replaced under it.
// Either its adapter throws on it, and the entry deletes it at once; or a
// view throws on it while rendering, which takes the whole page down (React
// unmounts the root: the page is blank). So an uncaught error that leaves
// the page blank while entries hold snapshots deletes those snapshots and
// loads the page again, without them (`recover`). The page never stays blank
// on a bad snapshot.
//
// An entry no view shows is not fetched on its topics, so what it holds may
// be old by the time a view shows it again (ticket 42). A `change` that
// touches a hidden entry marks it stale (a `home` change never marks a room:
// it moves only the room's strip, which its fetch on show corrects), and a
// `ready` marks every hidden one (an entry first asked for while online is
// stale from the start: its snapshot is an earlier page's). A stale entry is never drawn from its old
// body as current: until a fetch begun after it went stale answers, a view
// reads the loading state it reads with no snapshot. While its Environment is
// not online (offline, and each `connecting` of a retry since) it draws its
// last known state all the same (VW-4): no fetch can replace it. Back online,
// a view keeps drawing what it drew offline until its fetch answers. Hidden
// room entries of an effort a view shows are fetched on their topics, so
// entering a room from its effort or a sibling room usually finds it fresh;
// the other hidden entries are only marked.

import { useSyncExternalStore } from "react";
import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { ErrorResponse } from "../generated/ErrorResponse";
import type { EventTopic } from "../generated/EventTopic";
import type { RouteTypes } from "../generated/routes";
import { deleteSnapshot, getSnapshot, listSnapshots, putSnapshot } from "../store/snapshots";
import {
  allClients,
  type CallInput,
  type Connection,
  clientOf,
  type EnvironmentClient,
  Refused,
  useConnection,
} from "./client";
import { speaks, toCurrent } from "./protocol";

/** What a view reads: a read route and its params. */
export type ModelKey =
  | { route: "home" }
  | { route: "effort"; effort: EffortId; at?: EpochMs }
  | { route: "room"; effort: EffortId; room: string }
  | { route: "document"; effort: EffortId; ticket: string; document: string }
  | { route: "devices" };

/** The read routes a view reads. */
export type ModelRoute = ModelKey["route"];

/** What `useModel` gives a view. */
export interface Model<R extends ModelRoute> {
  /** The body: live, or the last known state; `undefined` before either. */
  data: RouteTypes[R]["response"] | undefined;
  /** Where `data` came from: this connection, the browser's snapshot, or nowhere yet. */
  source: "live" | "snapshot" | "none";
  /** The daemon's refusal of the last fetch, if it refused. */
  refusal: ErrorResponse | undefined;
  /** Where the Environment stands; `null` when it is not in the catalog. */
  connection: Connection | null;
  /** Fetches it again now (a view's Try again); nothing when there is no client. */
  refresh(): Promise<void>;
}

/** One entry's state, as a view reads it. */
interface View {
  data: unknown;
  source: "live" | "snapshot" | "none";
  refusal: ErrorResponse | undefined;
}

const EMPTY: View = { data: undefined, source: "none", refusal: undefined };

/** A read's path parameters and query, before they are typed by route. */
interface Input {
  params?: Readonly<Record<string, string>>;
  query?: Readonly<Record<string, unknown>>;
}

/** A key's call: its route and inputs. */
function callOf(key: ModelKey): { route: ModelRoute; input: Input } {
  switch (key.route) {
    case "home":
    case "devices":
      return { route: key.route, input: {} };
    case "effort":
      return {
        route: "effort",
        input: {
          params: { effort: key.effort },
          query: key.at === undefined ? {} : { at: key.at },
        },
      };
    case "room":
      return { route: "room", input: { params: { effort: key.effort, room: key.room } } };
    case "document":
      return {
        route: "document",
        input: { params: { effort: key.effort, ticket: key.ticket, document: key.document } },
      };
  }
}

/** A call's params and query as one string: the snapshot's `params`. */
function paramsText(input: Input): string {
  return JSON.stringify([input.params ?? {}, input.query ?? {}]);
}

/** The call a snapshot's `params` came from. */
function inputOfText(text: string): Input {
  const [params, query] = JSON.parse(text) as [Record<string, string>, Record<string, unknown>];
  return { params, query };
}

/** `input` typed for `route`: `callOf` builds each route's own params and query. */
function typed(input: Input): CallInput<ModelRoute> {
  return input as CallInput<ModelRoute>;
}

/** Whether a key is a live read (not a moment in the past, which never changes). */
function isLive(key: ModelKey): boolean {
  return key.route !== "effort" || key.at === undefined;
}

/** Whether a stream's `change` of `topic` touches `key`. */
function touches(topic: EventTopic, key: ModelKey): boolean {
  if (!isLive(key)) return false;
  switch (topic.kind) {
    case "environment":
      return true;
    case "home":
      // A room's "you are here" strip counts the Environment's items and
      // names its effort's phases: whatever moves home moves it too.
      return key.route === "home" || key.route === "room";
    case "effort":
      return (key.route === "effort" || key.route === "document") && key.effort === topic.effort;
    case "room":
    case "staged":
      return key.route === "room" && key.effort === topic.effort && key.room === topic.room;
  }
}

/** The entries whose body is still their snapshot's: no live body has replaced it this session. */
const fromSnapshot = new Set<Entry>();

/**
 * Whether the page is blank: React unmounted the root (`main.tsx`'s) on an
 * error no view caught.
 */
function blank(): boolean {
  return document.getElementById("root")?.childElementCount === 0;
}

/** The least time between two loads-again by `recover`. */
const RECOVER_EVERY_MS = 60_000;

/** This history entry's state, when it is an object. */
function historyState(): Record<string, unknown> {
  const state: unknown = history.state;
  return typeof state === "object" && state !== null ? (state as Record<string, unknown>) : {};
}

/**
 * After an uncaught error: when it left the page blank while entries held
 * snapshots (`held`, as the error found them), a view threw on one. Which one
 * cannot be told, so each is deleted, then the page loads again and fetches
 * them. An error that leaves the page standing, or a blank page with no
 * snapshot held, is not a snapshot's: nothing is done.
 *
 * It loads the page again once per RECOVER_EVERY_MS, kept in this history
 * entry's state (it outlives the load, and is no data of the store's, BST-1):
 * a view that throws on a live body too would otherwise load the page again
 * for ever, each load storing that body anew. Within that time the snapshots
 * are deleted and the page stays as it is.
 */
async function recover(held: readonly Entry[]): Promise<void> {
  if (held.length === 0) return;
  // Once React has unmounted the root.
  await new Promise((resolve) => setTimeout(resolve));
  if (!blank()) return;
  try {
    await Promise.all(held.map((entry) => entry.forget()));
  } catch {
    // The store cannot be written: loading again would meet the same snapshot.
    return;
  }
  const state = historyState();
  const last = typeof state.recoveredAt === "number" ? state.recoveredAt : 0;
  if (Date.now() - last < RECOVER_EVERY_MS) return;
  history.replaceState({ ...state, recoveredAt: Date.now() }, "");
  window.location.reload();
}

// Listened for from the module's load to the page's end, not from a start to
// its stop: the error unmounts the root, and its stops run with it.
if (typeof window !== "undefined") {
  window.addEventListener("error", () => void recover([...fromSnapshot]));
}

/** One key of one Environment. */
class Entry {
  private view: View = EMPTY;
  private readonly listeners = new Set<() => void>();
  private snapshotRead = false;
  private readonly route: ModelRoute;
  private readonly input: Input;
  private readonly params: string;
  /** How many times it was marked stale, and how many of those a live answer has cleared. */
  private marks = 0;
  private cleared = 0;

  constructor(
    private readonly client: EnvironmentClient,
    readonly key: ModelKey,
    /** Whether its Environment was last seen online, a retry's `connecting` aside. */
    private readonly online: () => boolean,
  ) {
    const call = callOf(key);
    this.route = call.route;
    this.input = call.input;
    this.params = paramsText(call.input);
    // Its snapshot is an earlier page's, and the stream may have moved past it.
    if (isLive(key) && client.connection.kind === "online") this.marks = 1;
  }

  /** Whether what it holds may be old: marked stale, and no fetch begun since has answered. */
  private get stale(): boolean {
    return this.cleared < this.marks;
  }

  /** Marks it stale: a `change` touched it, or the stream was `ready` again, while hidden. */
  markStale(): void {
    // A moment in the past never changes.
    if (isLive(this.key)) this.marks += 1;
  }

  /**
   * Back online, a view that drew its last known state while offline keeps
   * drawing it until its fetch answers, as any shown entry does.
   */
  keepDrawn(): void {
    this.cleared = this.marks;
  }

  /** Whether a view shows it. */
  get shown(): boolean {
    return this.listeners.size > 0;
  }

  /** What a view draws: never a stale body as current while online; offline, its last (VW-4). */
  readonly get = (): View => (this.stale && this.online() ? EMPTY : this.view);

  readonly subscribe = (listener: () => void): (() => void) => {
    const first = this.listeners.size === 0;
    this.listeners.add(listener);
    if (first) void this.show();
    return () => this.listeners.delete(listener);
  };

  /** First shown: the snapshot, then a live fetch when online. */
  private async show(): Promise<void> {
    if (!this.snapshotRead) {
      this.snapshotRead = true;
      const snapshot = await getSnapshot(this.client.id, this.route, this.params);
      if (snapshot !== undefined && !speaks(snapshot.protocol)) {
        await deleteSnapshot(this.client.id, this.route, this.params);
      } else if (snapshot !== undefined && this.view.source === "none") {
        let data: unknown;
        let readable = true;
        try {
          data = toCurrent(this.route, snapshot.body, snapshot.protocol);
        } catch {
          // Not a body of the protocol it is stored under: its adapter threw.
          readable = false;
        }
        if (readable) {
          this.set({ data, source: "snapshot", refusal: undefined });
        } else {
          await this.forget();
        }
      }
    }
    if (this.client.connection.kind !== "offline") await this.fetch();
  }

  /** Deletes its snapshot: one that cannot be read. */
  forget(): Promise<void> {
    fromSnapshot.delete(this);
    return deleteSnapshot(this.client.id, this.route, this.params);
  }

  /** The fetch in flight, and the one more asked for while it runs. */
  private inflight: Promise<void> | null = null;
  private again: Promise<void> | null = null;

  /**
   * Fetches it live; a live body replaces its snapshot. One fetch per key is
   * in flight at a time: asked again meanwhile (one write publishes its
   * room's and home's topic, say), one more fetch runs after it, shared by
   * every ask, so a slower older answer never lands after a newer one.
   */
  fetch(): Promise<void> {
    if (this.inflight === null) {
      this.inflight = this.fetchOnce().finally(() => {
        this.inflight = null;
      });
      return this.inflight;
    }
    if (this.again === null) {
      this.again = this.inflight.then(() => {
        this.again = null;
        return this.fetch();
      });
    }
    return this.again;
  }

  private async fetchOnce(): Promise<void> {
    // The marks this fetch answers: those made before it began.
    const marks = this.marks;
    try {
      const { body, protocol } = await this.client.callRaw(this.route, typed(this.input));
      this.cleared = Math.max(this.cleared, marks);
      this.set({ data: toCurrent(this.route, body, protocol), source: "live", refusal: undefined });
      if (isLive(this.key)) {
        await putSnapshot({
          environment: this.client.id,
          route: this.route,
          params: this.params,
          protocol,
          body,
          at: Date.now(),
        });
      }
    } catch (error) {
      if (error instanceof Refused) {
        // The daemon answered: a stale body gives way to its refusal.
        const view = this.stale ? EMPTY : this.view;
        this.cleared = Math.max(this.cleared, marks);
        this.set({ ...view, refusal: error.refusal });
      }
      // Unreachable: the view keeps what it has, and the connection says offline.
    }
  }

  private set(view: View): void {
    if (view.source === "snapshot") fromSnapshot.add(this);
    else fromSnapshot.delete(this);
    this.view = view;
    for (const listener of this.listeners) listener();
  }
}

/** One Environment's cache. */
class Cache {
  readonly entries = new Map<string, Entry>();
  /**
   * Where its Environment last settled: each retry while offline passes
   * through `connecting`, which leaves it offline here.
   */
  private settled: Connection["kind"];

  constructor(private readonly client: EnvironmentClient) {
    this.settled = client.connection.kind;
    client.onConnection(() => {
      const { kind } = client.connection;
      if (kind === "connecting") return;
      if (kind === "online" && this.settled !== "online") {
        for (const entry of this.entries.values()) if (entry.shown) entry.keepDrawn();
      }
      this.settled = kind;
    });
    client.onStream((event) => {
      const shownEfforts = this.shownEfforts();
      for (const entry of this.entries.values()) {
        if (event.kind !== "ready" && !touches(event.topic, entry.key)) continue;
        if (entry.shown) {
          void entry.fetch();
          continue;
        }
        // `home` touches a room only for its "you are here" strip, which its
        // fetch on show corrects: a hidden room's own state moves on its own
        // topics.
        if (event.kind === "change" && event.topic.kind === "home" && entry.key.route === "room") {
          continue;
        }
        entry.markStale();
        const { key } = entry;
        if (key.route === "room" && shownEfforts.has(key.effort)) void entry.fetch();
      }
    });
  }

  /** The efforts a view shows: an effort, one of its rooms or one of its documents. */
  private shownEfforts(): Set<EffortId> {
    const efforts = new Set<EffortId>();
    for (const entry of this.entries.values()) {
      if (entry.shown && "effort" in entry.key) efforts.add(entry.key.effort);
    }
    return efforts;
  }

  entry(key: ModelKey): Entry {
    const id = JSON.stringify(key);
    let entry = this.entries.get(id);
    if (entry === undefined) {
      entry = new Entry(this.client, key, () => this.settled === "online");
      this.entries.set(id, entry);
    }
    return entry;
  }
}

const perEnvironment = new WeakMap<EnvironmentClient, Cache>();

function cacheOf(client: EnvironmentClient): Cache {
  let cache = perEnvironment.get(client);
  if (cache === undefined) {
    cache = new Cache(client);
    perEnvironment.set(client, cache);
  }
  return cache;
}

const noSubscribe = (): (() => void) => () => undefined;
const noView = (): View => EMPTY;

/** `key` from `environment`: live, or its last known state while offline (VW-2, VW-4). */
export function useModel<K extends ModelKey>(
  environment: EnvironmentId | null,
  key: K,
): Model<K["route"]> {
  const connection = useConnection(environment);
  const client = environment === null || connection === null ? undefined : clientOf(environment);
  const entry = client === undefined ? undefined : cacheOf(client).entry(key);
  const view = useSyncExternalStore(entry?.subscribe ?? noSubscribe, entry?.get ?? noView);
  return {
    data: view.data as RouteTypes[K["route"]]["response"] | undefined,
    source: view.source,
    refusal: view.refusal,
    connection,
    refresh: () => entry?.fetch() ?? Promise.resolve(),
  };
}

/**
 * At start: deletes every snapshot under a protocol the page no longer
 * speaks, and fetches each again (a new snapshot) once its Environment is
 * online (BST-3). Answers the stop.
 */
export async function startModels(): Promise<() => void> {
  const stops: (() => void)[] = [];
  for (const client of allClients()) {
    const dropped: { route: ModelRoute; params: string }[] = [];
    for (const snapshot of await listSnapshots(client.id)) {
      if (speaks(snapshot.protocol)) continue;
      await deleteSnapshot(client.id, snapshot.route, snapshot.params);
      dropped.push({ route: snapshot.route as ModelRoute, params: snapshot.params });
    }
    if (dropped.length === 0) continue;
    const refetch = (): void => {
      if (client.connection.kind !== "online") return;
      for (const { route, params } of dropped.splice(0)) {
        void client
          .callRaw(route, typed(inputOfText(params)))
          .then(({ body, protocol }) =>
            putSnapshot({ environment: client.id, route, params, protocol, body, at: Date.now() }),
          )
          .catch(() => undefined);
      }
    };
    stops.push(client.onConnection(refetch));
    refetch();
  }
  return () => {
    for (const stop of stops) stop();
  };
}
