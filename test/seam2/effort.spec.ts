// Seam 2, ticket 72: the effort page's order and its offline state (spec "The
// effort page"; ADR 0007, 0028, 0034; VW-1, VW-4, VW-5), against the box's
// test daemon serving real journals (`fixtures/effort/world.ts`), in both
// colour schemes. VW-5's exemplar.
//
// Ported from matt-board's `test/seam2/22-effort-chrome.spec.ts` (its page
// layout and "did not load … Try again" cases); the offline state is new
// (ADR 0034: the Board dials each Environment, which may be away).
//
// Every element is found by its `data-*` attribute: the page by
// `main[data-view="effort"]`, its parts by `data-banners`, `data-main-asks`,
// `data-status-band`, `data-live-line`, `data-graph` and `data-scrubber`, a
// Banner by `data-banner`, its action by `data-banner-action`.

import type { Page, Response, Route } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { NO_ETA_YET } from "../../web/src/generated/words.ts";
import { BOX, DEVICE_NAME, expect, openPaired, type TestEnvironment, test } from "./fixture.ts";
import { CHROME, effortWorld, MERGED, mainIdle, STORED } from "./fixtures/effort/world.ts";

// A time as the page prints it (`timeText`): `14:02` on the page's today,
// `13 Dec 14:02` on another day: "offline since" names when this device
// last saw the Environment, yesterday's for a run that crosses midnight.
const CLOCK = String.raw`(?:\d{1,2} [A-Z][a-z]{2,3} )?\d{2}:\d{2}`;

const world = effortWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });

const effortPage = (page: Page) => page.locator('main[data-view="effort"]');

/** Waits for the box's live `effort` body for `effort`, answered 200. */
function served(page: Page, box: TestEnvironment, effort: string): Promise<EffortModel> {
  return page
    .waitForResponse(
      (r: Response) =>
        r.url() === `${box.address}/api/efforts/${effort}` &&
        r.request().method() === "GET" &&
        r.status() === 200,
    )
    .then((r) => r.json() as Promise<EffortModel>);
}

/** Opens `effort`'s page paired with the box; answers what it served. */
async function openEffort(
  page: Page,
  site: string,
  box: TestEnvironment,
  effort: string,
): Promise<EffortModel> {
  const model = served(page, box, effort);
  await openPaired(page, site, `/e/${BOX}/${effort}`, [box]);
  return model;
}

/** Whether `a` comes before `b` in the page. */
function before(page: Page, a: string, b: string): Promise<boolean> {
  return page.evaluate(
    ([first, second]) => {
      const doc = (
        globalThis as unknown as {
          document: {
            querySelector(s: string): { compareDocumentPosition(o: unknown): number } | null;
          };
        }
      ).document;
      const x = doc.querySelector(first);
      const y = doc.querySelector(second);
      if (x === null || y === null) throw new Error(`missing ${x === null ? first : second}`);
      // Node.DOCUMENT_POSITION_FOLLOWING
      return (x.compareDocumentPosition(y) & 4) !== 0;
    },
    [a, b] as const,
  );
}

