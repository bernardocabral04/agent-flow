// Seam 2, ticket 80: the keyboard sweep (User Story 65; DESIGN "Focus"; spec
// "Seam 2"; VW-5): every clickable element is reachable with Tab and
// activated with Enter or Space, with the lime focus ring. One world
// (`fixtures/cross-view/world.ts`): an effort on the box with every kind of
// item, rich Cards, a Prototype room, Documents and the daemon's own Main
// down Banner, and an effort waiting on the Mac. A Tab walk over home, the
// effort page, a room, a Prototype room, an Offline room, a Document, the
// Environments, the devices, the pairing page, Settings and the Forbidden
// view, on the Mac and on the phone, in their default state
// and in the states a key opens (node detail, a replayed moment, a staged
// answer, a thread, the Prototype's feedback and full screen, the drawer, a
// Remove confirm). Each walk must reach every clickable element the page
// shows (`missed`), each stop must draw a whole lime ring (`noRing`), and each
// stop must be a native control the browser activates with Enter or Space
// (`custom`). Then Enter and Space activate a link and a button on each view.
//
// Ported from matt-board's `test/seam2/27-keyboard.spec.ts`; each ported test
// names its origin. Changed in agent-flow: the ring is a box-shadow over a
// transparent outline (`fixtures/cross-view/keyboard.ts`); the views are
// agent-flow's (an effort's address names its Environment, the room's thread
// is a side panel, the Environments and Settings are pages of their own).
// Not ported: the graph's pan cases (`graph.spec.ts` holds them).
//
// Every walk holds every stop to the rule. Each ring defect an earlier sweep
// found (`FINDINGS`, fixed by ticket 106) also keeps a test of its own, so it
// cannot come back unnoticed.

import type { Page } from "@playwright/test";
import { BOX, expect, MAC, test } from "./fixture.ts";
import {
  type RingFault,
  ringFaults,
  ringLine,
  tabWalk,
  type Walk,
} from "./fixtures/cross-view/keyboard.ts";
import { look } from "./fixtures/cross-view/palette.ts";
import {
  CROSS,
  crossWorld,
  openCross,
  PATHS,
  REMOTE,
  refuseTheDevice,
  settled,
} from "./fixtures/cross-view/world.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

const world = crossWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box }, macOptions: { state: world.mac } });

/** A ring defect the sweep found: the stops it is on, and the one fault it is. */
interface Finding {
  readonly stop: RegExp;
  readonly fault: RingFault;
}

/**
 * The ring defects the sweep found (ticket 80) and ticket 106 fixed, each
 * held by a test of its own below: its stop is reached, without its fault.
 */
const FINDINGS = {
  /** `web/src/views/room/room.css` `.strip-jump:focus-visible { outline: none }`. */
  stripJump: { stop: /data-strip-jump=/, fault: "no outline" },
  /** `web/src/views/room/room.css` `.thread-input:focus-visible { outline: none }`: the thread's box. */
  threadInput: { stop: /data-thread-input=/, fault: "no outline" },
  /** The same rule on the Prototype's feedback box, which shares the class. */
  feedbackInput: { stop: /data-feedback-input=/, fault: "no outline" },
  /** `web/src/views/room/room.css` `.proto-row:focus-visible { outline: none }`. */
  protoRow: { stop: /data-proto-row=/, fault: "no outline" },
  /** `web/src/views/effort/asks/asks.css` `.ask-line`: the ask's line runs to the page's edge, which cuts its ring. */
  askLine: { stop: /data-ask-toggle=/, fault: "clipped" },
  /** `web/src/views/effort/effort.css` `.effort-phone .effort-graph`: no room below the list's last node, whose ring the screen's bottom cuts. */
  lastNode: { stop: /data-node-body=\] "B1/, fault: "clipped" },
} as const satisfies Record<string, Finding>;

