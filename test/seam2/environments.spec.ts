// Why page.route: the daemons' home is the compiler's stub until ticket 47, so `home` reaches the real daemons and its lists are filled from typed fixtures (`fixtures/environments/routes.ts`).
//
// Seam 2, ticket 78: the Environments (ADR 0031, 0034; spec "Environments",
// "The shell"; User Stories 66 to 86) and the browser store (BST-7), against
// two test daemons, one of them stopped to stand for an Offline environment,
// in both colour schemes (VW-5).
//
// - The Sidebar's Environments: live, offline since …, "needs a Release",
//   "behind", this device's clock, pair again; the version; the paired
//   devices.
// - BST-7: an Offline environment's last state (with its sends disabled), a
//   prepared answer kept, the clearing after a 401, and a snapshot from an
//   older protocol dropped and fetched again. Sending a prepared answer is the
//   ask Card's (ticket 74): here it is kept, and cleared only by a 401 or
//   "Remove from this device".
// - "Remove from this device", and the Environment's efforts coming back as
//   they were, the Settled shelf included, when the device pairs again.
// - Ticket 27 (ADR 0042, 0050): a folded Environment is one line (chevron,
//   its Machine kind's icon, its name, a dot for its state, no version), the
//   dot's words its accessible name and tooltip; open, its version, "Agent
//   Flow on <name>" and that its icon comes from T3 Code; each Machine kind's
//   icon in the Sidebar, the panel, its page and the effort's page, `server`
//   for none; the icon kept offline after a reload (VW-4); a device's name
//   never broken inside a word, its chips and Revoke after it or wrapped
//   together; the same in the phone drawer.
//
// Elements are found by `data-*`: each Environment's line
// (`data-sidebar-environment`), its head (`data-environment-head`), dot
// (`data-environment-dot`) and icon (`data-environment-icon`), its state
// (`data-environment-state`, which stays in the page, hidden, folded), version
// (`data-environment-version`), toggle and panel, devices (`data-device`), the
// Sidebar's efforts (`data-sidebar-effort`) and Settled shelf
// (`data-sidebar-settled-shelf`, `data-sidebar-settled`).

import type { Locator, Page, Request } from "@playwright/test";
import {
  BOX,
  DEVICE_NAME,
  expect,
  MAC,
  openPaired,
  REDEEM_MS,
  readStore,
  type SeedSnapshot,
  type TestEnvironment,
  test,
} from "./fixture.ts";
import { CHROME, effortWorld } from "./fixtures/effort/world.ts";
import { onSite, pairedOn, pairLink } from "./fixtures/environments/pairing.ts";
import { serveDevices, serveHomes, speak, throughDaemon } from "./fixtures/environments/routes.ts";
import {
  ABANDONED,
  ALPHA,
  BETA,
  boxHome,
  emptyHome,
  GAMMA,
  LEGACY,
  macHome,
} from "./fixtures/shell/homes.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";
import { ALLOWED_DEVICE, UNLISTED_DEVICE } from "./whois.ts";

const sidebar = (page: Page) => page.locator("nav[data-sidebar]");
const line = (page: Page, id: string) =>
  sidebar(page).locator(`[data-sidebar-environment="${id}"]`);
const stateOf = (page: Page, id: string) => line(page, id).locator("[data-environment-state]");
const dotOf = (page: Page, id: string) => line(page, id).locator("[data-environment-dot]");

/** The folded dot of `id`: its look, and its words as its accessible name and tooltip. */
async function expectDot(page: Page, id: string, look: string, words: RegExp) {
  const dot = dotOf(page, id);
  await expect(dot.locator("[data-dot]")).toHaveAttribute("data-dot", look);
  await expect(dot).toHaveAttribute("role", "img");
  await expect(dot).toHaveAccessibleName(words);
  await expect(dot).toHaveAttribute("title", words);
  // No word beside it.
  await expect(dot).toHaveText("");
}
const effort = (page: Page, id: string, name: string) =>
  sidebar(page).locator(`[data-sidebar-effort="${id}/${name}"]`);

/** A home snapshot of `environment`, under `protocol`, holding `fill`'s lists. */
function homeSnapshot(
  environment: string,
  fill: (real: ReturnType<typeof emptyHome>) => ReturnType<typeof emptyHome>,
  protocol = 2,
): SeedSnapshot {
  const now = Date.now();
  return {
    environment,
    route: "home",
    params: "[{},{}]",
    protocol,
    body: fill(emptyHome(environment, now)),
    at: now,
  };
}

