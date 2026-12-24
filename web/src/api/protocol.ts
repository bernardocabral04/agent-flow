// The protocols the page speaks (GEN-3; ADR 0034 "Versions"): N, the generated
// `PROTOCOL`, and N−1. On a `PROTOCOL` bump the previous generated directory is
// frozen as `web/src/generated/protocol-<N−1>/`, and this file alone maps its
// responses to N's, one entry of ADAPTERS per route whose shape changed. Both
// go at the next bump.
//
// Protocol 2 (ADR 0044; spec "The protocol rises from 1 to 2"): the Settled
// rename. A protocol-1 Environment's bodies are mapped here so its reads keep
// working on the page until its Release:
//
// - `home`: its `archive` list is the `settled` list, and its `nextForYou`
//   list is dropped (ticket 22: Next for you left the API, and the page
//   draws each card's own items; the same change, within protocol 2);
// - every effort's flags: `archived` is `settled`;
// - the merged Banner: `archiveOffered` is `settleOffered`;
// - the fields protocol 2 added are filled with their "none": a ticket node
//   has no Ticket type (no Type badge), no room kind, no last worker and no
//   lead; a room has no outstanding Send; a Card no Send state (drawn as
//   today);
// - an effort's `title` (its repo's basename) gives way to its effort name
//   and its Project (ticket 23, ADR 0043): a protocol-1 body carries no repo
//   path to strip worktree folders from, nor a T3 project, so its name is its
//   basename title shown as it is, joined to its `open` title, and its
//   Project is none: that title with the folder mark.
//
// Writes are not adapted: the client builds paths only from the current
// routes (VW-3), so a write a protocol-1 daemon lacks (`settle`, `unsettle`;
// `lacks`) is disabled on the page while its Environment is behind.

import type { Banner } from "../generated/Banner";
import type { CardView } from "../generated/CardView";
import type { EffortFlags } from "../generated/EffortFlags";
import type { EffortModel } from "../generated/EffortModel";
import type { EffortProject } from "../generated/EffortProject";
import type { Home } from "../generated/Home";
import type { ModelNode } from "../generated/ModelNode";
import type { Banner as Banner1 } from "../generated/protocol-1/Banner";
import type { CardView as CardView1 } from "../generated/protocol-1/CardView";
import type { EffortFlags as EffortFlags1 } from "../generated/protocol-1/EffortFlags";
import type { EffortModel as EffortModel1 } from "../generated/protocol-1/EffortModel";
import type { Home as Home1 } from "../generated/protocol-1/Home";
import type { ModelNode as ModelNode1 } from "../generated/protocol-1/ModelNode";
import type { RoomSummary as RoomSummary1 } from "../generated/protocol-1/RoomSummary";
import type { RoomView as RoomView1 } from "../generated/protocol-1/RoomView";
import type { RouteTypes as RouteTypes1 } from "../generated/protocol-1/routes";
import type { RoomSummary } from "../generated/RoomSummary";
import type { RoomView } from "../generated/RoomView";
import { PROTOCOL, type RouteTypes } from "../generated/routes";
import { JOIN } from "../generated/words";

/** Maps one route's N−1 body to N's. */
type Adapters = {
  readonly [R in keyof RouteTypes]?: (body: unknown) => RouteTypes[R]["response"];
};

/** The protocol N−1, when it has a frozen directory and adapters; `null` at protocol 1. */
const PREVIOUS: number | null = 1;

/** What a protocol-1 body names an effort by: its repo's basename and its `open` title. */
interface Titled {
  readonly title: string;
  readonly subtitle: string | null;
}

/**
 * A protocol-1 effort's name and Project, in place of its `title`: the
 * basename as it is, joined to the `open` title; no Project, so the folder.
 */
function named<T extends Titled>({ title, ...rest }: T) {
  const project: EffortProject = {
    id: null,
    name: title,
    mark: { kind: "folder" },
    monogram: null,
  };
  const subtitle = rest.subtitle;
  // As the compiler joins them: the title alone when the `open` title is empty or repeats it.
  const name =
    subtitle === null || subtitle === "" || subtitle === title
      ? title
      : `${title}${JOIN}${subtitle}`;
  return { ...rest, name, project };
}

