// Seam 2, ticket 62: "Open in T3" on a device with the T3 Code desktop app and
// on one without (VW-5, BST-7), against the box's real daemon serving
// `fixtures/room-context/world.ts`, in both colour schemes: a room's header, a
// node's detail and a Banner.
//
// The device is the Mac Environment's own machine in the cases with the app:
// its daemon's `hello` reaches the page saying `t3App` (`sayApp`), because the
// test's Mac daemon sees no bundle. The box, which serves the room, never says
// so: the app is preferred for every Environment's threads.
//
// A plain click's `t3code:` navigation is read from the browser itself
// (`Page.frameRequestedNavigation`), where it leaves the page as it is: the
// headless browser hands the scheme to no app.
//
// Elements are found by `data-*`: `data-room-t3`, `data-t3-link`,
// `data-banner-t3`, `data-node`, `data-t3`.

import type { Locator, Page } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import type { Hello } from "../../web/src/generated/Hello.ts";
import { BOX, expect, MAC, openPaired, readStore, type TestEnvironment } from "./fixture.ts";
import { throughDaemon } from "./fixtures/environments/routes.ts";
import {
  CONTEXT,
  mainThread,
  openRoom,
  roomPath,
  servedRoom,
  test,
} from "./fixtures/room-context/world.ts";

const APP = "in the T3 Code app";
const roomLink = (page: Page) => page.locator("[data-room-t3]");

/** Makes `environment`'s `hello` say `app()` of this device, over its daemon's own. */
async function sayApp(
  page: Page,
  environment: TestEnvironment,
  app: () => boolean | undefined,
): Promise<void> {
  await page.route(`${environment.address}/api/hello`, (route) =>
    throughDaemon(route, (body) => ({ ...(body as Hello), t3App: app() })),
  );
}

/** Every address this tab was asked to go to from now on, and every tab opened. */
async function watch(page: Page): Promise<{ asked: string[]; tabs: Page[] }> {
  const asked: string[] = [];
  const tabs: Page[] = [];
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Page.enable");
  cdp.on("Page.frameRequestedNavigation", ({ url }) => asked.push(url));
  page.context().on("page", (tab) => tabs.push(tab));
  return { asked, tabs };
}

/** `link`'s T3 thread as the app opens it: the served page's own two segments. */
function appLink(link: string): string {
  const [, environment, thread] = /^http:\/\/[^/]+\/([^/]+)\/([^/]+)$/.exec(link) ?? [];
  return `t3code://threads/${environment}/${thread}`;
}

/** Clicks `a` with nothing held, or runs `act` on it: the app gets `link`'s thread, from this tab, which stays. */
async function expectApp(
  page: Page,
  a: Locator,
  link: string,
  act: () => Promise<void> = () => a.click(),
): Promise<void> {
  const here = page.url();
  const { asked, tabs } = await watch(page);
  await expect(a).toHaveText("Open in T3");
  await expect(a).toHaveAttribute("href", link);
  await expect(a).toHaveAttribute("title", new RegExp(APP));
  await act();
  await expect.poll(() => asked).toEqual([appLink(link)]);
  expect(tabs).toEqual([]);
  expect(page.url()).toBe(here);
  await expect(a).toBeVisible();
}

/** Clicks `a` as `options` say: T3's web page opens in a new tab, and nothing asks for the app. */
async function expectWeb(
  page: Page,
  a: Locator,
  link: string,
  options: Parameters<Locator["click"]>[0] = {},
): Promise<void> {
  const { asked } = await watch(page);
  const opened = page.context().waitForEvent("page");
  await a.click(options);
  const tab = await opened;
  await expect.poll(() => tab.url()).toBe(link);
  await tab.close();
  expect(asked.filter((url) => url.startsWith("t3code:"))).toEqual([]);
}

/** Answers T3's web page at every thread's address, so a tab there loads. */
async function serveT3(page: Page, link: string): Promise<void> {
  await page
    .context()
    .route(`${new URL(link).origin}/**`, (route) =>
      route.fulfill({ contentType: "text/html", body: "<title>T3</title>" }),
    );
}

/** Opens room 04 on the box with the box and the Mac both paired; its served T3 link. */
async function openBoth(
  page: Page,
  site: string,
  box: TestEnvironment,
  mac: TestEnvironment,
): Promise<string> {
  const view = servedRoom(page, box, "04");
  await openRoom(page, site, box, "04");
  const link = String((await view).t3);
  await openPaired(page, site, roomPath("04"), [box, mac]);
  await expect(roomLink(page)).toBeVisible();
  await serveT3(page, link);
  return link;
}