/** A devices snapshot of `environment`: this browser, and a phone. */
function devicesSnapshot(environment: TestEnvironment): SeedSnapshot {
  const now = Date.now();
  return {
    environment: environment.id,
    route: "devices",
    params: "[{},{}]",
    protocol: 2,
    body: {
      devices: [
        {
          device: environment.device.id,
          name: DEVICE_NAME,
          pairedAt: now,
          lastUsed: now,
          pushes: "off",
          current: true,
        },
        {
          device: "seam2-phone-0000000000000000000000000000000",
          name: "seam2-phone",
          pairedAt: now,
          lastUsed: now,
          pushes: "on",
          current: false,
        },
      ],
    },
    at: now,
  };
}

/** A prepared answer to ask "1" of `effortId` on `environment`. */
function preparedAnswer(environment: string, effortId: string) {
  return {
    environment,
    effort: effortId,
    ask: "1",
    route: "ask-answer",
    body: { option: "a" },
    preparedAt: Date.now(),
  };
}

/** Rows of a store that belong to `environment`. */
async function rowsOf(page: Page, store: string, environment: string): Promise<unknown[]> {
  return (await readStore(page, store)).filter(
    (row) => row.environment === environment || row.id === environment,
  );
}

test.describe("the Sidebar's Environments", () => {
  test("lists each with its state and version, and opens its paired devices", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, [
      [box, boxHome],
      [mac, macHome],
    ]);
    await openPaired(page, site, "/", [box, mac]);
    for (const id of [BOX, MAC]) {
      await expect(stateOf(page, id)).toHaveAttribute("data-environment-state", "live");
      // `hello`'s version replaces the catalog's "0.0.0".
      await expect(line(page, id).locator("[data-environment-version]")).toHaveText(/^\d+\.\d+/);
      await expect(line(page, id).locator("[data-environment-version]")).not.toHaveText("0.0.0");
      await expect(line(page, id).locator("[data-environment-behind]")).toHaveCount(0);
    }
    await expect(line(page, BOX).locator("[data-environment-open]")).toHaveText("The box");

    await line(page, BOX).locator("[data-environment-toggle]").click();
    const panel = line(page, BOX).locator(`[data-environment-panel="${BOX}"]`);
    await expect(panel.locator("[data-device]")).toHaveCount(1);
    await expect(panel.locator(`[data-device="${DEVICE_NAME}"] [data-device-current]`)).toHaveText(
      "this device",
    );
    await expect(panel.locator("[data-pair-another]")).toBeEnabled();
    await expect(panel.locator("[data-environment-remove]")).toBeVisible();

    // Its name opens its page, with the same panel.
    await line(page, BOX).locator("[data-environment-open]").click();
    await expect(page).toHaveURL(`${site}/environments/${BOX}/devices`);
    await expect(
      page.locator(`[data-view="devices"] [data-device="${DEVICE_NAME}"]`),
    ).toBeVisible();
  });

  test("one too old for the page is offline, needs a Release", async ({ page, site, box, mac }) => {
    await serveHomes(page, [[box, boxHome]]);
    await speak(page, box, { version: "9.9.9" });
    await speak(page, mac, { protocol: 999 });
    await openPaired(page, site, "/", [box, mac]);
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "needs-release");
    await expect(stateOf(page, MAC)).toHaveText("offline: needs a Release");
    await expectDot(
      page,
      MAC,
      "broken",
      /^offline: needs a Release: nothing is sent until it is back$/,
    );
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
    await expect(line(page, BOX).locator("[data-environment-behind]")).toHaveCount(0);
  });

  // "behind" on version (main's Decision on Q2): a Release older, by its
  // numbers, than the newest any paired Environment reported in `hello`. Its
  // other trigger, protocol N−1 (protocol 1 since the bump to 2), is
  // `protocol.spec.ts`'s.
  test("an Environment on an older Release than another works, and shows behind", async ({
    page,
    site,
    box,
    mac,
  }) => {
    // By numbers: 0.9.0 is older than 0.10.0, though it sorts after it as text.
    await speak(page, box, { version: "0.10.0" });
    await speak(page, mac, { version: "0.9.0" });
    await openPaired(page, site, "/", [box, mac]);
    await expect(line(page, BOX).locator("[data-environment-version]")).toHaveText("0.10.0");
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live");
    await expect(line(page, MAC).locator("[data-environment-behind]")).toHaveText("behind");
    await expect(line(page, BOX).locator("[data-environment-behind]")).toHaveCount(0);
    // Behind works: the live green, "behind" in its words.
    await expectDot(page, MAC, "live", /^live, behind: /);
    await expectDot(page, BOX, "live", /^live: it answers this device$/);
  });

  test("with nothing to compare with, no Environment is behind on version", async ({
    page,
    site,
    box,
  }) => {
    await speak(page, box, { version: "0.0.1" });
    await openPaired(page, site, "/", [box]);
    await expect(line(page, BOX).locator("[data-environment-version]")).toHaveText("0.0.1");
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
    await expect(line(page, BOX).locator("[data-environment-behind]")).toHaveCount(0);
  });

  test("a version that does not parse is never behind on version", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await speak(page, box, { version: "9.9.9" });
    await speak(page, mac, { version: "nightly" });
    await openPaired(page, site, "/", [box, mac]);
    await expect(line(page, MAC).locator("[data-environment-version]")).toHaveText("nightly");
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live");
    await expect(line(page, MAC).locator("[data-environment-behind]")).toHaveCount(0);
    await expect(line(page, BOX).locator("[data-environment-behind]")).toHaveCount(0);
  });

  test("an Environment to pair again is not counted: none is behind its version", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await speak(page, box, { version: "9.9.9" });
    await speak(page, mac, { version: "0.9.0" });
    await openPaired(page, site, "/", [box, mac]);
    await expect(line(page, MAC).locator("[data-environment-behind]")).toHaveText("behind");

    // The box revokes this browser: its next request is a 401, pair again.
    const revoked = box.run(["pair", "revoke", DEVICE_NAME]);
    expect(revoked.code, revoked.stderr).toBe(0);
    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "pair-again");
    await expectDot(page, BOX, "broken", /^pair again: /);
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live");
    await expect(line(page, MAC).locator("[data-environment-behind]")).toHaveCount(0);
  });

  test("a clock this far off is this device's clock: the Environment stays paired", async ({
    page,
    site,
    box,
  }) => {
    // Ten minutes behind: every proof's `iat` is past the daemon's 60 s.
    await page.clock.setFixedTime(new Date(Date.now() - 10 * 60_000));
    await openPaired(page, site, "/", [box]);
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "clock");
    await expectDot(page, BOX, "clock", /^this device's clock is off: .*daemon's clock/);
    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expect(line(page, BOX).locator("[data-environment-clock]")).toContainText(
      "from the daemon's clock",
    );
    expect(await rowsOf(page, "keys", BOX)).toHaveLength(1);
    expect(await rowsOf(page, "environments", BOX)).toEqual([
      expect.objectContaining({ state: "paired" }),
    ]);
  });
});

