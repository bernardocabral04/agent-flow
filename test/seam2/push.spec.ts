// Seam 2, ticket 79: pushes on the device (SW-1 to SW-4; ADR 0035, 0039;
// spec "The installable page"), against two test daemons, in both colour
// schemes (VW-5). Settings' own tests are `settings.spec.ts`.
//
// - SW-4: one registration per Environment, `/sw.js` at scope
//   `/push/<environment>/`, each subscription made with that Environment's
//   VAPID public key and `userVisibleOnly: true`, and the subscription each
//   daemon received; a reload sends the same one again, and nothing new is
//   subscribed; a subscription the push service dropped is replaced, and
//   while it is not, the device's line in the Environment's panel says so
//   (PSH-6).
// - The opt-in is the device's (ADR 0035): its first pairing chooses it for
//   every Environment and the next pairing asks nothing; a device that never
//   chose keeps each Environment's own, and none switches another.
// - Turning pushes off, and "Remove from this device", unregister the scope.
// - The worker (SW-1): every push shows a notification with the payload's
//   title, body and link, a payload that does not read included; the built
//   /sw.js imports, fetches and caches nothing; the manifest (SW-3).
// - The installed page, which no link opens, pairs from a pasted link.
//
// The push service is the fake of `fixtures/push/fake-push.ts`: headless
// Chromium refuses a real subscription. The registrations are the browser's.
// Elements are found by `data-*`: Settings' switch (`data-settings-pushes`),
// each Environment's line (`data-settings-environment`,
// `data-settings-env-pushes`), the pairing page's pushes (`data-pair-pushes`,
// `data-pair-pushes-kept`) and paste field (`data-pair-paste`, `-submit`,
// `-error`), the device's line in a panel (`data-device`, `data-device-pushes`).

import { PUSHES_OFF_EXPIRED } from "../../web/src/generated/words.ts";
import { BOX, DEVICE_NAME, expect, MAC, openPaired, readStore, test } from "./fixture.ts";
import { codeOf, onSite, pairedOn, pairLink } from "./fixtures/environments/pairing.ts";
import {
  fakePushService,
  fakeSubscriptions,
  registrations,
  subscribeCalls,
} from "./fixtures/push/fake-push.ts";
import {
  envLine,
  heldFor,
  keepOn,
  kept,
  keptOnly,
  quietForm,
  scope,
  sent,
  setPushes,
  toggle,
  vapidKey,
  ZONE,
} from "./fixtures/push/settings-helpers.ts";

test.use({ timezoneId: ZONE });

test.beforeEach(async ({ page, site }) => {
  await page.context().grantPermissions(["notifications"], { origin: site });
  await fakePushService(page, "granted");
});

test("one registration per Environment's scope, each daemon receiving its own subscription", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await expect(page.locator('[data-settings-section="pushes"]')).toBeVisible();
  await expect(page.locator("[data-settings-permission]")).toHaveCount(0);
  await expect(page.locator("[data-settings-unchosen]")).toBeVisible();
  await setPushes(page, true);

  // One registration per Environment, each the one worker at its own scope.
  await expect
    .poll(() => registrations(page))
    .toEqual([
      { scope: scope(site, box), script: `${site}/sw.js` },
      { scope: scope(site, mac), script: `${site}/sw.js` },
    ]);

  // Each subscription made with its own Environment's key, user-visible only.
  expect(vapidKey(box)).not.toBe(vapidKey(mac));
  const calls = await subscribeCalls(page);
  expect([...calls].sort((a, b) => a.scope.localeCompare(b.scope))).toEqual([
    { scope: scope(site, box), userVisibleOnly: true, key: vapidKey(box) },
    { scope: scope(site, mac), userVisibleOnly: true, key: vapidKey(mac) },
  ]);

  // Each daemon received its own subscription, and keeps it.
  for (const environment of [box, mac]) {
    const subscription = await heldFor(page, site, environment);
    expect(subscription?.endpoint).toContain(`/push/${environment.id}/`);
    const wanted = { optIn: true, subscription, quietHours: null };
    expect(sent(environment).at(-1)).toEqual(wanted);
    expect(kept(environment)).toEqual(wanted);
    await expect(envLine(page, environment)).toHaveAttribute("data-settings-env-pushes", "on");
  }
  expect((await heldFor(page, site, box))?.endpoint).not.toBe(
    (await heldFor(page, site, mac))?.endpoint,
  );
});

