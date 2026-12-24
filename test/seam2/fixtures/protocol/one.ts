// An Environment that answers protocol 1 (ticket 21; GEN-3, API-7): the box's
// daemon speaks protocol 2, so `speakProtocol1` makes its `hello` say 1 and
// turns each read body the page adapts (`home`, `effort`, `room`) back into
// the shape a protocol-1 daemon really sends, typed by the frozen
// `web/src/generated/protocol-1/`. The page must then read them through its
// adapter (`web/src/api/protocol.ts`).
//
// Protocol 2's renames go back (`settled` to `archive` and `archived`,
// `settleOffered` to `archiveOffered`) and the fields it added go (a ticket's
// Ticket type, room kind, last worker and lead; a room's outstanding Send; a
// Card's Send state); protocol 1's home keeps its `nextForYou` list (ticket 22).
// An effort's name and Project go back to its `title`, the basename the
// protocol-1 daemon served: the Project's name (ticket 23).

import type { Page, Route } from "@playwright/test";
import type { Banner } from "../../../../web/src/generated/Banner.ts";
import type { CardView } from "../../../../web/src/generated/CardView.ts";
import type { EffortFlags } from "../../../../web/src/generated/EffortFlags.ts";
import type { EffortModel } from "../../../../web/src/generated/EffortModel.ts";
import type { EffortProject } from "../../../../web/src/generated/EffortProject.ts";
import type { Home } from "../../../../web/src/generated/Home.ts";
import type { ModelNode } from "../../../../web/src/generated/ModelNode.ts";
import type { Banner as Banner1 } from "../../../../web/src/generated/protocol-1/Banner.ts";
import type { CardView as CardView1 } from "../../../../web/src/generated/protocol-1/CardView.ts";
import type { EffortFlags as EffortFlags1 } from "../../../../web/src/generated/protocol-1/EffortFlags.ts";
import type { EffortModel as EffortModel1 } from "../../../../web/src/generated/protocol-1/EffortModel.ts";
import type { Home as Home1 } from "../../../../web/src/generated/protocol-1/Home.ts";
import type { ModelNode as ModelNode1 } from "../../../../web/src/generated/protocol-1/ModelNode.ts";
import type { RoomSummary as RoomSummary1 } from "../../../../web/src/generated/protocol-1/RoomSummary.ts";
import type { RoomView as RoomView1 } from "../../../../web/src/generated/protocol-1/RoomView.ts";
import type { RoomSummary } from "../../../../web/src/generated/RoomSummary.ts";
import type { RoomView } from "../../../../web/src/generated/RoomView.ts";
import type { TestEnvironment } from "../../fixture.ts";
import { speak, throughDaemon } from "../environments/routes.ts";

/** An effort's `title` in place of its name and Project: the Project's name, as protocol 1 named it. */
function titled<T extends { name: string | null; project: EffortProject | null; effort: string }>({
  name: _name,
  project,
  ...rest
}: T) {
  return { ...rest, title: project?.name ?? rest.effort };
}

function flags({ settled, ...rest }: EffortFlags): EffortFlags1 {
  return { ...rest, archived: settled };
}

function banner(b: Banner): Banner1 {
  if (b.kind !== "merged") return b;
  const { settleOffered, ...rest } = b;
  return { ...rest, archiveOffered: settleOffered };
}

function summary({ outstanding: _outstanding, ...rest }: RoomSummary): RoomSummary1 {
  return rest;
}

function node(n: ModelNode): ModelNode1 {
  if (n.type !== "ticket") return n;
  const {
    typeBadge: _typeBadge,
    roomKind: _roomKind,
    lastWorker: _lastWorker,
    lead: _lead,
    room,
    ...rest
  } = n;
  return { ...rest, room: room === null ? null : summary(room) };
}

function card(c: CardView): CardView1 {
  if (c.kind !== "card") return c;
  const { send: _send, ...rest } = c;
  return rest;
}

/** Home as a protocol-1 daemon sends it. */
export function home1({ settled, ...rest }: Home): Home1 {
  // Protocol 1 still served Next for you: every card's items, longest waiting first.
  const nextForYou = rest.efforts.flatMap((card) => card.waiting).sort((a, b) => a.since - b.since);
  return {
    ...rest,
    efforts: rest.efforts.map(titled),
    nextForYou,
    archive: settled.map((row) => ({ ...titled(row), flags: flags(row.flags) })),
  };
}

/** The effort model as a protocol-1 daemon sends it. */
export function effort1(model: EffortModel): EffortModel1 {
  return {
    ...titled(model),
    flags: flags(model.flags),
    banners: model.banners.map(banner),
    nodes: model.nodes.map(node),
    rooms: model.rooms.map(summary),
  };
}

/** The room view as a protocol-1 daemon sends it. */
export function room1(view: RoomView): RoomView1 {
  return {
    ...view,
    record: view.record === null ? null : { ...view.record, cards: view.record.cards.map(card) },
  };
}

/** Makes `environment` answer protocol 1: its `hello`, and its read bodies. */
export async function speakProtocol1(page: Page, environment: TestEnvironment): Promise<void> {
  await speak(page, environment, { protocol: 1 });
  await page.route(
    (url) => url.origin === environment.address && url.pathname.startsWith("/api/"),
    (route: Route) => {
      if (route.request().method() !== "GET") return route.fallback();
      const path = new URL(route.request().url()).pathname;
      if (path === "/api/home") return throughDaemon(route, (b) => home1(b as Home));
      if (/^\/api\/efforts\/[^/]+$/.test(path))
        return throughDaemon(route, (b) => effort1(b as EffortModel));
      if (/^\/api\/efforts\/[^/]+\/rooms\/[^/]+$/.test(path))
        return throughDaemon(route, (b) => room1(b as RoomView));
      return route.fallback();
    },
  );
}