test("a device paired with no Environment sees how to pair", async ({ page, site }) => {
  await page.goto(`${site}/`);
  // Ticket 101: with none paired, "Pair this device", never "Pair another Environment".
  await expect(sidebar(page).locator("[data-environments-how]")).toHaveText("Pair this device");
  await expect(sidebar(page).locator("[data-environments-pair-another]")).toHaveCount(0);
  await sidebar(page).locator("[data-environments-how]").click();
  await expect(page).toHaveURL(`${site}/environments`);
  const view = page.locator('[data-view="environments"]');
  await expect(view.locator("[data-environments-none]")).toBeVisible();
  await expect(view.locator("[data-pair-how]")).toContainText("agent-flow pair");
  // A link to an Environment it has not paired with shows the same.
  await page.goto(`${site}/e/${BOX}/${ALPHA}`);
  await expect(page.locator('[data-view="environments"] [data-pair-how]')).toBeVisible();
});

// Ticket 101: with an Environment paired, the Sidebar keeps a way to pair
// another (an installed page has no address bar to reach it by).
test.describe("Pair another Environment", () => {
  /** `locator`'s box; a missing one fails, never measures as 0. */
  async function boxOf(locator: Locator) {
    const box = await locator.boundingBox();
    if (box === null) throw new Error(`no box for ${locator}`);
    return box;
  }

  /** `entry` starts at or below the bottom of `above`. */
  async function expectBelow(entry: Locator, above: Locator) {
    const over = await boxOf(above);
    expect((await boxOf(entry)).y).toBeGreaterThanOrEqual(over.y + over.height);
  }

  test("shows below the list, reaches how to pair, and stays below it once a second Environment pairs", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, [
      [box, boxHome],
      [mac, macHome],
    ]);
    await openPaired(page, site, "/", [box]);
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
    const another = sidebar(page).locator("[data-environments-pair-another]");
    await expect(another).toHaveText("Pair another Environment");
    await expect(sidebar(page).locator("[data-environments-how]")).toHaveCount(0);
    await expectBelow(another, line(page, BOX));

    // By keyboard, like every side item.
    await another.focus();
    await expect(another).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`${site}/environments`);
    await expect(page.locator('[data-view="environments"] [data-pair-how]')).toBeVisible();

    // Pairing the Mac from its link: both are listed, and the entry stays.
    await page.goto(onSite(site, pairLink(mac)));
    await page.locator("[data-pair-name]").fill("The Mac");
    await page.locator("[data-pair-submit]").click();
    // The redeem fsyncs before it answers: REDEEM_MS.
    await expect(page).toHaveURL(`${site}/`, { timeout: REDEEM_MS });
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live");
    await expect(another).toBeVisible();
    await expectBelow(another, line(page, MAC));
  });

  test.describe("on the phone", () => {
    test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

    test("the drawer shows it, 44 px tall, and it leads to how to pair", async ({
      page,
      site,
      box,
    }) => {
      await serveHomes(page, [[box, boxHome]]);
      await openPaired(page, site, "/", [box]);
      await page.locator("[data-menu-button]").click();
      const drawer = page.locator("[data-phone-menu]");
      const another = drawer.locator("nav[data-sidebar] [data-environments-pair-another]");
      await expect(another).toBeVisible();
      expect((await boxOf(another)).height).toBeGreaterThanOrEqual(44);
      await another.click();
      await expect(page).toHaveURL(`${site}/environments`);
      await expect(drawer).toBeHidden();
      await expect(page.locator('[data-view="environments"] [data-pair-how]')).toBeVisible();
    });
  });
});

