// Seam 2, ticket 79: the Settings view, `/settings` (VW-1, VW-5; spec
// "Settings"; ADR 0035), against two test daemons, in both colour schemes.
//
// - Settings round-trip per device to each Environment: one opt-in and one
//   span of quiet hours for the device, kept by each daemon, shown again after
//   a reload, and reaching an Offline environment when it is back. Quiet
//   hours are saved in the zone shown: the one they were saved in, until this
//   device's is chosen.
// - Each Environment's line names what it holds of this device's pushes in
//   the chip's words (CHIP-14): `pushes on`, `pushes off`, and
//   `pushes off: subscription expired` (PSH-6).
// - The permission: a device that has not allowed notifications is offered
//   it, allowing subscribes a device that takes pushes at once, and a device
//   that blocked them cannot turn pushes on. A device that never chose is
//   offered both choices, and "No pushes" needs no permission.
// - The browser store's upgrade to version 2 keeps every store's rows and
//   adds this device's settings.
//
// The push service is the fake of `fixtures/push/fake-push.ts`.
// A device that chose at pairing is set up as it keeps that choice (`chooseOn`).
// Elements are found by `data-*`: Settings' sections (`data-settings-section`),
// the device's switch (`data-settings-pushes`), or its two choices while it
// never chose (`data-settings-unchosen`, `data-settings-choose`), each Environment's line
// (`data-settings-environment`, `data-settings-env-pushes`, its chip
// `data-device-pushes`), the permission
// (`data-settings-permission`, `data-settings-allow`), what became of a change
// (`data-settings-pushes-saving`, `data-settings-pushes-sent`), the quiet hours' form
// (`data-settings-quiet`, `-on`, `-from`, `-to`, `-save`, `-sent`,
// `data-settings-zone`, `data-settings-zone-here`).

import type { Page } from "@playwright/test";
import { PUSHES_OFF_EXPIRED } from "../../web/src/generated/words.ts";
import { expect, openPaired, readStore, test } from "./fixture.ts";
import { fakePushService, registrations } from "./fixtures/push/fake-push.ts";
import {
  choice,
  chooseOn,
  envChip,
  envLine,
  heldFor,
  keepOn,
  kept,
  quietForm,
  saveQuietHours,
  scope,
  sent,
  setPushes,
  toggle,
  ZONE,
} from "./fixtures/push/settings-helpers.ts";

test.use({ timezoneId: ZONE });

test.beforeEach(async ({ page, site }) => {
  await page.context().grantPermissions(["notifications"], { origin: site });
  await fakePushService(page, "granted");
});

test("Settings round-trip to each Environment: one opt-in and one span of quiet hours", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  // As a device that chose no pushes when it paired keeps it.
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  await expect(quietForm(page).locator("[data-settings-zone]")).toHaveText(ZONE);
  await expect(page.locator("[data-settings-zone-here]")).toHaveCount(0);

  // Quiet hours first, pushes still off: every Environment keeps them, opted out.
  await saveQuietHours(page, { from: "22:30", to: "06:45" });
  await expect(quietForm(page).locator('[data-settings-quiet-sent="all"]')).toBeVisible();
  const quietHours = { from: "22:30", to: "06:45", zone: ZONE };
  for (const environment of [box, mac]) {
    expect(kept(environment)).toEqual({ optIn: false, subscription: null, quietHours });
  }

  // Pushes on: each Environment gets the opt-in, its subscription and the same quiet hours.
  await setPushes(page, true);
  for (const environment of [box, mac]) {
    expect(kept(environment)).toEqual({
      optIn: true,
      subscription: await heldFor(page, site, environment),
      quietHours,
    });
  }

  // After a reload the page shows what the device chose.
  await page.reload();
  await expect(toggle(page)).toBeChecked();
  const form = quietForm(page);
  await expect(form.locator("[data-settings-quiet-on]")).toBeChecked();
  await expect(form.locator("[data-settings-quiet-from]")).toHaveValue("22:30");
  await expect(form.locator("[data-settings-quiet-to]")).toHaveValue("06:45");
  await expect(envLine(page, box)).toHaveAttribute("data-settings-env-pushes", "on");
  await expect(envLine(page, mac)).toHaveAttribute("data-settings-env-pushes", "on");

  // Quiet hours off: every Environment hears it, and keeps taking pushes.
  await saveQuietHours(page, null);
  await expect(form.locator('[data-settings-quiet-sent="all"]')).toBeVisible();
  for (const environment of [box, mac]) {
    expect(kept(environment)?.quietHours).toBeNull();
    expect(kept(environment)?.optIn).toBe(true);
    expect(kept(environment)?.subscription).toEqual(await heldFor(page, site, environment));
  }
});

