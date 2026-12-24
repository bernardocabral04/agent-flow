// Seam 2, ticket 21: an Environment answering protocol 1 (spec "The protocol
// rises from 1 to 2"; API-7, GEN-3, GEN-4, VW-3, BAN-6), in both colour
// schemes. The box's daemon speaks protocol 2; `fixtures/protocol/one.ts`
// makes it answer protocol 1, with the bodies a protocol-1 daemon sends, so
// the page reads them through its adapter (`web/src/api/protocol.ts`):
//
// - home and an effort render, each effort named by its basename `title` as
//   it is (ticket 23), with the folder mark (no Project; ticket 26) in its
//   card's eyebrow and its breadcrumb, the Settled shelf filled from its
//   `archive` list and a settled effort's line from its `archived` flag, and its
//   `nextForYou` list dropped by the adapter (ticket 22);
// - a node has no Type badge, and the room's Cards are drawn as today (no
//   Send state);
// - writes are not adapted: Settle and Un-settle are disabled with "behind:
//   Settle after its Release", and nothing is sent.
//
// Ticket 36: a body is stored and read only under a protocol the page
// verified for the daemon that answered it. A daemon restarted on another
// protocol while the page is open (the fixture drops the page's connections
// and the box answers another protocol from then on) makes the page ask
// `hello` again before any view fetches: it adapts, or says "needs a
// Release", and stores no snapshot under the wrong protocol; an answer that
// crossed the break is asked again. A snapshot whose body is not of its
// protocol (as a page before this ticket stored one) is deleted and fetched
// again: the page never stays blank on it.
//
// The world is the effort page's (`fixtures/effort/world.ts`): `chrome`
// working with its decision room 04 and a build ticket, `merged` Finished
// with Settle offered, `stored` settled.

import type { Page, Request } from "@playwright/test";
import type { Home } from "../../web/src/generated/Home.ts";
import {
  BOX,
  expect,
  openPaired,
  plantSnapshot,
  readStore,
  type SeedSnapshot,
  type TestEnvironment,
  test,
} from "./fixture.ts";
import { CHROME, effortWorld, MERGED, STORED } from "./fixtures/effort/world.ts";
import { speak } from "./fixtures/environments/routes.ts";
import { home1, speakProtocol1 } from "./fixtures/protocol/one.ts";

const world = effortWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

/** What a disabled Settle or Un-settle says on a protocol-1 Environment. */
const BEHIND = "behind: Settle after its Release";

const sidebar = (page: Page) => page.locator("nav[data-sidebar]");
const home = (page: Page) => page.locator('main[data-view="home"]');
const effortPage = (page: Page) => page.locator('main[data-view="effort"]');

const state = (page: Page) =>
  sidebar(page).locator(`[data-sidebar-environment="${BOX}"] [data-environment-state]`);

/** The box's home snapshots in the page's store: each one's protocol, and whose shape its body has. */
async function homeSnapshots(page: Page): Promise<{ protocol: unknown; shape: 1 | 2 | null }[]> {
  const rows = await readStore(page, "snapshots");
  return rows
    .filter((row) => row.environment === BOX && row.route === "home")
    .map((row) => {
      const keys = Object.keys((row.body ?? {}) as object);
      const shape = keys.includes("archive") ? 1 : keys.includes("settled") ? 2 : null;
      return { protocol: row.protocol, shape };
    });
}

/** The `hello`s that reached `environment`'s daemon. */
function hellos(environment: TestEnvironment): number {
  return environment
    .passed()
    .filter((entry) => entry.method === "GET" && entry.url === "/api/hello" && entry.status === 200)
    .length;
}

/** The `home` reads that reached `environment`'s daemon. */
function homes(environment: TestEnvironment): number {
  return environment.passed().filter((entry) => entry.method === "GET" && entry.url === "/api/home")
    .length;
}

/**
 * The page's own reads of `environment`'s `home` once its open stream has
 * ended; `null` while the stream is open. Counted in the page, not at the
 * daemon: a read the page began before the break may reach the daemon after
 * it, sent again by Chromium when its connection dropped.
 */
function homesSinceBreak(page: Page, environment: TestEnvironment): () => number | null {
  let reads: number | null = null;
  const ended = (request: Request): void => {
    if (request.url().startsWith(`${environment.address}/api/events?`)) reads ??= 0;
  };
  page.on("requestfinished", ended);
  page.on("requestfailed", ended);
  page.on("request", (request) => {
    const home = request.method() === "GET" && request.url() === `${environment.address}/api/home`;
    if (home && reads !== null) reads++;
  });
  return () => reads;
}