test.describe("the browser store (BST-7)", () => {
  test("an Offline environment shows its last state, its sends disabled, until it is back", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, [
      [box, boxHome],
      [mac, macHome],
    ]);
    await openPaired(page, site, "/", [box, mac], {
      snapshots: [devicesSnapshot(mac)],
    });
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live");
    await expect(effort(page, MAC, BETA)).toBeVisible();
    // This device saw it live; now it is gone, and the page opens again.
    await expect
      .poll(() => rowsOf(page, "snapshots", MAC))
      .toContainEqual(expect.objectContaining({ route: "home" }));
    await mac.stop();
    await page.reload();
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "offline");
    await expect(stateOf(page, MAC).locator("[data-offline]")).toHaveText(/^offline since \S/);
    await expectDot(page, MAC, "offline", /^offline since \S.*: nothing is sent until it is back$/);
    await expect(effort(page, MAC, BETA)).toBeVisible();

    await line(page, MAC).locator("[data-environment-toggle]").click();
    const panel = line(page, MAC).locator(`[data-environment-panel="${MAC}"]`);
    await expect(panel.locator("[data-device]")).toHaveCount(2);
    await expect(panel.locator('[data-device="seam2-phone"] [data-device-revoke]')).toBeDisabled();
    await expect(panel.locator("[data-pair-another]")).toBeDisabled();

    await mac.restart();
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "live", {
      timeout: 30_000,
    });
    await expect(panel.locator("[data-pair-another]")).toBeEnabled();
  });

  test("a prepared answer is kept while offline; a 401 clears that Environment alone, in the page too", async ({
    page,
    site,
    box,
    mac,
  }) => {
    await serveHomes(page, [
      [box, boxHome],
      [mac, macHome],
    ]);
    await mac.stop();
    await openPaired(page, site, "/", [box, mac], {
      snapshots: [homeSnapshot(MAC, macHome)],
      prepared: [preparedAnswer(MAC, BETA), preparedAnswer(BOX, ALPHA)],
    });
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "offline");
    await expect(effort(page, BOX, ALPHA)).toBeVisible();

    // Kept, across a reload, while its Environment is offline.
    await page.reload();
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "offline");
    expect(await rowsOf(page, "prepared", MAC)).toEqual([
      expect.objectContaining({ effort: BETA, ask: "1", body: { option: "a" } }),
    ]);

    // The box revokes this browser: its next request is a 401.
    const revoked = box.run(["pair", "revoke", DEVICE_NAME]);
    expect(revoked.code, revoked.stderr).toBe(0);
    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "pair-again");
    // Gone from the page at once, with no reload: its efforts, its Settled shelf.
    await expect(effort(page, BOX, ALPHA)).toHaveCount(0);
    await expect(line(page, BOX).locator("[data-pair-how]")).toBeVisible();

    expect(await rowsOf(page, "keys", BOX)).toEqual([]);
    expect(await rowsOf(page, "snapshots", BOX)).toEqual([]);
    expect(await rowsOf(page, "prepared", BOX)).toEqual([]);
    expect(await rowsOf(page, "environments", BOX)).toEqual([
      expect.objectContaining({ state: "pair-again" }),
    ]);
    // The Mac is untouched: its key, its last state, its prepared answer.
    expect(await rowsOf(page, "keys", MAC)).toHaveLength(1);
    expect(await rowsOf(page, "snapshots", MAC)).not.toEqual([]);
    expect(await rowsOf(page, "prepared", MAC)).toHaveLength(1);
    await expect(effort(page, MAC, BETA)).toBeVisible();
  });

  // new: review S3.3: an answer still on its way when the 401 cleared the store writes nothing back
  test("a read answered after a 401 cleared its Environment puts nothing back in the store", async ({
    page,
    site,
    box,
  }) => {
    await serveHomes(page, [[box, boxHome]]);
    await openPaired(page, site, "/", [box]);
    await expect(effort(page, BOX, ALPHA)).toBeVisible();

    // From now on, the box answers its home at once, but the page gets the
    // answer only once the 401 below has cleared the box from the store.
    let release = (): void => undefined;
    const released = new Promise<void>((resolve) => {
      release = resolve;
    });
    // Each held request is tracked until it ends, and its end says whether
    // the answer reached the page. The page may abort one: a reload aborts
    // any home still in flight. An aborted one is no late answer.
    const held = new Map<Request, Promise<boolean>>();
    const aborted = new Set<Request>();
    page.on("requestfailed", (request) => aborted.add(request));
    await page.route(`${box.address}/api/home`, (route) => {
      const delivered = (async () => {
        const response = await route.fetch();
        await released;
        await route.fulfill({ response });
        return true;
      })().catch(() => false);
      held.set(route.request(), delivered);
      return delivered;
    });
    await page.reload();
    const live = (): Promise<boolean>[] =>
      [...held].filter(([request]) => !aborted.has(request)).map(([, delivered]) => delivered);
    await expect.poll(() => live().length).toBeGreaterThan(0);

    // The box revokes this browser: its next request (the devices) is a 401.
    const revoked = box.run(["pair", "revoke", DEVICE_NAME]);
    expect(revoked.code, revoked.stderr).toBe(0);
    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "pair-again");
    await expect.poll(() => rowsOf(page, "snapshots", BOX)).toEqual([]);

    // The held home lands now: nothing of the box comes back.
    release();
    // At least one held answer reached the page: otherwise nothing was late.
    expect(await Promise.all(live())).toContain(true);
    await page.waitForTimeout(1_000);
    expect(await rowsOf(page, "snapshots", BOX)).toEqual([]);
    expect(await rowsOf(page, "keys", BOX)).toEqual([]);
  });

  test("a snapshot from a protocol the page no longer speaks is dropped, and fetched again once online", async ({
    page,
    site,
    box,
  }) => {
    await serveHomes(page, [[box, boxHome]]);
    await box.stop();
    // Protocol 0: the Mac's lists under the box's name, never to be shown.
    await openPaired(page, site, "/", [box], { snapshots: [homeSnapshot(BOX, macHome, 0)] });
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "offline");
    await expect.poll(() => rowsOf(page, "snapshots", BOX)).toEqual([]);
    await expect(effort(page, BOX, BETA)).toHaveCount(0);

    await box.restart();
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live", {
      timeout: 30_000,
    });
    await expect(effort(page, BOX, ALPHA)).toBeVisible();
    await expect(effort(page, BOX, BETA)).toHaveCount(0);
    await expect
      .poll(async () =>
        (await rowsOf(page, "snapshots", BOX)).map((row) => (row as { route: string }).route),
      )
      .toContain("home");
    for (const row of await rowsOf(page, "snapshots", BOX)) {
      expect(row).toMatchObject({ protocol: 2 });
    }
  });
});

