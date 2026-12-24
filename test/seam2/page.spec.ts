// Seam 2, ticket 16: the page ends where the shell ends (spec "The page's
// end"; user story 93; VW-5). On home, an effort and a room, on the Mac and
// the phone, in both colour schemes: the document's scroll height is the
// viewport's, so nothing scrolls past the shell; only its page area and its
// Sidebar scroll.
//
// The bug this guards: a Sidebar row's state word is visually hidden text
// (`.visually-hidden`, `position: absolute`). With the Sidebar's scroll area
// not positioned, that text's containing block was the page's initial one,
// so a row below the fold stretched the document past the shell. A Mac window
// shorter than the Sidebar's rows shows it: the world's rows end near 421 px.

import type { Page } from "@playwright/test";
import { BOX, expect, MAC, test } from "./fixture.ts";
import {
  CROSS,
  crossWorld,
  openCross,
  PATHS,
  REMOTE,
  type Settled,
  settled,
} from "./fixtures/cross-view/world.ts";

const world = crossWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box }, macOptions: { state: world.mac } });

/** The document's scroll height and the viewport's height. */
async function heights(page: Page): Promise<{ document: number; viewport: number }> {
  return page.evaluate(() => {
    const g = globalThis as unknown as {
      document: { documentElement: { scrollHeight: number } };
      innerHeight: number;
    };
    return { document: g.document.documentElement.scrollHeight, viewport: g.innerHeight };
  });
}

const VIEWS: readonly { readonly name: string; readonly path: string; readonly view: Settled }[] = [
  { name: "home", path: PATHS.home, view: "home" },
  { name: "an effort", path: PATHS.effort, view: "effort" },
  { name: "a room", path: PATHS.room("04"), view: "room" },
];

/** The world's two efforts, one per Environment: a Sidebar row each. */
const EFFORTS = [`${BOX}/${CROSS}`, `${MAC}/${REMOTE}`] as const;

const DEVICES = [
  { name: "the Mac", sidebar: true, use: { viewport: { width: 1440, height: 900 } } },
  { name: "a short Mac window", sidebar: true, use: { viewport: { width: 1280, height: 400 } } },
  {
    name: "the phone",
    sidebar: false,
    use: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true },
  },
] as const;

for (const device of DEVICES) {
  test.describe(device.name, () => {
    test.use(device.use);
    for (const { name, path, view } of VIEWS) {
      test(`${name}: the document's scroll height is the viewport's`, async ({
        page,
        site,
        box,
        mac,
      }) => {
        await openCross(page, site, box, mac, path);
        await settled(page, view);
        // The Sidebar's rows come from each Environment's home, apart from the
        // view's own data: measure once both are in (the phone's are in its
        // closed drawer, not on the page).
        if (device.sidebar) {
          for (const effort of EFFORTS) {
            await expect(page.locator(`[data-sidebar-effort="${effort}"]`)).toBeAttached();
          }
        }
        const { document, viewport } = await heights(page);
        expect(document, `${device.name}, ${name}: the document's scroll height`).toBe(viewport);
      });
    }
  });
}
