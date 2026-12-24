// Seam 2, ticket 77: images in a Document (spec "Documents and images"; ADR
// 0012, 0034; VW-5), against the box's real daemon serving the world of
// `fixtures/document/world.ts`, in both colour schemes. Ported from
// matt-board's `test/seam2/37-images.spec.ts`; each test names its origin.
// Its Card cases moved with ownership decision C1: tickets 74 and 75 prove
// images on Cards through this ticket's MdView and ImageViewer.
//
// A Document's images load through media tickets from the image route: a
// paragraph of only images is a grid, an image in running text sits in it,
// and one the route refuses reads "Image unavailable". A click opens one full
// size in a modal viewer that steps with the arrow keys and closes by
// keyboard, focus going back to the image. The phone keeps every image
// inside the screen and the viewer's controls touch-sized.
//
// Elements are found by `data-*`: the images (`data-md-image`,
// `data-md-image-open`, `data-md-image-unavailable`, `data-md-gallery`) and
// the viewer (`data-image-viewer*`).
//
// Ticket 26 (ADR 0045; VW-7, BST-1; user stories 25, 26): a Project's icon
// image is fetched once per Environment and hash for the session, shared by
// every mark that shows it (here a home card's eyebrow and the breadcrumb),
// and never written to the browser's storage. Against
// `fixtures/project-mark/world.ts`.

import type { Locator, Page, Route } from "@playwright/test";
import {
  BOX,
  expect,
  openPaired,
  readStore,
  test as seam2,
  type TestEnvironment,
} from "./fixture.ts";
import { DOCS, documentPath, LARGE, openDocument, test } from "./fixtures/document/world.ts";
import { ATLAS, projectMarkWorld } from "./fixtures/project-mark/world.ts";

const prose = (page: Page) => page.locator('main[data-view="document"] [data-md]');
const viewer = (page: Page) => page.locator("dialog[data-image-viewer]");

/** For each image of the prose, whether it has loaded real pixels. */
async function loaded(page: Page): Promise<boolean[]> {
  return prose(page)
    .locator("img[data-md-image]")
    .evaluateAll((images) =>
      images.map((image) => {
        const img = image as unknown as { complete: boolean; naturalWidth: number };
        return img.complete && img.naturalWidth > 0;
      }),
    );
}

/** The size an <img> draws its picture at: its box, less what `object-fit: contain` leaves empty. */
async function drawnSize(image: Locator): Promise<{ width: number; height: number }> {
  return image.evaluate((el) => {
    const img = el as unknown as {
      naturalWidth: number;
      naturalHeight: number;
      getBoundingClientRect(): { width: number; height: number };
    };
    const box = img.getBoundingClientRect();
    const scale = Math.min(box.width / img.naturalWidth, box.height / img.naturalHeight);
    return { width: img.naturalWidth * scale, height: img.naturalHeight * scale };
  });
}

async function openDesign(page: Page, site: string, box: TestEnvironment): Promise<void> {
  await openDocument(page, site, box, documentPath("DESIGN.md"));
}

test("a Document shows its images, and an image the route refuses reads Image unavailable", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/37-images.spec.ts ("a Document shows its images, and an image the route refuses …")
  await openDesign(page, site, box);
  // A paragraph of only images is a grid of them.
  const gallery = prose(page).locator("[data-md-gallery]");
  await expect(gallery.locator("[data-md-image-open]")).toHaveCount(2);
  await expect(gallery.locator("[data-md-image-open]").first()).toHaveAttribute(
    "aria-label",
    "Open image: Direction A",
  );
  // An image in running text sits in its text, outside the grid.
  const inText = prose(page).locator('[data-md-image-open][aria-label="Open image: The mark"]');
  await expect(inText).toHaveCount(1);
  await expect(gallery.locator('[aria-label="Open image: The mark"]')).toHaveCount(0);
  await expect.poll(() => loaded(page)).toEqual([true, true, true]);
  // Each picture came from the image route on a media ticket.
  for (const src of await prose(page)
    .locator("img[data-md-image]")
    .evaluateAll((images) => images.map((image) => (image as unknown as { src: string }).src))) {
    expect(src).toMatch(new RegExp(`/api/efforts/${DOCS}/images/[A-Za-z0-9_-]+\\?ticket=`));
  }
  const gone = prose(page).locator("[data-md-image-unavailable]");
  await expect(gone).toHaveCount(1);
  await expect(gone).toHaveAttribute("role", "img");
  await expect(gone).toHaveAttribute("aria-label", "Image unavailable: old mark");
  await expect(gone).toHaveText("Image unavailable: old mark");
});

