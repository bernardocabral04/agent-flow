// Why page.route: the daemons' home is ticket 38's stub until 47, and rooms need 45 and 46, so `home` and `effort` reach the real daemons and their answers are replaced by typed fixtures.
//
// Seam 2, ticket 70: the shell (spec "The shell", "UI primitives"; ADR 0024,
// 0025, 0028, 0031; VW-5, CHIP-16), against both test daemons, in both
// colour schemes. Ported from matt-board's `test/seam2/18-shell.spec.ts`.
//
// Every element is found by its `data-*` attribute: the Sidebar's efforts
// (`data-sidebar-effort`, their title `data-effort-title`), Settled rows
// (`data-sidebar-settled`) and live rooms (`data-sidebar-room`, their dot
// `data-dot`), each row's Project mark (`data-project-mark`) and State badge
// (`data-state-badge`), home's cards (`data-home-effort`) and their items
// (`data-home-item`), the logo (`data-logo`, `data-logo-cursor`), the theme
// switch (`data-theme-choice`), and each chip by its own
// (`data-environment-chip`, `data-offline`, `data-legacy`, `data-abandoned`,
// `data-count`). A word-less state is asserted by its accessible name and
// tooltip (CHIP-17, ADR 0050).
//
// The gate, the device session, `hello`, the event stream and the `display`
// write are the daemons' own. Only `home` (`fixtures/shell/homes.ts`) and the
// box's effort model (`fixtures/shell/efforts.ts`) are replaced, each after
// its request has reached its daemon; ticket 80 swaps them for journal
// fixtures once those land.

import type { Page, Route } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import type { Home } from "../../web/src/generated/Home.ts";
import {
  BOX,
  expect,
  MAC,
  openPaired,
  type Passed,
  type Seed,
  type TestEnvironment,
  test,
} from "./fixture.ts";
import {
  ATLAS,
  KINDS as MARK_KINDS,
  LEGACY as MARK_LEGACY,
  projectMarkWorld,
} from "./fixtures/project-mark/world.ts";
import { sendTo04, waitingOnRoom04 } from "./fixtures/shell/efforts.ts";
import {
  ABANDONED,
  ALPHA,
  BETA,
  BROKEN,
  BROKEN_ERROR,
  boxHome,
  emptyHome,
  everyState,
  GAMMA,
  LEGACY,
  LEGACY_MERGED,
  macHome,
  STATE_ROWS,
  sendOutstanding,
  withBroken,
  withLegacyMerged,
} from "./fixtures/shell/homes.ts";
import { BAKERY, FOLDERS, GREENHOUSE, GUEST, NAMES, namedWorld } from "./fixtures/shell/named.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

/** The few page globals these tests touch (the test tree compiles without the DOM library). */
interface PageGlobals {
  document: {
    documentElement: { getAttribute(name: string): string | null };
    body: unknown;
    activeElement: unknown;
    querySelector(selector: string): unknown;
  };
  localStorage: { getItem(key: string): string | null };
  getComputedStyle(element: unknown): Record<string, string>;
}

/** The lime of the focus ring, as the browser computes it. */
const LIME = "rgb(182, 240, 28)";
/** The page colour of each theme (DESIGN "Surfaces"), as the browser computes it. */
const PAGE = { dark: "rgb(19, 21, 24)", light: "rgb(244, 245, 247)" } as const;

type Fill = (real: Home) => Home;

/**
 * Passes `route` on to its daemon and answers its daemon's response, rewritten
 * by `rewrite` when the daemon answered 2xx. An Environment that is gone
 * (stopped, or torn down while the page still retries it) is unreachable to
 * the page, as it would be.
 */
async function throughDaemon(route: Route, rewrite?: (body: unknown) => unknown): Promise<void> {
  let response: Awaited<ReturnType<Route["fetch"]>>;
  try {
    response = await route.fetch();
  } catch {
    return route.abort("connectionrefused");
  }
  if (rewrite === undefined || !response.ok()) return route.fulfill({ response });
  return route.fulfill({ response, json: rewrite(await response.json()) });
}

/** Serves each Environment's home through its daemon, with its lists from `fills` by address. */
async function serveHomes(page: Page, fills: Map<string, Fill>): Promise<void> {
  await page.route(
    (url) => url.pathname === "/api/home",
    (route: Route) => {
      const fill = fills.get(new URL(route.request().url()).origin);
      return throughDaemon(route, fill && ((body) => fill(body as Home)));
    },
  );
}

/** Both Environments' homes, from the shell fixtures. */
function bothHomes(box: TestEnvironment, mac: TestEnvironment): Map<string, Fill> {
  return new Map([
    [box.address, boxHome],
    [mac.address, macHome],
  ]);
}

/** Requests that reached `environment`'s daemon at `path` (no preflights). */
function reached(environment: TestEnvironment, path: string): Passed[] {
  return environment
    .passed()
    .filter((entry) => entry.method !== "OPTIONS" && entry.url.split("?")[0] === path);
}

/** Serves the box's effort model over its daemon's own, from `fill`. */
async function serveEffort(page: Page, fill: (real: EffortModel) => EffortModel): Promise<void> {
  await page.route(
    (url) => url.pathname === `/api/efforts/${ALPHA}`,
    (route: Route) => throughDaemon(route, (body) => fill(body as EffortModel)),
  );
}

const sidebar = (page: Page) => page.locator("nav[data-sidebar]");
/** What Next for you left behind: its link, its list and its count (ticket 22). */
const nextForYou = (page: Page) =>
  page.locator("[data-next-for-you], [data-next-item], [data-next-for-you-count]");
/** An effort's home card. */
const card = (page: Page, environment: string, effort: string) =>
  page.locator(`[data-home-effort="${environment}/${effort}"]`);
/** One item on a home card. */
const homeItem = (page: Page, environment: string, effort: string, item: string) =>
  page.locator(`[data-home-item="${environment}/${effort}/${item}"]`);