/** The walk's rule: every stop reached, and each with a whole lime ring. */
function expectWalk(walk: Walk, where: string): void {
  expect(walk.stops.length, `${where}: tab stops`).toBeGreaterThan(0);
  expect(walk.wrapped, `${where}: focus wraps round (nothing traps it)`).toBe(true);
  expect(walk.missed, `${where}: clickable elements Tab never reaches`).toEqual([]);
  const faulty = walk.stops.flatMap((stop) => {
    const faults = ringFaults(stop);
    return faults.length === 0 ? [] : [`${ringLine(stop)}: ${faults.join(", ")}`];
  });
  expect(faulty, `${where}: stops with no whole lime ring`).toEqual([]);
  expect(walk.custom, `${where}: stops that are not native controls`).toEqual([]);
}

/** The walk reached `finding`'s stop, and none of its stops has the finding's fault (once the view is fixed). */
function expectFixed(walk: Walk, finding: Finding, where: string): void {
  const stops = walk.stops.filter((stop) => finding.stop.test(stop.what));
  expect(stops.length, `${where}: the stop is reached`).toBeGreaterThan(0);
  expect(
    stops.filter((stop) => ringFaults(stop).includes(finding.fault)).map(ringLine),
    `${where}: stops with the fault "${finding.fault}"`,
  ).toEqual([]);
}

/** The stop list of `walk`, by what each is. */
const reached = (walk: Walk): string => walk.stops.map((stop) => stop.what).join("\n");

const room = (page: Page) => page.locator('[data-view="room"]');
const card = (page: Page) => page.locator("[data-card]");