test("a reload sends each Environment the subscription it holds, and subscribes nothing new", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await setPushes(page, true);
  expect(await subscribeCalls(page)).toHaveLength(2);
  const before = { box: await heldFor(page, site, box), mac: await heldFor(page, site, mac) };
  const marks = { box: sent(box).length, mac: sent(mac).length };

  await page.goto(`${site}/`);
  await expect.poll(() => sent(box).length).toBeGreaterThan(marks.box);
  await expect.poll(() => sent(mac).length).toBeGreaterThan(marks.mac);
  expect(sent(box).at(-1)?.subscription).toEqual(before.box);
  expect(sent(mac).at(-1)?.subscription).toEqual(before.mac);
  expect(await subscribeCalls(page)).toHaveLength(2);
  expect(await registrations(page)).toHaveLength(2);
});

test("turning pushes off, or removing an Environment, unregisters its scope", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await setPushes(page, true);
  await expect.poll(async () => (await registrations(page)).length).toBe(2);

  // Off: every Environment drops the subscription, and every scope goes.
  await setPushes(page, false);
  for (const environment of [box, mac]) {
    expect(kept(environment)).toEqual({ optIn: false, subscription: null, quietHours: null });
    await expect(envLine(page, environment)).toHaveAttribute("data-settings-env-pushes", "off");
  }
  await expect.poll(() => registrations(page)).toEqual([]);
  expect(await fakeSubscriptions(page)).toEqual({});

  // On again, then "Remove from this device": the Mac's scope goes with it.
  await setPushes(page, true);
  await expect.poll(async () => (await registrations(page)).length).toBe(2);
  const line = page.locator(`nav[data-sidebar] [data-sidebar-environment="${MAC}"]`);
  await line.locator("[data-environment-toggle]").click();
  await line.locator("[data-environment-remove]").click();
  await line.locator("[data-environment-remove-confirm]").click();
  await expect(envLine(page, mac)).toHaveCount(0);
  await expect
    .poll(async () => (await registrations(page)).map((one) => one.scope))
    .toEqual([scope(site, box)]);
  expect(Object.keys(await fakeSubscriptions(page))).toEqual([scope(site, box)]);
});

test("a device that never chose keeps each Environment's own opt-in, and none switches another", async ({
  page,
  site,
  box,
  mac,
}) => {
  // Paired before the device kept a choice: the box with pushes on, the Mac off.
  keepOn(box, { optIn: true, subscription: null, quietHours: null });
  await openPaired(page, site, "/", [box, mac]);
  await expect
    .poll(async () => (await registrations(page)).map((one) => one.scope))
    .toEqual([scope(site, box)]);
  await expect.poll(() => kept(box)?.subscription).toBeTruthy();
  expect(kept(box)?.subscription).toEqual(await heldFor(page, site, box));
  // The Mac stays off: it was sent nothing, and nothing was kept as the device's choice.
  expect(sent(mac)).toEqual([]);
  expect(await readStore(page, "settings")).toEqual([]);

  await page.goto(`${site}/settings`);
  await expect(page.locator("[data-settings-unchosen]")).toBeVisible();
  await expect(page.locator("[data-settings-choose]")).toHaveCount(2);
  await expect(toggle(page)).toHaveCount(0);
  await expect(envLine(page, box)).toHaveAttribute("data-settings-env-pushes", "on");
  await expect(envLine(page, mac)).toHaveAttribute("data-settings-env-pushes", "off");
  // Quiet hours wait for the device's choice.
  await expect(page.locator("[data-settings-quiet-unchosen]")).toBeVisible();
  await expect(quietForm(page)).toHaveCount(0);

  // Choosing in Settings makes it one choice for both.
  await setPushes(page, true);
  await expect(page.locator("[data-settings-unchosen]")).toHaveCount(0);
  for (const environment of [box, mac]) {
    expect(kept(environment)?.optIn).toBe(true);
    expect(kept(environment)?.subscription).toEqual(await heldFor(page, site, environment));
  }
  expect(await readStore(page, "settings")).toEqual([{ optIn: true, quietHours: null }]);
});