test.describe("Next for you is gone", () => {
  test("the Sidebar has no link, list or count of it, and each card holds its own items, which open where Bernardo acts on them", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, "/", [box, mac]);

    await expect(sidebar(page).locator("[data-sidebar-effort]")).toHaveCount(3);
    await expect(nextForYou(page)).toHaveCount(0);
    await expect(sidebar(page).getByText("Next for you")).toHaveCount(0);
    await expect(sidebar(page).locator('[aria-label^="Next for you"]')).toHaveCount(0);
    await expect(sidebar(page).locator('[aria-label="Waiting on you"]')).toHaveCount(0);

    // The cards keep the items: the Mac's ask, the box's room and its ask.
    await expect(page.locator("[data-home-item]")).toHaveCount(3);
    await expect(card(page, MAC, BETA).locator("[data-home-item]")).toHaveCount(1);
    await expect(card(page, BOX, ALPHA).locator("[data-home-item]")).toHaveCount(2);
    await expect(homeItem(page, MAC, BETA, "ask/1")).toHaveAttribute(
      "href",
      `/e/${MAC}/${BETA}#ask-1`,
    );
    await expect(homeItem(page, BOX, ALPHA, "room/04")).toHaveAttribute(
      "href",
      `/e/${BOX}/${ALPHA}/rooms/04`,
    );

    // A card's item opens where he acts on it: the box's room.
    await homeItem(page, BOX, ALPHA, "room/04").click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${ALPHA}/rooms/04`);
    await expect(page.locator('[data-view="room"]')).toHaveAttribute("data-room", "04");
    // And from a room, the Sidebar still has none of it.
    await expect(nextForYou(page)).toHaveCount(0);
  });
});

test.describe("an Environment that is not online", () => {
  /** The Mac's home as this device last saw it, for the store. */
  function macSnapshot(): Seed {
    const now = Date.now();
    return {
      snapshots: [
        {
          environment: MAC,
          route: "home",
          params: "[{},{}]",
          protocol: 2,
          body: macHome(emptyHome(MAC, now)),
          at: now,
        },
      ],
    };
  }
  const macCard = (page: Page) => card(page, MAC, BETA);
  const macItem = (page: Page) => homeItem(page, MAC, BETA, "ask/1");

  test("an Offline environment's card keeps its items, marked offline", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, "/", [box, mac]);
    await expect(page.locator("[data-home-item]")).toHaveCount(3);
    await expect(macCard(page)).not.toHaveAttribute("data-offline-effort", /.*/);
    // The Mac's home is now this device's last known state of it; then the Mac goes away.
    await expect.poll(() => reached(mac, "/api/home").length).toBeGreaterThan(0);
    await mac.stop();
    await page.reload();

    await expect(macCard(page)).toHaveAttribute("data-offline-effort", "");
    await expect(macCard(page).locator("[data-offline]")).toHaveCount(1);
    await expect(macItem(page)).toBeVisible();
    await expect(page.locator("[data-home-item]")).toHaveCount(3);
    await expect(nextForYou(page)).toHaveCount(0);
  });

  test("while it is still connecting, its card carries no offline mark", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    // The Mac takes the requests and answers none: its hello stays pending.
    mac.goSilent();
    await openPaired(page, site, "/", [box, mac], macSnapshot());
    await expect(page.locator("[data-home-item]")).toHaveCount(3);
    await expect(macCard(page)).not.toHaveAttribute("data-offline-effort", /.*/);
    await expect(macCard(page).locator("[data-offline]")).toHaveCount(0);
  });

  test("an Offline environment's card keeps its mark while its retry is connecting", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    // The Mac's first hello finds nothing (Offline); its retry's hello gets no
    // answer, so the client sits in `connecting` for that request's timeout.
    let hellos = 0;
    await page.route(
      (url) => url.origin === mac.address && url.pathname === "/api/hello",
      async (route: Route) => {
        hellos += 1;
        if (hellos === 1) return route.abort("connectionrefused");
        // never answered
      },
    );
    await openPaired(page, site, "/", [box, mac], macSnapshot());
    await expect(macCard(page)).toHaveAttribute("data-offline-effort", "");
    await expect(macCard(page).locator("[data-offline]")).toHaveAttribute(
      "data-offline",
      "unreachable",
    );
    await expect.poll(() => hellos, { timeout: 10_000 }).toBe(2);
    // The retry is in flight for up to 10 s: read at once (no retrying
    // assertion, which would wait out the retry), the mark holds throughout.
    for (let check = 0; check < 6; check++) {
      await page.waitForTimeout(500);
      expect(await macCard(page).getAttribute("data-offline-effort")).toBe("");
      expect(await macCard(page).locator("[data-offline]").count()).toBe(1);
    }
    expect(hellos, "still the retry's hello, unanswered").toBe(2);
  });

  test("one too old for this page is offline with the reason, needs a Release", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    // The Mac's hello reaches it, and answers a protocol this page does not speak.
    await page.route(
      (url) => url.origin === mac.address && url.pathname === "/api/hello",
      (route: Route) =>
        throughDaemon(route, (body) => ({ ...(body as Record<string, unknown>), protocol: 999 })),
    );
    await openPaired(page, site, "/", [box, mac], macSnapshot());
    await expect(macCard(page)).toHaveAttribute("data-offline-effort", "");
    const chip = macCard(page).locator("[data-offline]");
    await expect(chip).toHaveAttribute("data-offline", "needs-release");
    await expect(chip).toHaveText("offline: needs a Release");
  });

  test("with only offline items waiting, the logo still blinks", async ({
    page,
    site,
    box,
    mac,
  }) => {
    // The box's own home: nothing waits there.
    await serveHomes(page, new Map([[mac.address, macHome]]));
    await mac.stop();
    await openPaired(page, site, "/", [box, mac], macSnapshot());
    await expect(macCard(page)).toHaveAttribute("data-offline-effort", "");
    await expect(macCard(page).locator("[data-offline]")).toHaveAttribute(
      "data-offline",
      "unreachable",
    );
    await expect(page.locator("[data-logo]")).toHaveAttribute("data-blinking", "true");
    await expect(nextForYou(page)).toHaveCount(0);
  });
});

test.describe("the logo's cursor", () => {
  /** The cursor's running animation, as the browser computes it. */
  async function cursorAnimation(page: Page): Promise<string> {
    return page.evaluate(() => {
      const { document, getComputedStyle } = globalThis as unknown as PageGlobals;
      const cursor = document.querySelector("[data-logo-cursor]");
      return getComputedStyle(cursor).animationName ?? "";
    });
  }

  test("blinks while something waits on Bernardo", async ({ page, site, box, mac }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, "/", [box, mac]);
    await expect(page.locator("[data-logo]")).toHaveAttribute("data-blinking", "true");
    expect(await cursorAnimation(page)).toBe("logo-blink");
  });

  test("stays still while nothing waits", async ({ page, site, box, mac }) => {
    await openPaired(page, site, "/", [box, mac]);
    await expect(page.locator("[data-home-item]")).toHaveCount(0);
    await expect(page.locator("[data-logo]")).toHaveAttribute("data-blinking", "false");
    expect(await cursorAnimation(page)).toBe("none");
  });

  test.describe("under reduced motion", () => {
    test.use({ reducedMotion: "reduce" });

    test("never blinks, even while something waits", async ({ page, site, box, mac }) => {
      await serveHomes(page, bothHomes(box, mac));
      await openPaired(page, site, "/", [box, mac]);
      await expect(page.locator("[data-logo]")).toHaveAttribute("data-blinking", "true");
      expect(await cursorAnimation(page)).toBe("none");
    });
  });
});

test.describe("the Sidebar", () => {
  test("is one flat list of one-line rows in wait order: the mark named by its Project, the title, the Count, the whole row named", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await serveEffort(page, waitingOnRoom04);
    await openPaired(page, site, "/", [box, mac]);
    const efforts = sidebar(page).locator("[data-sidebar-effort]");
    // The efforts in the compiler's order across Environments: the longest wait first, finished last; no groups.
    await expect(efforts).toHaveCount(3);
    await expect(efforts.nth(0)).toHaveAttribute("data-sidebar-effort", `${MAC}/${BETA}`);
    await expect(efforts.nth(1)).toHaveAttribute("data-sidebar-effort", `${BOX}/${ALPHA}`);
    await expect(efforts.nth(2)).toHaveAttribute("data-sidebar-effort", `${BOX}/${GAMMA}`);
    // One list: every row in the same list, no group headings between them.
    const oneList = await efforts.evaluateAll((rows) => {
      const list = (row: unknown) => (row as { closest(s: string): unknown }).closest("ul");
      return rows.every((row) => list(row) === list(rows[0]));
    });
    expect(oneList).toBe(true);

    // `alpha`'s row: one line of its mark, its `open` title and its Count; no
    // Environment, no dot, no state word on it.
    const alpha = efforts.nth(1);
    await expect(alpha.locator("[data-project-mark]")).toHaveAttribute(
      "data-project-mark",
      "lucide",
    );
    await expect(alpha.locator("[data-project-mark]")).toHaveAttribute("role", "img");
    await expect(alpha.locator("[data-project-mark]")).toHaveAccessibleName("Work / Acme");
    await expect(alpha.locator("[data-effort-title]")).toHaveText("rate limiter");
    await expect(alpha.locator("[data-dot], [data-environment-chip], [data-state]")).toHaveCount(0);
    expect((await alpha.boundingBox())?.height).toBe(30);
    // Its tooltip: the Project, the Environment and the state; its name adds the title and the Count.
    await expect(alpha).toHaveAttribute("title", "Work / Acme · on The box · waiting");
    await expect(alpha).toHaveAccessibleName(
      "Work / Acme · on The box · waiting · rate limiter · 2 waiting on you",
    );
    // Waiting has no badge: the Count says it, a 16 px pill with 12 px text.
    await expect(alpha.locator("[data-state-badge]")).toHaveCount(0);
    const count = alpha.locator("[data-count]");
    await expect(count).toHaveAttribute("data-count", "2");
    await expect(count).toHaveText("2 waiting on you");
    expect((await count.boundingBox())?.height).toBe(16);
    await expect(count).toHaveCSS("font-size", "12px");
    // A row with no Project is the folder, named by its Repo name.
    await expect(efforts.nth(0).locator("[data-project-mark]")).toHaveAttribute(
      "data-project-mark",
      "folder",
    );
    await expect(efforts.nth(0)).toHaveAttribute("title", "beta · on The Mac · waiting");
    // Merged: the teal check, and no Count.
    await expect(efforts.nth(2).locator("[data-state-badge]")).toHaveAttribute(
      "data-state-badge",
      "merged",
    );
    await expect(efforts.nth(2).locator("[data-count]")).toHaveCount(0);
    await expect(efforts.nth(2)).toHaveAttribute("title", "gamma · on The box · merged");

    // The open effort's live rooms: each only its dot and `Room NN · title`; a
    // room waiting on Bernardo's Send is the amber dot with its halo, named
    // by its state's words (CHIP-17).
    await alpha.click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${ALPHA}`);
    const room = sidebar(page).locator('[data-sidebar-room="04"]');
    await expect(room).toBeVisible();
    await expect(room.locator("[data-dot]")).toHaveAttribute("data-dot", "waiting");
    await expect(room.locator("[data-dot]")).toHaveAttribute("role", "img");
    await expect(room.locator("[data-dot]")).toHaveAccessibleName(/needs you$/);
    await expect(room).toHaveText(/^Room 04 · /);
    await expect(room).not.toContainText("needs you");
    await room.click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${ALPHA}/rooms/04`);
    await efforts.nth(0).click();
    await expect(sidebar(page).locator("[data-sidebar-room]")).toHaveCount(0);

    // The Settled shelf is collapsed; open, it holds the same one-line rows.
    const shelf = sidebar(page).locator("[data-sidebar-settled-shelf]");
    await expect(shelf).toHaveText(/^Settled/);
    await expect(shelf).toHaveAttribute("aria-expanded", "false");
    await expect(shelf.locator("[data-count]")).toHaveAttribute("data-count", "2");
    await expect(sidebar(page).locator("[data-sidebar-settled]")).toHaveCount(0);
    await shelf.click();
    // A Legacy effort: the folder with no badge, the `matt-board` chip at the
    // title's right, `abandoned` in its tooltip and not a chip.
    const legacy = sidebar(page).locator(`[data-sidebar-settled="${BOX}/${LEGACY}"]`);
    await expect(legacy.locator("[data-project-mark]")).toHaveAttribute(
      "data-project-mark",
      "folder",
    );
    await expect(legacy.locator("[data-state-badge]")).toHaveCount(0);
    await expect(legacy.locator("[data-legacy]")).toHaveText("matt-board");
    await expect(legacy.locator("[data-abandoned]")).toHaveCount(0);
    await expect(legacy).toHaveAttribute("title", "matt-board-old · matt-board · abandoned");
    expect((await legacy.boundingBox())?.height).toBe(30);
    // One abandoned here comes back with its main: its chip says so.
    const abandoned = sidebar(page).locator(`[data-sidebar-settled="${BOX}/${ABANDONED}"]`);
    await expect(abandoned.locator("[data-abandoned]")).toHaveText("abandoned");
    await expect(abandoned.locator("[data-abandoned]")).toHaveAttribute(
      "data-abandoned",
      "returns",
    );
    await expect(abandoned.locator("[data-abandoned]")).toHaveAttribute("title", /comes back/);
    await expect(abandoned.locator("[data-abandoned]")).toHaveAttribute("title", /Settled shelf/);
    await expect(abandoned).toHaveAttribute("title", "epsilon · on The box · abandoned");
    // No "Archive" word or `archive` attribute is left on the page (user story 50).
    await expectNoArchive(page);
  });

  test("shows each effort's state as its State badge, named in the row's words, open and on the folded strip", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const states = (real: Home): Home => ({ ...everyState(real), sidebarFolded: true });
    await serveHomes(page, new Map([[box.address, states]]));
    await serveEffort(page, waitingOnRoom04);
    await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
    for (const { effort, word, badge } of STATE_ROWS) {
      const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${effort}"]`);
      const drawn = row.locator("[data-state-badge]");
      if (badge === null) await expect(drawn).toHaveCount(0);
      else await expect(drawn).toHaveAttribute("data-state-badge", badge);
      await expect(row).toHaveAttribute("title", new RegExp(` · on The box · ${word}$`));
      await expect(row).toHaveAccessibleName(new RegExp(` · on The box · ${word} · rows`));
      expect((await row.boundingBox())?.height, effort).toBe(30);
    }
    // The working badge pulses on the working dot's loop.
    const working = sidebar(page).locator(
      `[data-sidebar-effort="${BOX}/delta-2026-12-01"] [data-state-badge]`,
    );
    await expect(working).toHaveCSS("animation-name", "dot-pulse");

    // Folded inside the room: one 22 px mark per effort, alone, with the same
    // badge, its two letters under it, the Count as a superscript, the same words.
    await sidebar(page).locator('[data-sidebar-room="04"]').click();
    await expect(sidebar(page)).toHaveAttribute("data-folded", "true");
    for (const { effort, word, badge } of STATE_ROWS) {
      const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${effort}"]`);
      const mark = row.locator("[data-project-mark]");
      await expect(mark).toHaveAttribute("role", "img");
      const size = await mark.boundingBox();
      expect([size?.width, size?.height], effort).toEqual([22, 22]);
      const drawn = row.locator("[data-state-badge]");
      if (badge === null) await expect(drawn).toHaveCount(0);
      else await expect(drawn).toHaveAttribute("data-state-badge", badge);
      // The strip shows no title, so its tooltip ends with it; never the Count.
      await expect(row).toHaveAttribute("title", new RegExp(` · on The box · ${word} · rows$`));
      await expect(row).toHaveAccessibleName(new RegExp(` · on The box · ${word} · rows`));
    }
    const alpha = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${ALPHA}"]`);
    await expect(alpha.locator("[data-effort-letters]")).toHaveText("RO");
    await expect(alpha.locator("[data-count]")).toHaveText("1 waiting on you");
    await expect(alpha).toHaveAccessibleName(/ · rows · 1 waiting on you$/);
    const [markBox, countBox] = await Promise.all([
      alpha.locator("[data-project-mark]").boundingBox(),
      alpha.locator("[data-count]").boundingBox(),
    ]);
    // The superscript sits above the mark's middle, at the strip item's top right.
    expect((countBox?.y ?? 0) < (markBox?.y ?? 0) + (markBox?.height ?? 0) / 2).toBe(true);
  });

  test.describe("under reduced motion", () => {
    test.use({ reducedMotion: "reduce" });

    test("the working badge is still", async ({ page, site, box, mac }) => {
      await serveHomes(page, new Map([[box.address, everyState]]));
      await openPaired(page, site, "/", [box, mac]);
      const working = sidebar(page).locator(
        `[data-sidebar-effort="${BOX}/delta-2026-12-01"] [data-state-badge]`,
      );
      await expect(working).toHaveAttribute("data-state-badge", "working");
      await expect(working).toHaveCSS("animation-name", "none");
    });
  });

  test("a broken effort is its folder with the coral badge, broken and its error in its words, and no broken chip", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, new Map([[box.address, withBroken]]));
    await openPaired(page, site, "/", [box, mac]);
    const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${BROKEN}"]`);
    await expect(row.locator("[data-project-mark]")).toHaveAttribute("data-project-mark", "folder");
    await expect(row.locator("[data-state-badge]")).toHaveAttribute("data-state-badge", "broken");
    await expect(row.locator("[data-broken]")).toHaveCount(0);
    await expect(row).toHaveAttribute("title", `${BROKEN} · on The box · broken: ${BROKEN_ERROR}`);
    await expect(row).toHaveAccessibleName(
      `${BROKEN} · on The box · broken: ${BROKEN_ERROR} · ${BROKEN}`,
    );
    expect((await row.boundingBox())?.height).toBe(30);
    // Its Environment offline: the hollow ring, and still broken and why in its words.
    await box.stop();
    await page.reload();
    await expect(row.locator("[data-state-badge]")).toHaveAttribute("data-state-badge", "offline");
    await expect(row).toHaveAttribute(
      "title",
      `${BROKEN} · on The box · offline · broken: ${BROKEN_ERROR}`,
    );
    await expect(row).toHaveAccessibleName(
      `${BROKEN} · on The box · offline · broken: ${BROKEN_ERROR} · ${BROKEN}`,
    );
  });

  test("the folded strip holds a broken effort too: its folder, the coral badge, its words", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const folded = (real: Home): Home => ({ ...withBroken(real), sidebarFolded: true });
    await serveHomes(page, new Map([[box.address, folded]]));
    await openPaired(page, site, `/e/${BOX}/${ALPHA}/rooms/04`, [box, mac]);
    await expect(sidebar(page)).toHaveAttribute("data-folded", "true");
    const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${BROKEN}"]`);
    const mark = row.locator("[data-project-mark]");
    await expect(mark).toHaveAttribute("data-project-mark", "folder");
    const size = await mark.boundingBox();
    expect([size?.width, size?.height]).toEqual([22, 22]);
    await expect(row.locator("[data-state-badge]")).toHaveAttribute("data-state-badge", "broken");
    await expect(row).toHaveAttribute(
      "title",
      `${BROKEN} · on The box · broken: ${BROKEN_ERROR} · ${BROKEN}`,
    );
  });

  test("a Legacy effort that merged says so, never abandoned", async ({ page, site, box, mac }) => {
    await serveHomes(page, new Map([[box.address, withLegacyMerged]]));
    await openPaired(page, site, "/", [box, mac]);
    await sidebar(page).locator("[data-sidebar-settled-shelf]").click();
    const row = sidebar(page).locator(`[data-sidebar-settled="${BOX}/${LEGACY_MERGED}"]`);
    await expect(row.locator("[data-project-mark]")).toHaveAttribute("data-project-mark", "folder");
    await expect(row.locator("[data-state-badge]")).toHaveCount(0);
    await expect(row.locator("[data-legacy]")).toHaveText("matt-board");
    await expect(row).toHaveAttribute("title", "matt-board-done · matt-board · merged");
    await expect(row).toHaveAccessibleName(/^matt-board-done · matt-board · merged · /);
  });

  test("an offline Environment's efforts carry the hollow ring over their own state", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, "/", [box, mac]);
    const gamma = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${GAMMA}"]`);
    await expect(gamma.locator("[data-state-badge]")).toHaveAttribute("data-state-badge", "merged");
    await box.stop();
    await page.reload();
    // Its words say offline, then the effort's last known state.
    for (const [effort, own, title] of [
      [ALPHA, "waiting", "rate limiter · 2 waiting on you"],
      [GAMMA, "merged", "csv import"],
    ] as const) {
      const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${effort}"]`);
      await expect(row.locator("[data-state-badge]")).toHaveAttribute(
        "data-state-badge",
        "offline",
      );
      await expect(row).toHaveAttribute("title", new RegExp(` · on The box · offline · ${own}$`));
      await expect(row).toHaveAccessibleName(
        new RegExp(` · on The box · offline · ${own} · ${title}$`),
      );
    }
    // The other Environment's efforts keep their own state.
    const beta = sidebar(page).locator(`[data-sidebar-effort="${MAC}/${BETA}"]`);
    await expect(beta).toHaveAttribute("title", "beta · on The Mac · waiting");
    await expect(beta.locator("[data-state-badge]")).toHaveCount(0);
  });

  test("an outstanding Send: the room's dot a still blue outside the Count, pulsing once the room works; the row's badge working", async ({
    page,
    site,
    box,
    mac,
  }) => {
    let model = sendTo04(null, "waiting");
    await serveHomes(page, new Map([[box.address, sendOutstanding]]));
    await serveEffort(page, (real) => model(real));
    await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
    const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${ALPHA}"]`);
    // The row: working, and its Count leaves the room out (ticket 19's attention).
    await expect(row.locator("[data-state-badge]")).toHaveAttribute("data-state-badge", "working");
    await expect(row.locator("[data-count]")).toHaveAttribute("data-count", "1");
    await expect(row).toHaveAttribute("title", "Work / Acme · on The box · working");
    // Queued: the still blue dot, `Send queued`, never "needs you".
    const dot = sidebar(page).locator('[data-sidebar-room="04"] [data-dot]');
    await expect(dot).toHaveAttribute("data-dot", "sent");
    await expect(dot).toHaveAccessibleName("Send queued");
    await expect(dot).toHaveCSS("animation-name", "none");
    // With the room, the Record still waiting: still blue, `with the room`.
    model = sendTo04(Date.now(), "waiting");
    await page.reload();
    await expect(dot).toHaveAccessibleName("with the room");
    await expect(dot).toHaveAttribute("data-dot", "sent");
    await expect(dot).toHaveCSS("animation-name", "none");
    // The graph's node says the same words, marked as a Send's (drawn blue:
    // views-agree.spec.ts asserts the colour of that mark).
    const word = page.locator('[data-effort-graph] [data-node="decision:04"] [data-node-state]');
    await expect(word).toHaveText("with the room");
    await expect(word).toHaveAttribute("data-node-send", "");
    // The room marks itself working: the dot pulses.
    model = sendTo04(Date.now(), "working");
    await page.reload();
    await expect(dot).toHaveAttribute("data-dot", "working");
    await expect(dot).toHaveAccessibleName("with the room");
    await expect(dot).toHaveCSS("animation-name", "dot-pulse");
    // A Send queued while the room works on something else has not reached
    // the room: the dot is still, as the room header's chip is. (Asked after
    // the pulsing state, so the page's last snapshot cannot pass for it.)
    model = sendTo04(null, "working");
    await page.reload();
    await expect(dot).toHaveAccessibleName("Send queued");
    await expect(dot).toHaveAttribute("data-dot", "sent");
    await expect(dot).toHaveCSS("animation-name", "none");
    await expect(sidebar(page)).not.toContainText("needs you");
  });

  test("folds to a strip inside a room as this device's display says, and its toggle writes display", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const folded = (real: Home): Home => ({ ...boxHome(real), sidebarFolded: true });
    await serveHomes(
      page,
      new Map([
        [box.address, folded],
        [mac.address, macHome],
      ]),
    );
    await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
    // Outside a room the Sidebar is full, with no toggle.
    await expect(sidebar(page)).toHaveAttribute("data-folded", "false");
    await expect(sidebar(page).locator("[data-fold-toggle]")).toHaveCount(0);

    await sidebar(page).locator('[data-sidebar-room="04"]').click();
    await expect(sidebar(page)).toHaveAttribute("data-folded", "true");
    await expect.poll(async () => (await sidebar(page).boundingBox())?.width).toBe(60);
    await expect(sidebar(page).locator(`[data-sidebar-effort="${BOX}/${ALPHA}"]`)).toBeVisible();
    await expect(nextForYou(page)).toHaveCount(0);

    await sidebar(page).locator("[data-fold-toggle]").click();
    await expect
      .poll(() => reached(box, "/api/display").map((entry) => JSON.parse(entry.body)))
      .toEqual([{ kind: "sidebar", folded: false }]);
    await expect(sidebar(page)).toHaveAttribute("data-folded", "false");
  });

  test("keeps a fold its Environment did not save, and says so", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const folded = (real: Home): Home => ({ ...boxHome(real), sidebarFolded: true });
    await serveHomes(
      page,
      new Map([
        [box.address, folded],
        [mac.address, macHome],
      ]),
    );
    await openPaired(page, site, `/e/${BOX}/${ALPHA}/rooms/04`, [box, mac]);
    await expect(sidebar(page)).toHaveAttribute("data-folded", "true");
    // The box goes away: the write cannot reach it.
    await box.stop();
    await sidebar(page).locator("[data-fold-toggle]").click();
    await expect(sidebar(page)).toHaveAttribute("data-folded", "false");
    await expect(sidebar(page).locator("[data-fold-error]")).toHaveText(
      "Not saved on this Environment: the fold holds until the page reloads.",
    );
    // Folded again, unsaved too: the strip's toggle carries the warning in its title.
    await sidebar(page).locator("[data-fold-toggle]").click();
    await expect(sidebar(page)).toHaveAttribute("data-folded", "true");
    await expect(sidebar(page).locator("[data-fold-toggle]")).toHaveAttribute(
      "title",
      /^Not saved on this Environment/,
    );
  });
});

