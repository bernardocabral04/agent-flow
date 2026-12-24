// Seam 2, ticket 26: the Project mark (ADR 0043, 0045, 0047; DS-7, VW-7; spec
// "The page: the Project mark"), against the box's real daemon serving
// `fixtures/project-mark/world.ts`, in both colour schemes. The fake T3's
// shell holds `synthetic-projects`' five Projects, so the daemon serves each
// mark kind, and Atlas's image by its hash on the Project icon route.
//
// The mark is found by `data-project-mark` (image, lucide, emoji, monogram,
// folder, loading) and its skeleton by `data-project-mark-skeleton`. The
// icon route and the Lucide chunk are held by the test where a case needs a
// load that takes its time. When a mark and its skeleton first show is
// recorded in the page by a MutationObserver (`installMarkClock`), on the
// page's own clock.

import type { Locator, Page, Request, Route } from "@playwright/test";
import { ATLAS_ICON, ATLAS_ROOT, projectRow, withFields } from "./fake-t3.ts";
import { BOX, expect, openPaired, test } from "./fixture.ts";
import {
  ATLAS,
  GREENHOUSE,
  KINDS,
  LEGACY,
  LIGHTHOUSE,
  MILL,
  ODDBALL,
  oddballRow,
  projectMarkWorld,
} from "./fixtures/project-mark/world.ts";

const world = projectMarkWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });

/** The icon route's requests, on any Environment. */
const ICON_ROUTE = "**/api/projects/*/icon/*";
/** The Lucide chunk. */
const LUCIDE_CHUNK = "**/assets/lucideByName-*.js";

const card = (page: Page, effort: string) =>
  page.locator(`main[data-view="home"] [data-home-effort="${BOX}/${effort}"]`);
const eyebrowMark = (page: Page, effort: string): Locator =>
  card(page, effort).locator("[data-home-eyebrow] [data-project-mark]");
const crumbMark = (page: Page): Locator =>
  page.getByRole("navigation", { name: "Breadcrumbs" }).locator("[data-project-mark]");

/** Holds every request matching `url` until `release` is called; counts them. */
async function hold(
  page: Page,
  url: string,
): Promise<{ release(): Promise<void>; count(): number }> {
  const held: Route[] = [];
  let released = false;
  let seen = 0;
  await page.route(url, async (route) => {
    seen++;
    if (released) await route.continue();
    else held.push(route);
  });
  return {
    async release() {
      released = true;
      for (const route of held.splice(0)) await route.continue();
    },
    count: () => seen,
  };
}

/**
 * When a card's mark last began to load, and when its skeleton then first
 * showed, on the page's clock (`state` is the mark's state last seen).
 */
type MarkTimes = { loading?: number; skeleton?: number; state?: string | null };

/** An element, as the in-page code below reads it (the tests' TypeScript has no DOM). */
interface PageElement {
  closest(selector: string): PageElement | null;
  getAttribute(name: string): string | null;
  querySelector(selector: string): PageElement | null;
}

/** The page's globals the in-page code below uses. */
interface PageGlobals {
  __markClock: Record<string, MarkTimes>;
  performance: { now(): number };
  document: { querySelectorAll(selector: string): Iterable<PageElement> };
  MutationObserver: new (
    callback: () => void,
  ) => { observe(target: unknown, options: Record<string, unknown>): void };
}

/**
 * Records, on the page's clock, when a mark inside each home card begins to
 * load and when its skeleton then first shows (`__markClock`, by card); a
 * mark that loads again starts its record again.
 */
async function installMarkClock(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const view = globalThis as unknown as PageGlobals;
    const clock: Record<string, MarkTimes> = {};
    view.__markClock = clock;
    const look = () => {
      const now = view.performance.now();
      for (const mark of view.document.querySelectorAll("[data-project-mark]")) {
        const owner = mark.closest("[data-home-effort]")?.getAttribute("data-home-effort");
        if (owner === null || owner === undefined) continue;
        const entry = clock[owner] ?? {};
        clock[owner] = entry;
        const state = mark.getAttribute("data-project-mark");
        if (state === "loading" && entry.state !== "loading") {
          entry.loading = now;
          delete entry.skeleton;
        }
        entry.state = state;
        if (
          state === "loading" &&
          mark.querySelector('[data-project-mark-skeleton="shown"]') !== null
        ) {
          entry.skeleton ??= now;
        }
      }
    };
    new view.MutationObserver(look).observe(view.document, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["data-project-mark", "data-project-mark-skeleton"],
    });
  });
}

