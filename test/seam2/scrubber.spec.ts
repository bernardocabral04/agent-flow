// Seam 2, ticket 72: the Scrubber (spec "The effort page"; story 61; ADR
// 0002, 0004, 0007; BAN-8), against the box's test daemon serving real
// journals (`fixtures/effort/world.ts`), in both colour schemes: it replays
// an earlier moment of the effort, which the daemon compiles, with the
// history Banner and no live chips (no Main down, no live line, ETA and NEXT
// live only), and comes back to live.
//
// Ported from matt-board's `test/seam2/25-scrubber.spec.ts`. Not ported here:
// the graph at a moment (its nodes, ghosts and drill records are ticket
// 73's graph), the drag throttle's request count, play's wait on a moment
// still loading, and an effort whose writes span no time (every fixture
// world here spans hours; the Scrubber's `min` handles it as matt-board's).
//
// Every element is found by its `data-*` attribute: the Scrubber by
// `data-scrubber` (its moment in `data-scrub-at`), its track by
// `data-scrub-input`, Play by `data-scrub-play`, Back to live by
// `data-scrub-live`.

import type { Page, Request } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { BOX, expect, openPaired, type TestEnvironment, test } from "./fixture.ts";
import { CHROME, effortWorld, MERGED } from "./fixtures/effort/world.ts";

const world = effortWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });

const effortPage = (page: Page) => page.locator('main[data-view="effort"]');
const scrubber = (page: Page) => effortPage(page).locator("[data-scrubber]");

/**
 * Opens `effort`'s page at `path` paired with the box; answers the live model
 * it served. The body is read as it lands: a read the page before left
 * behind (it reads its effort again on its stream's `ready` and on each
 * change) loses its body when the page navigates, and the next one is taken.
 */
async function openEffort(
  page: Page,
  site: string,
  box: TestEnvironment,
  query = "",
  effort = CHROME,
): Promise<EffortModel> {
  let model: EffortModel | undefined;
  const live = page.waitForResponse(async (r) => {
    if (
      r.url() !== `${box.address}/api/efforts/${effort}` ||
      r.request().method() !== "GET" ||
      r.status() !== 200
    ) {
      return false;
    }
    try {
      model = (await r.json()) as EffortModel;
      return true;
    } catch (error) {
      // Only a body the page navigated away from; any other fault fails.
      if (String(error).includes("No resource with given identifier found")) return false;
      throw error;
    }
  });
  await openPaired(page, site, `/e/${BOX}/${effort}${query}`, [box]);
  await live;
  if (model === undefined) throw new Error(`${effort}: no body served`);
  return model;
}

/** The moments the page asked the box for, in order. */
function moments(requests: readonly Request[], box: TestEnvironment): number[] {
  return requests
    .map((r) => new URL(r.url()))
    .filter((u) => u.origin === box.address && u.pathname === `/api/efforts/${CHROME}`)
    .map((u) => u.searchParams.get("at"))
    .filter((at): at is string => at !== null)
    .map(Number);
}

/**
 * A moment as the page prints it (`momentText`), in the page's own time zone:
 * `14:02:05` on the page's today, `13 Dec 14:02:05` on another day. The
 * worlds are stamped from now, so a write hours back is yesterday's after
 * local midnight.
 */
function shownMoment(page: Page, at: number): Promise<string> {
  return page.evaluate((t) => {
    const clock = { hour: "2-digit", minute: "2-digit", second: "2-digit" } as const;
    const today = new Date(t).toDateString() === new Date().toDateString();
    const format = today ? clock : ({ day: "numeric", month: "short", ...clock } as const);
    return new Intl.DateTimeFormat("en-GB", format).format(t).replace(",", "");
  }, at);
}

/** A fixed-offset zone whose clock reads `hour` o'clock now (the page's `timezoneId`). */
function zoneAtHour(hour: number, now = Date.now()): string {
  const ahead = (((hour - new Date(now).getUTCHours()) % 24) + 24) % 24;
  const offset = ahead > 14 ? ahead - 24 : ahead;
  // `Etc/GMT-3` is three hours ahead of UTC: the sign is the other way round.
  return offset === 0 ? "Etc/GMT" : `Etc/GMT${offset > 0 ? "-" : "+"}${Math.abs(offset)}`;
}

/** Every distinct write time of the model, oldest first. */
function writesOf(model: EffortModel): number[] {
  return [...new Set(model.moments.map((m) => m.at))].sort((a, b) => a - b);
}