test.describe("the theme switch", () => {
  /** The page's colour and theme attribute, as the browser has them. */
  async function look(
    page: Page,
  ): Promise<{ theme: string | null; page: string; stored: string | null }> {
    return page.evaluate(() => {
      const { document, getComputedStyle, localStorage } = globalThis as unknown as PageGlobals;
      return {
        theme: document.documentElement.getAttribute("data-theme"),
        page: getComputedStyle(document.body).backgroundColor ?? "",
        stored: localStorage.getItem("agent-flow:theme"),
      };
    });
  }

  test("switches this device between System, Dark and Light, and keeps its choice", async ({
    page,
    site,
    box,
    mac,
    browser,
  }, testInfo) => {
    const scheme = testInfo.project.use.colorScheme === "light" ? "light" : "dark";
    const other = scheme === "dark" ? "light" : "dark";
    await openPaired(page, site, "/", [box, mac]);
    const choice = (theme: string) => sidebar(page).locator(`[data-theme-choice="${theme}"]`);
    await expect(choice("system")).toHaveAttribute("aria-pressed", "true");
    expect(await look(page)).toEqual({ theme: null, page: PAGE[scheme], stored: null });

    await choice(other).click();
    await expect(choice(other)).toHaveAttribute("aria-pressed", "true");
    await expect(choice("system")).toHaveAttribute("aria-pressed", "false");
    await expect.poll(() => look(page)).toEqual({ theme: other, page: PAGE[other], stored: other });

    // Kept across a reload, on this device only: another browser profile still follows its system.
    await page.reload();
    await expect(sidebar(page).locator(`[data-theme-choice="${other}"]`)).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(await look(page)).toEqual({ theme: other, page: PAGE[other], stored: other });
    const elsewhere = await browser.newContext({ colorScheme: scheme });
    const second = await elsewhere.newPage();
    await second.goto(`${site}/settings`);
    expect(await look(second)).toEqual({ theme: null, page: PAGE[scheme], stored: null });
    await elsewhere.close();

    await choice(scheme).click();
    await expect
      .poll(() => look(page))
      .toEqual({ theme: scheme, page: PAGE[scheme], stored: scheme });
    await choice("system").click();
    await expect.poll(() => look(page)).toEqual({ theme: null, page: PAGE[scheme], stored: null });
  });
});