test.describe("the Mac", () => {
  // from matt-board test/seam2/27-keyboard.spec.ts ("home: every row, card, Main-down action and both Archives; Enter follows a row's link")
  test("home: the Sidebar, every card and its items, the Settled shelf; Space opens the shelf, Enter follows an item", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.home);
    await settled(page, "home");
    const walk = await tabWalk(page);
    expectWalk(walk, "home");
    for (const want of [
      `data-sidebar-effort=${MAC}/${REMOTE}`,
      `data-home-item=${MAC}/${REMOTE}/room/03`,
      `data-home-item=${BOX}/${CROSS}/ask/1`,
      "data-home-settled-toggle=",
      "data-theme-choice=light",
    ]) {
      expect(reached(walk), `a stop for ${want}`).toContain(want);
    }
    // Next for you left no stop: no link, no list (ticket 22).
    expect(reached(walk)).not.toContain("data-next-for-you");
    expect(reached(walk)).not.toContain("data-next-item");

    const shelf = page.locator("[data-home-settled-toggle]");
    await shelf.focus();
    await page.keyboard.press("Space");
    await expect(shelf).toHaveAttribute("aria-expanded", "true");
    expectWalk(await tabWalk(page), "home, Settled shelf open");
    await expectNoArchive(page);

    await page.locator(`[data-home-item="${BOX}/${CROSS}/room/04"]`).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`${site}${PATHS.room("04")}`);
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("the effort page: graph, node detail, zoom, collapse and the scrubber; Enter selects a node, Space a control")
  test("the effort page: the Banner, Main asks you, the Status band, the graph, node detail and the Scrubber; Enter opens a node, Space closes it", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.effort);
    await settled(page, "effort");
    const walk = await tabWalk(page);
    expectWalk(walk, "effort page");
    for (const want of [
      "data-banner-action=abandon",
      "data-ask-option=A",
      "data-ask-own-text=",
      `data-attention=${CROSS}/ask/1`,
      "data-lane-toggle=decisions",
      "data-graph-fit=",
      "data-scrub-input=",
    ]) {
      expect(reached(walk), `a stop for ${want}`).toContain(want);
    }

    // Enter on a node opens its detail, whose links and Close are reachable.
    const node = page.locator('[data-node="decision:04"] [data-node-body]');
    await node.focus();
    await page.keyboard.press("Enter");
    const detail = page.locator('[data-node-detail="decision:04"]');
    await expect(detail.locator('[data-room-link="04"]')).toBeVisible();
    const withDetail = await tabWalk(page);
    expectWalk(withDetail, "effort page, node detail open");
    expect(reached(withDetail)).toContain("data-room-link=04");
    // Space on Close closes it.
    await detail.locator("[data-detail-close]").focus();
    await page.keyboard.press("Space");
    await expect(detail).toHaveCount(0);

    // The Scrubber from the keyboard: Home replays the first moment; Back to live is reachable and works with Enter.
    await page.locator("[data-scrub-input]").focus();
    await page.keyboard.press("Home");
    const live = page.locator("[data-scrub-live]");
    await expect(live).toBeVisible();
    await expect(page.locator('[data-view="effort"]')).toHaveAttribute("aria-busy", "false");
    expectWalk(await tabWalk(page), "effort page, replaying");
    await live.focus();
    await page.keyboard.press("Enter");
    await expect(live).toHaveCount(0);
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("a room: Cards, staging, the dock and the thread; Space stages, Enter moves to a Card")
  test("a room: the dots, the Card, staging, the dock and the thread; Enter moves to a Card, Space stages", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("04"));
    await settled(page, "room");
    expectWalk(await tabWalk(page), "room");

    // Enter on a Card's dot moves to it, and back.
    await room(page).locator('[data-room-dots] [data-dot="4.2"]').focus();
    await page.keyboard.press("Enter");
    await expect(card(page)).toHaveAttribute("data-card", "4.2");
    await room(page).locator('[data-room-dots] [data-dot="4.1"]').focus();
    await page.keyboard.press("Enter");
    await expect(card(page)).toHaveAttribute("data-card", "4.1");
    // Space stages the recommendation: Unstage and Send join the walk.
    await card(page).locator('[data-card-accept="recommendation"]').focus();
    await page.keyboard.press("Space");
    await expect(page.locator("[data-dock] [data-staged-remove]")).toHaveCount(1);
    // The thread opened with Enter: its reply box and Close join the walk.
    await page.locator("[data-thread-toggle]").focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-thread-input]")).toBeVisible();
    const open = await tabWalk(page);
    expectWalk(open, "room, staged and thread open");
    for (const want of [
      "data-staged-remove=",
      "data-send=",
      "data-thread-close=",
      "data-thread-input=",
    ]) {
      expect(reached(open), `a stop for ${want}`).toContain(want);
    }
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("a Prototype room: the frame, Full screen and Feedback; Enter opens full screen, Escape returns")
  test("a Prototype room: the frame, Full screen and Feedback; Space opens Feedback, Enter full screen, Escape returns", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("06"));
    await settled(page, "prototype");
    expectWalk(await tabWalk(page), "Prototype room");

    await page.locator("[data-feedback-toggle]").focus();
    await page.keyboard.press("Space");
    await expect(page.locator("[data-feedback-input]")).toBeVisible();
    expectWalk(await tabWalk(page), "Prototype room, feedback open");
    await page.keyboard.press("Escape");

    const full = page.locator("[data-proto-full]");
    await full.focus();
    await page.keyboard.press("Enter");
    const dialog = page.locator("[data-proto-fullscreen]");
    await expect(dialog.locator("[data-proto-close]")).toBeVisible();
    const inside = await tabWalk(page);
    expectWalk(inside, "Prototype full screen");
    expect(reached(inside)).toContain("data-proto-close=");
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(full).toBeFocused();
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("the Document view: Enter follows a Document link")
  test("a Document: Enter follows a Document link", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.document("CONTEXT.md"));
    await settled(page, "document");
    expectWalk(await tabWalk(page), "Document");
    await page.locator('[data-md-link="document"]').focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`${site}${PATHS.document("spec.md")}`);
    await expect(page.locator('[data-md-link="external"]')).toHaveText("external");
    expectWalk(await tabWalk(page), "Document, the spec");
  });

  // new: the Environments, their devices and Settings are pages of their own in agent-flow
  test("the Environments: Space asks to remove one, its confirm is reachable, Enter cancels", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.environments);
    await settled(page, "environments");
    const panel = page.locator(`[data-environment-panel="${MAC}"]`);
    const remove = panel.locator("[data-environment-remove]");
    expectWalk(await tabWalk(page), "Environments");
    await remove.focus();
    await page.keyboard.press("Space");
    const cancel = panel.locator("[data-environment-remove-cancel]");
    await expect(cancel).toBeVisible();
    await expect(panel.locator("[data-environment-remove-confirm]")).toBeVisible();
    const confirming = await tabWalk(page);
    expectWalk(confirming, "Environments, Remove asked");
    expect(reached(confirming)).toContain("data-environment-remove-confirm=");
    await cancel.focus();
    await page.keyboard.press("Enter");
    await expect(cancel).toHaveCount(0);
    await expect(panel.locator("[data-environment-remove]")).toBeVisible();
  });

  test("the devices and Settings: Space picks a theme", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.devices);
    await settled(page, "devices");
    expectWalk(await tabWalk(page), "devices");

    await openCross(page, site, box, mac, PATHS.settings);
    await settled(page, "settings");
    expectWalk(await tabWalk(page), "Settings");
    await page.locator('[data-view="settings"] [data-theme-choice="light"]').focus();
    await page.keyboard.press("Space");
    await expect.poll(async () => (await look(page)).theme).toBe("light");
  });
});