test.describe("the Scrubber (Mac)", () => {
  // The world is stamped from now: its first write, two hours back, is
  // yesterday's just after local midnight. The page's zone puts now there,
  // and at midday, whatever the hour the suite runs.
  for (const [title, hour, dated] of [
    ["just after local midnight", 0, true],
    ["at local midday", 12, false],
  ] as const) {
    test.describe(title, () => {
      test.use({ timezoneId: zoneAtHour(hour) });

      // from matt-board test/seam2/25-scrubber.spec.ts ("scrubbed, the marker names the moment; Back to live returns to the live graph")
      test("Home replays the first write: the history Banner, no live chips, ETA and NEXT live only; Back to live returns", async ({
        page,
        site,
        box,
      }) => {
        const requests: Request[] = [];
        page.on("request", (r) => requests.push(r));
        const live = await openEffort(page, site, box);
        const writes = writesOf(live);
        expect(writes).toEqual(world.chromeWrites);
        const first = writes[0] ?? 0;
        const view = effortPage(page);
        await expect(view.locator('[data-banner="main-down"]')).toBeVisible();
        await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");

        const replayed = page.waitForResponse(
          (r) =>
            r.url() === `${box.address}/api/efforts/${CHROME}?at=${first}` && r.status() === 200,
        );
        await scrubber(page).locator("[data-scrub-input]").focus();
        await page.keyboard.press("Home");
        const model = (await (await replayed).json()) as EffortModel;
        expect(model.live).toBe(false);
        expect(model.banners.map((b) => b.kind)).toEqual(["history"]);

        await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(first));
        await expect(view).toHaveAttribute("data-live", "false");
        expect(new URL(page.url()).searchParams.get("at")).toBe(String(first));
        // The page draws what the daemon compiled for the moment: only History.
        const history = view.locator('[data-banner="history"]');
        const when = await shownMoment(page, first);
        // Two hours back is yesterday just after midnight, today at midday: this
        // proves the zone reached the page, so both of the page's forms are met.
        expect(when).toMatch(
          dated ? /^\d{1,2} [A-Z][a-z]{2,3} \d{2}:\d{2}:\d{2}$/ : /^\d{2}:\d{2}:\d{2}$/,
        );
        await expect(history.locator("[data-banner-text]")).toContainText(
          `History · replaying ${when}.`,
        );
        await expect(view.locator("[data-banner]")).toHaveCount(1);
        // No live chips: no live line, ETA and NEXT live only.
        await expect(view.locator("[data-live-line]")).toHaveCount(0);
        await expect(view.locator("[data-status-eta] [data-live-only]")).toHaveText("live only");
        await expect(view.locator("[data-status-next] [data-live-only]")).toHaveText("live only");
        expect(moments(requests, box)).toContain(first);

        await scrubber(page).locator("[data-scrub-live]").click();
        await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
        await expect(view).toHaveAttribute("data-live", "true");
        await expect(view.locator('[data-banner="history"]')).toHaveCount(0);
        await expect(view.locator('[data-banner="main-down"]')).toBeVisible();
        expect(new URL(page.url()).searchParams.get("at")).toBeNull();
      });
    });
  }

  // from matt-board test/seam2/25-scrubber.spec.ts (keyboard: Left and Right step one write, End goes to live)
  test("Left and Right step one write; End goes back to live", async ({ page, site, box }) => {
    const live = await openEffort(page, site, box);
    const writes = writesOf(live);
    const input = scrubber(page).locator("[data-scrub-input]");
    await input.focus();
    // From live, Left steps to the last write before the end.
    await page.keyboard.press("ArrowLeft");
    const last = writes.filter((t) => t < live.range.end).at(-1) ?? 0;
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(last));
    await page.keyboard.press("ArrowLeft");
    const before = writes.filter((t) => t < last).at(-1) ?? 0;
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(before));
    await page.keyboard.press("ArrowRight");
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(last));
    await page.keyboard.press("End");
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
  });

  // new: review S3.10: a link within the page to the effort, with no `?at=`, shows it live
  test("a link to this effort followed while replaying shows it live, as its URL says", async ({
    page,
    site,
    box,
  }) => {
    const live = await openEffort(page, site, box);
    const last = writesOf(live)
      .filter((t) => t < live.range.end)
      .at(-1);
    await scrubber(page).locator("[data-scrub-input]").focus();
    await page.keyboard.press("ArrowLeft");
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(last));
    const view = effortPage(page);
    await expect(view).toHaveAttribute("data-live", "false");

    // The Status band's row of main's ask: the same effort, `#ask-1`, no `?at=`.
    await view.locator(`[data-status-band] [data-attention="${CHROME}/ask/1"]`).click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${CHROME}#ask-1`);
    await expect(view).toHaveAttribute("data-live", "true");
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
    await expect(view.locator('[data-banner="history"]')).toHaveCount(0);
  });

  // from matt-board test/seam2/25-scrubber.spec.ts ("play steps through every moment of the effort in order, then stops at live")
  test("Play steps through every write in order, then stops at live", async ({
    page,
    site,
    box,
  }) => {
    const requests: Request[] = [];
    page.on("request", (r) => requests.push(r));
    const live = await openEffort(page, site, box);
    const stops = writesOf(live).filter((t) => t < live.range.end);
    await scrubber(page).locator("[data-scrub-play]").click();
    await expect(scrubber(page).locator("[data-scrub-play]")).toHaveAttribute(
      "aria-label",
      "Pause",
    );
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live", { timeout: 30_000 });
    await expect(scrubber(page).locator("[data-scrub-play]")).toHaveAttribute("aria-label", "Play");
    expect([...new Set(moments(requests, box))]).toEqual(stops);
  });

  // from matt-board test/seam2/25-scrubber.spec.ts ("… Pause holds")
  test("Pause holds the moment shown", async ({ page, site, box }) => {
    const live = await openEffort(page, site, box);
    const first = writesOf(live)[0] ?? 0;
    const play = scrubber(page).locator("[data-scrub-play]");
    await play.click();
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(first));
    await play.click();
    await expect(play).toHaveAttribute("aria-label", "Play");
    const held = await scrubber(page).getAttribute("data-scrub-at");
    // Two beats later it has not moved.
    await page.waitForTimeout(1_500);
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", held ?? "");
    expect(held).not.toBe("live");
  });

  // from matt-board test/seam2/25-scrubber.spec.ts ("on a Finished effort, … Back to the end returns to the end")
  test("on a Finished effort the track ends at its last write: Back to the end", async ({
    page,
    site,
    box,
  }) => {
    const merged = await openEffort(page, site, box, "", MERGED);
    const last = writesOf(merged).at(-1) ?? 0;
    await expect(scrubber(page).locator("[data-scrub-info]")).toHaveText(
      `end · ${await shownMoment(page, last)}`,
    );
    await scrubber(page).locator("[data-scrub-input]").focus();
    await page.keyboard.press("Home");
    await expect(effortPage(page)).toHaveAttribute("data-live", "false");
    const back = scrubber(page).locator("[data-scrub-live]");
    await expect(back).toHaveText("Back to the end");
    await back.click();
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
    await expect(effortPage(page).locator('[data-banner="merged"]')).toBeVisible();
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("a replay moment that is not a time is a quiet note, not an error")
  test("a replay moment that is not a time is a quiet note, and the page shows live", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, "?at=yesterday");
    await expect(effortPage(page).locator('[data-effort-notice="bad-moment"]')).toHaveText(
      "That replay moment is not a time; showing live.",
    );
    await expect(effortPage(page)).toHaveAttribute("data-live", "true");
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
  });

  // new: a moment the effort never had, against the real daemon
  test("a moment before the effort began or after now is never replayed: the page shows live and says so", async ({
    page,
    site,
    box,
  }) => {
    const requests: Request[] = [];
    page.on("request", (r) => requests.push(r));
    const future = Date.now() + 3_600_000;
    for (const at of [0, future]) {
      const live = await openEffort(page, site, box, `?at=${at}`);
      expect(at < live.range.start || at > live.range.end).toBe(true);
      const view = effortPage(page);
      await expect(view.locator('[data-effort-notice="outside-moment"]')).toHaveText(
        "That replay moment is outside this effort's writes; showing live.",
      );
      await expect(view).toHaveAttribute("data-live", "true");
      await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
      await expect(view.locator('[data-banner="history"]')).toHaveCount(0);
      await expect(view.locator('[data-banner="main-down"]')).toBeVisible();
      // The page never asked the daemon for it, so it never drew it.
      expect(moments(requests, box)).not.toContain(at);
    }
  });

  // new: a moment the daemon refuses (a fault no fixture world can make) says so, with the way back
  test("a moment the daemon refuses says so, with Back to live", async ({ page, site, box }) => {
    const second = world.chromeWrites[1] ?? 0;
    await page.route(`${box.address}/api/efforts/${CHROME}?at=${second}`, (route) =>
      route.fulfill({ status: 400, json: { error: "at: before the effort", code: "invalid" } }),
    );
    await openEffort(page, site, box);
    await page.goto(`${site}/e/${BOX}/${CHROME}?at=${second}`);
    const notice = effortPage(page).locator('[data-effort-notice="moment-refused"]');
    await expect(notice).toContainText("That moment did not load: at: before the effort");
    await notice.locator("[data-effort-back-live]").click();
    await expect(notice).toHaveCount(0);
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", "live");
    await expect(effortPage(page)).toHaveAttribute("data-live", "true");
  });

  // from matt-board test/seam2/25-scrubber.spec.ts (a replay link)
  test("a link with ?at= opens at that moment", async ({ page, site, box }) => {
    const second = world.chromeWrites[1] ?? 0;
    await openEffort(page, site, box, `?at=${second}`);
    await expect(scrubber(page)).toHaveAttribute("data-scrub-at", String(second));
    await expect(effortPage(page)).toHaveAttribute("data-live", "false");
    await expect(effortPage(page).locator('[data-banner="history"]')).toBeVisible();
  });
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  // from matt-board test/seam2/25-scrubber.spec.ts ("at 390 px there is no scrubber, and a replay link shows live")
  test("there is no Scrubber, and a replay link shows live", async ({ page, site, box }) => {
    const second = world.chromeWrites[1] ?? 0;
    await openEffort(page, site, box, `?at=${second}`);
    await expect(effortPage(page)).toHaveAttribute("data-live", "true");
    await expect(effortPage(page).locator("[data-scrubber]")).toHaveCount(0);
    await expect(effortPage(page).locator('[data-banner="history"]')).toHaveCount(0);
  });
});
