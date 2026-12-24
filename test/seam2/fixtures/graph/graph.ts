// What the graph's Seam 2 specs read off the page (ticket 73), every element
// by its `data-*` attribute (VW-5, CHIP-8, CHIP-16): the graph by
// `data-graph`, a node by `data-node`, a collapsed block by `data-block`, a
// lane label by `data-lane`, an edge by `data-edge`, an edge marker by
// `data-edge-marker`, the node detail by `data-node-detail`, one of its fields
// by `data-detail-field`, a node's pressable body by `data-node-body`.
//
// Ported from matt-board's `test/seam2/fixtures/19/graph.ts` (its page
// readers; the Board's own writers are the journals of `world.ts` here).

import type { Frame, Locator, Page, Response } from "@playwright/test";
import type { EffortModel } from "../../../../web/src/generated/EffortModel.ts";
import { BOX, openPaired, type TestEnvironment } from "../../fixture.ts";

/** The effort page. */
export const effortPage = (page: Page): Locator => page.locator('[data-view="effort"]');
/** The graph. */
export const graph = (page: Page): Locator => effortPage(page).locator("[data-graph]");
/** A node of the graph, by its id. */
export const nodeEl = (page: Page, id: string): Locator =>
  graph(page).locator(`[data-node="${id}"]`);
/** The node detail. */
export const detail = (page: Page): Locator => graph(page).locator("[data-node-detail]");
/** One field of the node detail, by its key (`blocked-by`, `sha`, `verdict`, …). */
export const field = (page: Page, key: string): Locator =>
  detail(page).locator(`[data-detail-field="${key}"]`);
/** One agent's entry in the node detail. */
export const detailAgent = (page: Page, name: string): Locator =>
  detail(page).locator(`[data-detail-agents] [data-agent="${name}"]`);

/** Waits for `box`'s `effort` body for `effort` (at `at` when given), answered 200. */
export function served(
  page: Page,
  box: TestEnvironment,
  effort: string,
  at?: number,
): Promise<EffortModel> {
  const url = `${box.address}/api/efforts/${effort}${at === undefined ? "" : `?at=${at}`}`;
  return page
    .waitForResponse(
      (r: Response) => r.url() === url && r.request().method() === "GET" && r.status() === 200,
    )
    .then((r) => r.json() as Promise<EffortModel>);
}

/**
 * Reloads `effort`'s page; answers the first model served to the reloaded
 * page. A read the page before the reload still had on its way is not it: its
 * body goes with that page.
 */
export async function reloadEffort(
  page: Page,
  box: TestEnvironment,
  effort: string,
): Promise<EffortModel> {
  const url = `${box.address}/api/efforts/${effort}`;
  let reloaded = false;
  const committed = (frame: Frame): void => {
    if (frame === page.mainFrame()) reloaded = true;
  };
  page.on("framenavigated", committed);
  try {
    const read = page.waitForRequest((r) => reloaded && r.url() === url && r.method() === "GET");
    await Promise.all([read, page.reload()]);
    const response = await (await read).response();
    if (response?.status() !== 200) throw new Error(`${url} answered ${response?.status()}`);
    return (await response.json()) as EffortModel;
  } finally {
    page.off("framenavigated", committed);
  }
}

/** Opens `effort`'s page (at `at` when given) paired with the box; answers what it served. */
export async function openEffort(
  page: Page,
  site: string,
  box: TestEnvironment,
  effort: string,
  at?: number,
): Promise<EffortModel> {
  const model = served(page, box, effort, at);
  const query = at === undefined ? "" : `?at=${at}`;
  await openPaired(page, site, `/e/${BOX}/${effort}${query}`, [box]);
  return model;
}

/** Opens a node's detail: its body focused first (as Tab does, so the graph pans a clipped node into view), then pressed unless it is open already. */
export async function openNode(page: Page, id: string): Promise<void> {
  const body = nodeEl(page, id).locator("[data-node-body]").first();
  await body.focus();
  const open =
    (await body.getAttribute("aria-pressed")) === "true" ||
    (await body.getAttribute("aria-expanded")) === "true";
  if (!open) await body.click();
}

/** An attribute of every element `selector` finds in the graph, in document order. */
function attributes(page: Page, selector: string, name: string): Promise<string[]> {
  return graph(page)
    .locator(selector)
    .evaluateAll(
      (els, attr) =>
        els.map((el) =>
          String((el as unknown as { getAttribute(a: string): string | null }).getAttribute(attr)),
        ),
      name,
    );
}

/** The Swimlanes drawn, top to bottom. */
export const laneOrder = (page: Page): Promise<string[]> =>
  attributes(page, "[data-graph-lanes] [data-lane]", "data-lane");

/** The ids of the nodes drawn. */
export const drawnNodes = (page: Page): Promise<string[]> =>
  attributes(page, "[data-graph-world] [data-node]", "data-node");

/** The ghost nodes drawn. */
export const ghostNodes = (page: Page): Promise<string[]> =>
  attributes(page, "[data-graph-world] [data-node][data-ghost]", "data-node");

/** The edges drawn, each `[from, to]`. */
export async function drawnEdges(page: Page): Promise<[string, string][]> {
  return (await attributes(page, "[data-edge]", "data-edge")).map((e) => {
    const [from = "", to = ""] = e.split(">");
    return [from, to];
  });
}

