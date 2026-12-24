// Seam 2, ticket 76: a room's type on the Board (ADR 0013; DESIGN "Room
// types"; CHIP-14, CHIP-16), against the box's real daemon serving the world
// of `fixtures/room-context/world.ts`, in both colour schemes. A room
// created with a type shows it as its own chip in the room's header, in its
// own hue with its icon and word, and its meaning as the title; a room with
// no type shows none. The chip is found by its `data-room-type` attribute
// inside the header, never by `.chip`, a tone class or its text (CHIP-16).
//
// Ported from matt-board's `test/seam2/38-room-types.spec.ts` (each ported
// test names its origin). Changed in agent-flow: the type sits in the room's
// own header (ADR 0028), not the top bar. Not ported here: the type on home's
// rows. On the graph (ticket 18, ADR 0049), a room's ticket shows its type as
// its Type badge, from the room's Record, and its detail the full tag and the
// room's kind chip; a room with no type shows no badge.

import type { Page } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { expect } from "./fixture.ts";
import { field, nodeEl, openEffort, openNode } from "./fixtures/graph/graph.ts";
import { CONTEXT, openRoom, test } from "./fixtures/room-context/world.ts";

const typeChip = (page: Page) => page.locator("[data-room-header] [data-room-type]");

/** A chip's background as the page draws it. */
function background(page: Page): Promise<string> {
  return typeChip(page).evaluate(
    (el) =>
      (
        globalThis as unknown as { getComputedStyle(n: unknown): { backgroundColor: string } }
      ).getComputedStyle(el).backgroundColor,
  );
}

// from test/seam2/38-room-types.spec.ts "a room's type shows in its top bar, its Requires-attention row and on its graph node"
test("each room's type shows in its header with its icon, word and meaning; a room with no type shows none", async ({
  page,
  site,
  box,
}) => {
  const seen = new Set<string>();
  for (const [room, type, word, icon, meaning] of [
    ["04", "technical", "Technical", "code-xml", /how it is built/],
    ["06", "domain", "Domain", "book-open", /its rules, terms and users/],
    ["07", "experience", "Experience", "palette", /how it looks and feels/],
  ] as const) {
    await openRoom(page, site, box, room);
    const chip = typeChip(page);
    await expect(chip).toHaveAttribute("data-room-type", type);
    await expect(chip).toHaveText(word);
    await expect(chip).toHaveAttribute("title", meaning);
    await expect(chip.locator(`[data-icon="${icon}"]`)).toHaveCount(1);
    // Its own hue: each type's tint differs from the others'.
    seen.add(await background(page));
  }
  expect(seen.size).toBe(3);

  await openRoom(page, site, box, "08");
  await expect(page.locator("[data-room-header] [data-room-status]")).toBeVisible();
  await expect(typeChip(page)).toHaveCount(0);
});

// from test/seam2/38-room-types.spec.ts "at 390 px the next item shows its room's type"
test("at 390 px the room's header still shows its type", async ({ page, site, box }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "07");
  await expect(typeChip(page)).toHaveText("Experience");
  await expect(typeChip(page)).toBeInViewport();
});

// new: ticket 18, ADR 0049 (the Type badge from the room's Record; the kind in the detail)
test("on the graph each room's ticket shows its type as its Type badge, and its detail the tag and the room's kind", async ({
  page,
  site,
  box,
}) => {
  const model: EffortModel = await openEffort(page, site, box, CONTEXT);
  const served = (id: string) => {
    const node = model.nodes.find((n) => n.type === "ticket" && n.id === id);
    return node?.type === "ticket" ? [node.typeBadge, node.roomKind] : null;
  };
  // [room, its type, its word, its type's icon, its kind, its word, its kind's icon]
  for (const [room, type, word, icon, kind, kindWord, kindIcon] of [
    ["04", "technical", "Technical", "code-xml", "grilling", "Grilling", "circle-question-mark"],
    ["06", "domain", "Domain", "book-open", "grilling", "Grilling", "circle-question-mark"],
    ["07", "experience", "Experience", "palette", "prototype", "Prototype", "app-window"],
  ] as const) {
    const id = `decision:${room}`;
    expect(served(id), id).toEqual([type, kind]);
    const badge = nodeEl(page, id).locator("[data-type-badge]");
    await expect(badge, id).toHaveAttribute("data-ticket-type", type);
    await expect(badge, id).toHaveAttribute("title", word);
    await expect(nodeEl(page, id).getByRole("img", { name: word, exact: true }), id).toBeVisible();
    await expect(badge.locator(`[data-icon="${icon}"]`), id).toHaveCount(1);
    // The kind is off the node.
    await expect(nodeEl(page, id).locator("[data-room-kind]"), id).toHaveCount(0);
    await openNode(page, id);
    const tag = field(page, "type").locator("[data-ticket-type]");
    await expect(tag, id).toHaveText(word);
    await expect(tag.locator(`[data-icon="${icon}"]`), id).toHaveCount(1);
    const chip = field(page, "type").locator("[data-room-kind]");
    await expect(chip, id).toHaveAttribute("data-room-kind", kind);
    await expect(chip, id).toHaveText(kindWord);
    await expect(chip.locator(`[data-icon="${kindIcon}"]`), id).toHaveCount(1);
  }
  // Room 08's Record names no type: no badge, no stripe; its kind still in the detail.
  await expect(nodeEl(page, "decision:08").locator("[data-ticket-type]")).toHaveCount(0);
  await expect(nodeEl(page, "decision:08")).not.toHaveAttribute("data-type-stripe");
  await openNode(page, "decision:08");
  await expect(field(page, "type").locator("[data-room-kind]")).toHaveText("Grilling");
});