test.describe("the effort page", () => {
  // from matt-board test/seam2/22-effort-chrome.spec.ts ("the banners stack in the fixed order"; the page's layout)
  test("reads top to bottom: the Banners, Main asks you, the Status band and main's live line, the graph, the Scrubber", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, CHROME);
    const view = effortPage(page);
    await expect(view).toHaveAttribute("data-effort", CHROME);
    // Main shows idle on T3 once T3 answered (Main down until then): main is
    // live, so its live line shows.
    await expect(view.locator('[data-banner="main-down"]')).toContainText("missing");
    box.t3.setThread(mainIdle(CHROME));
    await expect(view.locator("[data-live-line]")).toBeVisible();
    // "Main asks you" (ticket 74) holds the open ask.
    await expect(view.locator("[data-main-asks] [data-ask]")).toHaveCount(1);
    for (const part of [
      "[data-banners]",
      "[data-main-asks]",
      "[data-status-band]",
      "[data-live-line]",
      "[data-graph]",
      "[data-scrubber]",
    ]) {
      await expect(view.locator(part)).toHaveCount(1);
    }
    const scope = 'main[data-view="effort"]';
    const order = [
      `${scope} [data-banners]`,
      `${scope} [data-main-asks]`,
      `${scope} [data-status-band]`,
      `${scope} [data-live-line]`,
      `${scope} [data-graph]`,
      `${scope} [data-scrubber]`,
    ];
    for (let i = 1; i < order.length; i++) {
      expect(await before(page, order[i - 1] ?? "", order[i] ?? ""), `${order[i - 1]} first`).toBe(
        true,
      );
    }
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("an effort that did not load says so with Try again; an unknown effort says so with a way back to Home")
  test("an unknown effort says so with a way back to home", async ({ page, site, box }) => {
    await openPaired(page, site, `/e/${BOX}/nowhere-2026-12-12`, [box]);
    const notice = effortPage(page).locator('[data-effort-notice="not-found"]');
    await expect(notice).toContainText("There is no effort “nowhere-2026-12-12”");
    await expect(notice.locator("[data-effort-home]")).toHaveAttribute("href", "/");
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("an effort that did not load says so with Try again")
  test("an effort that did not load says so with Try again, which loads it", async ({
    page,
    site,
    box,
  }) => {
    const matcher = `${box.address}/api/efforts/${CHROME}`;
    let asked = 0;
    const refuse = (route: Route) => {
      asked++;
      return route.fulfill({
        status: 503,
        json: { error: "the daemon is busy", code: "unavailable" },
      });
    };
    await page.route(matcher, refuse);
    await openPaired(page, site, `/e/${BOX}/${CHROME}`, [box]);
    const notice = effortPage(page).locator('[data-effort-notice="refused"]');
    await expect(notice).toContainText("The effort did not load: the daemon is busy");
    // Try again asks again; still refused, it still says so.
    const before = asked;
    await notice.locator("[data-effort-retry]").click();
    await expect.poll(() => asked).toBeGreaterThan(before);
    await expect(notice).toBeVisible();
    // The daemon answers again: the next ask (Try again, or the event stream's) loads it.
    await page.unroute(matcher, refuse);
    const retry = notice.locator("[data-effort-retry]");
    await expect(async () => {
      if ((await retry.count()) > 0) await retry.click({ timeout: 2_000 });
      await expect(effortPage(page).locator('[data-banner="main-down"]')).toBeVisible({
        timeout: 2_000,
      });
    }).toPass();
    await expect(notice).toHaveCount(0);
  });
});

test.describe("while its Environment is offline", () => {
  // new: VW-4, ADR 0034 (an Offline environment's last state)
  test("the page keeps the last state with offline since …, and every send is disabled", async ({
    page,
    site,
    box,
  }) => {
    const live = await openEffort(page, site, box, CHROME);
    const view = effortPage(page);
    // Live: main is down (its thread is not in T3), and Abandon can be sent.
    const down = view.locator('[data-banner="main-down"]');
    await expect(down).toBeVisible();
    const abandon = down.locator('[data-banner-action="abandon"]');
    await expect(abandon).toBeEnabled();
    // Main's open ask (expanded, the oldest) can be sent from here.
    const ask = view.locator('[data-main-asks] [data-ask="1"]');
    await expect(ask.locator("[data-ask-send]")).toHaveCount(1);
    await expect(view.locator("[data-effort-offline]")).toHaveCount(0);
    const attention = await view
      .locator("[data-status-band] [data-attention]")
      .evaluateAll((els) =>
        els.map((el) =>
          (el as unknown as { getAttribute(a: string): string | null }).getAttribute(
            "data-attention",
          ),
        ),
      );
    expect(attention).toEqual(live.attention.map((item) => item.id));

    // This device also saw the Finished effort and the settled one.
    for (const other of [MERGED, STORED]) {
      const seen = served(page, box, other);
      await page.goto(`${site}/e/${BOX}/${other}`);
      await seen;
      await expect(view).toHaveAttribute("data-effort", other);
    }
    await expect(
      view.locator('[data-effort-settled] [data-banner-action="unsettle"]'),
    ).toBeEnabled();
    await page.goto(`${site}/e/${BOX}/${CHROME}`);
    await expect(abandon).toBeEnabled();

    // The box goes away; the page comes back with only what this device saw.
    await box.stop();
    await page.reload();

    const mark = view.locator("[data-effort-offline] [data-offline]");
    await expect(mark).toHaveAttribute("data-offline", "unreachable");
    await expect(mark).toHaveText(new RegExp(`^offline since ${CLOCK}$`));
    // Its last state, as it was: the Banners, the band's items, the ETA.
    expect(
      await view
        .locator("[data-banner]")
        .evaluateAll((els) =>
          els.map((el) =>
            (el as unknown as { getAttribute(a: string): string | null }).getAttribute(
              "data-banner",
            ),
          ),
        ),
    ).toEqual(live.banners.map((b) => b.kind));
    await expect(view.locator("[data-status-band] [data-attention]")).toHaveCount(
      live.attention.length,
    );
    await expect(view.locator("[data-status-eta]")).toHaveText(live.eta?.text ?? NO_ETA_YET);
    // Nothing is sent: Abandon is disabled, and so is the Scrubber; the
    // ask's Send gives way to Prepare, which keeps an answer in the browser.
    await expect(abandon).toBeDisabled();
    await expect(ask.locator("[data-ask-send]")).toHaveCount(0);
    await expect(ask.locator("[data-ask-prepare]")).toBeVisible();
    await expect(view.locator("[data-scrub-input]")).toBeDisabled();
    await expect(view.locator("[data-scrub-play]")).toBeDisabled();

    // Settle and Un-settle too, each on its last state.
    await page.goto(`${site}/e/${BOX}/${MERGED}`);
    await expect(view.locator("[data-effort-offline] [data-offline]")).toBeVisible();
    await expect(
      view.locator('[data-banner="merged"] [data-banner-action="settle"]'),
    ).toBeDisabled();
    await page.goto(`${site}/e/${BOX}/${STORED}`);
    await expect(view.locator("[data-effort-offline] [data-offline]")).toBeVisible();
    await expect(
      view.locator('[data-effort-settled] [data-banner-action="unsettle"]'),
    ).toBeDisabled();
  });

  // new: VW-4 (never seen on this device)
  test("an effort this device never saw says so, with offline since …", async ({
    page,
    site,
    box,
  }) => {
    await box.stop();
    await openPaired(page, site, `/e/${BOX}/${CHROME}`, [box]);
    const view = effortPage(page);
    await expect(view.locator("[data-effort-offline] [data-offline]")).toBeVisible();
    await expect(view.locator('[data-effort-notice="not-seen"]')).toBeVisible();
    await expect(view.locator("[data-banners]")).toHaveCount(0);
  });
});

test.describe("once its pairing ended (BST-6)", () => {
  // new: review S3.2: a 401 leaves no revoked Environment's last state on the page
  test("a 401 takes the page off the effort: it shows how to pair again, not the last state", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, CHROME);
    const view = effortPage(page);
    await expect(view.locator("[data-status-band]")).toBeVisible();

    // The box revokes this browser: its next request (the Sidebar's devices) is a 401.
    const revoked = box.run(["pair", "revoke", DEVICE_NAME]);
    expect(revoked.code, revoked.stderr).toBe(0);
    const line = page.locator(`nav[data-sidebar] [data-sidebar-environment="${BOX}"]`);
    await line.locator("[data-environment-toggle]").click();
    await expect(line.locator("[data-environment-state]")).toHaveAttribute(
      "data-environment-state",
      "pair-again",
    );
    await expect(view).toHaveCount(0);
    await expect(
      page.locator(`[data-view="environments"] [data-environment="${BOX}"] [data-pair-how]`),
    ).toBeVisible();
  });
});