/** One keyboard stop: what it is, its ring, its size, and whether an edge clips its ring. */
interface TabStop {
  key: string;
  ring: string;
  outline: string;
  w: number;
  h: number;
  /** The clipping edges (the screen's, or a scroll container's) that cut into its ring. */
  clippedBy: string[];
}

/** The focus ring's reach outside a control (DESIGN "Focus": 2 px gap, 2 px ring, 1.5 px edge). */
const RING_REACH = 5.5;

/** The focused element as a stop, in the page. */
function focusedStop(reach: number): TabStop | null {
  interface Rect {
    left: number;
    top: number;
    right: number;
    bottom: number;
    width: number;
    height: number;
  }
  interface El {
    outerHTML: string;
    tagName: string;
    className: string;
    clientLeft: number;
    clientTop: number;
    clientWidth: number;
    clientHeight: number;
    parentElement: El | null;
    getAttributeNames(): string[];
    getAttribute(name: string): string | null;
    getBoundingClientRect(): Rect;
  }
  const g = globalThis as unknown as {
    document: { activeElement: El | null; body: El };
    getComputedStyle(element: El): Record<string, string>;
    innerWidth: number;
    innerHeight: number;
  };
  const el = g.document.activeElement;
  if (el === null || el === g.document.body) return null;
  const style = g.getComputedStyle(el);
  const key = el
    .getAttributeNames()
    .filter((name) => name.startsWith("data-") || name === "aria-label")
    .map((name) => `${name}=${el.getAttribute(name) ?? ""}`)
    .join(" ");
  const box = el.getBoundingClientRect();
  const ring = style.boxShadow ?? "";
  const out = ring.includes("inset") ? 0 : reach;
  const edge = { l: box.left - out, t: box.top - out, r: box.right + out, b: box.bottom + out };
  const clippedBy: string[] = [];
  const slack = 0.5;
  if (
    edge.l < -slack ||
    edge.t < -slack ||
    edge.r > g.innerWidth + slack ||
    edge.b > g.innerHeight + slack
  ) {
    clippedBy.push("the screen");
  }
  for (let a = el.parentElement; a !== null; a = a.parentElement) {
    const cs = g.getComputedStyle(a);
    if (cs.overflowX === "visible" && cs.overflowY === "visible") continue;
    const r = a.getBoundingClientRect();
    const l = r.left + a.clientLeft;
    const t = r.top + a.clientTop;
    if (
      edge.l < l - slack ||
      edge.t < t - slack ||
      edge.r > l + a.clientWidth + slack ||
      edge.b > t + a.clientHeight + slack
    ) {
      clippedBy.push(`${a.tagName.toLowerCase()}.${a.className}`);
    }
  }
  return {
    key: key === "" ? el.outerHTML.slice(0, 80) : key,
    ring,
    outline: style.outlineStyle ?? "",
    w: box.width,
    h: box.height,
    clippedBy,
  };
}