/** Collects the page's uncaught errors: a view that threw on a body it could not read. */
function uncaught(page: Page): string[] {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  return errors;
}

/** Opens home on the box at protocol 2 and waits for its card, its stream and its snapshot. */
async function openHomeAtProtocol2(page: Page, site: string, box: TestEnvironment): Promise<void> {
  await openPaired(page, site, "/", [box]);
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect
    .poll(() => box.passed().some((e) => e.url.startsWith("/api/events?") && e.status === 200))
    .toBe(true);
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 2, shape: 2 }]);
  expect(hellos(box)).toBe(1);
}

test("a daemon restarted on protocol 1 under an open page: hello is asked again, home adapts, and no snapshot is stored under protocol 2", async ({
  page,
  site,
  box,
}) => {
  const errors = uncaught(page);
  await openHomeAtProtocol2(page, site, box);

  // The restart: the stream breaks and comes back by itself, no request fails.
  await speakProtocol1(page, box);
  await box.dropConnections();

  await expect.poll(() => hellos(box)).toBe(2);
  await expect(
    sidebar(page).locator(`[data-sidebar-environment="${BOX}"] [data-environment-behind]`),
  ).toHaveText("behind");
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 1, shape: 1 }]);
  // Home is read through the adapter: protocol 1's basename title.
  const card = home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`);
  await expect(card).toHaveAttribute("aria-label", "orchard · rate limiter");
  expect(errors).toEqual([]);
});

test("a daemon restarted on a protocol the page does not speak: needs a Release, and no view fetches", async ({
  page,
  site,
  box,
}) => {
  const errors = uncaught(page);
  await openHomeAtProtocol2(page, site, box);
  const homesRead = homesSinceBreak(page, box);

  await speak(page, box, { protocol: 999 });
  await box.dropConnections();

  await expect(state(page)).toHaveAttribute("data-environment-state", "needs-release");
  expect(hellos(box)).toBeGreaterThanOrEqual(2);
  // Its last known state stays, under the protocol it came under; nothing was fetched.
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect.poll(homesRead).toBe(0);
  expect(await homeSnapshots(page)).toEqual([{ protocol: 2, shape: 2 }]);
  expect(errors).toEqual([]);
});

test("an answer that crossed the restart is asked again under the new hello, never stored under the old one", async ({
  page,
  site,
  box,
}) => {
  const errors = uncaught(page);
  // The first `home` is held on its way back: asked of the protocol-2 daemon,
  // answered (in protocol 1's shape) only after the restart.
  let release = (): void => undefined;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let holding = false;
  await page.route(
    (url) => url.origin === box.address && url.pathname === "/api/home",
    async (route) => {
      if (holding) return route.fallback();
      holding = true;
      const response = await route.fetch();
      const body = (await response.json()) as Home;
      await held;
      await route.fulfill({ response, json: home1(body) });
    },
  );
  // The stream's second ticket is held too. The page asks for it only once
  // it knows its stream broke, and while it is held no reopened stream makes
  // the views fetch again: what is stored is the held answer's own outcome.
  let ticketAsked = (): void => undefined;
  const asked = new Promise<void>((resolve) => {
    ticketAsked = resolve;
  });
  let releaseTicket = (): void => undefined;
  const ticketHeld = new Promise<void>((resolve) => {
    releaseTicket = resolve;
  });
  let tickets = 0;
  await page.route(
    (url) => url.origin === box.address && url.pathname === "/api/events-ticket",
    async (route) => {
      if (route.request().method() !== "POST" || tickets++ === 0) return route.fallback();
      ticketAsked();
      await ticketHeld;
      await route.fallback();
    },
  );
  await openPaired(page, site, "/", [box]);
  await expect
    .poll(() => box.passed().some((e) => e.url.startsWith("/api/events?") && e.status === 200))
    .toBe(true);
  expect(hellos(box)).toBe(1);
  expect(await homeSnapshots(page)).toEqual([]);

  await speakProtocol1(page, box);
  await box.dropConnections();
  await asked;
  release();

  // Asked again under a new hello, and stored under it: never the held answer under protocol 2.
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 1, shape: 1 }]);
  // Three reads: the held one, the same asked again under the new hello, and
  // the one more the first stream's `ready` queued behind it. Two would be
  // the held answer taken as it came.
  await expect.poll(() => homes(box)).toBe(3);
  expect(hellos(box)).toBe(2);
  expect(await homeSnapshots(page)).toEqual([{ protocol: 1, shape: 1 }]);
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  releaseTicket();
  expect(errors).toEqual([]);
});

test("an answer that crossed a failed request is not stored: the Environment went offline meanwhile", async ({
  page,
  site,
  box,
}) => {
  // The first `home` is held on its way back, as above.
  let release = (): void => undefined;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let holding = false;
  await page.route(
    (url) => url.origin === box.address && url.pathname === "/api/home",
    async (route) => {
      if (holding) return route.fallback();
      holding = true;
      const response = await route.fetch();
      const body = (await response.json()) as Home;
      await held;
      await route.fulfill({ response, json: home1(body) });
    },
  );
  await openPaired(page, site, "/", [box]);
  await expect
    .poll(() => box.passed().some((e) => e.url.startsWith("/api/events?") && e.status === 200))
    .toBe(true);

  // The daemon goes: a request of the page's fails (a proxy's 502, no stream
  // break heard first), and what comes back speaks no protocol of the page's.
  await speak(page, box, { protocol: 999 });
  await page.route(
    (url) => url.origin === box.address && url.pathname === "/api/presence",
    (route) => route.fulfill({ status: 502, contentType: "text/plain", body: "Bad Gateway\n" }),
  );
  await page.evaluate(() => {
    const { document } = globalThis as unknown as {
      document: { dispatchEvent(event: Event): boolean };
    };
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await expect(state(page)).not.toHaveAttribute("data-environment-state", "live");

  const answered = page.waitForResponse((r) => r.url() === `${box.address}/api/home`);
  release();
  await answered;
  await expect(state(page)).toHaveAttribute("data-environment-state", "needs-release");
  expect(await homeSnapshots(page)).toEqual([]);
});

/** A home snapshot of the box, stored at protocol `protocol` with `body`. */
function planted(protocol: number, body: unknown): SeedSnapshot {
  return { environment: BOX, route: "home", params: "[{},{}]", protocol, body, at: 1 };
}

test("a planted snapshot, a protocol-2 home tagged protocol 1, is deleted and home renders after a fetch", async ({
  page,
  site,
  box,
}) => {
  // What a page before ticket 36 stored when its daemon went from 1 to 2 under it.
  const poisoned: Home = {
    now: 1,
    environment: BOX,
    efforts: [],
    broken: [],
    settled: [],
    sidebarFolded: false,
  };
  const errors = uncaught(page);
  await openPaired(page, site, "/", [box], { snapshots: [planted(1, poisoned)] });
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 2, shape: 2 }]);
  // Its adapter threw on it: caught, and the snapshot deleted, not left to an uncaught error.
  expect(errors).toEqual([]);
});

test("the same planted snapshot with its Environment offline is deleted, and the page draws", async ({
  page,
  site,
  box,
}) => {
  const poisoned: Home = {
    now: 1,
    environment: BOX,
    efforts: [],
    broken: [],
    settled: [],
    sidebarFolded: false,
  };
  const errors = uncaught(page);
  await box.stop();
  await openPaired(page, site, "/", [box], { snapshots: [planted(1, poisoned)] });
  await expect.poll(() => homeSnapshots(page)).toEqual([]);
  await expect(home(page)).toBeVisible();
  expect(errors).toEqual([]);
});

/** The page's reads of the box's `home`: let through, or held back while `hold`s. */
interface HomeGate {
  /** Holds every read asked from now on; answers the last one let through, once it is answered. */
  hold(): Promise<Home>;
  /** Lets the held reads through, and each one after them. */
  release(): void;
}

/** Puts a gate, open, on the page's reads of `box`'s `home`: before the page opens, so it sees each. */
async function gateHome(page: Page, box: TestEnvironment): Promise<HomeGate> {
  const passed: Request[] = [];
  let held: Promise<void> | null = null;
  let release = (): void => undefined;
  await page.route(
    (url) => url.origin === box.address && url.pathname === "/api/home",
    async (route) => {
      if (held !== null) await held;
      passed.push(route.request());
      await route.fallback();
    },
  );
  return {
    async hold() {
      held = new Promise<void>((resolve) => {
        release = () => {
          held = null;
          resolve();
        };
      });
      for (const request of [...passed].reverse()) {
        // `null`: a load of the page aborted it.
        const response = await request.response();
        if (response !== null) return (await response.json()) as Home;
      }
      throw new Error("the page read no home of the box");
    },
    release: () => release(),
  };
}

/**
 * Leaves in the store a home snapshot the Home view cannot read: the box's
 * own, without its lists, under protocol 2. (This page reads a whole
 * protocol-1 home tagged protocol 2 without throwing; the published
 * protocol-1 page threw on a protocol-2 one, "nextForYou is not iterable".)
 * `gate` holds the live `home` back first, so the next load draws the
 * snapshot first; and it is planted only once the page has stored the last
 * answer let through, which would otherwise land over it (the page reads home
 * again on its stream's `ready`, and stores each answer).
 */
async function poisonHome(page: Page, gate: HomeGate): Promise<void> {
  const last = await gate.hold();
  const stored = async (): Promise<Home | undefined> =>
    (await readStore(page, "snapshots")).find((r) => r.environment === BOX && r.route === "home")
      ?.body as Home | undefined;
  await expect.poll(async () => (await stored())?.now).toBe(last.now);
  const { now, environment } = last;
  await plantSnapshot(page, planted(2, { now, environment }));
  expect(await homeSnapshots(page)).toEqual([{ protocol: 2, shape: null }]);
}

test("a snapshot its view cannot read is deleted, and home renders after a fetch", async ({
  page,
  site,
  box,
}) => {
  const gate = await gateHome(page, box);
  await openHomeAtProtocol2(page, site, box);
  await poisonHome(page, gate);
  const threw = page.waitForEvent("pageerror");
  await page.reload();
  // The view threw on it: the page deletes it and loads again without it
  // (the next test reads the store then), and the live home draws.
  await threw;
  gate.release();
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 2, shape: 2 }]);
});

test("the same unreadable snapshot with its Environment offline: the page draws, never blank", async ({
  page,
  site,
  box,
}) => {
  const gate = await gateHome(page, box);
  await openHomeAtProtocol2(page, site, box);
  await poisonHome(page, gate);
  await box.stop();
  const threw = page.waitForEvent("pageerror");
  await page.reload();
  await threw;
  // Loaded again without it: the store read waits out that load.
  await expect(home(page)).toBeVisible();
  expect(await homeSnapshots(page)).toEqual([]);
  await expect(sidebar(page).locator(`[data-sidebar-environment="${BOX}"]`)).toBeVisible();
});

test("a second unreadable snapshot within the minute is deleted, and the page is not loaded again for it", async ({
  page,
  site,
  box,
}) => {
  const gate = await gateHome(page, box);
  await openHomeAtProtocol2(page, site, box);
  await poisonHome(page, gate);
  let threw = page.waitForEvent("pageerror");
  await page.reload();
  await threw;
  gate.release();
  // Loaded again once, by itself.
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect.poll(() => homeSnapshots(page)).toEqual([{ protocol: 2, shape: 2 }]);

  // Again at once, as a view that throws on every body would have it: no loop of loads.
  await poisonHome(page, gate);
  let loads = 0;
  page.on("load", () => loads++);
  threw = page.waitForEvent("pageerror");
  await page.reload();
  await threw;
  await expect.poll(() => homeSnapshots(page)).toEqual([]);
  expect(loads).toBe(1);
  await expect(home(page)).toHaveCount(0);
  // The next load, Bernardo's, draws: the snapshot is gone.
  gate.release();
  await page.reload();
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  expect(loads).toBe(2);
});

test("home renders through the adapter: the efforts, and the Settled shelf from the archive list", async ({
  page,
  site,
  box,
}) => {
  await speakProtocol1(page, box);
  const served = page.waitForResponse(
    (r) => r.url() === `${box.address}/api/home` && r.status() === 200,
  );
  await openPaired(page, site, "/", [box]);
  const body = (await (await served).json()) as Record<string, unknown>;
  // The page was served protocol 1's shape.
  expect(Object.keys(body)).toContain("archive");
  expect(Object.keys(body)).not.toContain("settled");
  expect(Object.keys(body)).toContain("nextForYou");

  const line = sidebar(page).locator(`[data-sidebar-environment="${BOX}"]`);
  await expect(line.locator("[data-environment-state]")).toHaveAttribute(
    "data-environment-state",
    "live",
  );
  await expect(line.locator("[data-environment-behind]")).toHaveText("behind");
  await expect(home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`)).toBeVisible();
  await expect(home(page).locator(`[data-home-effort="${BOX}/${MERGED}"]`)).toBeVisible();
  // Protocol 1 names an effort by its basename `title` (no Project, no
  // effort name): the adapter shows it as it is, joined to its `open`
  // title (ticket 23).
  const chrome = (body.efforts as { effort: string; title: string }[]).find(
    (c) => c.effort === CHROME,
  );
  expect(chrome).toMatchObject({ title: "orchard", subtitle: "rate limiter" });
  expect(Object.keys(chrome ?? {})).not.toContain("name");
  expect(Object.keys(chrome ?? {})).not.toContain("project");
  // Its card: the basename beside the folder mark in its eyebrow, its `open` title the heading.
  const card = home(page).locator(`[data-home-effort="${BOX}/${CHROME}"]`);
  await expect(card).toHaveAttribute("aria-label", "orchard · rate limiter");
  await expect(card.locator("[data-home-eyebrow]")).toHaveText("orchard");
  await expect(card.locator("[data-home-eyebrow] [data-project-mark]")).toHaveAttribute(
    "data-project-mark",
    "folder",
  );
  await expect(card.locator("[data-home-open]")).toHaveText("rate limiter");
  // The adapter drops Next for you: the Sidebar draws none, and each card holds its own items.
  await expect(page.locator("[data-next-for-you], [data-next-item]")).toHaveCount(0);

  const toggle = home(page).locator("[data-home-settled-toggle]");
  await expect(toggle.locator("[data-count]")).toHaveAttribute("data-count", "1");
  await toggle.click();
  await expect(home(page).locator(`[data-home-settled="${BOX}/${STORED}"]`)).toBeVisible();
  const shelf = sidebar(page).locator("[data-sidebar-settled-shelf]");
  await shelf.click();
  await expect(sidebar(page).locator(`[data-sidebar-settled="${BOX}/${STORED}"]`)).toBeVisible();
});