test("with the app, a plain click in a room, a node's detail and a Banner opens the thread there, from the same tab", async ({
  page,
  site,
  box,
  mac,
}) => {
  await sayApp(page, mac, () => true);
  const room = await openBoth(page, site, box, mac);
  await expectApp(page, roomLink(page), room);
  await expectApp(page, roomLink(page), room, () => roomLink(page).press("Enter"));
  await expect(roomLink(page)).toHaveAttribute(
    "title",
    "Open the room's thread in the T3 Code app: what you type there reaches the room too",
  );

  // A thread id with a reserved character stays one encoded segment.
  const main = "http://127.0.0.1:1/env-seam2-box/mcp%3At-main";
  await page.route(`${box.address}/api/efforts/${CONTEXT}`, (route) =>
    throughDaemon(route, (body) => {
      const model = body as EffortModel;
      const late = {
        kind: "drill-late",
        rule: "ring",
        since: Date.now(),
        reason: "no turn 5 minutes after a ring",
        t3: main,
        pushNotSent: null,
      };
      return { ...model, banners: [late] };
    }),
  );
  await page.goto(`${site}/e/${BOX}/${CONTEXT}`);
  await expectApp(page, page.locator('[data-banner="drill-late"] [data-banner-t3]'), main);
  await page.locator('[data-node="main"]').click();
  await expectApp(
    page,
    page.locator('[data-t3="main"] [data-t3-link]'),
    room.replace(/[^/]+$/, mainThread(CONTEXT)),
  );
});

test("with the app, a ⌘, Ctrl or middle click still opens T3's web page in a new tab", async ({
  page,
  site,
  box,
  mac,
}) => {
  await sayApp(page, mac, () => true);
  const link = await openBoth(page, site, box, mac);
  await expect(roomLink(page)).toHaveAttribute("title", new RegExp(APP));
  await expectWeb(page, roomLink(page), link, { modifiers: ["Meta"] });
  await expectWeb(page, roomLink(page), link, { modifiers: ["Control"] });
  await expectWeb(page, roomLink(page), link, { button: "middle" });
});

test("without the app, or with an Environment that serves no such field, a click opens T3's web page in a new tab", async ({
  page,
  site,
  box,
  mac,
}) => {
  // The box's daemon says no itself; the Mac's is an older one.
  await sayApp(page, mac, () => undefined);
  const link = await openBoth(page, site, box, mac);
  await expectWeb(page, roomLink(page), link);
  await expect(roomLink(page)).toHaveAttribute(
    "title",
    "Open the room's thread in T3: what you type there reaches the room too",
  );
});

test("the last answer holds while its Environment is offline, and goes when it says otherwise or is removed", async ({
  page,
  site,
  box,
  mac,
}) => {
  let app = true;
  await sayApp(page, mac, () => app);
  const link = await openBoth(page, site, box, mac);
  await expect(roomLink(page)).toHaveAttribute("title", new RegExp(APP));

  // Known to be offline, and the page loaded afresh: the answer is the browser store's.
  await mac.stop();
  await page.goto(`${site}/`);
  const line = page.locator(`[data-sidebar-environment="${MAC}"]`);
  const state = line.locator("[data-environment-state]");
  await expect(state).toHaveAttribute("data-environment-state", "offline");
  await page.goto(`${site}${roomPath("04")}`);
  await expectApp(page, roomLink(page), link);

  // Back, with the app gone.
  app = false;
  await mac.restart();
  await page.reload();
  await expect(roomLink(page)).not.toHaveAttribute("title", new RegExp(APP));
  await expectWeb(page, roomLink(page), link);

  // Installed again under an open page: the next `hello` says so.
  app = true;
  await mac.dropConnections();
  await expect(roomLink(page)).toHaveAttribute("title", new RegExp(APP));

  // Removed from this device: nothing says so any more.
  await page.goto(`${site}/`);
  await line.locator("[data-environment-toggle]").click();
  await line.locator("[data-environment-remove]").click();
  await line.locator("[data-environment-remove-confirm]").click();
  await expect(line).toHaveCount(0);
  // The row leaves the store after its line does: a load before that brings it back.
  const kept = async () => (await readStore(page, "environments")).map((row) => row.id);
  await expect.poll(kept).toEqual([BOX]);
  await page.goto(`${site}${roomPath("04")}`);
  await expect(roomLink(page)).not.toHaveAttribute("title", new RegExp(APP));
  await expectWeb(page, roomLink(page), link);
});