test("Remove from this device takes it off this browser only; pairing again brings its efforts back, the Settled shelf included", async ({
  page,
  site,
  box,
  mac,
}) => {
  await serveHomes(page, [
    [box, boxHome],
    [mac, macHome],
  ]);
  await openPaired(page, site, "/", [box, mac], {
    prepared: [preparedAnswer(BOX, ALPHA), preparedAnswer(MAC, BETA)],
  });
  await expect(effort(page, BOX, ALPHA)).toBeVisible();
  await expect(effort(page, BOX, GAMMA)).toBeVisible();
  expect(await rowsOf(page, "prepared", BOX)).toHaveLength(1);
  const shelf = sidebar(page).locator("[data-sidebar-settled-shelf]");
  await shelf.click();
  const settled = (id: string | null, name: string) =>
    sidebar(page).locator(`[data-sidebar-settled="${id}/${name}"]`);
  await expect(settled(BOX, ABANDONED)).toBeVisible();
  await expect(sidebar(page).locator(`[data-sidebar-settled$="/${LEGACY}"]`)).toBeVisible();
  const settledBefore = await sidebar(page).locator("[data-sidebar-settled]").count();
  // Let the box's snapshots land before removing it.
  await expect.poll(() => rowsOf(page, "snapshots", BOX)).not.toEqual([]);

  // By keyboard: focus moves to the confirm that replaces the button, and
  // back to the button on Cancel.
  await line(page, BOX).locator("[data-environment-toggle]").click();
  const remove = line(page, BOX).locator("[data-environment-remove]");
  const confirm = line(page, BOX).locator("[data-environment-remove-confirm]");
  await remove.focus();
  await page.keyboard.press("Enter");
  await expect(confirm).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(line(page, BOX).locator("[data-environment-remove-cancel]")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(remove).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(confirm).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(line(page, BOX)).toHaveCount(0);
  // Its line is gone: focus lands on the Sidebar's Environments.
  await expect(sidebar(page).locator("[data-sidebar-environments]")).toBeFocused();
  await expect(effort(page, BOX, ALPHA)).toHaveCount(0);
  await expect(sidebar(page).locator("[data-sidebar-settled]")).toHaveCount(0);
  await expect(effort(page, MAC, BETA)).toBeVisible();
  for (const store of ["environments", "keys", "snapshots", "prepared"]) {
    expect(await rowsOf(page, store, BOX), store).toEqual([]);
  }
  // The Mac keeps its prepared answer.
  expect(await rowsOf(page, "prepared", MAC)).toHaveLength(1);
  // This browser only: the box still holds its pairing with this device.
  expect(pairedOn(box).map((device) => device.name)).toContain(DEVICE_NAME);

  // Pair again, from a fresh link.
  await page.goto(onSite(site, pairLink(box)));
  await page.locator("[data-pair-name]").fill("The box");
  await page.locator("[data-pair-submit]").click();
  // The redeem fsyncs before it answers: REDEEM_MS.
  await expect(page).toHaveURL(`${site}/`, { timeout: REDEEM_MS });
  await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
  await expect(effort(page, BOX, ALPHA)).toBeVisible();
  await expect(effort(page, BOX, GAMMA)).toBeVisible();
  await sidebar(page).locator("[data-sidebar-settled-shelf]").click();
  await expect(settled(BOX, ABANDONED)).toBeVisible();
  await expect(sidebar(page).locator("[data-sidebar-settled]")).toHaveCount(settledBefore);
  await expectNoArchive(page);
});

// ---------------------------------------------------------------------------
// Ticket 27: the Environments section (ADR 0042, 0050)

/** `locator`'s box; a missing one fails, never measures as 0. */
async function boxOf(locator: Locator) {
  const box = await locator.boundingBox();
  if (box === null) throw new Error(`no box for ${locator}`);
  return box;
}

/** The folded line of `id` is one line: nothing below its head, its icon, name and dot on it. */
async function expectOneLine(page: Page, id: string) {
  const head = await boxOf(line(page, id).locator("[data-environment-head]"));
  const whole = await boxOf(line(page, id));
  expect(Math.abs(whole.height - head.height)).toBeLessThanOrEqual(1);
  for (const part of [
    "[data-environment-icon]",
    "[data-environment-name]",
    "[data-environment-dot]",
  ]) {
    const box = await boxOf(line(page, id).locator(`[data-environment-head] ${part}`));
    expect(box.y, part).toBeGreaterThanOrEqual(head.y);
    expect(box.y + box.height, part).toBeLessThanOrEqual(head.y + head.height);
  }
  // No version, no "Agent Flow on" folded.
  await expect(line(page, id).locator("[data-environment-version]")).toBeHidden();
  await expect(line(page, id).locator("[data-environment-hostname]")).toHaveCount(0);
}

/**
 * Waits until home's first answer is drawn, before a case measures the
 * Environments section. With no stored home (these cases start so), the Sidebar
 * reads "Loading…" until that answer, whose effort rows then move everything
 * below them down: a case measuring on both sides of it compares two layouts.
 * The page does move them so; these cases measure each row, not that move.
 */
async function expectHomeDrawn(page: Page) {
  await expect(effort(page, BOX, ALPHA)).toBeVisible();
}

/** The Machine kinds, and the drawing each is (a Lucide name, or T3 Code's own drawing). */
const KINDS = [
  ["server", "server"],
  ["cloud", "cloud"],
  ["desktop", "monitor"],
  ["laptop", "laptop"],
  ["linux", "linux"],
  ["mac-mini", "mac-mini"],
  ["mac-studio", "mac-studio"],
] as const;

/** `scope`'s Environment icon draws `kind`: its Lucide icon, or T3 Code's drawing. */
async function expectIcon(scope: Locator, kind: string) {
  const icon = scope.locator("[data-environment-icon]").first();
  await expect(icon).toHaveAttribute("data-environment-icon", kind);
  const drawing = KINDS.find(([k]) => k === kind)?.[1] ?? "server";
  if (["linux", "mac-mini", "mac-studio"].includes(drawing)) {
    await expect(icon).toHaveAttribute("data-environment-drawing", drawing);
  } else {
    await expect(icon).toHaveAttribute("data-icon", drawing);
  }
}

test.describe("the Environments section", () => {
  test("a folded Environment is one line, its dot's words its name and tooltip; open, its version, host and icon's source", async ({
    page,
    site,
    box,
  }) => {
    await serveHomes(page, [[box, boxHome]]);
    await openPaired(page, site, "/", [box]);
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
    await expectDot(page, BOX, "live", /^live: it answers this device$/);
    // Home's first answer moves the rows below its efforts: measured once it is drawn.
    await expectHomeDrawn(page);
    await expectOneLine(page, BOX);
    // Beside its name the icon only decorates.
    await expect(
      line(page, BOX).locator("[data-environment-head] [data-environment-icon]"),
    ).toHaveAttribute("aria-hidden", "true");

    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expect(line(page, BOX).locator("[data-environment-version]")).toBeVisible();
    await expect(line(page, BOX).locator("[data-environment-hostname]")).toBeVisible();
    const source = line(page, BOX).locator("[data-environment-machine]");
    await expect(source).toContainText("T3 Code");
    await expect(source.locator("[data-environment-icon]")).toHaveAttribute("aria-hidden", "true");
  });

  test("connecting is a dashed dot, and not an Allowed device a coral one", async ({
    page,
    site,
    box,
    mac,
  }) => {
    // The Mac's hello never answers: it stays connecting.
    await page.route(
      (url) => url.origin === mac.address && url.pathname === "/api/hello",
      () => undefined,
    );
    box.whois.set({ ...UNLISTED_DEVICE, ip: ALLOWED_DEVICE.ip });
    await openPaired(page, site, "/", [box, mac]);
    await expect(stateOf(page, MAC)).toHaveAttribute("data-environment-state", "connecting");
    await expectDot(page, MAC, "connecting", /^connecting: asking it for the first time$/);
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "forbidden");
    await expectDot(page, BOX, "broken", /^not an Allowed device: /);
    await expectOneLine(page, BOX);
  });

  test("each Machine kind draws its icon in the Sidebar and the panel; none, or one unknown, draws server", async ({
    page,
    site,
    box,
  }) => {
    let kind: string | undefined = "server";
    await page.route(
      (url) => url.origin === box.address && url.pathname === "/api/hello",
      (route) => throughDaemon(route, (body) => ({ ...(body as object), machineKind: kind })),
    );
    await serveHomes(page, [[box, boxHome]]);
    await openPaired(page, site, "/", [box]);
    const cases: [string | undefined, string][] = [
      ...KINDS.map(([k]) => [k, k] as [string, string]),
      [undefined, "server"],
      ["a-toaster", "server"],
    ];
    for (const [served, drawn] of cases) {
      kind = served;
      await page.reload();
      await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
      await expectIcon(line(page, BOX).locator("[data-environment-head]"), drawn);
      await line(page, BOX).locator("[data-environment-toggle]").click();
      await expectIcon(line(page, BOX).locator("[data-environment-machine]"), drawn);
    }
  });

  test("the daemon serves its T3's Machine kind, and the icon holds after a reload while offline (VW-4)", async ({
    page,
    site,
    box,
  }) => {
    box.t3.setEnvironmentIcon("linux");
    await serveHomes(page, [[box, boxHome]]);
    await openPaired(page, site, "/", [box]);
    // The daemon takes the push on its own time: a reload asks hello again.
    await expect(async () => {
      await page.reload();
      await expectIcon(line(page, BOX).locator("[data-environment-head]"), "linux");
    }).toPass({ timeout: 15_000 });
    await expect
      .poll(() => rowsOf(page, "environments", BOX))
      .toEqual([expect.objectContaining({ machineKind: "linux" })]);

    await box.stop();
    await page.reload();
    await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "offline");
    await expectIcon(line(page, BOX).locator("[data-environment-head]"), "linux");
  });

  test("its page draws the icon beside its name", async ({ page, site, box }) => {
    await speak(page, box, { machineKind: "mac-mini" });
    await openPaired(page, site, `/environments/${BOX}/devices`, [box]);
    const view = page.locator(`[data-view="devices"][data-environment="${BOX}"]`);
    await expectIcon(view.locator("h1"), "mac-mini");
    await expect(view.locator("h1 [data-environment-icon]")).toHaveAttribute("aria-hidden", "true");
    await expectIcon(view.locator("[data-environment-machine]"), "mac-mini");
  });
});