/** When `effort`'s card mark first read loading, and when its skeleton first showed. */
async function markClock(page: Page, effort: string): Promise<MarkTimes> {
  return page.evaluate(
    (key) => (globalThis as unknown as PageGlobals).__markClock[key] ?? {},
    `${BOX}/${effort}`,
  );
}

test("each kind is drawn by data-project-mark, beside the Project's name and hidden from assistive technology", async ({
  page,
  site,
  box,
}) => {
  await openPaired(page, site, "/", [box]);
  for (const [stamped, kind] of KINDS) {
    const mark = eyebrowMark(page, stamped.effort);
    await expect(mark).toHaveAttribute("data-project-mark", kind);
    await expect(mark).toHaveAttribute("aria-hidden", "true");
    await expect(card(page, stamped.effort).locator("[data-home-project]")).toHaveText(
      stamped.project.name,
    );
  }
  // The image: the icon's bytes as a `blob:` URL, contained, its alt empty.
  const image = eyebrowMark(page, ATLAS.effort).locator("img");
  await expect(image).toHaveAttribute("alt", "");
  await expect(image).toHaveAttribute("src", /^blob:/);
  await expect(image).toHaveCSS("object-fit", "contain");
  await expect
    .poll(() => image.evaluate((img) => (img as unknown as { naturalWidth: number }).naturalWidth))
    .toBeGreaterThan(0);
  // The Lucide icon by its name, the emoji and the monogram's letters as text.
  await expect(eyebrowMark(page, LIGHTHOUSE.effort).locator('[data-icon="rocket"]')).toHaveCount(1);
  await expect(eyebrowMark(page, GREENHOUSE.effort)).toHaveText("🌱");
  await expect(eyebrowMark(page, MILL.effort)).toHaveText("MW");
  // Every mark is 16 px square at a 25 % radius.
  for (const [stamped] of KINDS) {
    const size = await eyebrowMark(page, stamped.effort).boundingBox();
    expect(size?.width).toBe(16);
    expect(size?.height).toBe(16);
    await expect(eyebrowMark(page, stamped.effort)).toHaveCSS("border-radius", "25%");
  }

  // A Legacy effort has no Project: the neutral folder, which never loads.
  await page.goto(`${site}/e/${BOX}/${LEGACY}`);
  await expect(crumbMark(page)).toHaveAttribute("data-project-mark", "folder");
  await expect(crumbMark(page).locator('[data-icon="folder"]')).toHaveCount(1);
});

test("a held icon route shows nothing for 200 ms, then the skeleton, then the image", async ({
  page,
  site,
  box,
}) => {
  await installMarkClock(page);
  const route = await hold(page, ICON_ROUTE);
  await openPaired(page, site, "/", [box]);
  const mark = eyebrowMark(page, ATLAS.effort);
  await expect(mark).toHaveAttribute("data-project-mark", "loading");
  const skeleton = mark.locator('[data-project-mark-skeleton="shown"]');
  await expect(skeleton).toBeVisible();
  await expect(skeleton).toHaveCSS("animation-name", "dot-pulse");
  const { loading, skeleton: shownAt } = await markClock(page, ATLAS.effort);
  expect(loading).toBeDefined();
  expect(shownAt).toBeDefined();
  // Nothing before --skeleton-delay (a MutationObserver records a moment after the fact).
  expect((shownAt ?? 0) - (loading ?? 0)).toBeGreaterThanOrEqual(180);
  // Its space held while it loads: the 16 px square.
  expect((await mark.boundingBox())?.width).toBe(16);

  await route.release();
  await expect(mark).toHaveAttribute("data-project-mark", "image");
  await expect(mark.locator("img")).toHaveAttribute("src", /^blob:/);
  await expect(mark.locator('[data-project-mark-skeleton="shown"]')).toHaveCount(0);
  expect(route.count()).toBe(1);
});

/** An element whose running animations the frame sampler below reads. */
interface AnimatedElement extends PageElement {
  getAnimations(): { readonly currentTime: number | null }[];
}

/** The page's globals the frame sampler below uses. */
interface SamplerGlobals {
  __skeletonSamples: [string | null, number][];
  document: { querySelector(selector: string): AnimatedElement | null };
  getComputedStyle(element: PageElement): { opacity: string };
  requestAnimationFrame(callback: () => void): void;
}

