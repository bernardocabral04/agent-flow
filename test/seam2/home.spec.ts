// Seam 2, ticket 71: home, efforts first (spec "Home"; ADR 0028, 0031, 0032;
// VW-1, VW-2, VW-4, VW-5, CHIP-1, CHIP-14, CHIP-16), against both test
// daemons serving real journals (`fixtures/home/world.ts`), in both colour
// schemes. What the page shows is compared with what each daemon's `home`
// route serves.
//
// Ported from matt-board's `test/seam2/23-home.spec.ts`, rewritten for
// efforts first: its Requires-attention table and the phone's next item are
// retired by ADR 0028, so each effort's card carries its own waiting items,
// and the order is across two Environments. Its effort-card, broken-card,
// Archive (now the Settled shelf, ADR 0044), "did not load … Try again" and
// phone cases carry over; Main down with Copy resume, Abandon, Settle and
// Un-settle are not here (no resume command under T3, ADR 0030; the settled
// writes are ticket 58's).
//
// Ticket 26 (ADR 0044, 0045; user stories 53, 54): each card opens with an
// eyebrow, its Project's 16 px mark (aria-hidden, beside the name) and the
// Project's name in muted text, above its title heading, which reads main's
// `open` title; home stays ordered by the longest wait, never grouped.
//
// Every element is found by its `data-*` attribute: a card by
// `data-home-effort="<environment>/<effort>"`, its items by
// `data-home-item="<environment>/<item id>"`, the Settled shelf's rows by
// `data-home-settled`, a broken card by `data-home-broken`, and each chip by
// its own (`data-effort-phase`, `data-environment-chip`, `data-offline`,
// `data-legacy`, `data-broken`).

import type { Page, Response, Route } from "@playwright/test";
import type { EffortCard } from "../../web/src/generated/EffortCard.ts";
import type { Home } from "../../web/src/generated/Home.ts";
import { BOX, expect, MAC, openPaired, type TestEnvironment, test } from "./fixture.ts";
import {
  homeWorld,
  LEGACY,
  logSend,
  OLDER,
  ORPHAN,
  placeLegacy,
  WAITS,
  WORKS,
} from "./fixtures/home/world.ts";
import { BAKERY, FOLDERS, GREENHOUSE, GUEST, NAMES, namedWorld } from "./fixtures/shell/named.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

// A time as the page prints it (`timeText`): `14:02` on the page's today,
// `13 Dec 14:02` on another day: "offline since" names when this device
// last saw the Environment, yesterday's for a run that crosses midnight.
const CLOCK = String.raw`(?:\d{1,2} [A-Z][a-z]{2,3} )?\d{2}:\d{2}`;

const world = homeWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box }, macOptions: { state: world.mac } });

const home = (page: Page) => page.locator('main[data-view="home"]');
const cards = (page: Page) => home(page).locator("[data-home-effort]");
const card = (page: Page, environment: string, effort: string) =>
  home(page).locator(`[data-home-effort="${environment}/${effort}"]`);
const shelf = (page: Page) => home(page).locator("[data-home-settled-shelf]");
const shelfToggle = (page: Page) => shelf(page).locator("[data-home-settled-toggle]");

/**
 * A card's title heading: main's `open` title, its Project's name being in
 * the eyebrow above it; the effort name when it has none of its own.
 */
function titleOf(served: EffortCard): string {
  const subtitle = served.subtitle ?? "";
  return subtitle === "" ? (served.name ?? "") : subtitle;
}

/** Waits for `environment`'s served home, answered 200. */
function served(page: Page, environment: TestEnvironment): Promise<Home> {
  return page
    .waitForResponse(
      (r: Response) =>
        r.url() === `${environment.address}/api/home` &&
        r.request().method() === "GET" &&
        r.status() === 200,
    )
    .then((r) => r.json() as Promise<Home>);
}

/** Opens home paired with both Environments; answers what each served. */
async function openHome(
  page: Page,
  site: string,
  box: TestEnvironment,
  mac: TestEnvironment,
): Promise<{ box: Home; mac: Home }> {
  const homes = Promise.all([served(page, box), served(page, mac)]);
  await openPaired(page, site, "/", [box, mac]);
  const [b, m] = await homes;
  return { box: b, mac: m };
}

/** An attribute of every match, in the page's order. */
function attrs(page: Page, selector: string, name: string): Promise<(string | null)[]> {
  return page
    .locator(selector)
    .evaluateAll(
      (els, n) =>
        els.map((el) =>
          (el as unknown as { getAttribute(a: string): string | null }).getAttribute(n),
        ),
      name,
    );
}