/** An effort's flags: `archived` is `settled`. */
function flags({ archived, ...rest }: EffortFlags1): EffortFlags {
  return { ...rest, settled: archived };
}

/** A Banner: the merged one's `archiveOffered` is `settleOffered`. */
function banner(b: Banner1): Banner {
  if (b.kind !== "merged") return b;
  const { archiveOffered, ...rest } = b;
  return { ...rest, settleOffered: archiveOffered };
}

/** A room's summary: no outstanding Send. */
function roomSummary(room: RoomSummary1): RoomSummary {
  return { ...room, outstanding: null };
}

/** A node: a ticket has no Ticket type, room kind, last worker or lead. */
function node(n: ModelNode1): ModelNode {
  if (n.type !== "ticket") return n;
  return {
    ...n,
    room: n.room === null ? null : roomSummary(n.room),
    typeBadge: null,
    roomKind: null,
    lastWorker: null,
    lead: null,
  };
}

/** A Card in a room's Record: no Send state. */
function card(c: CardView1): CardView {
  return c.kind === "card" ? { ...c, send: null } : c;
}

/** Home: its `archive` list is the `settled` list, and its `nextForYou` list is dropped. */
function home({ archive, nextForYou: _nextForYou, efforts, ...rest }: Home1): Home {
  return {
    ...rest,
    efforts: efforts.map(named),
    settled: archive.map((row) => ({ ...named(row), flags: flags(row.flags) })),
  };
}

/** The effort model: its flags, Banners, nodes and rooms. */
function effort(model: EffortModel1): EffortModel {
  return {
    ...named(model),
    flags: flags(model.flags),
    banners: model.banners.map(banner),
    nodes: model.nodes.map(node),
    rooms: model.rooms.map(roomSummary),
  };
}

/** The room view: its Record's Cards. */
function room(view: RoomView1): RoomView {
  return {
    ...view,
    record: view.record === null ? null : { ...view.record, cards: view.record.cards.map(card) },
  };
}

/**
 * The write routes N−1 lacks: writes are not adapted (the client builds paths
 * only from N's routes, VW-3), so a view disables them on an Environment
 * behind the page.
 */
const MISSING: ReadonlySet<keyof RouteTypes> = new Set(["settle", "unsettle"]);

/** N−1's adapters, by route; a route absent here kept its shape. */
const ADAPTERS: Adapters = {
  home: (body) => home(body as RouteTypes1["home"]["response"]),
  effort: (body) => effort(body as RouteTypes1["effort"]["response"]),
  room: (body) => room(body as RouteTypes1["room"]["response"]),
};

/** The protocols the page speaks, newest first. */
export const SPOKEN: readonly number[] = PREVIOUS === null ? [PROTOCOL] : [PROTOCOL, PREVIOUS];

/** Whether the page speaks `protocol`. */
export function speaks(protocol: number): boolean {
  return SPOKEN.includes(protocol);
}

/** Whether a daemon on `protocol` is behind the page (it speaks N−1: it works, and shows "behind"). */
export function isBehind(protocol: number): boolean {
  return speaks(protocol) && protocol < PROTOCOL;
}

/** Whether a daemon on `protocol` lacks `route`: N−1 and one of N's routes it has not. */
export function lacks(route: keyof RouteTypes, protocol: number): boolean {
  return protocol === PREVIOUS && MISSING.has(route);
}

/** `body` of `route` as N shapes it, from a daemon on `protocol` (one the page speaks). */
export function toCurrent<R extends keyof RouteTypes>(
  route: R,
  body: unknown,
  protocol: number,
): RouteTypes[R]["response"] {
  const adapter = protocol === PROTOCOL ? undefined : ADAPTERS[route];
  return (adapter === undefined ? body : adapter(body)) as RouteTypes[R]["response"];
}