/** Tabs from where focus is until it wraps (or `max` stops); every stop. */
async function tabStops(page: Page, max = 60): Promise<TabStop[]> {
  const stops: TabStop[] = [];
  let first: string | null = null;
  for (let i = 0; i < max; i++) {
    await page.keyboard.press("Tab");
    const stop = await page.evaluate(focusedStop, RING_REACH);
    if (stop === null) continue;
    if (stop.key === first) break;
    first ??= stop.key;
    stops.push(stop);
  }
  return stops;
}

/** Every stop has the lime ring, the forced-colours outline, no clipped ring, and `floor` px or more each way. */
function expectRings(stops: readonly TabStop[], floor: number): void {
  expect(stops.length).toBeGreaterThan(0);
  for (const stop of stops) {
    expect(stop.ring, `the focus ring on ${stop.key}`).toContain(LIME);
    expect(stop.outline, `the forced-colours outline on ${stop.key}`).not.toBe("none");
    expect(stop.clippedBy, `what clips the ring on ${stop.key}`).toEqual([]);
    expect(
      Math.min(stop.w, stop.h),
      `${stop.key}: ${stop.w} x ${stop.h} px, the floor ${floor}`,
    ).toBeGreaterThanOrEqual(floor);
  }
}

test.describe("the keyboard", () => {
  test("reaches every control of the shell, each with an unclipped lime focus ring and at least 24 px", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
    await expect(sidebar(page).locator('[data-sidebar-room="04"]')).toBeVisible();
    const stops = await tabStops(page);
    expectRings(stops, 24);
    const keys = stops.map((stop) => stop.key).join("\n");
    for (const want of [
      "data-home-link",
      `data-sidebar-effort=${BOX}/${ALPHA}`,
      "data-sidebar-room=04",
      "data-sidebar-settled-shelf",
      "data-theme-choice=system",
      "data-theme-choice=dark",
      "data-theme-choice=light",
    ]) {
      expect(keys, `a tab stop for ${want}`).toContain(want);
    }
    // Next for you left no stop: no link, no list.
    expect(keys).not.toContain("data-next-for-you");
    expect(keys).not.toContain("data-next-item");
    // The breadcrumbs: Home, then the Environment, before the page.
    expect(stops.filter((stop) => stop.key.startsWith("<a")).length).toBeGreaterThan(0);

    // Enter follows a focused link.
    await sidebar(page).locator('[data-sidebar-room="04"]').focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`${site}/e/${BOX}/${ALPHA}/rooms/04`);

    // In the room: the folded strip first, as ADR 0007 has it for a device
    // that never chose, then the full Sidebar after the fold toggle.
    for (const folded of ["true", "false"]) {
      await expect(sidebar(page)).toHaveAttribute("data-folded", folded);
      const inRoom = await tabStops(page);
      expectRings(inRoom, 24);
      const keys = inRoom.map((stop) => stop.key).join("\n");
      expect(keys).toContain("data-fold-toggle");
      expect(keys).toContain(`data-sidebar-effort=${BOX}/${ALPHA}`);
      if (folded === "true") await sidebar(page).locator("[data-fold-toggle]").click();
    }
  });
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  /** Every visible control's size: links and buttons. */
  async function controls(
    page: Page,
    within: string,
  ): Promise<{ key: string; w: number; h: number }[]> {
    return page.locator(`${within} a[href], ${within} button`).evaluateAll((els) =>
      els
        .map((el) => {
          const box = (
            el as unknown as { getBoundingClientRect(): { width: number; height: number } }
          ).getBoundingClientRect();
          const named = el as unknown as {
            getAttributeNames(): string[];
            getAttribute(n: string): string | null;
            outerHTML: string;
          };
          const key = named
            .getAttributeNames()
            .filter((name) => name.startsWith("data-") || name === "aria-label")
            .map((name) => `${name}=${named.getAttribute(name) ?? ""}`)
            .join(" ");
          return {
            key: key === "" ? named.outerHTML.slice(0, 80) : key,
            w: box.width,
            h: box.height,
          };
        })
        .filter((c) => c.w > 0 && c.h > 0),
    );
  }

  test("the header holds the menu and the logo, no Next for you, the drawer the Sidebar, every control 44 px", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, bothHomes(box, mac));
    await openPaired(page, site, `/e/${BOX}/${ALPHA}/rooms/04`, [box, mac]);
    await expect(page.locator("[data-appbar]")).toBeVisible();
    await expect(page.locator("nav[data-sidebar]")).toHaveCount(0);
    const header = await controls(page, "[data-appbar]");
    expect(header.length).toBeGreaterThanOrEqual(2);
    await expect(page.locator("[data-appbar]").locator("[data-count]")).toHaveCount(0);
    await expect(nextForYou(page)).toHaveCount(0);
    expect(header.filter((c) => c.w < 44 || c.h < 44)).toEqual([]);

    // The drawer: opened by the menu button, focus inside; Escape closes it and focus returns.
    const button = page.locator("[data-menu-button]");
    await expect(button).toHaveAttribute("aria-expanded", "false");
    await button.click();
    const drawer = page.locator("[data-phone-menu]");
    await expect(drawer.locator("nav[data-sidebar]")).toBeVisible();
    await expect(drawer.locator("[data-sidebar-effort]")).toHaveCount(3);
    await expect(drawer.locator("[data-phone-back]")).toBeFocused();
    const inDrawer = await controls(page, "[data-phone-menu]");
    expect(inDrawer.length).toBeGreaterThan(5);
    expect(inDrawer.filter((c) => c.w < 44 || c.h < 44)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();
    await expect(button).toBeFocused();

    // By keyboard: the header's controls, then the drawer's, each ring whole, each 44 px.
    await page.locator("[data-home-link]").focus();
    const inHeader = await tabStops(page, 6);
    expectRings(
      inHeader.filter((stop) => !stop.key.includes("data-view")),
      44,
    );
    expect(inHeader.map((stop) => stop.key).join("\n")).not.toContain("data-next-for-you-count");
    await button.focus();
    await page.keyboard.press("Enter");
    await expect(drawer.locator("[data-phone-back]")).toBeFocused();
    // Measured once the drawer has slid in.
    await expect.poll(async () => (await page.locator("#phone-menu").boundingBox())?.x).toBe(0);
    const inDrawerKeys = await tabStops(page);
    expectRings(inDrawerKeys, 44);
    const drawerKeys = inDrawerKeys.map((stop) => stop.key).join("\n");
    for (const want of [
      "data-phone-back",
      `data-sidebar-effort=${BOX}/${ALPHA}`,
      "data-sidebar-settled-shelf",
      "data-theme-choice=light",
    ]) {
      expect(drawerKeys, `a drawer stop for ${want}`).toContain(want);
    }
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();

    // A link in the drawer navigates and closes it.
    await button.click();
    await drawer.locator(`[data-sidebar-effort="${MAC}/${BETA}"]`).click();
    await expect(page).toHaveURL(`${site}/e/${MAC}/${BETA}`);
    await expect(drawer).toBeHidden();

    // The header has no count and no jump, here or anywhere.
    await page.goto(`${site}/e/${BOX}/${ALPHA}`);
    await expect(page.locator("[data-appbar]")).toBeVisible();
    await expect(nextForYou(page)).toHaveCount(0);
  });
});