test("an Environment that dropped this device's subscription says so on the device's line", async ({
  page,
  site,
  box,
  mac,
}) => {
  // Notifications not allowed, so nothing subscribes again and the mark stays.
  await fakePushService(page, "default");
  keepOn(box, { optIn: true, subscription: null, quietHours: null }, true);
  await openPaired(page, site, "/", [box, mac]);
  for (const [environment, words, pushes] of [
    [box, PUSHES_OFF_EXPIRED, "expired"],
    [mac, "pushes off", "off"],
  ] as const) {
    const line = page.locator(`nav[data-sidebar] [data-sidebar-environment="${environment.id}"]`);
    await line.locator("[data-environment-toggle]").click();
    const chip = line.locator(
      `[data-environment-panel="${environment.id}"] [data-device] [data-device-pushes]`,
    );
    await expect(chip).toHaveText(words);
    await expect(chip).toHaveAttribute("data-device-pushes", pushes);
  }
});

test("the worker shows every push, with its title, body and own-origin link", async ({
  playwright,
  colorScheme,
  site,
  box,
}) => {
  // Headless Chromium's shell shows no notification, even granted; the full
  // Chromium, headless, does. Its channel cannot be chosen per test, so this
  // test launches its own.
  const browser = await playwright.chromium.launch({ channel: "chromium" });
  const context = await browser.newContext({ colorScheme, timezoneId: ZONE });
  await context.grantPermissions(["notifications"], { origin: site });
  const page = await context.newPage();
  await fakePushService(page, "granted");
  try {
    await openPaired(page, site, "/settings", [box]);
    await setPushes(page, true);
    await expect.poll(async () => (await registrations(page)).length).toBe(1);

    const cdp = await page.context().newCDPSession(page);
    const ids = new Map<string, string>();
    cdp.on("ServiceWorker.workerRegistrationUpdated", (event) => {
      for (const registration of event.registrations) {
        if (!registration.isDeleted) ids.set(registration.scopeURL, registration.registrationId);
      }
    });
    await cdp.send("ServiceWorker.enable");
    await expect.poll(() => ids.get(scope(site, box))).toBeDefined();
    // The pushes the worker finished handling: its `showNotification` settled.
    let handled = 0;
    cdp.on("BackgroundService.backgroundServiceEventReceived", (event) => {
      if (event.backgroundServiceEvent.eventName === "Push event completed") handled++;
    });
    await cdp.send("BackgroundService.startObserving", { service: "pushMessaging" });
    await cdp.send("BackgroundService.setRecording", {
      shouldRecord: true,
      service: "pushMessaging",
    });
    /**
     * Delivers a push and waits until the worker finished handling it. The
     * notifications are read only then: Chromium drops for good one that a
     * `getNotifications` overlaps while it is being shown.
     */
    const deliver = async (data: string) => {
      const before = handled;
      await cdp.send("ServiceWorker.deliverPushMessage", {
        origin: site,
        registrationId: ids.get(scope(site, box)) ?? "",
        data,
      });
      await expect.poll(() => handled).toBe(before + 1);
    };
    const shown = () =>
      page.evaluate(
        async (at) => {
          const container = (
            navigator as unknown as {
              serviceWorker: {
                getRegistration(url: string): Promise<
                  | {
                      getNotifications(): Promise<{ title: string; body: string; data: unknown }[]>;
                    }
                  | undefined
                >;
              };
            }
          ).serviceWorker;
          const registration = await container.getRegistration(at);
          const list = (await registration?.getNotifications()) ?? [];
          return list.map(({ title, body, data }) => ({ title, body, data }));
        },
        scope(site, box),
      );

    await deliver(
      JSON.stringify({
        title: "Room 04 waits for you",
        body: "alpha-2026-12-12",
        link: "/e/env-seam2-box/alpha-2026-12-12/rooms/04",
      }),
    );
    expect(await shown()).toContainEqual({
      title: "Room 04 waits for you",
      body: "alpha-2026-12-12",
      data: { link: "/e/env-seam2-box/alpha-2026-12-12/rooms/04" },
    });

    // A link to another origin opens home instead.
    await deliver(JSON.stringify({ title: "Elsewhere", body: "x", link: "//evil.test/x" }));
    expect(await shown()).toContainEqual({
      title: "Elsewhere",
      body: "x",
      data: { link: "/" },
    });

    // A payload that does not read still shows: no silent push.
    await deliver("not json");
    expect(await shown()).toContainEqual({
      title: "Agent Flow",
      body: "",
      data: { link: "/" },
    });
  } finally {
    await browser.close();
  }
});

