// Seam 2, ticket 78: pairing (ADR 0034, pairing steps 1 to 3 and 6; spec
// "Environments"; User Stories 77 to 80, 94), in both colour schemes (VW-5).
//
// - From a link: `agent-flow pair` on the Environment prints
//   `<page>/environments/add#<API address>&<code>`; the page asks `pair-info`,
//   shows the hostname, Environment id and version, takes the names and the
//   pushes, and redeems. The code never leaves the `#`: no request's URL or
//   Referer holds it, the browser store never keeps it, and the address bar
//   drops it once it is used.
// - From a QR code's link: "Pair another device" on a paired device shows the
//   link and its QR code; a phone opens that link and pairs, pushes on by
//   default, and the first device lists it, then revokes it.
//
// Elements are found by `data-*` (`data-view="pair"`, `data-pair-*`,
// `data-sidebar-environment`, `data-environment-*`, `data-device*`).

import { hostname } from "node:os";
import type { Browser, Page } from "@playwright/test";
import { encode } from "../../web/node_modules/uqr/dist/index.mjs";
import { BOX, DEVICE_NAME, expect, openPaired, REDEEM_MS, readStore, test } from "./fixture.ts";
import { codeOf, onSite, pairedOn, pairLink } from "./fixtures/environments/pairing.ts";
import { serveHomes } from "./fixtures/environments/routes.ts";
import { boxHome } from "./fixtures/shell/homes.ts";

/** Every URL and Referer the page sends, as it sends them. */
function watchRequests(page: Page): string[] {
  const seen: string[] = [];
  page.on("request", (request) => {
    seen.push(request.url());
    const referer = request.headers().referer;
    if (referer !== undefined) seen.push(referer);
  });
  return seen;
}

/** Every value of every record of every object store, as text. */
async function storeText(page: Page): Promise<string> {
  const stores = ["environments", "keys", "snapshots", "prepared", "folds"];
  const all = await Promise.all(stores.map((store) => readStore(page, store)));
  return JSON.stringify(all);
}

const environmentLine = (page: Page, id: string) =>
  page.locator(`nav[data-sidebar] [data-sidebar-environment="${id}"]`);

test.describe("pairing from a link", () => {
  test.use({ boxOptions: { paired: false } });

  test("shows the daemon's hostname, Environment id and version, pairs under the names given, and the code never leaves the #", async ({
    page,
    site,
    box,
  }) => {
    await serveHomes(page, [[box, boxHome]]);
    const link = pairLink(box);
    const code = codeOf(link);
    expect(new URL(link).hash).toBe(`#${box.address}&${code}`);
    const requests = watchRequests(page);

    await page.goto(onSite(site, link));
    const view = page.locator('[data-view="pair"]');
    await expect(view.locator("[data-pair-hostname]")).toHaveText(hostname());
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    const version = (await view.locator("[data-pair-version]").textContent())?.trim() ?? "";
    expect(version).toMatch(/\S/);
    // The name defaults to the hostname; pushes default off on the Mac.
    await expect(view.locator("[data-pair-name]")).toHaveValue(hostname());
    await expect(view.locator("[data-pair-pushes]")).not.toBeChecked();

    await view.locator("[data-pair-name]").fill("Box at home");
    await view.locator("[data-pair-device-name]").fill("seam2-mac-browser");
    await view.locator("[data-pair-submit]").click();

    // Home, with the box paired and live, its efforts in the Sidebar. The
    // redeem fsyncs before it answers: REDEEM_MS.
    await expect(page).toHaveURL(`${site}/`, { timeout: REDEEM_MS });
    const line = environmentLine(page, BOX);
    await expect(line.locator("[data-environment-open]")).toHaveText("Box at home");
    await expect(line.locator("[data-environment-state]")).toHaveAttribute(
      "data-environment-state",
      "live",
    );
    await expect(line.locator("[data-environment-version]")).toHaveText(version);
    await expect(
      page.locator(`nav[data-sidebar] [data-sidebar-effort="${BOX}/alpha-2026-12-12"]`),
    ).toBeVisible();

    // The Environment knows the device by the name given, pushes off.
    expect(pairedOn(box)).toEqual([
      expect.objectContaining({ name: "seam2-mac-browser", pushes: false }),
    ]);

    // The browser keeps the row and a non-extractable key, never the code.
    const [row] = await readStore(page, "environments");
    expect(row).toMatchObject({ id: BOX, name: "Box at home", address: box.address });
    const [key] = await readStore(page, "keys");
    expect(key).toMatchObject({
      environment: BOX,
      privateKey: { cryptoKey: "private", extractable: false },
    });
    expect(await storeText(page)).not.toContain(code);

    // No request's URL or Referer held the code; the address bar dropped it.
    expect(requests.length).toBeGreaterThan(0);
    expect(requests.filter((text) => text.includes(code))).toEqual([]);
    expect(new URL(page.url()).hash).toBe("");
  });

  test("a used code says so, offers how to get another, and leaves neither the address bar nor history", async ({
    page,
    site,
    box,
  }) => {
    const link = pairLink(box);
    const code = codeOf(link);
    await page.goto(onSite(site, link));
    await page.locator("[data-pair-submit]").click();
    // The redeem fsyncs before it answers: REDEEM_MS.
    await expect(page).toHaveURL(`${site}/`, { timeout: REDEEM_MS });

    await page.goto(onSite(site, link));
    const error = page.locator('[data-view="pair"] [data-pair-error]');
    await expect(error).toBeVisible();
    await expect(error).toContainText("agent-flow pair");
    await expect(page.locator("[data-pair-submit]")).toHaveCount(0);

    // BST-4: a refused code is gone from the `#` and from its history entry.
    expect(new URL(page.url()).hash).toBe("");
    await page.goBack();
    await expect(page).toHaveURL(`${site}/`);
    await page.goForward();
    await expect(page).toHaveURL(`${site}/environments/add`);
    expect(page.url()).not.toContain(code);
  });

  test("a link with no address and code shows how to pair", async ({ page, site }) => {
    await page.goto(`${site}/environments/add`);
    await expect(page.locator('[data-view="pair"] [data-pair-how]')).toBeVisible();
  });
});