test.describe("the effort's page", () => {
  const world = effortWorld();
  test.afterAll(() => world.dispose());
  test.use({ boxOptions: { state: world.box } });

  test("its Environment chip draws each Machine kind's icon; none draws server", async ({
    page,
    site,
    box,
  }) => {
    let kind: string | undefined = "server";
    await page.route(
      (url) => url.origin === box.address && url.pathname === "/api/hello",
      (route) => throughDaemon(route, (body) => ({ ...(body as object), machineKind: kind })),
    );
    await openPaired(page, site, `/e/${BOX}/${CHROME}`, [box]);
    const chip = page.locator('main[data-view="effort"] [data-environment-chip]');
    const cases: [string | undefined, string][] = [
      ...KINDS.map(([k]) => [k, k] as [string, string]),
      [undefined, "server"],
    ];
    for (const [served, drawn] of cases) {
      kind = served;
      await page.reload();
      await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
      await expectIcon(chip, drawn);
      await expect(chip.locator("[data-environment-icon]")).toHaveAttribute("aria-hidden", "true");
      await expect(chip).toHaveText(box.name);
    }
  });
});

/**
 * Devices of every length: this device's short name, a phone's, and one too
 * long for the Sidebar.
 */
const LONG_NAME = "Bernardo's MacBook Pro in the studio upstairs";