test("a notification's click moves the open Board there, or opens the link when it does not answer", async ({
  playwright,
  colorScheme,
  site,
  box,
}) => {
  // A click can only be dispatched in the worker, on a notification it
  // shows: the full Chromium, which shows them (as above).
  const browser = await playwright.chromium.launch({ channel: "chromium" });
  const context = await browser.newContext({ colorScheme, timezoneId: ZONE });
  await context.grantPermissions(["notifications"], { origin: site });
  const page = await context.newPage();
  await fakePushService(page, "granted");
  try {
    await openPaired(page, site, "/settings", [box]);
    await setPushes(page, true);
    await expect.poll(() => context.serviceWorkers().length).toBe(1);
    const [worker] = context.serviceWorkers();
    if (worker === undefined) throw new Error("no worker");

    /** Clicks a notification linking to `link`; the worker's `openWindow` only records. */
    const click = (link: string) =>
      worker.evaluate(async (at) => {
        const scope = globalThis as unknown as {
          registration: {
            showNotification(title: string, options: unknown): Promise<void>;
            getNotifications(): Promise<{ data: { link?: string } | null }[]>;
          };
          clients: { openWindow(url: string): Promise<unknown> };
          opened?: string[];
          NotificationEvent: new (type: string, init: { notification: unknown }) => unknown;
          dispatchEvent(event: unknown): boolean;
        };
        const opened: string[] = scope.opened ?? [];
        scope.opened = opened;
        scope.clients.openWindow = async (url) => {
          opened.push(url);
          return null;
        };
        await scope.registration.showNotification("Open me", { data: { link: at } });
        const notification = (await scope.registration.getNotifications()).find(
          (one) => one.data?.link === at,
        );
        scope.dispatchEvent(new scope.NotificationEvent("notificationclick", { notification }));
      }, link);
    const opened = () =>
      worker.evaluate(() => (globalThis as unknown as { opened?: string[] }).opened ?? []);

    // The open Board answers, and moves there, query and # kept: nothing is opened.
    await page.goto(`${site}/environments`);
    await expect(page.locator('[data-view="environments"]')).toBeVisible();
    await click("/settings?from=push#pushes");
    await expect(page).toHaveURL(`${site}/settings?from=push#pushes`);
    await page.waitForTimeout(1500);
    expect(await opened()).toEqual([]);

    // A Board whose answer never reaches the worker (a backgrounded iPhone app
    // took the link late, or not at all): the worker opens the link itself.
    await page.evaluate(() => {
      const ports = (
        globalThis as unknown as { MessagePort: { prototype: { postMessage(): void } } }
      ).MessagePort;
      ports.prototype.postMessage = () => undefined;
    });
    await click("/environments");
    await expect.poll(opened).toEqual([`${site}/environments`]);
  } finally {
    await browser.close();
  }
});

test("a 401 on the start's own read of this device puts the Environment to pair again", async ({
  page,
  site,
  box,
  mac,
}) => {
  // The box's first `devices` read waits until the box has revoked this browser.
  let release = (): void => undefined;
  const released = new Promise<void>((resolve) => {
    release = resolve;
  });
  let held = false;
  await page.route(`${box.address}/api/devices`, async (route) => {
    if (!held) {
      held = true;
      await released;
    }
    await route.continue();
  });
  await openPaired(page, site, "/", [box, mac]);
  await expect.poll(() => held).toBe(true);
  const revoked = box.run(["pair", "revoke", DEVICE_NAME]);
  expect(revoked.code, revoked.stderr).toBe(0);
  release();

  // The 401 forgets the box's key and its scope without waiting on the read that met it.
  const state = (id: string) =>
    page.locator(`nav[data-sidebar] [data-sidebar-environment="${id}"] [data-environment-state]`);
  await expect(state(BOX)).toHaveAttribute("data-environment-state", "pair-again");
  await expect(state(MAC)).toHaveAttribute("data-environment-state", "live");
  expect(await registrations(page)).toEqual([]);
});