test("a change made while an Environment is offline reaches it when it is back", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await setPushes(page, true);
  await mac.stop();
  await expect(envLine(page, mac).locator("[data-offline]")).toBeVisible();

  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  await expect(quietForm(page).locator('[data-settings-quiet-sent="some"]')).toBeVisible();
  const quietHours = { from: "23:00", to: "07:30", zone: ZONE };
  expect(kept(box)?.quietHours).toEqual(quietHours);
  expect(kept(mac)?.quietHours).toBeNull();

  await mac.restart();
  await page.reload();
  await expect.poll(() => kept(mac)?.quietHours).toEqual(quietHours);
  expect(kept(mac)?.optIn).toBe(true);
  expect(kept(mac)?.subscription).toEqual(await heldFor(page, site, mac));
});

/** Makes `page` one that takes no pushes, as an iPhone's tab before the page is on its home screen. */
async function takeNoPushes(page: Page): Promise<void> {
  await page.addInitScript(() => {
    delete (globalThis as { PushManager?: unknown }).PushManager;
  });
}

// new: ticket 58: a device's settings are kept by every Environment (ADR 0035),
// whether or not this browser takes pushes
test("a change made in a browser that takes no pushes reaches an offline Environment when it is back", async ({
  page,
  site,
  box,
  mac,
}) => {
  await takeNoPushes(page);
  // Paired as a phone is, taking pushes, which it can still turn off here.
  const paired = { optIn: true, subscription: null, quietHours: null };
  for (const environment of [box, mac]) keepOn(environment, paired);
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", { optIn: true, quietHours: null });
  await expect(page.locator('[data-settings-permission="unsupported"]')).toBeVisible();
  await expect(envChip(page, mac)).toHaveText("pushes on");
  await mac.stop();
  await expect(envLine(page, mac).locator("[data-offline]")).toBeVisible();

  const pushes = page.locator("[data-settings-pushes-sent]");
  const quiet = quietForm(page).locator("[data-settings-quiet-sent]");
  await toggle(page).setChecked(false);
  await expect(pushes).toHaveText("Saved. The Mac gets it when it is back.");
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  await expect(quiet).toHaveText("Saved. The Mac gets it when it is back.");
  const wanted = {
    optIn: false,
    subscription: null,
    quietHours: { from: "23:00", to: "07:30", zone: ZONE },
  };
  expect(kept(box)).toEqual(wanted);
  expect(kept(mac)).toEqual(paired);

  await mac.restart();
  await expect(envLine(page, mac).locator("[data-offline]")).toHaveCount(0);
  await expect(pushes).toHaveText("Saved, and sent to The box, The Mac.");
  await expect(quiet).toHaveText("Saved, and sent to The box, The Mac.");
  expect(kept(mac)).toEqual(wanted);
  expect(await registrations(page)).toEqual([]);
});

// new: ticket 58
test("a browser that takes no pushes, and never chose, sends an Environment nothing until it chooses", async ({
  page,
  site,
  box,
}) => {
  await takeNoPushes(page);
  const before = {
    optIn: true,
    subscription: {
      endpoint: "https://push.seam2.test/push/held",
      keys: { p256dh: "held", auth: "held" },
    },
    quietHours: { from: "23:00", to: "07:30", zone: ZONE },
  };
  keepOn(box, before);
  await openPaired(page, site, "/settings", [box]);
  await expect(envChip(page, box)).toHaveText("pushes on");
  await setPushes(page, false);
  // Changes go in turn: one sent on connecting would stand before the choice.
  expect(sent(box)).toEqual([{ optIn: false, subscription: null, quietHours: null }]);
});

