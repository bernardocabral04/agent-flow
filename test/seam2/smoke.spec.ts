// Seam 2's smoke spec (ticket 69): the page's plumbing against two
// test-instance daemons, through the fixture's support (`fixture.ts`,
// `whois.ts`, `fake-t3.ts`, `global-setup.ts`). It finds the routed view by
// its `data-view` and reads the browser store through IndexedDB; what reached
// each daemon it reads from the fixture's stand-in for `tailscale serve`.

import type { Page } from "@playwright/test";
import {
  ALPHA,
  BETA,
  BOX,
  decodeProof,
  expect,
  MAC,
  openPaired,
  type Passed,
  readStore,
  T3_TOKEN,
  type TestEnvironment,
  test,
} from "./fixture.ts";
import { ALLOWED_DEVICE } from "./whois.ts";

/** The few page globals these tests touch (the test tree compiles without the DOM library). */
interface PageGlobals {
  document: {
    documentElement: { getAttribute(name: string): string | null };
    body: unknown;
    querySelectorAll(selector: string): Iterable<{ getAttribute(name: string): string | null }>;
    dispatchEvent(event: Event): boolean;
  };
  localStorage: { setItem(key: string, value: string): void };
  requestAnimationFrame(callback: () => void): number;
  MutationObserver: new (
    callback: () => void,
  ) => { observe(target: unknown, options: object): void; disconnect(): void };
}

/** The routes a ticket opens instead of a proof. */
const TICKET_PATHS = ["/api/events?"];

/** Requests that reached `environment`'s daemon at `path` (no preflights). */
function reached(environment: TestEnvironment, path: string): Passed[] {
  return environment
    .passed()
    .filter((entry) => entry.method !== "OPTIONS" && entry.url.split("?")[0] === path);
}

/** Waits until `environment`'s event stream is open: `events` answered 200. */
async function streamOpen(environment: TestEnvironment): Promise<void> {
  await expect
    .poll(() => reached(environment, "/api/events").some((entry) => entry.status === 200))
    .toBe(true);
}

/** The presence bodies `environment` got, in order. */
function presences(environment: TestEnvironment): { effort: string | null; visible: boolean }[] {
  return reached(environment, "/api/presence").map((entry) => JSON.parse(entry.body));
}

/** The page's requests still in flight, its event streams aside (they stay open). */
function inFlight(page: Page): () => number {
  const open = new Set<unknown>();
  page.on("request", (request) => {
    if (!request.url().includes("/api/events?")) open.add(request);
  });
  page.on("requestfinished", (request) => open.delete(request));
  page.on("requestfailed", (request) => open.delete(request));
  return () => open.size;
}

/**
 * Waits until every request the page sent has come back: a clock jump past
 * their timeout would abort them, and the page would count the Environment
 * offline and connect again.
 */
async function settle(pending: () => number): Promise<void> {
  await expect.poll(pending).toBe(0);
}

/** Makes the page hidden or visible, as a tab switch would. */
async function setVisible(page: Page, visible: boolean): Promise<void> {
  await page.evaluate(
    (state) => {
      const { document } = globalThis as unknown as PageGlobals;
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
      document.dispatchEvent(new Event("visibilitychange"));
    },
    visible ? "visible" : "hidden",
  );
}

test("the page starts paired: a signed request reaches each daemon, and hello is asked once per Environment", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/", [box, mac]);
  await streamOpen(box);
  await streamOpen(mac);

  for (const environment of [box, mac]) {
    const hellos = reached(environment, "/api/hello");
    expect(hellos).toHaveLength(1);
    expect(hellos[0]?.status).toBe(200);
    expect(reached(environment, "/api/events-ticket")[0]?.status).toBe(200);
    // The gate asked whois about the device serve forwarded.
    expect(environment.whois.asked()).toContain(ALLOWED_DEVICE.ip);
    // The fake T3 took the daemon's reach, with the token the `t3` fake issued.
    // The reach starts with the daemon, apart from the page: wait for it.
    await expect
      .poll(() => environment.t3.handshakes()[0]?.authorization)
      .toBe(`Bearer ${T3_TOKEN}`);
  }
});

test("every request carries a DPoP proof with htm, htu, iat and a jti never used before", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
  await streamOpen(box);
  await streamOpen(mac);

  const seen = new Set<string>();
  let signed = 0;
  for (const environment of [box, mac]) {
    for (const entry of environment.passed()) {
      if (entry.method === "OPTIONS") continue;
      if (TICKET_PATHS.some((path) => entry.url.startsWith(path))) {
        expect(entry.headers.dpop).toBeUndefined();
        continue;
      }
      const dpop = entry.headers.dpop;
      expect(typeof dpop, `${entry.method} ${entry.url} carries a DPoP header`).toBe("string");
      const { header, claims } = decodeProof(dpop as string);
      expect(header).toEqual({ typ: "dpop+jwt", alg: "ES256", jwk: environment.device.publicJwk });
      expect(claims.htm).toBe(entry.method);
      expect(claims.htu).toBe(`${environment.address}${entry.url.split("?")[0]}`);
      expect(Math.abs((claims.iat as number) - Date.now() / 1000)).toBeLessThan(60);
      expect(seen.has(claims.jti as string), "a jti is never used twice").toBe(false);
      seen.add(claims.jti as string);
      expect(entry.status, `${entry.method} ${entry.url} passed the device session`).not.toBe(401);
      signed++;
    }
  }
  // hello, events-ticket and presence on each, at least.
  expect(signed).toBeGreaterThanOrEqual(6);
});