test.describe("the Mac, more views", () => {
  // new: an Offline room and the pairing page are views of agent-flow's own
  test("an Offline room and the pairing page", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.remoteRoom);
    await settled(page, "remoteRoom");
    expectWalk(await tabWalk(page), "an Offline room");

    await openCross(page, site, box, mac, PATHS.pair);
    await settled(page, "pair");
    expectWalk(await tabWalk(page), "the pairing page");
  });

  // new: the Forbidden view needs a page the gate refuses from its first request on (`forbidden.spec.ts`'s refusal)
  test("the Forbidden view: Enter on Try again asks again", async ({ page, site, box, mac }) => {
    refuseTheDevice(box);
    await openCross(page, site, box, mac, PATHS.effort);
    const forbidden = page.locator('[data-view="forbidden"]');
    await settled(page, "forbidden");
    const walk = await tabWalk(page);
    expectWalk(walk, "the Forbidden view");
    expect(reached(walk)).toContain("data-forbidden-copy=");
    expect(reached(walk)).toContain("data-forbidden-retry=");
    const asked = box.passed().length;
    await forbidden.locator("[data-forbidden-retry]").focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => box.passed().length).toBeGreaterThan(asked);
    await expect(forbidden).toBeVisible();
  });
});

test.describe("the phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  // from matt-board test/seam2/27-keyboard.spec.ts ("home: the next item, Also waiting, the efforts and the Archive; Space skips, Enter opens")
  test("home and the drawer: Enter opens the drawer, whose Sidebar is reachable; Escape returns", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.home);
    await settled(page, "home");
    expectWalk(await tabWalk(page), "phone home");
    // The drawer from a room's page, where it holds the back link and the open effort's rooms.
    await page.locator(`[data-home-item="${BOX}/${CROSS}/room/04"]`).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`${site}${PATHS.room("04")}`);
    await settled(page, "room");
    const menu = page.locator("[data-menu-button]");
    await menu.focus();
    await page.keyboard.press("Enter");
    const drawer = page.locator("[data-phone-menu]");
    await expect(drawer.locator("[data-phone-back]")).toBeFocused();
    await expect
      .poll(
        async () => (await page.locator('[data-phone-menu] [aria-modal="true"]').boundingBox())?.x,
      )
      .toBe(0);
    await expect(drawer.locator('[data-sidebar-room="05"]')).toBeVisible();
    await expect(drawer.locator(`[data-sidebar-effort="${MAC}/${REMOTE}"]`)).toBeVisible();
    await expect(drawer.locator("[data-next-for-you], [data-next-item]")).toHaveCount(0);
    const inDrawer = await tabWalk(page);
    expectWalk(inDrawer, "phone drawer");
    expect(reached(inDrawer)).toContain(`data-sidebar-effort=${MAC}/${REMOTE}`);
    expect(reached(inDrawer)).not.toContain("data-next-for-you");
    expect(reached(inDrawer)).toContain("data-sidebar-room=05");
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();
    await expect(menu).toBeFocused();
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("the effort list: Enter opens a row's room")
  test("the effort page's list: Enter opens a node's detail", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.effort);
    await settled(page, "effort");
    expectWalk(await tabWalk(page), "phone effort page");
    const node = page.locator('[data-graph-phone] [data-node="decision:04"] [data-node-body]');
    await node.focus();
    await page.keyboard.press("Enter");
    await expect(
      page.locator('[data-node-detail="decision:04"] [data-room-link="04"]'),
    ).toBeVisible();
    expectWalk(await tabWalk(page), "phone effort page, node open");
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("a room: the thread opens inline with Space")
  test("a room: the thread opens with Space", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.room("04"));
    await settled(page, "room");
    expectWalk(await tabWalk(page), "phone room");
    await page.locator("[data-thread-toggle]").focus();
    await page.keyboard.press("Space");
    await expect(page.locator("[data-thread-input]")).toBeVisible();
    expectWalk(await tabWalk(page), "phone room, thread open");
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("a Prototype room: Enter opens full screen, whose controls are reachable; Escape returns")
  test("a Prototype room: Enter on its row opens full screen, whose controls are reachable; Escape returns", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("06"));
    await settled(page, "phonePrototype");
    expectWalk(await tabWalk(page), "phone Prototype room");
    await page.locator("[data-proto-row]").focus();
    await page.keyboard.press("Enter");
    const dialog = page.locator("[data-proto-fullscreen]");
    await expect(dialog.locator("[data-proto-close]")).toBeVisible();
    expectWalk(await tabWalk(page), "phone Prototype full screen");
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
  });

  // from matt-board test/seam2/27-keyboard.spec.ts ("the Document view")
  test("a Document, the Environments and Settings", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.document("CONTEXT.md"));
    await settled(page, "document");
    expectWalk(await tabWalk(page), "phone Document");
    for (const view of ["environments", "settings"] as const) {
      await openCross(page, site, box, mac, PATHS[view]);
      await settled(page, view);
      await expect(page.locator("[data-menu-button]")).toBeVisible();
      expectWalk(await tabWalk(page), `phone ${view}`);
    }
  });
});