/** A box in the graph's own coordinates (its style props). */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Every drawn unit's place in graph coordinates, by its node id or `block:<key>`. */
export async function graphPositions(page: Page): Promise<Record<string, Box>> {
  const rows = await graph(page)
    .locator("[data-graph-world] [data-node], [data-graph-world] [data-block]")
    .evaluateAll((els) =>
      els.map((el) => {
        const e = el as unknown as {
          getAttribute(a: string): string | null;
          style: { left: string; top: string; width: string; height: string };
        };
        const id = e.getAttribute("data-node") ?? `block:${e.getAttribute("data-block")}`;
        return [
          id,
          {
            x: Number.parseFloat(e.style.left),
            y: Number.parseFloat(e.style.top),
            w: Number.parseFloat(e.style.width),
            h: Number.parseFloat(e.style.height),
          },
        ] as const;
      }),
    );
  return Object.fromEntries(rows);
}

/** A screen rectangle. */
export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** The view area's rectangle on screen. */
export async function viewRect(page: Page): Promise<Rect> {
  const box = await graph(page).locator("[data-graph-view]").boundingBox();
  if (box === null) throw new Error("the graph's view is not drawn");
  return { left: box.x, top: box.y, right: box.x + box.width, bottom: box.y + box.height };
}

/** Every drawn unit's rectangle on screen, by its node id or `block:<key>`. */
export async function unitRects(page: Page): Promise<Record<string, Rect>> {
  const out: Record<string, Rect> = {};
  for (const el of await graph(page)
    .locator("[data-graph-world] [data-node], [data-graph-world] [data-block]")
    .all()) {
    const id =
      (await el.getAttribute("data-node")) ?? `block:${await el.getAttribute("data-block")}`;
    const box = await el.boundingBox();
    if (box !== null) {
      out[id] = { left: box.x, top: box.y, right: box.x + box.width, bottom: box.y + box.height };
    }
  }
  return out;
}

/** Whether `a` lies wholly inside `b` (half a pixel of slack). */
export const inside = (a: Rect, b: Rect): boolean =>
  a.left >= b.left - 0.5 &&
  a.right <= b.right + 0.5 &&
  a.top >= b.top - 0.5 &&
  a.bottom <= b.bottom + 0.5;

/** How many units are clipped on each side of the view. */
export function clippedCounts(
  rects: Record<string, Rect>,
  view: Rect,
): { left: number; right: number } {
  const out = { left: 0, right: 0 };
  for (const r of Object.values(rects)) {
    if (r.left < view.left - 0.5) out.left++;
    else if (r.right > view.right + 0.5) out.right++;
  }
  return out;
}

/** The edge markers drawn, each with the count it says. */
export async function edgeMarkers(page: Page): Promise<Record<string, number>> {
  const out: Record<string, number> = {};
  for (const el of await graph(page).locator("[data-edge-marker]").all()) {
    const side = (await el.getAttribute("data-edge-marker")) ?? "";
    const n = /(\d+) more/.exec((await el.textContent()) ?? "");
    out[side] = Number(n?.[1] ?? Number.NaN);
  }
  return out;
}

/**
 * Whether an element is drawn as a chip: a fill, an outline or a border on
 * it, on anything inside it, or on anything around it up to its node's body.
 * Run in the page (`locator.evaluate(drawnAsChip)`): it reads computed style.
 */
export function drawnAsChip(el: unknown): boolean {
  type El = {
    parentElement: El | null;
    hasAttribute(name: string): boolean;
    querySelectorAll(selector: string): ArrayLike<El>;
  };
  type Style = { backgroundColor: string; boxShadow: string; borderTopStyle: string };
  const view = globalThis as unknown as { getComputedStyle(e: El): Style };
  const filled = (e: El): boolean => {
    const s = view.getComputedStyle(e);
    return (
      s.backgroundColor !== "rgba(0, 0, 0, 0)" ||
      s.boxShadow !== "none" ||
      s.borderTopStyle !== "none"
    );
  };
  const self = el as El;
  if (filled(self) || Array.from(self.querySelectorAll("*")).some(filled)) return true;
  for (let up = self.parentElement; up !== null; up = up.parentElement) {
    if (up.hasAttribute("data-node-body") || up.hasAttribute("data-node")) return false;
    if (filled(up)) return true;
  }
  return false;
}

/**
 * What a node's top line cuts, where ADR 0049 cuts no word: the line itself
 * and each chip text inside it, by its text, when its content overflows its
 * box. Run in the page (`locator.evaluate(cutParts)`).
 */
export function cutParts(el: unknown): string[] {
  type El = {
    scrollWidth: number;
    clientWidth: number;
    textContent: string | null;
    querySelectorAll(selector: string): ArrayLike<El>;
  };
  const line = el as El;
  return [line, ...Array.from(line.querySelectorAll(".node-chip-text"))]
    .filter((e) => e.scrollWidth > e.clientWidth)
    .map((e) => e.textContent ?? "");
}

/**
 * A node's stripe as the page draws it (ADR 0049): the width and colour of
 * its body's `::before`, beside its Type badge's colour. Run in the page on
 * the node (`locator.evaluate(stripeOf)`).
 */
export function stripeOf(el: unknown): { width: string; colour: string; badge: string | null } {
  type El = { querySelector(selector: string): El | null };
  type Style = { width: string; backgroundColor: string; color: string };
  const view = globalThis as unknown as { getComputedStyle(e: El, pseudo?: string): Style };
  const node = el as El;
  const body = node.querySelector("[data-node-body]");
  const badge = node.querySelector("[data-type-badge]");
  if (body === null) return { width: "", colour: "", badge: null };
  const before = view.getComputedStyle(body, "::before");
  return {
    width: before.width,
    colour: before.backgroundColor,
    badge: badge === null ? null : view.getComputedStyle(badge).color,
  };
}