/** Holds every `hello` the page asks until `release`; `count` says how many wait. */
async function holdHellos(page: Page) {
  const waiting: (() => void)[] = [];
  let open = false;
  await page.route("**/api/hello", async (route) => {
    if (!open) await new Promise<void>((go) => waiting.push(go));
    // A `hello` held past the page's own timeout is gone: ending it does nothing.
    await route.continue().catch(() => undefined);
  });
  return {
    count: () => waiting.length,
    release(): void {
      open = true;
      for (const go of waiting.splice(0)) go();
    },
  };
}

// new: ticket 57: an Environment still connecting is not an Offline one
test("a choice made while the Environments are still connecting waits for them, then says they took it", async ({
  page,
  site,
  box,
  mac,
}) => {
  const hellos = await holdHellos(page);
  await openPaired(page, site, "/settings", [box, mac]);
  await expect.poll(hellos.count, { intervals: [20] }).toBe(2);
  await choice(page, true).click();
  // The tap shows and says it is being saved; nothing is said to be sent, and
  // no second tap is taken.
  const saving = page.locator("[data-settings-pushes-saving]");
  await expect(saving).toHaveText("Saving…");
  await expect(toggle(page)).toBeChecked();
  await expect(toggle(page)).toBeDisabled();
  await expect(page.locator("[data-settings-pushes-sent]")).toHaveCount(0);
  expect(kept(box)).toBeUndefined();

  hellos.release();
  const said = page.locator("[data-settings-pushes-sent]");
  await expect(said).toHaveText("Saved, and sent to The box, The Mac.");
  await expect(said).toHaveAttribute("data-settings-pushes-sent", "all");
  await expect(saving).toHaveCount(0);
  await expect(toggle(page)).toBeEnabled();
  for (const environment of [box, mac]) {
    expect(kept(environment)).toEqual({
      optIn: true,
      subscription: await heldFor(page, site, environment),
      quietHours: null,
    });
  }
});

// new: ticket 57: what an Environment took late is shown, once it took it
test("a change an Environment did not answer is said to be sent once it took it, with no reload", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  // The Mac answers no write, as one whose disk stalls: it counts as Offline until its retry.
  let answers = false;
  await page.route(`${mac.address}/api/push-settings`, (route) =>
    answers ? route.continue() : route.abort("connectionrefused"),
  );
  const pushes = page.locator("[data-settings-pushes-sent]");
  const quiet = quietForm(page).locator("[data-settings-quiet-sent]");
  await choice(page, false).click();
  await expect(pushes).toHaveText("Saved. The Mac gets it when it is back.");
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  await expect(quiet).toHaveText("Saved. The Mac gets it when it is back.");
  await expect(pushes).toHaveText("Saved. The Mac gets it when it is back.");
  expect(kept(mac)).toBeUndefined();

  answers = true;
  await expect(pushes).toHaveText("Saved, and sent to The box, The Mac.");
  await expect(pushes).toHaveAttribute("data-settings-pushes-sent", "all");
  await expect(quiet).toHaveText("Saved, and sent to The box, The Mac.");
  await expect(quiet).toHaveAttribute("data-settings-quiet-sent", "all");
  expect(kept(mac)).toEqual({
    optIn: false,
    subscription: null,
    quietHours: { from: "23:00", to: "07:30", zone: ZONE },
  });
});

// new: ticket 57: a refusal is not the last word either
test("a change an Environment refused is said to be sent once it took it at its next connection", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  await expect.poll(() => kept(mac)?.optIn).toBe(false);
  await page.route(`${mac.address}/api/push-settings`, (route) =>
    route.fulfill({
      status: 500,
      headers: { "access-control-allow-origin": site },
      json: { error: "the disk is full", code: "internal" },
    }),
  );
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  const said = quietForm(page).locator("[data-settings-quiet-sent]");
  await expect(said).toHaveText("Saved. The Mac refused it: the disk is full");

  await page.unroute(`${mac.address}/api/push-settings`);
  await mac.stop();
  await expect(envLine(page, mac).locator("[data-offline]")).toBeVisible();
  await expect(said).toHaveText("Saved. The Mac refused it: the disk is full");
  await mac.restart();
  await expect(said).toHaveText("Saved, and sent to The box, The Mac.");
  expect(kept(mac)?.quietHours).toEqual({ from: "23:00", to: "07:30", zone: ZONE });
});