async function devicesOfEveryLength(page: Page, box: TestEnvironment) {
  const now = Date.now();
  await serveDevices(page, box, [
    {
      device: box.device.id,
      name: "Mac",
      pairedAt: now,
      lastUsed: now,
      pushes: "off",
      current: true,
    },
    {
      device: "seam2-phone-0000000000000000000000000000000",
      name: "iPhone",
      pairedAt: now,
      lastUsed: now,
      pushes: "on",
      current: false,
    },
    {
      device: "seam2-long-00000000000000000000000000000000",
      name: LONG_NAME,
      pairedAt: now,
      lastUsed: now,
      pushes: "off",
      current: false,
    },
  ]);
}

/**
 * Each device row of `scope`: its name on one line, whole or cut with its
 * tooltip, its chips and Revoke together.
 */
async function expectDeviceRows(scope: Locator) {
  const rows = scope.locator("[data-device]");
  await expect(rows).toHaveCount(3);
  for (const name of ["Mac", "iPhone", LONG_NAME]) {
    const row = scope.locator(`[data-device="${name}"]`);
    const label = row.locator("[data-device-name]");
    await expect(label).toHaveText(name);
    const fit = await label.evaluate((el) => {
      const style = (
        globalThis as unknown as { getComputedStyle(n: unknown): { fontSize: string } }
      ).getComputedStyle(el);
      // A line is under two of its font size tall; two lines are over it.
      const size = Number.parseFloat(style.fontSize);
      return {
        lines: el.getBoundingClientRect().height / (2 * size),
        cut: el.scrollWidth > el.clientWidth,
        title: el.getAttribute("title"),
      };
    });
    // Never broken inside a word: one line.
    expect(fit.lines, name).toBeLessThan(1);
    if (name === LONG_NAME) {
      expect(fit.cut, name).toBe(true);
      expect(fit.title, name).toBe(name);
    } else {
      expect(fit.cut, name).toBe(false);
      expect(fit.title, name).toBeNull();
    }
    // Its chips and Revoke share one row, after the name or wholly under it.
    const tail = row.locator("[data-device-tail]");
    const parts = tail.locator(":scope > .chip, :scope [data-device-revoke]");
    const middles = await parts.evaluateAll((els) =>
      els.map((el) => {
        const box = el.getBoundingClientRect();
        return box.top + box.height / 2;
      }),
    );
    expect(middles.length, name).toBeGreaterThan(0);
    expect(Math.max(...middles) - Math.min(...middles), name).toBeLessThanOrEqual(2);
    const nameBox = await boxOf(label);
    const tailBox = await boxOf(tail);
    const sameRow =
      Math.abs(tailBox.y + tailBox.height / 2 - (nameBox.y + nameBox.height / 2)) <= 4;
    expect(sameRow || tailBox.y >= nameBox.y + nameBox.height - 1, name).toBe(true);
  }
  // This device keeps `laptop`; the others are phones.
  await expect(scope.locator('[data-device="Mac"] [data-icon="laptop"]')).toHaveCount(1);
  await expect(scope.locator('[data-device="iPhone"] [data-icon="smartphone"]')).toHaveCount(1);
}

