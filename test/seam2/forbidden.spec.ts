// Seam 2, ticket 78: the Forbidden view, the gate's 403 as the page draws it
// (ADR 0005, 0007; spec "Environments"), in both colour schemes (VW-5).
// Ported from matt-board's `test/seam2/26-forbidden.spec.ts`: the device's
// name, its full StableID and the one Allowed-device line to copy. There the
// Board served the 403 page itself; here the page draws it from the daemon's
// 403 `gate` body.
//
// The gate refuses the browser's CORS preflight like any request, so a device
// the gate refuses first sees its signed request fail at the network level.
// The page then probes the Environment once with a simple `GET` of `devices`
// (no custom header, so no preflight); the gate's 403 arrives with CORS
// headers for the page's origin, and the page draws Forbidden (the ticket's
// note from main). Here the stub whois names another device, not on the
// Allowed-device list, at the address serve forwards.
//
// Elements are found by `data-*`: the view (`data-view="forbidden"`), the
// device (`data-forbidden-device`), its StableID (`data-forbidden-stable-id`),
// the line (`data-forbidden-line`) and the Allowed-device list
// (`data-forbidden-list`).

import { BOX, expect, openPaired, readStore, type TestEnvironment, test } from "./fixture.ts";
import { codeOf, onSite, pairLink } from "./fixtures/environments/pairing.ts";
import { ALLOWED_DEVICE, UNLISTED_DEVICE } from "./whois.ts";

/** The forwarded IP whois now maps to the box: a known device, not on the list. */
function refuseTheDevice(environment: TestEnvironment): void {
  environment.whois.set({ ...UNLISTED_DEVICE, ip: ALLOWED_DEVICE.ip });
}

const LINE = `${UNLISTED_DEVICE.stableId} ${UNLISTED_DEVICE.name}`;

test("a device outside the Allowed-device list sees the 403 naming it, its StableID and the line to copy", async ({
  page,
  site,
  box,
}) => {
  refuseTheDevice(box);
  const preflights: string[] = [];
  page.on("requestfailed", (request) => {
    if (new URL(request.url()).origin === box.address) preflights.push(request.method());
  });
  await openPaired(page, site, `/e/${BOX}/alpha-2026-12-12`, [box]);

  const view = page.locator('[data-view="forbidden"]');
  await expect(view).toBeVisible();
  await expect(view).toHaveAttribute("data-environment", BOX);
  await expect(view.locator("[data-forbidden-title]")).toHaveText(
    "This device cannot open The box",
  );
  await expect(view.locator("[data-forbidden-device]")).toHaveText(UNLISTED_DEVICE.name);
  await expect(view.locator("[data-forbidden-stable-id]")).toHaveText(UNLISTED_DEVICE.stableId);
  // The one line to copy: `<StableID> <name>`.
  await expect(view.locator("[data-forbidden-line]")).toHaveText(LINE);
  await expect(view.locator("[data-forbidden-list]")).toContainText("allowed-devices");

  // The signed request failed at its preflight; the simple probe reached the gate.
  expect(preflights.length).toBeGreaterThan(0);
  const probes = box
    .passed()
    .filter(
      (entry) =>
        entry.method === "GET" && entry.url === "/api/devices" && entry.headers.dpop === undefined,
    );
  expect(probes.length).toBeGreaterThan(0);
  expect(probes.map((entry) => entry.status)).toEqual(probes.map(() => 403));
});

test("a refused device sees it from the Sidebar too, and the Environment is kept", async ({
  page,
  site,
  box,
}) => {
  refuseTheDevice(box);
  await openPaired(page, site, "/", [box]);
  const line = page.locator(`nav[data-sidebar] [data-sidebar-environment="${BOX}"]`);
  await expect(line.locator("[data-environment-state]")).toHaveAttribute(
    "data-environment-state",
    "forbidden",
  );
  await line.locator("[data-environment-open]").click();
  await expect(page.locator('[data-view="forbidden"] [data-forbidden-line]')).toHaveText(LINE);
  // Nothing was forgotten: a 403 is not a 401.
  await expect(line).toBeVisible();
  expect(await readStore(page, "keys")).toEqual([expect.objectContaining({ environment: BOX })]);
  expect(await readStore(page, "environments")).toEqual([
    expect.objectContaining({ id: BOX, state: "paired" }),
  ]);
});

test("the pairing page shows the 403 when the gate refuses the device it pairs", async ({
  page,
  site,
  box,
}) => {
  const link = pairLink(box);
  refuseTheDevice(box);
  await page.goto(onSite(site, link));
  const view = page.locator('[data-view="forbidden"]');
  await expect(view.locator("[data-forbidden-line]")).toHaveText(LINE);
  await expect(view.locator("[data-forbidden-device]")).toHaveText(UNLISTED_DEVICE.name);
  // BST-4: the refused code left the address bar, and its history entry.
  expect(new URL(page.url()).hash).toBe("");
  expect(page.url()).not.toContain(codeOf(link));
});