test("at the handover the skeleton fades out from where its pulse stands, never back to full", async ({
  page,
  site,
  box,
}) => {
  // Each frame: Atlas's card skeleton's state and computed opacity, except in
  // the frame an animation starts in when Chromium puts that frame before the
  // start: it rounds the page's timeline down to 0.1 ms, and not the start. The
  // fade's computed opacity is then 0, its value once over, while the screen
  // shows the fade's first value, which no script can read.
  await page.addInitScript((effort) => {
    const view = globalThis as unknown as SamplerGlobals;
    view.__skeletonSamples = [];
    const tick = () => {
      const skeleton = view.document.querySelector(
        `[data-home-effort$="/${effort}"] [data-project-mark-skeleton]`,
      );
      const starting = skeleton
        ?.getAnimations()
        .some(({ currentTime }) => currentTime !== null && currentTime < 0 && currentTime > -0.1);
      if (skeleton !== null && starting !== true) {
        view.__skeletonSamples.push([
          skeleton.getAttribute("data-project-mark-skeleton"),
          Number(view.getComputedStyle(skeleton).opacity),
        ]);
      }
      view.requestAnimationFrame(tick);
    };
    view.requestAnimationFrame(tick);
  }, ATLAS.effort);
  const route = await hold(page, ICON_ROUTE);
  await openPaired(page, site, "/", [box]);
  const mark = eyebrowMark(page, ATLAS.effort);
  await expect(mark.locator('[data-project-mark-skeleton="shown"]')).toBeVisible();
  // Release near the pulse's trough (35 % at half of --loop-pulse, 1.6 s, on the page's clock).
  await page.waitForFunction(
    () => {
      const t = (globalThis as unknown as { performance: { now(): number } }).performance.now();
      return t % 1600 > 700 && t % 1600 < 760;
    },
    undefined,
    { polling: "raf" },
  );
  await route.release();
  await expect(mark).toHaveAttribute("data-project-mark", "image");
  await expect(mark.locator("[data-project-mark-skeleton]")).toHaveCount(0);
  const samples = await page.evaluate(
    () => (globalThis as unknown as SamplerGlobals).__skeletonSamples,
  );
  const shown = samples.filter(([state]) => state === "shown");
  const out = samples.filter(([state]) => state === "out").map(([, opacity]) => opacity);
  const last = shown.at(-1)?.[1] ?? 0;
  expect(last).toBeLessThan(0.8);
  expect(out.length).toBeGreaterThan(0);
  expect(out[0] ?? 1).toBeLessThanOrEqual(last + 0.05);
  for (let i = 1; i < out.length; i++) expect(out[i] ?? 0).toBeLessThanOrEqual(out[i - 1] ?? 0);
});