test.describe("a paired device's name", () => {
  test("keeps its whole word at the Sidebar's width, its chips and Revoke after it or wrapped together", async ({
    page,
    site,
    box,
  }) => {
    await devicesOfEveryLength(page, box);
    await openPaired(page, site, "/", [box]);
    // Home's first answer moves the rows below its efforts: measured once it is drawn.
    await expectHomeDrawn(page);
    await line(page, BOX).locator("[data-environment-toggle]").click();
    await expectDeviceRows(line(page, BOX).locator(`[data-environment-panel="${BOX}"]`));
  });

  test.describe("in the phone drawer", () => {
    test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

    test("the same rows, a folded Environment one line, 44 px targets", async ({
      page,
      site,
      box,
    }) => {
      await devicesOfEveryLength(page, box);
      await serveHomes(page, [[box, boxHome]]);
      await openPaired(page, site, "/", [box]);
      await page.locator("[data-menu-button]").click();
      await expect(stateOf(page, BOX)).toHaveAttribute("data-environment-state", "live");
      // Home's first answer moves the rows below its efforts: measured once it is drawn.
      await expectHomeDrawn(page);
      await expectOneLine(page, BOX);
      await expectDot(page, BOX, "live", /^live: it answers this device$/);
      const toggle = line(page, BOX).locator("[data-environment-toggle]");
      expect((await boxOf(toggle)).height).toBeGreaterThanOrEqual(44);
      expect(
        (await boxOf(line(page, BOX).locator("[data-environment-open]"))).height,
      ).toBeGreaterThanOrEqual(44);
      await toggle.click();
      await expectDeviceRows(line(page, BOX).locator(`[data-environment-panel="${BOX}"]`));
    });
  });
});