// new: ticket 57: a `sync` waits its turn behind the change (`inTurn`)
test("an Environment back while another is still taking a change does not leave the line behind", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  await expect.poll(() => kept(box)?.optIn).toBe(false);
  await expect.poll(() => kept(mac)?.optIn).toBe(false);
  // The box does not answer the change; the Mac takes it only when the test lets it.
  let refused = false;
  await page.route(`${box.address}/api/push-settings`, (route) => {
    if (refused) return route.continue();
    refused = true;
    return route.abort("connectionrefused");
  });
  let asked = false;
  let answer: () => void = () => undefined;
  const answered = new Promise<void>((resolve) => (answer = resolve));
  await page.route(`${box.address}/api/hello`, async (route) => {
    asked = true;
    await answered;
    await route.continue().catch(() => undefined);
  });
  let take: () => void = () => undefined;
  const taken = new Promise<void>((resolve) => (take = resolve));
  await page.route(`${mac.address}/api/push-settings`, async (route) => {
    await taken;
    await route.continue().catch(() => undefined);
  });
  await saveQuietHours(page, { from: "23:00", to: "07:30" });

  // The box went offline, as its next `hello` says; then it is online again,
  // as the ticket it is asked once its `hello` answered says. All before the
  // change's own answer.
  await expect.poll(() => asked).toBe(true);
  const online = page.waitForRequest(
    (request) =>
      request.method() === "POST" && request.url() === `${box.address}/api/events-ticket`,
  );
  answer();
  await online;
  await expect(quietForm(page).locator("[data-settings-quiet-save]")).toHaveText("Saving…");
  expect(kept(box)?.quietHours).toBeNull();
  take();
  await expect(quietForm(page).locator("[data-settings-quiet-sent]")).toHaveText(
    "Saved, and sent to The box, The Mac.",
  );
  expect(kept(box)?.quietHours).toEqual({ from: "23:00", to: "07:30", zone: ZONE });
});

// new: ticket 57, 58: the line speaks only for the change it was shown for, and goes with it
for (const other of ["pushes", "quiet hours"] as const) {
  test(`a change another tab replaced before an Environment took it takes its line down, and is never said to be sent: ${other}`, async ({
    page,
    site,
    box,
    mac,
  }) => {
    await openPaired(page, site, "/settings", [box, mac]);
    await chooseOn(page, site, "/settings", { optIn: true, quietHours: null });
    await expect.poll(() => kept(mac)?.optIn).toBe(true);
    // The Mac answers no change, from either tab, until the test lets it.
    let answers = false;
    const fromHere: { optIn: boolean; quietHours: unknown }[] = [];
    const macTakes = `${mac.address}/api/push-settings`;
    await page.route(macTakes, (route) => {
      fromHere.push(route.request().postDataJSON());
      return answers ? route.continue() : route.abort("connectionrefused");
    });
    const waits = "Saved. The Mac gets it when it is back.";
    const all = "Saved, and sent to The box, The Mac.";
    const lineOf = (tab: Page, what: typeof other) =>
      what === "pushes"
        ? tab.locator("[data-settings-pushes-sent]")
        : quietForm(tab).locator("[data-settings-quiet-sent]");
    await toggle(page).setChecked(false);
    await expect(lineOf(page, "pushes")).toHaveText(waits);
    await saveQuietHours(page, { from: "23:00", to: "07:30" });
    await expect(lineOf(page, "quiet hours")).toHaveText(waits);

    // Another tab of the same browser replaces one of the two.
    const tab = await page.context().newPage();
    await fakePushService(tab, "granted");
    await tab.route(macTakes, (route) =>
      answers ? route.continue() : route.abort("connectionrefused"),
    );
    await tab.goto(`${site}/settings`);
    await expect(toggle(tab)).not.toBeChecked();
    if (other === "pushes") await toggle(tab).setChecked(true);
    else await saveQuietHours(tab, null);
    await expect(lineOf(tab, other)).toHaveText(waits);
    // The Mac will never take the replaced one, so its line goes before the Mac
    // answers; the other change still waits for it.
    await expect(lineOf(page, other)).toHaveCount(0);
    await expect(toggle(page)).toBeChecked({ checked: other === "pushes" });
    const still = other === "pushes" ? "quiet hours" : "pushes";
    await expect(lineOf(page, still)).toHaveText(waits);
    const now =
      other === "pushes"
        ? { optIn: true, quietHours: { from: "23:00", to: "07:30", zone: ZONE } }
        : { optIn: false, quietHours: null };
    // From here on, what the first tab sends is what the other one chose.
    fromHere.length = 0;
    await expect.poll(() => fromHere.at(-1)).toEqual(expect.objectContaining(now));

    answers = true;
    // The change that still holds is said to be sent; the replaced one never is.
    await expect(lineOf(page, still)).toHaveText(all);
    await expect(lineOf(page, other)).toHaveCount(0);
    await expect(lineOf(tab, other)).toHaveText(all);
    expect(kept(mac)).toEqual(expect.objectContaining(now));
  });
}