test("the built worker loads nothing, and the manifest installs the page", async ({
  page,
  site,
}) => {
  const worker = await (await page.request.get(`${site}/sw.js`)).text();
  expect(worker).toContain("showNotification");
  expect(worker).toContain("notificationclick");
  for (const banned of [
    "import",
    "fetch(",
    "importScripts",
    "caches",
    '"fetch"',
    "http://",
    "https://",
  ]) {
    expect(worker, `/sw.js holds ${banned}`).not.toContain(banned);
  }

  await page.goto(`${site}/settings`);
  await expect(page.locator('link[rel="manifest"]')).toHaveAttribute(
    "href",
    "/manifest.webmanifest",
  );
  const answer = await page.request.get(`${site}/manifest.webmanifest`);
  expect(answer.status()).toBe(200);
  const manifest = (await answer.json()) as {
    display: string;
    start_url: string;
    scope: string;
    icons: { src: string; sizes: string }[];
  };
  expect(manifest.display).toBe("standalone");
  expect(manifest.start_url).toBe("/");
  expect(manifest.scope).toBe("/");
  expect(manifest.icons.map((icon) => icon.sizes)).toEqual(
    expect.arrayContaining(["192x192", "512x512"]),
  );
  for (const icon of manifest.icons) {
    expect(icon.src.startsWith("/") && !icon.src.startsWith("//")).toBe(true);
    expect((await page.request.get(`${site}${icon.src}`)).status()).toBe(200);
  }
});

test("a subscription the push service dropped is replaced by a fresh one", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await setPushes(page, true);
  const old = await heldFor(page, site, box);
  // A Web Push answered 410: the box dropped the subscription and marks it expired (PSH-6).
  keepOn(box, { optIn: true, subscription: null, quietHours: null }, true);

  await page.reload();
  await expect.poll(() => kept(box)?.subscription?.endpoint).not.toBe(undefined);
  const fresh = await heldFor(page, site, box);
  expect(fresh?.endpoint).not.toBe(old?.endpoint);
  expect(kept(box)?.subscription).toEqual(fresh);
  expect(
    (await subscribeCalls(page)).filter((call) => call.scope === scope(site, box)),
  ).toHaveLength(2);
  await expect(envLine(page, box)).toHaveAttribute("data-settings-env-pushes", "on");
});