test("presence is renewed on each visibility change and every 30 s while the page is visible", async ({
  page,
  site,
  box,
  mac,
}) => {
  // The page's clock starts 30 s behind the daemons' and jumps 61 s in all, so
  // every proof's iat stays within their 60 s skew. `fastForward` fires each
  // due timer once at the jump's end, as a page woken from a long sleep would.
  const pending = inFlight(page);
  await page.clock.install({ time: Date.now() - 30_000 });
  await openPaired(page, site, `/e/${BOX}/${ALPHA}`, [box, mac]);
  await streamOpen(box);
  await expect.poll(() => presences(box).length).toBeGreaterThan(0);
  await expect.poll(() => presences(mac).length).toBeGreaterThan(0);
  // The box hears its effort; the Mac hears none of its own.
  expect(presences(box).at(-1)).toEqual({ effort: ALPHA, visible: true });
  expect(presences(mac).at(-1)).toEqual({ effort: null, visible: true });

  let count = presences(box).length;
  await setVisible(page, false);
  await expect.poll(() => presences(box).length).toBe(count + 1);
  expect(presences(box).at(-1)).toEqual({ effort: ALPHA, visible: false });

  // Hidden, no renewal comes with time: once visible again, the only renewal
  // since is the visibility change's (a hidden one would be sent first).
  count = presences(box).length;
  await settle(pending);
  await page.clock.fastForward(31_000);
  await setVisible(page, true);
  await expect.poll(() => presences(box).at(-1)?.visible).toBe(true);
  await settle(pending);
  expect(presences(box).slice(count)).toEqual([{ effort: ALPHA, visible: true }]);

  count = presences(box).length;
  await page.clock.fastForward(30_000);
  await expect.poll(() => presences(box).length).toBe(count + 1);
  expect(presences(box).at(-1)).toEqual({ effort: ALPHA, visible: true });
});

test("a snapshot under a protocol the page no longer speaks is deleted and fetched again", async ({
  page,
  site,
  box,
  mac,
}) => {
  const stale = {
    environment: BOX,
    route: "home",
    params: "[{},{}]",
    protocol: 999,
    body: { stale: true },
    at: 1,
  };
  await openPaired(page, site, "/settings", [box, mac], { snapshots: [stale] });
  await expect
    .poll(async () => {
      const rows = await readStore(page, "snapshots");
      return rows
        .filter((row) => row.environment === BOX && row.route === "home")
        .map((row) => row.protocol);
    })
    .toEqual([2]);
  const homes = reached(box, "/api/home");
  expect(homes.length).toBeGreaterThanOrEqual(1);
  expect(homes[0]?.status).toBe(200);
  const [snapshot] = (await readStore(page, "snapshots")).filter(
    (row) => row.environment === BOX && row.route === "home",
  );
  expect(snapshot?.body).not.toEqual({ stale: true });
});

test.describe("a 401", () => {
  test.use({ macOptions: { paired: false } });

  test("clears that Environment's key, session, snapshots and prepared answers, and marks it pair again", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const snapshot = (environment: string) => ({
      environment,
      route: "home",
      params: "[{},{}]",
      protocol: 2,
      // A home the views can read: one they cannot is deleted (ticket 36).
      body: { now: 1, environment, efforts: [], broken: [], settled: [], sidebarFolded: false },
      at: 1,
    });
    const prepared = (environment: string, effort: string) => ({
      environment,
      effort,
      ask: "1",
      route: "ask-answer",
      body: { choice: "a" },
      preparedAt: 1,
    });
    await openPaired(page, site, "/settings", [box, mac], {
      snapshots: [snapshot(BOX), snapshot(MAC)],
      prepared: [prepared(BOX, ALPHA), prepared(MAC, BETA)],
    });
    await expect
      .poll(
        async () => (await readStore(page, "environments")).find((row) => row.id === MAC)?.state,
      )
      .toBe("pair-again");
    expect(reached(mac, "/api/hello")[0]?.status).toBe(401);

    const keys = await readStore(page, "keys");
    expect(keys.map((row) => row.environment)).toEqual([BOX]);
    // The box's key stayed non-extractable.
    expect(keys[0]?.privateKey).toEqual({ cryptoKey: "private", extractable: false });
    // Only the box's are left: its home, and whatever else the page read of it since.
    const left = (await readStore(page, "snapshots")).map((row) => row.environment);
    expect([...new Set(left)]).toEqual([BOX]);
    expect((await readStore(page, "prepared")).map((row) => row.environment)).toEqual([BOX]);
    const box_ = (await readStore(page, "environments")).find((row) => row.id === BOX);
    expect(box_?.state).toBe("paired");
  });
});