// new: ticket 58: a change replaced while it was still on its way
test("a change another tab replaced while it was still on its way to an Environment that missed it says nothing of it", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  await expect.poll(() => kept(mac)?.optIn).toBe(false);
  // This tab's change to the Mac hangs, and is lost when the test says so.
  let lose: () => void = () => undefined;
  const lost = new Promise<void>((resolve) => (lose = resolve));
  let hung = false;
  await page.route(`${mac.address}/api/push-settings`, async (route) => {
    if (hung) return route.continue();
    hung = true;
    await lost;
    await route.abort("connectionrefused").catch(() => undefined);
  });
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  const save = quietForm(page).locator("[data-settings-quiet-save]");
  await expect(save).toHaveText("Saving…");
  await expect.poll(() => kept(box)?.quietHours?.from).toBe("23:00");

  const tab = await page.context().newPage();
  await fakePushService(tab, "granted");
  await tab.goto(`${site}/settings`);
  await saveQuietHours(tab, { from: "21:00", to: "06:00" });
  await expect(quietForm(tab).locator('[data-settings-quiet-sent="all"]')).toBeVisible();

  lose();
  await expect(save).toHaveText("Save quiet hours");
  // At once, before the Mac's next connection could take the line down.
  expect(await quietForm(page).locator("[data-settings-quiet-sent]").count()).toBe(0);
  expect(kept(mac)?.quietHours).toEqual({ from: "21:00", to: "06:00", zone: ZONE });
});

// new: ticket 57: a second save does not stand beside what the first one said
test("a second save of the quiet hours takes down what the first one said until it is taken", async ({
  page,
  site,
  box,
}) => {
  await openPaired(page, site, "/settings", [box]);
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  const said = quietForm(page).locator("[data-settings-quiet-sent]");
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  await expect(said).toHaveText("Saved, and sent to The box.");

  // The box takes the second one only when the test lets it.
  let take: () => void = () => undefined;
  const taken = new Promise<void>((resolve) => (take = resolve));
  await page.route("**/api/push-settings", async (route) => {
    await taken;
    await route.continue().catch(() => undefined);
  });
  await saveQuietHours(page, null);
  await expect(quietForm(page).locator("[data-settings-quiet-save]")).toHaveText("Saving…");
  await expect(said).toHaveCount(0);
  take();
  await expect(said).toHaveText("Saved, and sent to The box.");
  expect(kept(box)?.quietHours).toBeNull();
});

// new: ticket 57: the quiet hours' Save, the same way
test("quiet hours saved while the Environments are still connecting wait for them, then say they took them", async ({
  page,
  site,
  box,
  mac,
}) => {
  const hellos = await holdHellos(page);
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", { optIn: false, quietHours: null });
  const form = quietForm(page);
  const save = form.locator("[data-settings-quiet-save]");
  await expect(save).toHaveText("Save quiet hours");
  await saveQuietHours(page, { from: "23:00", to: "07:30" });
  // What is being saved does not change meanwhile.
  await expect(save).toHaveText("Saving…");
  await expect(save).toBeDisabled();
  await expect(form.locator("[data-settings-quiet-on]")).toBeDisabled();
  await expect(form.locator("[data-settings-quiet-from]")).toBeDisabled();
  await expect(form.locator("[data-settings-quiet-to]")).toBeDisabled();
  await expect(form.locator("[data-settings-quiet-sent]")).toHaveCount(0);

  hellos.release();
  const said = form.locator("[data-settings-quiet-sent]");
  await expect(said).toHaveText("Saved, and sent to The box, The Mac.");
  await expect(save).toBeEnabled();
  await expect(form.locator("[data-settings-quiet-from]")).toBeEnabled();
  const quietHours = { from: "23:00", to: "07:30", zone: ZONE };
  for (const environment of [box, mac]) expect(kept(environment)?.quietHours).toEqual(quietHours);
});