test("the control: at protocol 2 the same effort draws its Type badges, and Settle is offered", async ({
  page,
  site,
  box,
}) => {
  await openPaired(page, site, `/e/${BOX}/${CHROME}`, [box]);
  const view = effortPage(page);
  await expect(view.locator('[data-node="build:01"] [data-type-badge]').first()).toBeVisible();
  await page.goto(`${site}/e/${BOX}/${MERGED}`);
  const settle = effortPage(page).locator('[data-banner="merged"] [data-banner-action="settle"]');
  await expect(settle).toBeEnabled();
  await expect(effortPage(page).locator("[data-banner-behind]")).toHaveCount(0);
});

test("an effort renders through the adapter: no Type badge, and its room's Cards as today", async ({
  page,
  site,
  box,
}) => {
  await speakProtocol1(page, box);
  await openPaired(page, site, `/e/${BOX}/${CHROME}`, [box]);
  const view = effortPage(page);
  await expect(view).toHaveAttribute("data-effort", CHROME);
  await expect(view.locator('[data-node="decision:04"]').first()).toBeVisible();
  await expect(view.locator('[data-node="build:01"]').first()).toBeVisible();
  await expect(view.locator("[data-type-badge]")).toHaveCount(0);
  // Its crumb: the folder mark, then its basename title as it is.
  const crumb = page.getByRole("navigation", { name: "Breadcrumbs" }).getByRole("listitem").last();
  await expect(crumb).toHaveText("orchard · rate limiter");
  await expect(crumb.locator("[data-project-mark]")).toHaveAttribute("data-project-mark", "folder");

  await page.goto(`${site}/e/${BOX}/${CHROME}/rooms/04`);
  const room = page.locator('[data-view="room"]');
  await expect(room.locator("[data-card]").first()).toBeVisible();
  await expect(room.locator('[data-option-mark-tag="sent"]')).toHaveCount(0);
  await expect(room.locator("[data-card-continued]")).toHaveCount(0);
});