// Ticket 23 (ADR 0043; user stories 2, 10): the Sidebar's rows and its
// Settled rows read the effort name the box's daemon compiled from its own
// journals (`fixtures/shell/named.ts`), never a worktree's folder or hash.
test.describe("each effort named by its Project", () => {
  const named = namedWorld();
  test.afterAll(() => named.dispose());
  test.use({ boxOptions: { state: named.box } });

  test("the Sidebar's rows and Settled rows read the effort's title, named with its Project, never a worktree folder", async ({
    page,
    site,
    box,
  }) => {
    await openPaired(page, site, "/", [box]);
    for (const effort of [BAKERY, GREENHOUSE]) {
      const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${effort}"]`);
      const [project = "", title = ""] = (NAMES[effort] ?? "").split(" · ");
      await expect(row.locator("[data-effort-title]")).toHaveText(title);
      await expect(row).toHaveAttribute("title", new RegExp(`^${project} · on The box · `));
      await expect(row).toHaveAccessibleName(new RegExp(`^${project} · .* · ${title}$`));
    }
    await sidebar(page).locator("[data-sidebar-settled-shelf]").click();
    const settled = sidebar(page).locator(`[data-sidebar-settled="${BOX}/${GUEST}"]`);
    const [project = "", title = ""] = (NAMES[GUEST] ?? "").split(" · ");
    await expect(settled.locator("[data-effort-title]")).toHaveText(title);
    await expect(settled).toHaveAttribute("title", `${project} · on The box · merged · settled`);
    await expect(settled.locator("[data-state-badge]")).toHaveAttribute(
      "data-state-badge",
      "merged",
    );
    const text = (await sidebar(page).textContent()) ?? "";
    for (const folder of FOLDERS) expect(text).not.toContain(folder);
  });
});

