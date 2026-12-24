// Seam 2, ticket 72: the effort page's chrome (spec "The effort page"; ADR
// 0007, 0020, 0028; stories 54, 56, 57, 64; BAN-3 to BAN-6, BAN-9 to
// BAN-11): the Banners and their stacking order, the missing-capability
// Banner, the Banner actions (Abandon, Settle, Un-settle), the Status band
// and main's live line, on the Mac and the phone, in both colour schemes.
//
// Why page.route: Drill late needs the watchdog's alarm (ticket 62), and the
// missing-capability Banner needs the Harness verification's result (ticket
// 65); until they land the daemon never serves them, so the order cases
// append them, typed, to the body the box's daemon served (as shell.spec.ts
// does for routes not filled yet). Harness unverified is the daemon's own:
// the fake T3's descriptor names T3's version and no verification has passed
// here, so the daemon serves it on every live effort (ticket 73 gave the fake
// its descriptor). Main down, merged, the settled line and their actions come
// from the real daemon.
//
// Ported from matt-board's `test/seam2/22-effort-chrome.spec.ts`. Not ported:
// Copy resume (main is a T3 thread, ADR 0030; "Open in T3" takes its place),
// the phone's flat list and the graph's cases (ticket 73's).
//
// Ticket 26 (ADR 0044, 0045; user stories 55 to 57): the breadcrumb reads
// `Home › [mark] Project · title › Room NN`, the effort's one crumb carrying
// its Project mark (aria-hidden, beside the name); on every page of an
// effort the tab title reads the same words from the effort's crumb on
// (`Project · title › Room NN · …`, a Document's name). The phone header's
// crumb is `phone.spec.ts`'s.
//
// Every element is found by its `data-*` attribute (BAN-9): a Banner by
// `data-banner="<kind>"`, its action by `data-banner-action="<route>"`, its
// refusal by `data-banner-error`, the settled line by `data-effort-settled`.

import type { Locator, Page, Response, Route } from "@playwright/test";
import type { AttentionItem } from "../../web/src/generated/AttentionItem.ts";
import type { Banner } from "../../web/src/generated/Banner.ts";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { BANNER_TITLES, NO_ETA_YET } from "../../web/src/generated/words.ts";
import { BOX, expect, openPaired, readStore, type TestEnvironment, test } from "./fixture.ts";
import { CROSS, PATHS as CROSS_PATHS, crossWorld, openCross } from "./fixtures/cross-view/world.ts";
import { CHROME, effortWorld, MERGED, mainIdle, PR_URL, STORED } from "./fixtures/effort/world.ts";
import { BAKERY, FOLDERS, GREENHOUSE, NAMES, namedWorld } from "./fixtures/shell/named.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

// A time as the page prints it (`timeText`): `14:02` on the page's today,
// `13 Dec 14:02` on another day. The world is stamped from now, so a moment
// shown here is yesterday's just after local midnight.
const CLOCK = String.raw`(?:\d{1,2} [A-Z][a-z]{2,3} )?\d{2}:\d{2}`;

const world = effortWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });
// The page outlives the box: the box is torn down first, while the page may
// still read its effort (on its stream's `ready`, or a change). A route's
// fetch in flight then fails on a box gone; that is the teardown's, not the
// test's, so the routes go, their errors ignored, before it.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

const effortPage = (page: Page) => page.locator('main[data-view="effort"]');
const banner = (page: Page, kind: string) => effortPage(page).locator(`[data-banner="${kind}"]`);

/**
 * Waits for the box's live `effort` body for `effort`, answered 200. The
 * body is read as it lands: a read the page left behind (it reads its effort
 * again on its stream's `ready` and on each change) loses its body when the
 * page navigates, and the next one is taken.
 */