test("a click opens the viewer full size: it steps with the arrows and closes by keyboard", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/37-images.spec.ts ("a Card shows its images, … and a click opens the viewer")
  await openDesign(page, site, box);
  await expect.poll(() => loaded(page)).toEqual([true, true, true]);
  const first = prose(page).locator("[data-md-image-open]").first();
  await first.click();

  // Modal, counted, the refused image stepped over: three images, not four.
  await expect(viewer(page)).toBeVisible();
  await expect(viewer(page)).toHaveAttribute("aria-label", "Image: Direction A");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 1 of 3");
  await expect(viewer(page).locator("[data-image-viewer-close]")).toBeFocused();
  const full = viewer(page).locator("[data-image-viewer-image]");
  await expect
    .poll(() => full.evaluate((el) => (el as unknown as { naturalWidth: number }).naturalWidth))
    .toBe(LARGE.width);
  // Full size: the picture itself is drawn far larger than its slot in the
  // Document, as large as the screen lets a 1200 × 900 image be.
  const slot = await drawnSize(first.locator("img"));
  const shown = await drawnSize(full);
  const viewport = page.viewportSize() ?? { width: 0, height: 0 };
  expect(shown.width).toBeGreaterThan(slot.width * 2);
  expect(
    shown.width >= viewport.width * 0.8 || shown.height >= viewport.height * 0.7,
    `drawn ${shown.width}×${shown.height} in ${viewport.width}×${viewport.height}`,
  ).toBe(true);
  expect(shown.width / shown.height).toBeCloseTo(LARGE.width / LARGE.height, 1);

  await page.keyboard.press("ArrowRight");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 2 of 3");
  await expect(viewer(page).locator("[data-image-viewer-caption]")).toHaveText("Direction B");
  await expect(viewer(page).locator("[data-image-viewer-original]")).toHaveAttribute(
    "href",
    new RegExp(`/api/efforts/${DOCS}/images/[A-Za-z0-9_-]+\\?ticket=`),
  );
  await page.keyboard.press("ArrowRight");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 3 of 3");
  await expect(viewer(page).locator("[data-image-viewer-next]")).toBeDisabled();
  // Focus leaves the buttons (a click on the bar's label): the keys still belong to the viewer.
  await viewer(page).locator("[data-image-viewer-count]").click();
  await page.keyboard.press("ArrowLeft");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 2 of 3");
  await page.keyboard.press("Escape");
  await expect(viewer(page)).toHaveCount(0);
  await expect(first).toBeFocused();

  // Enter opens it from the keyboard; Close closes it.
  await page.keyboard.press("Enter");
  await expect(viewer(page)).toBeVisible();
  await viewer(page).locator("[data-image-viewer-close]").click();
  await expect(viewer(page)).toHaveCount(0);

  // A click outside the bar closes it too.
  await first.click();
  await viewer(page)
    .locator("[data-image-viewer-panel]")
    .click({ position: { x: 5, y: 5 } });
  await expect(viewer(page)).toHaveCount(0);
});

test("an image whose ticket is refused reads Image unavailable and is left out of the viewer's steps", async ({
  page,
  site,
  box,
  world,
}) => {
  // New for ticket 77: an image now loads through a media ticket (ADR 0034),
  // a second way it can fail besides the image route's refusal.
  const refused = world.imageId("b.png");
  await page.route(
    (url) => url.pathname === `/api/efforts/${DOCS}/media-ticket`,
    async (route: Route) => {
      const request = route.request();
      if (request.method() !== "POST" || !(request.postData() ?? "").includes(refused)) {
        return route.fallback();
      }
      const response = await route.fetch();
      return route.fulfill({
        response,
        status: 404,
        json: { error: "no such image", code: "not-found" },
      });
    },
  );
  await openDesign(page, site, box);
  const gone = prose(page).locator("[data-md-image-unavailable]");
  await expect(gone).toHaveCount(2);
  await expect(gone.first()).toHaveAttribute("aria-label", "Image unavailable: Direction B");
  await expect.poll(() => loaded(page)).toEqual([true, true]);
  await prose(page).locator("[data-md-image-open]").first().click();
  // Two images left to step through: Direction A, then the mark.
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 1 of 2");
  await page.keyboard.press("ArrowRight");
  await expect(viewer(page)).toHaveAttribute("aria-label", "Image: The mark");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 2 of 2");
});

test("an image the route refuses inside the viewer reads Image unavailable there, never a broken icon", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/37-images.spec.ts ("… an image the route refuses reads Image unavailable"), in the viewer
  await openDesign(page, site, box);
  await expect.poll(() => loaded(page)).toEqual([true, true, true]);
  await prose(page).locator("[data-md-image-open]").first().click();
  await expect(viewer(page).locator("[data-image-viewer-image]")).toBeVisible();
  // From now on the image route refuses every request: the viewer's next picture is refused.
  await page.route(
    (url) => url.pathname.startsWith(`/api/efforts/${DOCS}/images/`),
    async (route: Route) => {
      const response = await route.fetch();
      return route.fulfill({
        response,
        status: 404,
        json: { error: "no such image", code: "not-found" },
      });
    },
  );
  await page.keyboard.press("ArrowRight");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 2 of 3");
  const missing = viewer(page).locator("[data-image-viewer-unavailable]");
  await expect(missing).toBeVisible();
  await expect(missing).toHaveAttribute("role", "img");
  await expect(missing).toHaveAttribute("aria-label", "Image unavailable: Direction B");
  await expect(missing).toHaveText("Image unavailable: Direction B");
  await expect(viewer(page).locator("[data-image-viewer-image]")).toHaveCount(0);
  // The keys still step and close.
  await page.keyboard.press("ArrowLeft");
  await expect(viewer(page).locator("[data-image-viewer-count]")).toHaveText("Image 1 of 3");
  // The picture stepped back to is refused too. The test waits for it: ending
  // sooner stops the box while the route above still fetches from it.
  await expect(missing).toHaveText("Image unavailable: Direction A");
  await page.keyboard.press("Escape");
  await expect(viewer(page)).toHaveCount(0);
});