test("the browser store's upgrade keeps every store's rows and adds the settings", async ({
  page,
  site,
}) => {
  // A database at version 1, as the page left it before this ticket.
  await page.goto(`${site}/blank.txt`);
  await page.evaluate(async () => {
    const { indexedDB } = globalThis as unknown as {
      indexedDB: {
        open(
          name: string,
          version: number,
        ): {
          result: {
            createObjectStore(
              name: string,
              options: { keyPath: string | string[] },
            ): {
              createIndex(name: string, path: string): void;
              put(value: unknown): void;
            };
            close(): void;
          };
          onupgradeneeded: (() => void) | null;
          onsuccess: (() => void) | null;
          onerror: (() => void) | null;
          transaction: { oncomplete: (() => void) | null } | null;
        };
      };
    };
    await new Promise<void>((resolve, reject) => {
      const request = indexedDB.open("agent-flow", 1);
      request.onupgradeneeded = () => {
        const db = request.result;
        db.createObjectStore("environments", { keyPath: "id" }).put({
          id: "env-old",
          name: "Old",
          address: "http://127.0.0.1:9",
          hostname: "old",
          version: "0.0.0",
          protocol: 1,
          state: "pair-again",
          pairedAt: 1,
          lastOnline: null,
        });
        db.createObjectStore("keys", { keyPath: "environment" });
        for (const [store, path] of [
          ["snapshots", ["environment", "route", "params"]],
          ["prepared", ["environment", "effort", "ask"]],
          ["folds", ["environment", "effort", "banner"]],
        ] as const) {
          db.createObjectStore(store, { keyPath: [...path] }).createIndex(
            "environment",
            "environment",
          );
        }
      };
      request.onsuccess = () => {
        request.result.close();
        resolve();
      };
      request.onerror = () => reject(new Error("version 1 was not made"));
    });
  });

  await page.goto(`${site}/settings`);
  await expect(page.locator(`[data-settings-environment="env-old"]`)).toBeVisible();
  expect(await readStore(page, "environments")).toEqual([
    expect.objectContaining({ id: "env-old", name: "Old" }),
  ]);
  expect(await readStore(page, "settings")).toEqual([]);
});

test("a device that has not allowed notifications is offered the permission", async ({
  page,
  site,
  box,
}) => {
  await fakePushService(page, "default");
  await openPaired(page, site, "/settings", [box]);
  await expect(page.locator('[data-settings-permission="default"]')).toBeVisible();
  await expect(page.locator("[data-settings-allow]")).toBeVisible();
  await expect(choice(page, true)).toBeEnabled();
  await expect(choice(page, false)).toBeEnabled();
  expect(await registrations(page)).toEqual([]);
});

test("a device that blocked notifications can still choose no pushes, and cannot turn them on", async ({
  page,
  site,
  box,
  mac,
}) => {
  await fakePushService(page, "denied");
  // Paired before it kept a choice: the box with pushes on, the Mac off.
  keepOn(box, { optIn: true, subscription: null, quietHours: null });
  await openPaired(page, site, "/settings", [box, mac]);
  await expect(page.locator('[data-settings-permission="denied"]')).toBeVisible();
  await expect(page.locator("[data-settings-allow]")).toHaveCount(0);
  await expect(page.locator("[data-settings-unchosen]")).toBeVisible();
  await expect(choice(page, true)).toBeDisabled();

  // "No pushes" needs no permission: every Environment's opt-in goes off.
  await setPushes(page, false);
  for (const environment of [box, mac]) {
    expect(kept(environment)).toEqual({ optIn: false, subscription: null, quietHours: null });
    await expect(envChip(page, environment)).toHaveText("pushes off");
  }
  expect(await readStore(page, "settings")).toEqual([{ optIn: false, quietHours: null }]);
  await expect(page.locator("[data-settings-unchosen]")).toHaveCount(0);
  await expect(toggle(page)).not.toBeChecked();
  await expect(toggle(page)).toBeDisabled();
});