/** A phone-sized page in a context of its own: another device. */
async function phone(browser: Browser, colorScheme: "dark" | "light"): Promise<Page> {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    colorScheme,
  });
  return context.newPage();
}

test("pairs another device from the QR code's link, which the first device lists and can revoke", async ({
  page,
  site,
  box,
  browser,
}, testInfo) => {
  await serveHomes(page, [[box, boxHome]]);
  await openPaired(page, site, "/", [box]);
  const line = environmentLine(page, BOX);
  await expect(line.locator("[data-environment-state]")).toHaveAttribute(
    "data-environment-state",
    "live",
  );
  await line.locator("[data-environment-toggle]").click();
  // By keyboard: focus moves to the link's Done, which replaces the button.
  await line.locator("[data-pair-another]").focus();
  await page.keyboard.press("Enter");
  await expect(line.locator("[data-pair-link-close]")).toBeFocused();

  // The QR code draws the link the daemon minted, module for module.
  const qr = line.locator("svg[data-qr-link]");
  const link = (await qr.getAttribute("data-qr-link")) ?? "";
  await expect(line.locator("[data-pair-link-text]")).toHaveText(link);
  expect(new URL(link).hash).toMatch(new RegExp(`^#${box.address}&[A-Za-z0-9_-]{8,128}$`));
  const drawn = new Set<string>();
  for (const [, x, y] of ((await qr.locator("path").getAttribute("d")) ?? "").matchAll(
    /M(\d+) (\d+)h1v1h-1z/g,
  )) {
    drawn.add(`${x},${y}`);
  }
  const encoded = encode(link, { ecc: "M", border: 2 });
  const dark = new Set<string>();
  encoded.data.forEach((row, y) => {
    row.forEach((on, x) => {
      if (on) dark.add(`${x},${y}`);
    });
  });
  expect(drawn).toEqual(dark);
  await expect(qr).toHaveAttribute("viewBox", `0 0 ${encoded.size} ${encoded.size}`);

  // The phone opens it: pushes on by default.
  const scheme = testInfo.project.name === "light" ? "light" : "dark";
  const other = await phone(browser, scheme);
  try {
    await serveHomes(other, [[box, boxHome]]);
    await other.goto(onSite(site, link));
    const view = other.locator('[data-view="pair"]');
    await expect(view.locator("[data-pair-environment]")).toHaveText(BOX);
    await expect(view.locator("[data-pair-pushes]")).toBeChecked();
    await view.locator("[data-pair-device-name]").fill("seam2-phone");
    await view.locator("[data-pair-submit]").click();
    // Headless Chromium allows no notifications: it pairs, and says the phone
    // takes no pushes yet. The redeem fsyncs before it answers: REDEEM_MS.
    const unallowed = view.locator("[data-pair-unallowed]");
    await expect(unallowed).toBeVisible({ timeout: REDEEM_MS });
    expect(pairedOn(box)).toContainEqual(
      expect.objectContaining({ name: "seam2-phone", pushes: true }),
    );
    await unallowed.locator('a[href="/"]').click();
    await expect(other).toHaveURL(`${site}/`);

    // Done returns focus to "Pair another device".
    await line.locator("[data-pair-link-close]").focus();
    await page.keyboard.press("Enter");
    await expect(line.locator("[data-pair-another]")).toBeFocused();

    // The first device lists it beside itself, then revokes it, by keyboard.
    await line.locator("[data-environment-toggle]").click();
    await line.locator("[data-environment-toggle]").click();
    const devices = line.locator("[data-device]");
    await expect(devices).toHaveCount(2);
    await expect(
      line.locator(`[data-device="${DEVICE_NAME}"] [data-device-current]`),
    ).toBeVisible();
    const phoneRow = line.locator('[data-device="seam2-phone"]');
    await phoneRow.locator("[data-device-revoke]").focus();
    await page.keyboard.press("Enter");
    await expect(phoneRow.locator("[data-device-revoke-confirm]")).toBeFocused();
    // Cancel returns focus to Revoke.
    await page.keyboard.press("Tab");
    await expect(phoneRow.locator("[data-device-revoke-cancel]")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(phoneRow.locator("[data-device-revoke]")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(phoneRow.locator("[data-device-revoke-confirm]")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(devices).toHaveCount(1);
    // Its row is gone: focus lands on the list's heading, not the page.
    await expect(line.locator("[data-devices-heading]")).toBeFocused();
    expect(pairedOn(box).map((device) => device.name)).not.toContain("seam2-phone");

    // The phone's next hello is a 401: it pairs again, its data cleared.
    await other.reload();
    const otherLine = other.locator(`[data-sidebar-environment="${BOX}"]`);
    await other.locator("[data-menu-button]").click();
    await expect(otherLine.locator("[data-environment-state]")).toHaveAttribute(
      "data-environment-state",
      "pair-again",
    );
    expect(await readStore(other, "keys")).toEqual([]);
  } finally {
    await other.context().close();
  }
});