test("Open original opens the image on its own, on a ticket of its own", async ({
  page,
  site,
  box,
  context,
}) => {
  // New for ticket 77: a media ticket opens one request (ADR 0034), so the
  // viewer's picture and its link each hold their own.
  await openDesign(page, site, box);
  await prose(page).locator("[data-md-image-open]").first().click();
  const original = viewer(page).locator("[data-image-viewer-original]");
  await expect(original).toHaveAttribute("href", /\?ticket=/);
  await expect(original).toHaveAttribute("rel", /\bnoreferrer\b/);
  const spent = await original.getAttribute("href");
  const [tab] = await Promise.all([context.waitForEvent("page"), original.click()]);
  await tab.waitForLoadState();
  expect(tab.url()).toBe(spent);
  expect(await tab.evaluate("document.contentType")).toBe("image/png");
  await tab.close();
  // The spent ticket is replaced: the link opens again.
  await expect.poll(async () => original.getAttribute("href")).not.toBe(spent);
  await expect(original).toHaveAttribute("href", /\?ticket=/);
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("at 390 px every image stays inside the screen, and the viewer's controls are touch-sized", async ({
    page,
    site,
    box,
  }) => {
    // from test/seam2/37-images.spec.ts ("at 390 px every image stays inside the screen")
    await openDesign(page, site, box);
    await expect.poll(() => loaded(page)).toEqual([true, true, true]);
    await prose(page).locator("[data-md-image-open]").first().click();
    for (const name of ["previous", "next", "original", "close"]) {
      const box = await viewer(page).locator(`[data-image-viewer-${name}]`).boundingBox();
      expect(box?.height ?? 0, name).toBeGreaterThanOrEqual(44);
    }
    await page.keyboard.press("Escape");
    const widest = await prose(page)
      .locator("img[data-md-image]")
      .evaluateAll((images) =>
        Math.max(
          ...images.map(
            (image) =>
              (
                image as unknown as { getBoundingClientRect(): { right: number } }
              ).getBoundingClientRect().right,
          ),
        ),
      );
    expect(widest).toBeLessThanOrEqual(390);
    expect(await page.evaluate("document.documentElement.scrollWidth")).toBeLessThanOrEqual(390);
  });
});

seam2.describe("a Project's icon image", () => {
  const marks = projectMarkWorld();
  seam2.afterAll(() => marks.dispose());
  seam2.use({ boxOptions: { state: marks.box } });

  seam2(
    "is asked once per Environment and hash across a home card and the breadcrumb, and never stored",
    async ({ page, site, box }) => {
      const asked: string[] = [];
      page.on("request", (request) => {
        if (/\/api\/projects\/[^/]+\/icon\/[^/]+$/.test(new URL(request.url()).pathname)) {
          asked.push(request.url());
        }
      });
      await openPaired(page, site, "/", [box]);
      const card = page.locator(
        `main[data-view="home"] [data-home-effort="${BOX}/${ATLAS.effort}"]`,
      );
      const onCard = card.locator("[data-home-eyebrow] [data-project-mark]");
      await expect(onCard).toHaveAttribute("data-project-mark", "image");
      const src = await onCard.locator("img").getAttribute("src");
      expect(src).toMatch(/^blob:/);

      // The effort's page: the breadcrumb's mark draws the same bytes at once.
      await card.locator("[data-home-open]").click();
      const crumbs = page.getByRole("navigation", { name: "Breadcrumbs" });
      const onCrumb = crumbs.locator("[data-project-mark]");
      await expect(onCrumb).toHaveAttribute("data-project-mark", "image");
      await expect(onCrumb.locator("img")).toHaveAttribute("src", src ?? "");
      // And home again.
      await crumbs.getByRole("link", { name: "Home" }).click();
      await expect(onCard).toHaveAttribute("data-project-mark", "image");
      expect(asked).toHaveLength(1);

      // Nothing of it in the browser's storage: no store holds a `blob:` URL or bytes.
      for (const store of ["environments", "keys", "snapshots", "prepared", "folds", "settings"]) {
        const text = JSON.stringify(await readStore(page, store));
        expect(text).not.toContain("blob:");
      }
      // The theme is localStorage's one key (BST-1); sessionStorage holds nothing.
      const [local, session] = (await page.evaluate(
        "[Object.keys(localStorage), Object.keys(sessionStorage)]",
      )) as [string[], string[]];
      expect(local.filter((key) => key !== "agent-flow:theme")).toEqual([]);
      expect(session).toEqual([]);
    },
  );
});