test("Settle and Un-settle are disabled with their reason, and nothing is sent", async ({
  page,
  site,
  box,
}) => {
  await speakProtocol1(page, box);
  await openPaired(page, site, `/e/${BOX}/${MERGED}`, [box]);
  const merged = effortPage(page).locator('[data-banner="merged"]');
  const settle = merged.locator('[data-banner-action="settle"]');
  await expect(settle).toBeVisible();
  await expect(settle).toBeDisabled();
  await expect(settle).toHaveAttribute("title", BEHIND);
  await expect(merged.locator('[data-banner-behind="settle"]')).toHaveText(BEHIND);

  // A settled effort's line, from protocol 1's `archived` flag.
  await page.goto(`${site}/e/${BOX}/${STORED}`);
  const line = effortPage(page).locator('[data-effort-settled="settled"]');
  await expect(line).toContainText("On the Settled shelf since");
  const unsettle = line.locator('[data-banner-action="unsettle"]');
  await expect(unsettle).toBeDisabled();
  await expect(unsettle).toHaveAttribute("title", BEHIND);
  await expect(line.locator('[data-banner-behind="unsettle"]')).toHaveText(BEHIND);

  const posts = box.passed().filter((p) => p.method === "POST");
  expect(posts.map((p) => p.url).filter((url) => /settle|archive/.test(url))).toEqual([]);
});