// new: each finding of the sweep (ticket 80), fixed by ticket 106 and kept as
// a regression test. Each asserts only its finding's one fault.
test.describe("findings: rings a view does not draw whole", () => {
  test("the room's jump to the next item keeps the outline forced-colours mode paints", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("04"));
    await settled(page, "room");
    expectFixed(await tabWalk(page), FINDINGS.stripJump, "room");
  });

  test("the thread's message box keeps the outline forced-colours mode paints", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("04"));
    await settled(page, "room");
    await page.locator("[data-thread-toggle]").click();
    await expect(page.locator("[data-thread-input]")).toBeVisible();
    expectFixed(await tabWalk(page), FINDINGS.threadInput, "room, thread open");
  });

  test("the Prototype's feedback box keeps the outline forced-colours mode paints", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openCross(page, site, box, mac, PATHS.room("06"));
    await settled(page, "prototype");
    await page.locator("[data-feedback-toggle]").click();
    await expect(page.locator("[data-feedback-input]")).toBeVisible();
    expectFixed(await tabWalk(page), FINDINGS.feedbackInput, "Prototype room, feedback open");
  });

  test("no edge cuts an ask's line's ring", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.effort);
    await settled(page, "effort");
    expectFixed(await tabWalk(page), FINDINGS.askLine, "effort page");
  });

  test.describe("on the phone", () => {
    test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

    test("no edge cuts an ask's line's ring on the phone", async ({ page, site, box, mac }) => {
      await openCross(page, site, box, mac, PATHS.effort);
      await settled(page, "effort");
      expectFixed(await tabWalk(page), FINDINGS.askLine, "phone effort page");
    });

    test("no edge cuts the effort page's last node's ring", async ({ page, site, box, mac }) => {
      await openCross(page, site, box, mac, PATHS.effort);
      await settled(page, "effort");
      expectFixed(await tabWalk(page), FINDINGS.lastNode, "phone effort page");
    });

    test("the Prototype's row keeps the outline forced-colours mode paints", async ({
      page,
      site,
      box,
      mac,
    }) => {
      await openCross(page, site, box, mac, PATHS.room("06"));
      await settled(page, "phonePrototype");
      expectFixed(await tabWalk(page), FINDINGS.protoRow, "phone Prototype room");
    });
  });
});