test("allowing notifications subscribes a device that takes pushes at once", async ({
  page,
  site,
  box,
  mac,
}) => {
  await fakePushService(page, "default", "granted");
  await openPaired(page, site, "/settings", [box, mac]);
  // Opted in at pairing, but nothing can be subscribed before the permission.
  await chooseOn(page, site, "/settings", { optIn: true, quietHours: null });
  await expect(toggle(page)).toBeChecked();
  await expect.poll(() => kept(box)?.optIn).toBe(true);
  await expect.poll(() => kept(mac)?.optIn).toBe(true);
  expect(await registrations(page)).toEqual([]);

  await page.locator("[data-settings-allow]").click();
  await expect(page.locator("[data-settings-permission]")).toHaveCount(0);
  await expect
    .poll(async () => (await registrations(page)).map((one) => one.scope))
    .toEqual([scope(site, box), scope(site, mac)]);
  for (const environment of [box, mac]) {
    await expect.poll(() => kept(environment)?.subscription).toBeTruthy();
    expect(kept(environment)?.subscription).toEqual(await heldFor(page, site, environment));
  }
});

test("quiet hours saved in another zone show that zone, and save it, until this device's is chosen", async ({
  page,
  site,
  box,
  mac,
}) => {
  const away = "America/New_York";
  await openPaired(page, site, "/settings", [box, mac]);
  await chooseOn(page, site, "/settings", {
    optIn: false,
    quietHours: { from: "21:00", to: "06:00", zone: away },
  });
  const form = quietForm(page);
  await expect(form.locator("[data-settings-zone]")).toHaveText(away);

  // Saved as shown: the span in the zone it was saved in, not this device's.
  await form.locator("[data-settings-quiet-from]").fill("21:30");
  await form.locator("[data-settings-quiet-save]").click();
  await expect(form.locator('[data-settings-quiet-sent="all"]')).toBeVisible();
  for (const environment of [box, mac]) {
    expect(kept(environment)?.quietHours).toEqual({ from: "21:30", to: "06:00", zone: away });
  }

  // This device's zone, once chosen, is shown and saved.
  await form.locator("[data-settings-zone-here]").click();
  await expect(form.locator("[data-settings-zone]")).toHaveText(ZONE);
  await expect(form.locator("[data-settings-zone-here]")).toHaveCount(0);
  await form.locator("[data-settings-quiet-save]").click();
  await expect(form.locator('[data-settings-quiet-sent="all"]')).toBeVisible();
  for (const environment of [box, mac]) {
    expect(kept(environment)?.quietHours).toEqual({ from: "21:30", to: "06:00", zone: ZONE });
  }
});

test("each Environment's line names what it holds of this device's pushes: on, off, or expired", async ({
  page,
  site,
  box,
  mac,
}) => {
  // Notifications not allowed, so nothing subscribes again and the marks stay.
  await fakePushService(page, "default");
  keepOn(
    box,
    {
      optIn: true,
      subscription: {
        endpoint: "https://push.seam2.test/push/gone",
        keys: { p256dh: "gone", auth: "gone" },
      },
      quietHours: null,
    },
    true,
  );
  await openPaired(page, site, "/settings", [box, mac]);
  await expect(envChip(page, box)).toHaveText(PUSHES_OFF_EXPIRED);
  await expect(envChip(page, box)).toHaveAttribute("data-device-pushes", "expired");
  await expect(envChip(page, mac)).toHaveText("pushes off");
  await expect(envChip(page, mac)).toHaveAttribute("data-device-pushes", "off");

  await chooseOn(page, site, "/settings", { optIn: true, quietHours: null });
  await expect(envChip(page, mac)).toHaveText("pushes on");
  await expect(envChip(page, mac)).toHaveAttribute("data-device-pushes", "on");
  await expect(envChip(page, box)).toHaveText(PUSHES_OFF_EXPIRED);
});
