// Seam 2, ticket 80: the phone (User Story 65; DESIGN "Type": "Phone: every
// control at least 44 × 44 px"; spec "Seam 2": "the phone at 44 px"; VW-5).
// Every view of the cross-view world (`fixtures/cross-view/world.ts`), at
// 390 × 844 with touch, in its default state and in the states a tap opens
// (the drawer, the Settled shelf, node detail, a staged answer, a thread, the
// Prototype's full screen, a Remove confirm), the pairing page and the
// Forbidden view included: every control is at least
// 44 px each way (`fixtures/cross-view/touch.ts` says what a control is and
// what is exempt), and nothing runs past the phone's width.
//
// Ticket 28 (ADR 0050; user story 47): the drawer's rows are the Mac's one-line
// rows, with 44 px targets.
//
// Ticket 26 (ADR 0044; user story 56): on every page of an effort the header
// reads the effort's crumb, its Project mark and its name, then the page's own
// segment (`› Room NN · …`, a Document's name), truncated at the end; the tab
// title reads the same (an effort's page against `fixtures/project-mark/
// world.ts`, a room's and a Document's against the cross-view world).
//
// New for agent-flow: matt-board checked the phone inside its keyboard
// sweep (`test/seam2/27-keyboard.spec.ts`, `expectTouch`); here each view
// has its own case. A view's own spec may check its controls too; this one
// holds every view to the rule in one place.

import type { Page, Response } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { BOX, expect, MAC, openPaired, type TestEnvironment, test } from "./fixture.ts";
import { overflowX, touchControls, underTouch } from "./fixtures/cross-view/touch.ts";
import {
  CROSS,
  crossWorld,
  openCross,
  PATHS,
  REMOTE,
  refuseTheDevice,
  settled,
} from "./fixtures/cross-view/world.ts";
import { LONG, projectMarkWorld } from "./fixtures/project-mark/world.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

const world = crossWorld();
test.afterAll(() => world.dispose());
test.use({
  boxOptions: { state: world.box },
  macOptions: { state: world.mac },
  viewport: { width: 390, height: 844 },
  hasTouch: true,
  isMobile: true,
});

/** Every control 44 px or more, and the page within the phone's width, in this state. */
async function expectPhone(page: Page, where: string): Promise<void> {
  const controls = await touchControls(page);
  expect(controls.length, `${where}: controls`).toBeGreaterThan(0);
  expect(underTouch(controls), `${where}: controls under 44 px`).toEqual([]);
  expect(await overflowX(page), `${where}: px past the phone's width`).toBeLessThanOrEqual(0);
}

test("home: the efforts and their items, the Settled shelf open", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.home);
  await settled(page, "home");
  await expectPhone(page, "home");
  await page.locator("[data-home-settled-toggle]").tap();
  await expect(page.locator("[data-home-settled-toggle]")).toHaveAttribute("aria-expanded", "true");
  await expectPhone(page, "home, Settled shelf open");
  await expectNoArchive(page);
});

test("the drawer: the efforts, the open effort's rooms, the Environments and the theme", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.room("04"));
  await settled(page, "room");
  await page.locator("[data-menu-button]").tap();
  const drawer = page.locator("[data-phone-menu]");
  await expect(drawer.locator('[data-sidebar-room="05"]')).toBeVisible();
  await expect(drawer.locator(`[data-sidebar-effort="${MAC}/${REMOTE}"]`)).toBeVisible();
  await expect(drawer.locator("[data-next-for-you], [data-next-item]")).toHaveCount(0);
  await expect(page.locator("[data-appbar] [data-next-for-you-count]")).toHaveCount(0);
  // The same one-line rows as the Mac's (ADR 0050), 44 px each: the mark, the
  // title, the Count; the room rows only their dot and title.
  const rows = drawer.locator("[data-sidebar-effort]");
  expect(await rows.count()).toBeGreaterThan(1);
  for (const row of await rows.all()) {
    await expect(row.locator("[data-project-mark]")).toHaveCount(1);
    await expect(row.locator("[data-effort-title]")).toHaveCount(1);
    await expect(row).toHaveAttribute("title", / · on The (box|Mac) · /);
    expect((await row.boundingBox())?.height).toBe(44);
  }
  const room = drawer.locator('[data-sidebar-room="05"]');
  await expect(room.locator("[data-dot]")).toHaveAttribute("role", "img");
  expect((await room.boundingBox())?.height).toBe(44);
  await expect
    .poll(
      async () => (await page.locator('[data-phone-menu] [aria-modal="true"]').boundingBox())?.x,
    )
    .toBe(0);
  await expectPhone(page, "the drawer");
});

test("the effort page: the Banner, Main asks you, the Status band and the list; a node's detail", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.effort);
  await settled(page, "effort");
  await expectPhone(page, "the effort page");
  await page.locator('[data-graph-phone] [data-node="decision:04"] [data-node-body]').tap();
  await expect(
    page.locator('[data-node-detail="decision:04"] [data-room-link="04"]'),
  ).toBeVisible();
  await expectPhone(page, "the effort page, node detail open");
});

test("a room: the Card, a staged answer and the dock, the thread open", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.room("04"));
  await settled(page, "room");
  await expectPhone(page, "a room");
  await page.locator('[data-card-accept="recommendation"]').tap();
  await expect(page.locator("[data-dock] [data-staged-remove]")).toHaveCount(1);
  await page.locator("[data-thread-toggle]").tap();
  await expect(page.locator("[data-thread-input]")).toBeVisible();
  await expectPhone(page, "a room, staged and thread open");
});