test("an Offline environment holds up no other: the box comes online while the Mac never answers", async ({
  page,
  site,
  box,
  mac,
}) => {
  // The Mac's address takes each request and answers none, so its hello waits
  // out the page's whole timeout (10 s); it is listed first, so a page that
  // reached its Environments one after another would hold the box behind it.
  mac.goSilent();
  await openPaired(page, site, "/", [mac, box]);
  await expect
    .poll(() => reached(box, "/api/events").some((entry) => entry.status === 200), {
      timeout: 5_000,
    })
    .toBe(true);
  expect(reached(box, "/api/hello")[0]?.status).toBe(200);
  // The Mac was asked, and is still unanswered.
  expect(mac.passed().length).toBeGreaterThan(0);
  expect(mac.passed().every((entry) => entry.status === 0)).toBe(true);
});

test.describe("the router", () => {
  test.use({ boxIsDefault: true });

  test("/e/<effort> opens the box's effort; /e/<environment>/<effort> opens the named one", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openPaired(page, site, `/e/${ALPHA}`, [mac, box]);
    await expect(page.locator(`[data-view="effort"]`)).toHaveAttribute("data-environment", BOX);
    await expect(page.locator(`[data-view="effort"]`)).toHaveAttribute("data-effort", ALPHA);

    await page.goto(`${site}/e/${MAC}/${BETA}`);
    await expect(page.locator(`[data-view="effort"]`)).toHaveAttribute("data-environment", MAC);
    await expect(page.locator(`[data-view="effort"]`)).toHaveAttribute("data-effort", BETA);

    // An Environment this device never paired with: how to pair.
    await page.goto(`${site}/e/env-elsewhere/${BETA}`);
    await expect(page.locator(`[data-view="environments"]`)).toHaveCount(1);
  });
});

test("the stored theme is on <html> and its theme-color meta before the first paint", async ({
  page,
  site,
}, testInfo) => {
  const other = testInfo.project.use.colorScheme === "dark" ? "light" : "dark";
  const scripts: { status: number; type: string | undefined }[] = [];
  page.on("response", (response) => {
    if (new URL(response.url()).pathname === "/theme.js") {
      scripts.push({ status: response.status(), type: response.headers()["content-type"] });
    }
  });
  await page.addInitScript((theme) => {
    const probe = globalThis as unknown as PageGlobals & {
      firstWrite?: { theme: string | null; body: boolean; metas: (string | null)[] };
      firstFrame?: { theme: string | null; metas: (string | null)[] };
    };
    const { document } = probe;
    const look = () => ({
      theme: document.documentElement.getAttribute("data-theme"),
      metas: [...document.querySelectorAll('meta[name="theme-color"]')].map((meta) =>
        meta.getAttribute("media"),
      ),
    });
    probe.localStorage.setItem("agent-flow:theme", theme);
    // The first write of data-theme, and whether <body> was parsed by then:
    // only a script in the head runs before it is (the bundle is deferred).
    const observer = new probe.MutationObserver(() => {
      probe.firstWrite = { ...look(), body: document.body !== null };
      observer.disconnect();
    });
    observer.observe(document, {
      subtree: true,
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    probe.requestAnimationFrame(() => {
      probe.firstFrame = look();
    });
  }, other);
  await page.goto(`${site}/settings`);
  const expected = {
    theme: other,
    // The dark meta first, then the light one (index.html's order).
    metas: other === "dark" ? ["all", "not all"] : ["not all", "all"],
  };
  // The classic /theme.js was served, as a script.
  await expect.poll(() => scripts).toEqual([{ status: 200, type: "text/javascript" }]);
  // It wrote the theme while the head was being parsed, before any paint.
  await expect
    .poll(() => page.evaluate(() => (globalThis as { firstWrite?: unknown }).firstWrite))
    .toEqual({ ...expected, body: false });
  await expect
    .poll(() => page.evaluate(() => (globalThis as { firstFrame?: unknown }).firstFrame))
    .toEqual(expected);
  // The bundle applies it again once the app runs, to the same result.
  await expect(page.locator('[data-view="settings"]')).toHaveCount(1);
  const now = await page.evaluate(() => {
    const { document } = globalThis as unknown as PageGlobals;
    return {
      theme: document.documentElement.getAttribute("data-theme"),
      metas: [...document.querySelectorAll('meta[name="theme-color"]')].map((meta) =>
        meta.getAttribute("media"),
      ),
    };
  });
  expect(now).toEqual(expected);
});