test("under reduced motion the skeleton is still, after the same 200 ms", async ({
  page,
  site,
  box,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await installMarkClock(page);
  const route = await hold(page, ICON_ROUTE);
  await openPaired(page, site, "/", [box]);
  const mark = eyebrowMark(page, ATLAS.effort);
  const skeleton = mark.locator('[data-project-mark-skeleton="shown"]');
  await expect(skeleton).toBeVisible();
  await expect(skeleton).toHaveCSS("animation-name", "none");
  await expect(skeleton).toHaveCSS("opacity", "1");
  const { loading, skeleton: shownAt } = await markClock(page, ATLAS.effort);
  expect((shownAt ?? 0) - (loading ?? 0)).toBeGreaterThanOrEqual(180);
  await route.release();
  await expect(mark).toHaveAttribute("data-project-mark", "image");
});

test("a mark that loads again waits its 200 ms again, under reduced motion too", async ({
  page,
  site,
  box,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await installMarkClock(page);
  // The first load shows its skeleton before its image.
  const first = await hold(page, ICON_ROUTE);
  await openPaired(page, site, "/", [box]);
  const mark = eyebrowMark(page, ATLAS.effort);
  await expect(mark.locator('[data-project-mark-skeleton="shown"]')).toBeVisible();
  await first.release();
  await expect(mark).toHaveAttribute("data-project-mark", "image");
  await page.unroute(ICON_ROUTE);
  // T3 finds a new icon in Atlas's root: a new hash, whose read the test holds.
  const route = await hold(page, ICON_ROUTE);
  box.t3.setAsset(ATLAS_ROOT, {
    name: "favicon.png",
    bytes: Buffer.concat([ATLAS_ICON.bytes, Buffer.from([0])]),
  });
  box.t3.setProject(withFields(projectRow(ATLAS.project.id, ATLAS_ROOT), { title: "Atlas" }));
  await expect(mark).toHaveAttribute("data-project-mark", "loading");
  await expect(mark.locator('[data-project-mark-skeleton="shown"]')).toBeVisible();
  const { loading, skeleton } = await markClock(page, ATLAS.effort);
  expect((skeleton ?? 0) - (loading ?? 0)).toBeGreaterThanOrEqual(180);
  await route.release();
  await expect(mark).not.toHaveAttribute("data-project-mark", "loading");
  // Under reduced motion no fade ends: the skeleton goes at once.
  await expect(mark.locator("[data-project-mark-skeleton]")).toHaveCount(0);
});

test("the Lucide chunk is its own lazy chunk: index.html neither names nor preloads it", async ({
  page,
  site,
  box,
}) => {
  const html = await (await page.request.get(`${site}/`)).text();
  expect(html).not.toContain("lucideByName");
  const asked: string[] = [];
  page.on("request", (request) => {
    if (/\/assets\/lucideByName-[^/]+\.js$/.test(new URL(request.url()).pathname)) {
      asked.push(request.url());
    }
  });
  // A page with no Lucide mark never asks for it.
  await page.goto(`${site}/settings`);
  await expect(page.locator('main[data-view="settings"]')).toBeVisible();
  expect(asked).toEqual([]);
  // The first Lucide mark loads it, once, from the page's own origin.
  await openPaired(page, site, "/", [box]);
  await expect(eyebrowMark(page, LIGHTHOUSE.effort).locator('[data-icon="rocket"]')).toHaveCount(1);
  expect(asked).toHaveLength(1);
  expect(new URL(asked[0] ?? "").origin).toBe(site);
});

test("a failed icon route draws the monogram for the session, asked once", async ({
  page,
  site,
  box,
}) => {
  const asked: Request[] = [];
  await page.route(ICON_ROUTE, async (route) => {
    asked.push(route.request());
    await route.fulfill({
      status: 404,
      contentType: "application/json",
      body: JSON.stringify({ error: "no such icon", code: "not-found" }),
    });
  });
  await openPaired(page, site, "/", [box]);
  await expect(eyebrowMark(page, ATLAS.effort)).toHaveAttribute("data-project-mark", "monogram");
  await expect(eyebrowMark(page, ATLAS.effort)).not.toHaveText("");
  // Its effort's page, reached in the page: the breadcrumb's mark is the monogram too, not asked again.
  await card(page, ATLAS.effort).locator("[data-home-open]").click();
  await expect(crumbMark(page)).toHaveAttribute("data-project-mark", "monogram");
  expect(asked).toHaveLength(1);
});

test("an unknown Lucide name is loading until the chunk loads, then draws folder-code", async ({
  page,
  site,
  box,
}) => {
  const chunk = await hold(page, LUCIDE_CHUNK);
  await openPaired(page, site, "/", [box]);
  // The daemon's whole snapshot replaces every Project (RCH-10), so Oddball is
  // pushed only once a Project from that snapshot shows: Lighthouse's Lucide
  // mark, waiting on the held chunk.
  await expect(eyebrowMark(page, LIGHTHOUSE.effort)).toHaveAttribute(
    "data-project-mark",
    "loading",
  );
  box.t3.setProject(oddballRow());
  const mark = eyebrowMark(page, ODDBALL.effort);
  await expect(card(page, ODDBALL.effort).locator("[data-home-project]")).toHaveText("Oddball");
  await expect(mark).toHaveAttribute("data-project-mark", "loading");
  await chunk.release();
  await expect(mark).toHaveAttribute("data-project-mark", "lucide");
  await expect(mark.locator('[data-icon="folder-code"]')).toHaveCount(1);
  await expect(eyebrowMark(page, LIGHTHOUSE.effort).locator('[data-icon="rocket"]')).toHaveCount(1);
});

test("a Lucide chunk that fails to load draws folder-code, never an endless skeleton", async ({
  page,
  site,
  box,
}) => {
  await page.route(LUCIDE_CHUNK, (route) => route.abort());
  await openPaired(page, site, "/", [box]);
  const mark = eyebrowMark(page, LIGHTHOUSE.effort);
  await expect(mark).toHaveAttribute("data-project-mark", "lucide");
  await expect(mark.locator('[data-icon="folder-code"]')).toHaveCount(1);
});

test("after a reload with its Environment offline, an image mark draws the monogram", async ({
  page,
  site,
  box,
}) => {
  await openPaired(page, site, "/", [box]);
  await expect(eyebrowMark(page, ATLAS.effort)).toHaveAttribute("data-project-mark", "image");
  await box.stop();
  await page.reload();
  await expect(card(page, ATLAS.effort)).toHaveAttribute("data-offline-effort", "");
  await expect(eyebrowMark(page, ATLAS.effort)).toHaveAttribute("data-project-mark", "monogram");
  // The kinds that need no bytes draw as before.
  await expect(eyebrowMark(page, MILL.effort)).toHaveText("MW");
});