test("an Offline room on the Mac's effort", async ({ page, site, box, mac }) => {
  await openCross(page, site, box, mac, PATHS.remoteRoom);
  await settled(page, "remoteRoom");
  await expectPhone(page, "an Offline room");
});

test("a Prototype room: its row, and full screen", async ({ page, site, box, mac }) => {
  await openCross(page, site, box, mac, PATHS.room("06"));
  await settled(page, "phonePrototype");
  await expectPhone(page, "a Prototype room");
  await page.locator("[data-proto-row]").tap();
  await expect(page.locator("[data-proto-fullscreen] [data-proto-close]")).toBeVisible();
  await expectPhone(page, "the Prototype full screen");
});

test("a Document", async ({ page, site, box, mac }) => {
  await openCross(page, site, box, mac, PATHS.document("CONTEXT.md"));
  await settled(page, "document");
  await expectPhone(page, "a Document");
});

test("the Environments, a Remove confirm, the devices, the pairing page and Settings", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.environments);
  await settled(page, "environments");
  const panel = page.locator(`[data-environment-panel="${MAC}"]`);
  await expectPhone(page, "the Environments");
  await panel.locator("[data-environment-remove]").tap();
  await expect(panel.locator("[data-environment-remove-confirm]")).toBeVisible();
  await expectPhone(page, "the Environments, Remove asked");

  await openCross(page, site, box, mac, PATHS.devices);
  await settled(page, "devices");
  await expectPhone(page, "the devices");

  await openCross(page, site, box, mac, PATHS.pair);
  await settled(page, "pair");
  await expectPhone(page, "the pairing page");

  await openCross(page, site, box, mac, PATHS.settings);
  await settled(page, "settings");
  await expectPhone(page, "Settings");
});

test("the Forbidden view", async ({ page, site, box, mac }) => {
  refuseTheDevice(box);
  await openCross(page, site, box, mac, PATHS.effort);
  await settled(page, "forbidden");
  await expectPhone(page, "the Forbidden view");
});

test.describe("the header's crumb", () => {
  const marks = projectMarkWorld();
  test.afterAll(() => marks.dispose());
  test.use({ boxOptions: { state: marks.box } });

  test("is the effort's Project mark and its name, truncated at the end", async ({
    page,
    site,
    box,
  }) => {
    const name = `${LONG.project.name} · ${LONG.title}`;
    await openPaired(page, site, `/e/${BOX}/${LONG.effort}`, [box]);
    const title = page.locator("[data-appbar] [data-appbar-title]");
    const mark = title.locator("[data-project-mark]");
    await expect(mark).toHaveAttribute("data-project-mark", "lucide");
    await expect(mark).toHaveAttribute("aria-hidden", "true");
    const words = title.locator("[data-crumb-text]");
    await expect(words).toHaveText(name);
    await expect(page).toHaveTitle(`${name} · Agent Flow`);
    // Cut at its end: the words overflow their box, drawn with an ellipsis, inside the phone.
    await expect(words).toHaveCSS("text-overflow", "ellipsis");
    const cut = await words.evaluate((el) => {
      const box = el as unknown as { scrollWidth: number; clientWidth: number };
      return box.scrollWidth > box.clientWidth;
    });
    expect(cut).toBe(true);
    const right = await words.boundingBox();
    expect((right?.x ?? 0) + (right?.width ?? 0)).toBeLessThanOrEqual(390);
    expect((await mark.boundingBox())?.x ?? 0).toBeLessThan(right?.x ?? 0);
  });
});

/** The effort name `box` serves for `effort`, read as the page reads its effort. */
function servedName(page: Page, box: TestEnvironment, effort: string): Promise<string> {
  return page
    .waitForResponse(
      (r: Response) => r.url() === `${box.address}/api/efforts/${effort}` && r.status() === 200,
    )
    .then((r) => r.json() as Promise<EffortModel>)
    .then((model) => model.name ?? "");
}

for (const [path, segment] of [
  [PATHS.room("04"), "Room 04 · How long do journals keep history?"],
  [PATHS.document("CONTEXT.md"), "CONTEXT.md"],
] as const) {
  test(`the header on ${segment}: the effort's mark and crumb, then the page's, cut at the end`, async ({
    page,
    site,
    box,
    mac,
  }) => {
    const served = servedName(page, box, CROSS);
    await openCross(page, site, box, mac, path);
    const name = await served;
    const title = page.locator("[data-appbar] [data-appbar-title]");
    const mark = title.locator("[data-project-mark]");
    await expect(mark).toHaveAttribute("aria-hidden", "true");
    const words = title.locator("[data-crumb-text]");
    await expect(words).toHaveText(`${name} › ${segment}`);
    await expect(words).toHaveCSS("text-overflow", "ellipsis");
    await expect(words).toHaveCSS("white-space", "nowrap");
    const box390 = await words.boundingBox();
    expect((box390?.x ?? 0) + (box390?.width ?? 0)).toBeLessThanOrEqual(390);
    expect((await mark.boundingBox())?.x ?? 0).toBeLessThan(box390?.x ?? 0);
    await expect(page).toHaveTitle(`${name} › ${segment} · Agent Flow`);
  });
}