async function served(page: Page, box: TestEnvironment, effort: string): Promise<EffortModel> {
  let model: EffortModel | undefined;
  await page.waitForResponse(async (r: Response) => {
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
  if (model === undefined) throw new Error(`${effort}: no body served`);
  return model;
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

/**
 * Opens `effort`'s page and answers the first body that carries the daemon's
 * own Harness unverified Banner: the daemon serves it once its reach has read
 * T3's descriptor, so a body served before that is read again.
 */
async function openUnverified(
  page: Page,
  site: string,
  box: TestEnvironment,
  effort: string,
): Promise<EffortModel> {
  let model = await openEffort(page, site, box, effort);
  for (let tries = 0; !model.banners.some((b) => b.kind === "harness-unverified"); tries++) {
    if (tries >= 50) throw new Error(`${effort}: the daemon never served Harness unverified`);
    await new Promise((resolve) => setTimeout(resolve, 200));
    const again = served(page, box, effort);
    await page.reload();
    model = await again;
  }
  return model;
}

/** The daemon's own Harness unverified Banner of `model`. */
function ownUnverified(model: EffortModel): Extract<Banner, { kind: "harness-unverified" }> {
  const own = model.banners.find((b) => b.kind === "harness-unverified");
  if (own?.kind !== "harness-unverified") throw new Error("no Harness unverified Banner");
  return own;
}

/** The `data-banner` of every Banner, in the page's order. */
function kinds(page: Page): Promise<(string | null)[]> {
  return effortPage(page)
    .locator("[data-banner]")
    .evaluateAll((els) =>
      els.map((el) =>
        (el as unknown as { getAttribute(a: string): string | null }).getAttribute("data-banner"),
      ),
    );
}

/**
 * Rewrites the live `effort` body of `effort`: `banners` maps the Banners
 * the daemon served. Every later fetch (the event stream's) is rewritten too.
 */
async function rewriteBanners(
  page: Page,
  box: TestEnvironment,
  effort: string,
  banners: (served: Banner[]) => Banner[],
): Promise<void> {
  await page.route(`${box.address}/api/efforts/${effort}`, async (route: Route) => {
    const response = await route.fetch();
    if (!response.ok()) return route.fulfill({ response });
    const model = (await response.json()) as EffortModel;
    return route.fulfill({ response, json: { ...model, banners: banners(model.banners) } });
  });
}

/**
 * Shows the box's `CHROME` main idle on the fake T3, once the page reads it
 * down because T3 answered without it (a thread pushed before T3's shell
 * snapshot would be lost under it); waits for the page to read it live.
 */
async function showMainIdle(page: Page, box: TestEnvironment): Promise<void> {
  await expect(banner(page, "main-down").locator("[data-banner-text]")).toContainText("missing");
  box.t3.setThread(mainIdle(CHROME));
  await expect(effortPage(page).locator("[data-live-line]")).toBeVisible();
}

/** The contrast ratio (WCAG 2.2) of `text`'s colour on `surface`'s background, both opaque. */
async function contrast(text: Locator, surface: Locator): Promise<number> {
  const fg = await text.evaluate((el) => {
    const s = (
      globalThis as unknown as { getComputedStyle(n: unknown): { color: string } }
    ).getComputedStyle(el);
    return s.color;
  });
  const bg = await surface.evaluate((el) => {
    const s = (
      globalThis as unknown as { getComputedStyle(n: unknown): { backgroundColor: string } }
    ).getComputedStyle(el);
    return s.backgroundColor;
  });
  const luminance = (css: string): number => {
    const numbers = (css.match(/-?[\d.]+/g) ?? []).map(Number);
    // `color(srgb r g b)` is 0..1; `rgb(r, g, b)` is 0..255.
    const scale = css.startsWith("color(") ? 1 : 255;
    const [r = 0, g = 0, b = 0] = numbers.slice(0, 3).map((n) => n / scale);
    const lin = (v: number): number => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  };
  for (const css of [fg, bg]) expect(css, "an sRGB colour").toMatch(/^(rgb\(|color\(srgb )/);
  expect(bg, "an opaque background").not.toMatch(/rgba\(.*, 0\)|transparent/);
  const [a, b] = [luminance(fg), luminance(bg)];
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/** Two capabilities a Harness verification found missing. */
const MISSING_CLAUDE: Banner = {
  kind: "missing-capabilities",
  harness: "claude-t3",
  capabilities: [
    {
      id: "CAP-7",
      capability: "steering a running Sub-session",
      lost: "a message to a room waits for its next turn",
    },
    {
      id: "CAP-9",
      capability: "Sub-sessions on OpenAI",
      lost: "every lane runs on Claude",
    },
  ],
};
const MISSING_CODEX: Banner = {
  kind: "missing-capabilities",
  harness: "codex-t3",
  capabilities: [
    { id: "CAP-3", capability: "resuming a lane by its id", lost: "a lane starts over" },
  ],
};

test.describe("the Banners (Mac)", () => {
  // from matt-board test/seam2/22-effort-chrome.spec.ts ("the harness-unverified banner shows for a newer CLI; the banners stack in the fixed order")
  test("stack as the model serves them: Main down, Harness unverified, then the missing-capability Banners", async ({
    page,
    site,
    box,
  }) => {
    await rewriteBanners(page, box, CHROME, (b) => [...b, MISSING_CLAUDE, MISSING_CODEX]);
    const model = await openUnverified(page, site, box, CHROME);
    // The daemon's own: main's thread is not in T3, so Main down; T3's version is known
    // and no verification passed here, so Harness unverified.
    expect(model.banners.map((b) => b.kind)).toEqual([
      "main-down",
      "harness-unverified",
      "missing-capabilities",
      "missing-capabilities",
    ]);
    await expect(effortPage(page).locator("[data-banner]")).toHaveCount(4);
    expect(await kinds(page)).toEqual(model.banners.map((b) => b.kind));
    // Each is named by its title, which opens its text followed by " · " (BAN-3, BAN-11).
    for (const kind of ["main-down", "harness-unverified"] as const) {
      const el = banner(page, kind);
      await expect(el).toHaveAttribute("aria-label", BANNER_TITLES[kind]);
      await expect(el.locator("[data-banner-title]")).toHaveText(BANNER_TITLES[kind]);
      await expect(el.locator("[data-banner-text]")).toContainText(`${BANNER_TITLES[kind]} · `);
      await expect(el.locator("[data-banner-text]")).not.toHaveText(/\s[-–—]\s/);
      await expect(el.locator("[data-banner-title] [data-icon]")).toHaveAttribute(
        "aria-hidden",
        "true",
      );
    }
    const own = ownUnverified(model);
    expect(own.running).toMatch(/T3 0\.1\.15$/);
    expect(own.verified).toBeNull();
    await expect(banner(page, "harness-unverified")).toContainText(own.running);
  });

  // new: Drill late (ADR 0020) and merged, in the order of ADR 0028
  test("Drill late names its rule, its reason, Open in T3 and a push not sent; merged stacks after the missing capabilities", async ({
    page,
    site,
    box,
  }) => {
    const since = world.now - 12 * 60_000;
    const late: Banner = {
      kind: "drill-late",
      rule: "ring",
      since,
      reason: "no turn 5 minutes after a ring",
      t3: "http://127.0.0.1:1/threads/t-main",
      pushNotSent: "no pushover.conf",
    };
    await rewriteBanners(page, box, CHROME, (b) => [
      late,
      ...b.filter((x) => x.kind === "harness-unverified"),
      MISSING_CLAUDE,
    ]);
    await openUnverified(page, site, box, CHROME);
    expect(await kinds(page)).toEqual(["drill-late", "harness-unverified", "missing-capabilities"]);
    const el = banner(page, "drill-late");
    await expect(el.locator("[data-banner-text]")).toContainText(
      "Drill late · no turn after a ring, since",
    );
    await expect(el.locator("[data-banner-text]")).toContainText("no turn 5 minutes after a ring");
    await expect(el.locator("[data-banner-t3]")).toHaveAttribute("href", late.t3 ?? "");
    await expect(el.locator("[data-banner-t3]")).toHaveAttribute("target", "_blank");
    await expect(el.locator("[data-banner-push]")).toHaveText("push not sent: no pushover.conf");

    // A Finished effort: Harness unverified, the missing capabilities, then merged.
    await page.unrouteAll();
    await rewriteBanners(page, box, MERGED, (b) => [
      ...b.filter((x) => x.kind !== "merged"),
      MISSING_CLAUDE,
      ...b.filter((x) => x.kind === "merged"),
    ]);
    const merged = await openUnverified(page, site, box, MERGED);
    expect(merged.banners.map((b) => b.kind)).toEqual([
      "harness-unverified",
      "missing-capabilities",
      "merged",
    ]);
    await expect(effortPage(page)).toHaveAttribute("data-effort", MERGED);
    await expect(effortPage(page).locator("[data-banner]")).toHaveCount(3);
    expect(await kinds(page)).toEqual(["harness-unverified", "missing-capabilities", "merged"]);
  });

  // new: story 56, ADR 0028 (the missing-capability Banner)
  test("the missing-capability Banner names each capability and what is lost, and folds to one line on this device", async ({
    page,
    site,
    box,
  }) => {
    await rewriteBanners(page, box, CHROME, (b) => [...b, MISSING_CLAUDE]);
    await openEffort(page, site, box, CHROME);
    const el = banner(page, "missing-capabilities");
    await expect(el).toHaveAttribute("data-harness", "claude-t3");
    await expect(el.locator("[data-banner-text]")).toContainText(
      "Missing capabilities · Claude in T3 runs without 2 optional capabilities",
    );
    await expect(el.locator('[data-capability="CAP-7"]')).toHaveText(
      "steering a running Sub-session: a message to a room waits for its next turn",
    );
    await expect(el.locator('[data-capability="CAP-9"]')).toHaveText(
      "Sub-sessions on OpenAI: every lane runs on Claude",
    );
    // Neutral: never amber, never a state's tint.
    await expect(el).toHaveClass(/\bbanner-missing-capabilities\b/);
    const background = await el.evaluate(
      (node) =>
        (
          globalThis as unknown as { getComputedStyle(n: unknown): { backgroundColor: string } }
        ).getComputedStyle(node).backgroundColor,
    );
    const down = await banner(page, "main-down").evaluate(
      (node) =>
        (
          globalThis as unknown as { getComputedStyle(n: unknown): { backgroundColor: string } }
        ).getComputedStyle(node).backgroundColor,
    );
    expect(background).not.toEqual(down);

    // Folded: one line, its list gone; kept on this device across a reload.
    const fold = el.locator("[data-banner-fold]");
    await expect(fold).toHaveAttribute("aria-expanded", "true");
    await fold.click();
    await expect(el).toHaveAttribute("data-folded", "true");
    await expect(el.locator("[data-capability]")).toHaveCount(0);
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    // Kept in this device's store (BST-1) before the page goes.
    await expect
      .poll(async () => (await readStore(page, "folds")).map((row) => row.folded))
      .toEqual([true]);
    await page.reload();
    await expect(banner(page, "missing-capabilities")).toHaveAttribute("data-folded", "true");
    await expect(banner(page, "missing-capabilities").locator("[data-capability]")).toHaveCount(0);
    await banner(page, "missing-capabilities").locator("[data-banner-fold]").click();
    await expect(banner(page, "missing-capabilities").locator("[data-capability]")).toHaveCount(2);
  });
});

test.describe("the Banner actions (story 64)", () => {
  // from matt-board test/seam2/22-effort-chrome.spec.ts ("with main killed the Main-down banner shows its time; … Abandon moves the effort into the Archive")
  test("Main down offers Abandon; once abandoned it says so, and the page offers Un-settle", async ({
    page,
    site,
    box,
  }) => {
    const model = await openEffort(page, site, box, CHROME);
    const served0 = model.banners[0];
    expect(served0?.kind).toBe("main-down");
    const down = banner(page, "main-down");
    await expect(down.locator("[data-banner-text]")).toContainText(
      "Main down · main's thread is missing, since",
    );
    const abandon = down.locator('[data-banner-action="abandon"]');
    await abandon.click();

    // The daemon recorded it: the Banner says so in place of Abandon.
    await expect(down.locator("[data-banner-settled]")).toHaveText(
      "Abandoned · on the Settled shelf",
    );
    await expect(abandon).toHaveCount(0);
    const line = effortPage(page).locator("[data-effort-settled]");
    await expect(line).toHaveAttribute("data-effort-settled", "abandoned");
    const passed = box.passed().filter((p) => p.method === "POST");
    expect(passed.map((p) => p.url)).toContain(`/api/efforts/${CHROME}/abandon`);

    // Un-settle: off the Settled shelf, and Abandon offered again.
    await expect(line.locator('[data-banner-action="unsettle"]')).toHaveText("Un-settle");
    await line.locator('[data-banner-action="unsettle"]').click();
    await expect(line).toHaveCount(0);
    await expect(down.locator('[data-banner-action="abandon"]')).toBeEnabled();
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("a Finished effort with main down shows the merged banner with Archive and no Main-down banner")
  test("merged offers Settle with its PR; settled, it says so and the page offers Un-settle", async ({
    page,
    site,
    box,
  }) => {
    const model = await openUnverified(page, site, box, MERGED);
    // The daemon's own Harness unverified, then merged.
    expect(model.banners).toEqual([
      expect.objectContaining({ kind: "harness-unverified" }),
      expect.objectContaining({ kind: "merged", url: PR_URL, settleOffered: true }),
    ]);
    const merged = banner(page, "merged");
    await expect(merged.locator("[data-banner-pr]")).toHaveText("PR #7");
    await expect(merged.locator("[data-banner-pr]")).toHaveAttribute("href", PR_URL);
    await expect(effortPage(page).locator('[data-banner="main-down"]')).toHaveCount(0);
    // A Finished effort: its merge in the ETA's place; no NEXT written.
    await expect(effortPage(page).locator("[data-status-eta] [data-status-merged]")).toContainText(
      "merged",
    );
    await expect(effortPage(page).locator("[data-status-next]")).toHaveText("No NEXT yet");
    await expect(merged.locator("[data-banner-text]")).toContainText("settle it?");
    await expect(merged.locator('[data-banner-action="settle"]')).toHaveText("Settle");
    await merged.locator('[data-banner-action="settle"]').click();

    await expect(merged.locator("[data-banner-settled]")).toHaveText("On the Settled shelf");
    const line = effortPage(page).locator("[data-effort-settled]");
    await expect(line).toHaveAttribute("data-effort-settled", "settled");
    const posted = box.passed().filter((p) => p.method === "POST");
    expect(posted.map((p) => p.url)).toContain(`/api/efforts/${MERGED}/settle`);
    await expectNoArchive(page);
    await line.locator('[data-banner-action="unsettle"]').click();
    await expect(line).toHaveCount(0);
    await expect(merged.locator('[data-banner-action="settle"]')).toBeEnabled();
    expect(box.passed().map((p) => p.url)).toContain(`/api/efforts/${MERGED}/unsettle`);
  });

  // new: story 64 (Un-settle, on the effort's page)
  test("a settled effort's page offers Un-settle", async ({ page, site, box }) => {
    const model = await openEffort(page, site, box, STORED);
    expect(model.flags.settled).not.toBeNull();
    const line = effortPage(page).locator('[data-effort-settled="settled"]');
    await expect(line).toContainText("On the Settled shelf since");
    await expect(line).toHaveAttribute("aria-label", "On the Settled shelf");
    await line.locator('[data-banner-action="unsettle"]').click();
    await expect(line).toHaveCount(0);
    await expect(banner(page, "merged").locator('[data-banner-action="settle"]')).toBeEnabled();
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("a refused Abandon shows the Board's line in the banner")
  test("a refused action shows the daemon's line in its Banner, readable on the Banner's tint", async ({
    page,
    site,
    box,
  }) => {
    // Each action on the surface it sits on: Main down's coral tint, merged's
    // teal tint, and the settled line's neutral one.
    const cases = [
      { effort: CHROME, route: "abandon", surface: '[data-banner="main-down"]' },
      { effort: MERGED, route: "settle", surface: '[data-banner="merged"]' },
      { effort: STORED, route: "unsettle", surface: "[data-effort-settled]" },
    ] as const;
    for (const { effort, route } of cases) {
      await page.route(`${box.address}/api/efforts/${effort}/${route}`, (r: Route) =>
        r.request().method() === "POST"
          ? r.fulfill({ status: 409, json: { error: `${route} refused here`, code: "conflict" } })
          : r.fallback(),
      );
    }
    await openEffort(page, site, box, CHROME);
    for (const { effort, route, surface } of cases) {
      if (effort !== CHROME) {
        const seen = served(page, box, effort);
        await page.goto(`${site}/e/${BOX}/${effort}`);
        await seen;
      }
      const on = effortPage(page).locator(surface);
      await on.locator(`[data-banner-action="${route}"]`).click();
      const error = on.locator(`[data-banner-error="${route}"]`);
      await expect(error).toHaveText(`${route} refused here`);
      await expect(error).toHaveAttribute("role", "alert");
      // Still offered: it can be tried again.
      await expect(on.locator(`[data-banner-action="${route}"]`)).toBeEnabled();
      // WCAG AA: the error text on the surface's tint, in this colour scheme.
      expect(await contrast(error, on), `${route}'s line on ${surface}`).toBeGreaterThanOrEqual(
        4.5,
      );
    }
  });
});

test.describe("the Status band and main's live line (Mac)", () => {
  // from matt-board test/seam2/22-effort-chrome.spec.ts ("it shows the attention items, the ETA … and NEXT")
  test("shows what requires attention with its age, the ETA, main's NEXT and main's live line with the Sub-session count", async ({
    page,
    site,
    box,
  }) => {
    const model = await openEffort(page, site, box, CHROME);
    const band = effortPage(page).locator("[data-status-band]");
    // The room waiting on its Card, and main's open ask.
    await expect(band.locator("[data-attention]")).toHaveCount(model.attention.length);
    const room = band.locator(`[data-attention="${CHROME}/room/04"]`);
    await expect(room).toContainText("Room 04 · Which store?");
    await expect(room.locator("[data-age]")).toHaveText(/^\d+m$/);
    await expect(room).toHaveAttribute("href", `/e/${BOX}/${CHROME}/rooms/04`);
    const ask = band.locator(`[data-attention="${CHROME}/ask/1"]`);
    await expect(ask).toContainText("FYI · ask 1: The sync batch size");
    await expect(ask).toHaveAttribute("href", `/e/${BOX}/${CHROME}#ask-1`);
    await expect(band.locator('[data-status-cell="attention"] [data-count]')).toHaveAttribute(
      "data-count",
      String(model.attention.length),
    );
    await expect(band.locator("[data-status-eta]")).toHaveText(model.eta?.text ?? NO_ETA_YET);
    await expect(band.locator("[data-status-next]")).toHaveText("read this before room 04");
    await expect(band.locator("[data-status-next] strong")).toHaveText("this");

    // Main shows idle on T3 (once T3 answered, as Seam 1 shows it): main is
    // live, and the page reads it from the event stream.
    await showMainIdle(page, box);
    const line = effortPage(page).locator("[data-live-line]");
    await expect(line).toHaveText(
      /^main: (idle|in a turn) \d+(m|h \d+m) · (nothing waiting|\d+ tickets? waiting, oldest \d+m) · Sub-sessions \d+ of 10$/,
    );
    await expect(line).toContainText(`Sub-sessions ${model.subSessions.open} of 10`);
    // No Main down while main is live.
    await expect(effortPage(page).locator('[data-banner="main-down"]')).toHaveCount(0);
  });

  // new: review S3.7 (PSH-6): an alarm's row says its push did not go, as its Banner does
  test("an alarm's row says push not sent and why", async ({ page, site, box }) => {
    const since = world.now - 12 * 60_000;
    const down: AttentionItem = {
      id: `${CHROME}/down`,
      effort: CHROME,
      effortTitle: "rate limiter",
      since,
      where: "t3",
      subject: {
        kind: "down",
        alarm: {
          kind: "main-down",
          rule: null,
          since,
          reason: "main's thread is missing",
          pushNotSent: "no pushover.conf",
        },
        t3: null,
      },
    };
    await page.route(`${box.address}/api/efforts/${CHROME}`, async (route: Route) => {
      const response = await route.fetch();
      if (!response.ok()) return route.fulfill({ response });
      const model = (await response.json()) as EffortModel;
      const attention = [...model.attention.filter((item) => item.id !== down.id), down];
      return route.fulfill({ response, json: { ...model, attention } });
    });
    await openEffort(page, site, box, CHROME);
    const row = effortPage(page).locator(`[data-status-band] [data-attention="${CHROME}/down"]`);
    await expect(row).toContainText(
      `${BANNER_TITLES["main-down"]} · push not sent: no pushover.conf`,
    );
  });

  // new: spec "Main's live line" (none while Main down)
  test("while Main down there is no live line", async ({ page, site, box }) => {
    const model = await openEffort(page, site, box, CHROME);
    expect(model.mainLine).toBeNull();
    await expect(banner(page, "main-down")).toBeVisible();
    await expect(effortPage(page).locator("[data-live-line]")).toHaveCount(0);
  });
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("on the phone the harness-unverified banner is compact, its title followed by ' · '")
  test("each Banner is compact, its title followed by ' · ', and every control at least 44 px", async ({
    page,
    site,
    box,
  }) => {
    await rewriteBanners(page, box, CHROME, (b) => [...b, MISSING_CLAUDE]);
    const model = await openUnverified(page, site, box, CHROME);
    await expect(effortPage(page).locator("[data-banner]")).toHaveCount(3);
    await expect(banner(page, "main-down").locator("[data-banner-text]")).toHaveText(
      new RegExp(`^Main down · main's thread is missing, since ${CLOCK}\\.$`),
    );
    await expect(banner(page, "harness-unverified").locator("[data-banner-text]")).toHaveText(
      `Harness unverified · Claude in T3 ${ownUnverified(model).running}, not verified. Nothing is blocked.`,
    );
    await expect(banner(page, "missing-capabilities").locator("[data-banner-text]")).toHaveText(
      "Missing capabilities · Claude in T3, 2 optional capabilities missing.",
    );
    // Main down's Abandon (and Open in T3 when T3 gave a link), and the fold.
    const down = model.banners.find((b) => b.kind === "main-down");
    const t3 = down !== undefined && "t3" in down && down.t3 !== null ? 1 : 0;
    const controls = effortPage(page).locator("[data-banners] button, [data-banners] a");
    await expect(controls).toHaveCount(2 + t3);
    await expect(banner(page, "main-down").locator('[data-banner-action="abandon"]')).toBeVisible();
    await expect(banner(page, "missing-capabilities").locator("[data-banner-fold]")).toBeVisible();
    for (const control of await controls.all()) {
      const box = await control.boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
      expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    }
    // No Scrubber on the phone.
    await expect(effortPage(page).locator("[data-scrubber]")).toHaveCount(0);
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("on the phone a Finished effort shows the merged banner with Archive, and no Main-down banner, Copy resume or Abandon")
  test("a Finished effort's merged Banner and its Settle, 44 px", async ({ page, site, box }) => {
    await openEffort(page, site, box, MERGED);
    const merged = banner(page, "merged");
    await expect(merged.locator("[data-banner-text]")).toHaveText(
      new RegExp(`^Merged · PR #7, ${CLOCK}$`),
    );
    const settle = merged.locator('[data-banner-action="settle"]');
    const size = await settle.boundingBox();
    expect(size?.height ?? 0).toBeGreaterThanOrEqual(44);
    await expect(effortPage(page).locator('[data-banner="main-down"]')).toHaveCount(0);
    await settle.click();
    await expect(merged.locator("[data-banner-settled]")).toHaveText("On the Settled shelf");
    // Settled: Un-settle, 44 px too.
    const back = effortPage(page).locator('[data-effort-settled] [data-banner-action="unsettle"]');
    const backSize = await back.boundingBox();
    expect(backSize?.height ?? 0).toBeGreaterThanOrEqual(44);
    expect(backSize?.width ?? 0).toBeGreaterThanOrEqual(44);
  });

  // from matt-board test/seam2/22-effort-chrome.spec.ts ("at 390 px the Requires-attention cell takes the band's whole width")
  test("the Status band stacks: the Requires-attention cell takes its whole width", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, CHROME);
    const band = effortPage(page).locator("[data-status-band]");
    const cell = band.locator('[data-status-cell="attention"]');
    await expect(cell).toBeVisible();
    const [bandBox, cellBox] = [await band.boundingBox(), await cell.boundingBox()];
    // The band's 1 px edges aside, the cell is as wide as the band.
    expect(Math.abs((bandBox?.width ?? 0) - (cellBox?.width ?? 0))).toBeLessThanOrEqual(2);
    const item = band.locator("[data-attention]").first();
    expect((await item.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
  });
});

// Ticket 23 (ADR 0043; user stories 2, 10): the breadcrumb and the tab title
// read the effort name the box's daemon compiled (`fixtures/shell/named.ts`),
// the Project's name live from T3 or the Repo name, never a worktree's folder.
test.describe("each effort named by its Project", () => {
  const named = namedWorld();
  test.afterAll(() => named.dispose());
  test.use({ boxOptions: { state: named.box } });

  for (const [effort, kind] of [
    [BAKERY, "lucide"],
    [GREENHOUSE, "folder"],
  ] as const) {
    test(`the breadcrumb and the tab title read ${effort}'s effort name, after its Project mark`, async ({
      page,
      site,
      box,
    }) => {
      const name = NAMES[effort] ?? "";
      await openPaired(page, site, `/e/${BOX}/${effort}`, [box]);
      const crumbs = page.getByRole("navigation", { name: "Breadcrumbs" });
      const here = crumbs.getByRole("listitem").last();
      await expect(here).toHaveText(name);
      await expect(page).toHaveTitle(`${name} · Agent Flow`);
      const mark = here.locator("[data-project-mark]");
      await expect(mark).toHaveAttribute("data-project-mark", kind);
      await expect(mark).toHaveAttribute("aria-hidden", "true");
      expect((await mark.boundingBox())?.width).toBe(16);
      const text = (await crumbs.textContent()) ?? "";
      for (const folder of FOLDERS) expect(text).not.toContain(folder);
    });
  }
});

// Ticket 26 (ADR 0044; user story 55).
test("a room's breadcrumb reads Home › [mark] Project · title › Room NN, the effort's crumb a link", async ({
  page,
  site,
  box,
}) => {
  const model = served(page, box, CHROME);
  await openPaired(page, site, `/e/${BOX}/${CHROME}/rooms/04`, [box]);
  const name = (await model).name ?? "";
  const crumbs = page.getByRole("navigation", { name: "Breadcrumbs" }).getByRole("listitem");
  await expect(crumbs).toHaveText(["Home", name, "Room 04 · Which store?"]);
  const effort = crumbs.nth(1);
  await expect(effort.getByRole("link", { name })).toHaveAttribute("href", `/e/${BOX}/${CHROME}`);
  // Its mark before its name: an effort T3 does not know draws the folder.
  const mark = effort.locator("[data-project-mark]");
  await expect(mark).toHaveAttribute("data-project-mark", "folder");
  await expect(mark).toHaveAttribute("aria-hidden", "true");
  const words = effort.locator("[data-crumb-text]");
  await expect(words).toHaveText(name);
  expect((await mark.boundingBox())?.x ?? 0).toBeLessThan((await words.boundingBox())?.x ?? 0);
  // Only the effort's crumb carries a mark.
  await expect(
    page.getByRole("navigation", { name: "Breadcrumbs" }).locator("[data-project-mark]"),
  ).toHaveCount(1);
  await expect(page).toHaveTitle(`${name} › Room 04 · Which store? · Agent Flow`);
});

// Ticket 34, finding B1 (ADR 0044 "The breadcrumb"; user story 93): a crumb
// wider than the app bar is cut at its end, and the document never scrolls
// sideways.
test.describe("a long breadcrumb on the Mac", () => {
  test.use({ viewport: { width: 800, height: 700 } });

  test("truncates with an ellipsis and never widens the document", async ({ page, site, box }) => {
    const long = "Which store keeps every journal line for as long as the effort lives, and where";
    await page.route(`${box.address}/api/efforts/${CHROME}`, async (route: Route) => {
      const response = await route.fetch();
      if (!response.ok()) return route.fulfill({ response });
      const model = (await response.json()) as EffortModel;
      const ticket = model.rooms.find((r) => r.room === "04")?.ticket;
      const nodes = model.nodes.map((n) =>
        n.type === "ticket" && n.id === ticket ? { ...n, title: long } : n,
      );
      return route.fulfill({ response, json: { ...model, nodes } });
    });
    await openPaired(page, site, `/e/${BOX}/${CHROME}/rooms/04`, [box]);
    const nav = page.getByRole("navigation", { name: "Breadcrumbs" });
    const here = nav.getByRole("listitem").last().locator("[data-crumb-text]");
    await expect(here).toHaveText(`Room 04 · ${long}`);
    const sizes = () =>
      page.evaluate(() => {
        const doc = (
          globalThis as unknown as {
            document: { documentElement: { scrollWidth: number; clientWidth: number } };
          }
        ).document.documentElement;
        return [doc.scrollWidth, doc.clientWidth];
      });
    await expect.poll(sizes).toEqual([800, 800]);
    const navBox = await nav.boundingBox();
    expect((navBox?.x ?? 0) + (navBox?.width ?? 0)).toBeLessThanOrEqual(800);
    // The crumb's words are cut, with the ellipsis.
    const cut = await here.evaluate((el) => {
      const node = el as unknown as { scrollWidth: number; clientWidth: number };
      return node.scrollWidth > node.clientWidth;
    });
    expect(cut).toBe(true);
    await expect(here).toHaveCSS("text-overflow", "ellipsis");
    // Home stays whole.
    const home = nav.getByRole("listitem").first().locator("[data-crumb-text]");
    const homeCut = await home.evaluate((el) => {
      const node = el as unknown as { scrollWidth: number; clientWidth: number };
      return node.scrollWidth > node.clientWidth;
    });
    expect(homeCut).toBe(false);
  });
});

// Ticket 26 (ADR 0044:23): a room's and a Document's page read the effort's
// crumb, then their own, in the breadcrumb and the tab title alike.
test.describe("an effort's room and Document pages", () => {
  const cross = crossWorld();
  test.afterAll(() => cross.dispose());
  test.use({ boxOptions: { state: cross.box }, macOptions: { state: cross.mac } });

  for (const [path, segment] of [
    [CROSS_PATHS.room("04"), "Room 04 · How long do journals keep history?"],
    [CROSS_PATHS.document("CONTEXT.md"), "CONTEXT.md"],
  ] as const) {
    test(`${segment}: Home › [mark] Project · title › its own crumb, and the tab title from the effort on`, async ({
      page,
      site,
      box,
      mac,
    }) => {
      const model = served(page, box, CROSS);
      await openCross(page, site, box, mac, path);
      const name = (await model).name ?? "";
      const nav = page.getByRole("navigation", { name: "Breadcrumbs" });
      await expect(nav.getByRole("listitem")).toHaveText(["Home", name, segment]);
      await expect(nav.locator("[data-project-mark]")).toHaveCount(1);
      await expect(nav.getByRole("listitem").nth(1).locator("[data-project-mark]")).toHaveAttribute(
        "aria-hidden",
        "true",
      );
      await expect(page).toHaveTitle(`${name} › ${segment} · Agent Flow`);
    });
  }
});