test.describe("the efforts, across two Environments", () => {
  test("are ordered as the compiler serves them: the longest wait first, then others that need Bernardo, then working", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const servedHomes = await openHome(page, site, box, mac);
    // Each daemon serves its own efforts in the compiler's order.
    expect(servedHomes.box.efforts.map((c) => c.effort)).toEqual([WAITS, WORKS]);
    expect(servedHomes.mac.efforts.map((c) => c.effort)).toEqual([OLDER]);

    // One list: the Mac's room has waited longest, then the box's waiting
    // effort, then the working one.
    await expect(cards(page)).toHaveCount(3);
    expect(
      await attrs(page, 'main[data-view="home"] [data-home-effort]', "data-home-effort"),
    ).toEqual([`${MAC}/${OLDER}`, `${BOX}/${WAITS}`, `${BOX}/${WORKS}`]);
    // The Sidebar lists them in the same order, the broken one after them.
    const sidebarOrder = (
      await attrs(page, "nav[data-sidebar] [data-sidebar-effort]", "data-sidebar-effort")
    ).filter((id) => id !== `${BOX}/${ORPHAN}`);
    expect(sidebarOrder).toEqual([`${MAC}/${OLDER}`, `${BOX}/${WAITS}`, `${BOX}/${WORKS}`]);
  });

  // New in agent-flow (ADR 0046; CHIP-17; user story 78).
  test("a room with a Send outstanding leaves its card's items, and the card's dot works", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openHome(page, site, box, mac);
    const el = card(page, MAC, OLDER);
    const item = el.locator(`[data-home-item="${MAC}/${OLDER}/room/05"]`);
    await expect(item).toBeVisible();
    await expect(el.locator("[data-dot]")).toHaveAttribute("data-dot", "waiting");

    logSend(mac, OLDER, "05", 1);

    await expect(item).toHaveCount(0);
    await expect(el.locator("[data-home-item]")).toHaveCount(0);
    await expect(el.locator("[data-dot]")).toHaveAttribute("data-dot", "working");
    await expect(el.locator("[data-home-state]")).toHaveText("working");
    await expect(el).not.toContainText("needs you");
  });

  test("each card shows its name, state, phase, Environment chip, Effort preview, ETA, NEXT and its own items with their age", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const servedHomes = await openHome(page, site, box, mac);
    const waits = servedHomes.box.efforts.find((c) => c.effort === WAITS);
    if (waits === undefined) throw new Error("no card for the waiting effort");
    const el = card(page, BOX, WAITS);

    await expect(el.locator("[data-home-open]")).toHaveText(titleOf(waits));
    await expect(el).toHaveAttribute("aria-label", waits.name ?? "");
    await expect(el.locator("[data-dot]")).toHaveAttribute("data-dot", "waiting");
    await expect(el.locator("[data-home-state]")).toHaveText("waiting");
    await expect(el.locator("[data-effort-phase]")).toHaveAttribute(
      "data-effort-phase",
      waits.phase,
    );
    await expect(el.locator("[data-environment-chip]")).toHaveAttribute(
      "data-environment-chip",
      BOX,
    );
    await expect(el.locator("[data-environment-chip]")).toHaveText(box.name);
    await expect(el.locator("[data-offline]")).toHaveCount(0);

    // The preview: the graph's Swimlanes in the served order, every node in its phase.
    const preview = el.locator("[data-preview]");
    await expect(preview).toHaveAttribute("role", "img");
    await expect(preview).toHaveAttribute("aria-label", `${waits.name}: effort preview`);
    expect(
      await attrs(page, `[data-home-effort="${BOX}/${WAITS}"] [data-lane]`, "data-lane"),
    ).toEqual(waits.preview.lanes);
    await expect(preview.locator("[data-preview-node]")).toHaveCount(waits.preview.nodes.length);
    for (const node of waits.preview.nodes) {
      await expect(
        preview.locator(`[data-lane="${node.lane}"] [data-preview-node="${node.id}"]`),
      ).toHaveAttribute("data-phase", node.phase);
    }

    // ETA as the daemon words it, and main's NEXT with its bold word.
    if (waits.eta === null) await expect(el.locator("[data-home-eta]")).toHaveText("No ETA yet");
    else await expect(el.locator("[data-home-eta]")).toHaveText(waits.eta.text);
    await expect(el.locator("[data-home-next]")).toHaveText("read this before room 04");
    await expect(el.locator("[data-home-next] strong", { hasText: "this" })).toHaveCount(1);

    // Its own items, longest waiting first, each with its age, each opening its room.
    expect(waits.waiting.map((i) => i.id)).toEqual([`${WAITS}/room/06`, `${WAITS}/room/04`]);
    expect(
      await attrs(page, `[data-home-effort="${BOX}/${WAITS}"] [data-home-item]`, "data-home-item"),
    ).toEqual(waits.waiting.map((i) => `${BOX}/${i.id}`));
    await expect(el.locator(`[data-home-item="${BOX}/${WAITS}/room/06"]`)).toContainText(
      "Room 06 · Which naming?",
    );
    await expect(el.locator(`[data-home-item="${BOX}/${WAITS}/room/06"] [data-age]`)).toHaveText(
      /^(49|50|51|52)m$/,
    );
    await expect(el.locator(`[data-home-item="${BOX}/${WAITS}/room/04"] [data-age]`)).toHaveText(
      /^(19|20|21|22)m$/,
    );

    // The Mac's card: its Environment's chip, its room's age in hours.
    const older = card(page, MAC, OLDER);
    await expect(older.locator("[data-environment-chip]")).toHaveText(mac.name);
    await expect(older.locator(`[data-home-item="${MAC}/${OLDER}/room/05"] [data-age]`)).toHaveText(
      /^(2h 59m|3h [0-2]m)$/,
    );

    // A working effort has no items; its NEXT is main's.
    const works = card(page, BOX, WORKS);
    await expect(works.locator("[data-home-item]")).toHaveCount(0);
    await expect(works.locator("[data-home-next]")).toHaveText("wait for room 02");

    // The card's name opens its effort; an item opens where Bernardo acts on it.
    await el.locator(`[data-home-item="${BOX}/${WAITS}/room/06"]`).click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${WAITS}/rooms/06`);
    await page.goBack();
    await card(page, MAC, OLDER).locator("[data-home-open]").click();
    await expect(page).toHaveURL(`${site}/e/${MAC}/${OLDER}`);
  });

  test("an effort that cannot be read shows as a broken card with its error", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const servedHomes = await openHome(page, site, box, mac);
    const broken = servedHomes.box.broken.find((b) => b.effort === ORPHAN);
    if (broken === undefined) throw new Error("the orphan is not broken");
    const el = home(page).locator(`[data-home-broken="${BOX}/${ORPHAN}"]`);
    await expect(el.locator("[data-broken]")).toHaveText("broken");
    await expect(el.locator("[data-home-broken-error]")).toHaveText(broken.error);
    await expect(el.locator("[data-home-open]")).toHaveAttribute("href", `/e/${BOX}/${ORPHAN}`);
    // Never a card among the efforts.
    await expect(card(page, BOX, ORPHAN)).toHaveCount(0);
  });

  test("a home that did not load says so with Try again; the other Environment's efforts still show", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const refuse = (route: Route) =>
      route.fulfill({
        status: 500,
        contentType: "application/json",
        body: JSON.stringify({ error: "the state dir cannot be read", code: "internal" }),
      });
    const matcher = (url: URL) => url.origin === box.address && url.pathname === "/api/home";
    await page.route(matcher, refuse);
    await openPaired(page, site, "/", [box, mac]);
    const notice = home(page).locator(`[data-home-refused="${BOX}"]`);
    await expect(notice).toHaveAttribute("role", "alert");
    await expect(notice).toContainText("Home did not load: the state dir cannot be read");
    await expect(card(page, MAC, OLDER)).toBeVisible();
    await expect(card(page, BOX, WAITS)).toHaveCount(0);

    await page.unroute(matcher, refuse);
    await notice.locator("[data-home-retry]").click();
    await expect(card(page, BOX, WAITS)).toBeVisible();
    await expect(notice).toHaveCount(0);
  });
});

test.describe("the Settled shelf", () => {
  test("is collapsed; Legacy efforts appear only there, with the matt-board chip", async ({
    page,
    site,
    box,
    mac,
  }) => {
    placeLegacy(box);
    const servedHomes = await openHome(page, site, box, mac);
    expect(servedHomes.box.settled.map((a) => [a.effort, a.flags.legacy, a.environment])).toEqual([
      [LEGACY, true, null],
    ]);
    expect(servedHomes.box.efforts.map((c) => c.effort)).not.toContain(LEGACY);

    // Home starts with Agent Flow efforts only.
    await expect(cards(page)).toHaveCount(3);
    await expect(home(page).locator(`[data-home-effort$="/${LEGACY}"]`)).toHaveCount(0);
    await expect(home(page).locator("[data-legacy]")).toHaveCount(0);

    // Collapsed: its name and count show, its rows do not.
    await expect(shelf(page)).toHaveAttribute("aria-label", "Settled");
    await expect(shelfToggle(page)).toHaveText(/^Settled/);
    await expect(shelfToggle(page)).toHaveAttribute("aria-expanded", "false");
    await expect(shelfToggle(page).locator("[data-count]")).toHaveAttribute("data-count", "1");
    await expect(shelf(page).locator("[data-home-settled]")).toHaveCount(0);

    await shelfToggle(page).click();
    await expect(shelfToggle(page)).toHaveAttribute("aria-expanded", "true");
    const legacy = shelf(page).locator(`[data-home-settled="${BOX}/${LEGACY}"]`);
    await expect(legacy.locator("[data-legacy]")).toHaveText("matt-board");
    // A Legacy effort belongs to no Environment: no Environment chip.
    await expect(legacy.locator("[data-environment-chip]")).toHaveCount(0);
    await expect(legacy).toHaveAttribute("href", `/e/${BOX}/${LEGACY}`);
    // No "Archive" word or `archive` attribute is left on the page (user story 50).
    await expectNoArchive(page);
  });
});

test.describe("an Offline environment", () => {
  test("keeps its efforts as this device last saw them, each with offline since …", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openHome(page, site, box, mac);
    const older = card(page, MAC, OLDER);
    await expect(older.locator(`[data-home-item="${MAC}/${OLDER}/room/05"]`)).toBeVisible();
    const before = {
      phase: await older.locator("[data-effort-phase]").getAttribute("data-effort-phase"),
      items: await attrs(
        page,
        `[data-home-effort="${MAC}/${OLDER}"] [data-home-item]`,
        "data-home-item",
      ),
      eta: await older.locator("[data-home-eta]").textContent(),
      next: await older.locator("[data-home-next]").textContent(),
      ages: await older.locator("[data-age]").allTextContents(),
      nodes: await older.locator("[data-preview-node]").count(),
    };
    // The Mac goes away; the page comes back with only what this device saw.
    await mac.stop();
    await page.reload();

    await expect(older).toHaveAttribute("data-offline-effort", "");
    const chip = older.locator("[data-offline]");
    await expect(chip).toHaveAttribute("data-offline", "unreachable");
    await expect(chip).toHaveText(new RegExp(`^offline since ${CLOCK}$`));
    // Its last state, as it was.
    await expect(older.locator("[data-effort-phase]")).toHaveAttribute(
      "data-effort-phase",
      before.phase ?? "",
    );
    expect(
      await attrs(page, `[data-home-effort="${MAC}/${OLDER}"] [data-home-item]`, "data-home-item"),
    ).toEqual(before.items);
    await expect(older.locator("[data-home-eta]")).toHaveText(before.eta ?? "");
    await expect(older.locator("[data-home-next]")).toHaveText(before.next ?? "");
    // Ages read as they were when this device last saw them, on that home's clock.
    await expect(older.locator("[data-age]")).toHaveText(before.ages);
    await expect(older.locator("[data-preview-node]")).toHaveCount(before.nodes);
    // Still in the compiler's order, and the box's cards carry no mark.
    expect(
      await attrs(page, 'main[data-view="home"] [data-home-effort]', "data-home-effort"),
    ).toEqual([`${MAC}/${OLDER}`, `${BOX}/${WAITS}`, `${BOX}/${WORKS}`]);
    await expect(card(page, BOX, WAITS).locator("[data-offline]")).toHaveCount(0);
  });

  // Its Sidebar line is ticket 78's (SidebarEnvironments, a stub at this
  // integration head), so only home's side is asserted here.
  test("never seen online on this device, it shows no efforts on home", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await mac.stop();
    const boxHome = served(page, box);
    await openPaired(page, site, "/", [box, mac]);
    await boxHome;
    await expect(cards(page)).toHaveCount(2);
    await expect(home(page).locator(`[data-environment="${MAC}"]`)).toHaveCount(0);
    await expect(home(page).locator("[data-offline]")).toHaveCount(0);
    await expect(page.locator(`nav[data-sidebar] [data-sidebar-effort^="${MAC}/"]`)).toHaveCount(0);
  });
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("home is the efforts, in one column and the same order, every control 44 px", async ({
    page,
    site,
    box,
    mac,
  }) => {
    placeLegacy(box);
    await openHome(page, site, box, mac);
    await expect(page.locator("nav[data-sidebar]")).toHaveCount(0);
    expect(
      await attrs(page, 'main[data-view="home"] [data-home-effort]', "data-home-effort"),
    ).toEqual([`${MAC}/${OLDER}`, `${BOX}/${WAITS}`, `${BOX}/${WORKS}`]);
    // One column: every card starts at the same left edge.
    const lefts = await cards(page).evaluateAll((els) =>
      els.map((el) =>
        Math.round(
          (el as unknown as { getBoundingClientRect(): { left: number } }).getBoundingClientRect()
            .left,
        ),
      ),
    );
    expect(new Set(lefts).size).toBe(1);

    await shelfToggle(page).click();
    await expect(shelf(page).locator("[data-home-settled]")).toHaveCount(1);
    const small = await home(page)
      .locator("a[href], button")
      .evaluateAll((els) =>
        els
          .map((el) => {
            const box = (
              el as unknown as { getBoundingClientRect(): { width: number; height: number } }
            ).getBoundingClientRect();
            const named = el as unknown as { outerHTML: string };
            return { key: named.outerHTML.slice(0, 90), w: box.width, h: box.height };
          })
          .filter((c) => c.w > 0 && c.h > 0 && (c.w < 44 || c.h < 44)),
      );
    expect(small).toEqual([]);
  });
});

// Ticket 23 (ADR 0043; user stories 2, 10): each card and each Settled row
// reads the effort name the box's daemon compiled (`fixtures/shell/named.ts`),
// never a worktree's folder or hash.
test.describe("each effort named by its Project", () => {
  const named = namedWorld();
  test.afterAll(() => named.dispose());
  test.use({ boxOptions: { state: named.box } });

  test("the cards and the Settled rows read the effort name, never a worktree folder", async ({
    page,
    site,
    box,
  }) => {
    await openPaired(page, site, "/", [box]);
    // The card names the effort in full; its eyebrow the Project, its heading the title.
    for (const [effort, project, title] of [
      [BAKERY, "Lighthouse", "Bakery Backend"],
      [GREENHOUSE, "greenhouse", "Phone service"],
    ] as const) {
      const el = card(page, BOX, effort);
      await expect(el).toHaveAttribute("aria-label", NAMES[effort] ?? "");
      await expect(el.locator("[data-home-project]")).toHaveText(project);
      await expect(el.locator("[data-home-open]")).toHaveText(title);
      await expect(el.locator("[data-home-open]")).toHaveAttribute("title", NAMES[effort] ?? "");
    }
    await shelfToggle(page).click();
    await expect(home(page).locator(`[data-home-settled="${BOX}/${GUEST}"]`)).toContainText(
      NAMES[GUEST] ?? "",
    );
    const text = (await home(page).textContent()) ?? "";
    for (const folder of FOLDERS) expect(text).not.toContain(folder);
  });
});

// Ticket 26 (ADR 0044, 0045; user stories 53, 54).
test.describe("each card's eyebrow", () => {
  const named = namedWorld();
  test.afterAll(() => named.dispose());
  test.use({ boxOptions: { state: named.box } });

  test("is the Project's 16 px mark, aria-hidden, and its name in muted text, above the title", async ({
    page,
    site,
    box,
  }) => {
    await openPaired(page, site, "/", [box]);
    // Lighthouse's Lucide rocket, and the folder for an effort T3 does not know.
    for (const [effort, kind] of [
      [BAKERY, "lucide"],
      [GREENHOUSE, "folder"],
    ] as const) {
      const el = card(page, BOX, effort);
      const eyebrow = el.locator("[data-home-eyebrow]");
      const mark = eyebrow.locator("[data-project-mark]");
      await expect(mark).toHaveAttribute("data-project-mark", kind);
      await expect(mark).toHaveAttribute("aria-hidden", "true");
      const size = await mark.boundingBox();
      expect([size?.width, size?.height]).toEqual([16, 16]);
      // Muted: the same colour as the muted token.
      const muted = await page.evaluate(`(() => {
        const probe = document.createElement("span");
        probe.style.color = "var(--muted)";
        document.body.append(probe);
        const color = getComputedStyle(probe).color;
        probe.remove();
        return color;
      })()`);
      await expect(eyebrow.locator("[data-home-project]")).toHaveCSS("color", String(muted));
      // Above the title heading.
      const above = await eyebrow.boundingBox();
      const heading = await el.locator("[data-home-open]").boundingBox();
      expect((above?.y ?? 0) + (above?.height ?? 0)).toBeLessThanOrEqual(heading?.y ?? 0);
    }
    // The eyebrow names the Project once: the mark adds nothing to the card's text.
    await expect(card(page, BOX, BAKERY).locator("[data-home-eyebrow]")).toHaveText("Lighthouse");
  });
});