// Ticket 28 (ADR 0045, 0050; DS-7, VW-7; user story 25): the Sidebar's rows
// draw each Project's mark as the box's daemon serves it
// (`fixtures/project-mark/world.ts`), alone beside the title, so named by
// the Project; and its marks add no icon-route request: Atlas's image is
// asked once per Environment and hash across the Sidebar, home's card and
// the breadcrumb.
test.describe("the Sidebar's Project marks", () => {
  const marks = projectMarkWorld();
  test.afterAll(() => marks.dispose());
  test.use({ boxOptions: { state: marks.box } });

  test("each kind by data-project-mark, named by its Project; a Legacy row the folder", async ({
    page,
    site,
    box,
  }) => {
    await openPaired(page, site, "/", [box]);
    for (const [stamped, kind] of MARK_KINDS) {
      const row = sidebar(page).locator(`[data-sidebar-effort="${BOX}/${stamped.effort}"]`);
      const mark = row.locator("[data-project-mark]");
      await expect(mark).toHaveAttribute("data-project-mark", kind);
      await expect(mark).toHaveAttribute("role", "img");
      await expect(mark).toHaveAccessibleName(stamped.project.name);
      const size = await mark.boundingBox();
      expect([size?.width, size?.height], stamped.effort).toEqual([16, 16]);
      await expect(row.locator("[data-effort-title]")).toHaveText(stamped.title);
      await expect(row).toHaveAttribute(
        "title",
        new RegExp(`^${stamped.project.name} · on The box · `),
      );
    }
    await sidebar(page).locator("[data-sidebar-settled-shelf]").click();
    const legacy = sidebar(page).locator(`[data-sidebar-settled$="/${MARK_LEGACY}"]`);
    await expect(legacy.locator("[data-project-mark]")).toHaveAttribute(
      "data-project-mark",
      "folder",
    );
    await expect(legacy.locator("[data-state-badge]")).toHaveCount(0);
  });

  test("an icon is asked once per Environment and hash across the Sidebar, home's card and the breadcrumb", async ({
    page,
    site,
    box,
  }) => {
    const asked: string[] = [];
    page.on("request", (request) => {
      if (/\/api\/projects\/[^/]+\/icon\/[^/]+$/.test(new URL(request.url()).pathname)) {
        asked.push(request.url());
      }
    });
    await openPaired(page, site, "/", [box]);
    const inSidebar = sidebar(page).locator(
      `[data-sidebar-effort="${BOX}/${ATLAS.effort}"] [data-project-mark]`,
    );
    const onCard = card(page, BOX, ATLAS.effort).locator("[data-home-eyebrow] [data-project-mark]");
    await expect(inSidebar).toHaveAttribute("data-project-mark", "image");
    await expect(onCard).toHaveAttribute("data-project-mark", "image");
    const src = await inSidebar.locator("img").getAttribute("src");
    expect(src).toMatch(/^blob:/);
    await expect(onCard.locator("img")).toHaveAttribute("src", src ?? "");
    // The effort's page: the breadcrumb and the Sidebar draw the same bytes.
    await sidebar(page).locator(`[data-sidebar-effort="${BOX}/${ATLAS.effort}"]`).click();
    const onCrumb = page
      .getByRole("navigation", { name: "Breadcrumbs" })
      .locator("[data-project-mark]");
    await expect(onCrumb).toHaveAttribute("data-project-mark", "image");
    await expect(onCrumb.locator("img")).toHaveAttribute("src", src ?? "");
    await expect(inSidebar.locator("img")).toHaveAttribute("src", src ?? "");
    expect(asked).toHaveLength(1);
  });
});