test.describe("pairing makes the device's one choice of pushes", () => {
  test.use({ boxOptions: { paired: false }, macOptions: { paired: false } });

  test("the first pairing chooses for every Environment, and the next one pairs with it unasked", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const view = page.locator('[data-view="pair"]');
    await page.goto(onSite(site, pairLink(box)));
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await expect(view.locator("[data-pair-pushes]")).toBeVisible();
    await expect(view.locator("[data-pair-pushes-kept]")).toHaveCount(0);
    await view.locator("[data-pair-pushes]").check();
    await view.locator("[data-pair-submit]").click();
    await expect(page).toHaveURL(`${site}/`);
    expect(pairedOn(box)).toEqual([expect.objectContaining({ pushes: true })]);
    await expect
      .poll(() => readStore(page, "settings"))
      .toEqual([{ optIn: true, quietHours: null }]);

    // The next pairing asks nothing: it pairs with the device's choice.
    await page.goto(onSite(site, pairLink(mac)));
    await expect(view.locator("[data-pair-environment]")).toHaveText(MAC);
    await expect(view.locator('[data-pair-pushes-kept="on"]')).toBeVisible();
    await expect(view.locator("[data-pair-pushes]")).toHaveCount(0);
    await view.locator("[data-pair-submit]").click();
    await expect(page).toHaveURL(`${site}/`);
    expect(pairedOn(mac)).toEqual([expect.objectContaining({ pushes: true })]);

    // Both take the device's setting: subscribed, each with its own scope.
    await expect
      .poll(async () => (await registrations(page)).map((one) => one.scope).sort())
      .toEqual([scope(site, box), scope(site, mac)].sort());
    for (const environment of [box, mac]) {
      await expect.poll(() => keptOnly(environment)?.subscription).toBeTruthy();
      expect(keptOnly(environment)).toEqual({
        optIn: true,
        subscription: await heldFor(page, site, environment),
        quietHours: null,
      });
    }
  });

  test("a first pairing with notifications not yet allowed asks for them in the tap, and subscribes", async ({
    page,
    site,
    box,
  }) => {
    await fakePushService(page, "default", "granted");
    const view = page.locator('[data-view="pair"]');
    await page.goto(onSite(site, pairLink(box)));
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await view.locator("[data-pair-pushes]").check();
    await view.locator("[data-pair-submit]").click();
    await expect(page).toHaveURL(`${site}/`);
    expect(pairedOn(box)).toEqual([expect.objectContaining({ pushes: true })]);
    await expect.poll(() => keptOnly(box)?.subscription).toBeTruthy();
    expect(keptOnly(box)).toEqual({
      optIn: true,
      subscription: await heldFor(page, site, box),
      quietHours: null,
    });
  });

  test("a first pairing whose notifications are refused still pairs, and says the device takes no pushes yet", async ({
    page,
    site,
    box,
  }) => {
    await fakePushService(page, "default", "denied");
    const view = page.locator('[data-view="pair"]');
    await page.goto(onSite(site, pairLink(box)));
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await view.locator("[data-pair-pushes]").check();
    await view.locator("[data-pair-submit]").click();
    const note = view.locator("[data-pair-unallowed]");
    await expect(note).toHaveAttribute("data-pair-unallowed", "denied");
    await expect(note).toContainText("takes no pushes");
    expect(pairedOn(box)).toEqual([expect.objectContaining({ pushes: true })]);
    await expect
      .poll(() => readStore(page, "settings"))
      .toEqual([{ optIn: true, quietHours: null }]);
    expect(await subscribeCalls(page)).toEqual([]);
    await note.locator('a[href="/settings"]').click();
    await expect(page).toHaveURL(`${site}/settings`);
  });

  // new: review R3: Settings cannot allow pushes where the browser takes none
  // (an iPhone's Safari before the page is on the home screen)
  test("a first pairing on a browser that takes no pushes still pairs, and says where it can take them", async ({
    page,
    site,
    box,
  }) => {
    await page.addInitScript(() => {
      delete (globalThis as { PushManager?: unknown }).PushManager;
    });
    const view = page.locator('[data-view="pair"]');
    await page.goto(onSite(site, pairLink(box)));
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await view.locator("[data-pair-pushes]").check();
    await view.locator("[data-pair-submit]").click();
    const note = view.locator("[data-pair-unallowed]");
    await expect(note).toHaveAttribute("data-pair-unallowed", "unsupported");
    await expect(note).toContainText("This browser takes no pushes");
    await expect(note).toContainText("home screen");
    await expect(note).not.toContainText("not allowed");
    await expect(note.locator('a[href="/settings"]')).toHaveCount(0);
    expect(pairedOn(box)).toEqual([expect.objectContaining({ pushes: true })]);
    await note.locator('a[href="/"]').click();
    await expect(page).toHaveURL(`${site}/`);
  });
});

test.describe("the installed page, which no link opens", () => {
  test.use({ boxOptions: { paired: false } });

  test("pairs from a pasted link, and refuses text that is not one", async ({
    page,
    site,
    box,
  }) => {
    const link = onSite(site, pairLink(box));
    await page.goto(`${site}/environments`);
    await page.locator('[data-view="environments"] [data-pair-paste-how] a').click();
    await expect(page).toHaveURL(`${site}/environments/add`);
    const view = page.locator('[data-view="pair"]');
    await expect(view.locator("[data-pair-error]")).toHaveCount(0);

    const field = view.locator("[data-pair-paste]");
    await field.fill("https://example.test/environments/add");
    await view.locator("[data-pair-paste-submit]").click();
    await expect(view.locator("[data-pair-paste-error]")).toBeVisible();
    await expect(field).toHaveValue("");

    await field.fill(link);
    await view.locator("[data-pair-paste-submit]").click();
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await view.locator("[data-pair-submit]").click();
    await expect(page).toHaveURL(`${site}/`);
    expect(pairedOn(box)).toHaveLength(1);
    // The code is kept nowhere in the browser, nor left in the address bar.
    expect(page.url()).not.toContain(codeOf(link));
    const stores = ["environments", "keys", "snapshots", "prepared", "folds", "settings"];
    const all = JSON.stringify(await Promise.all(stores.map((store) => readStore(page, store))));
    expect(all).not.toContain(codeOf(link));
  });
});
