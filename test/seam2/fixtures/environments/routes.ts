// What ticket 78's specs (environments, pairing, forbidden) put between the
// page and the test daemons, all through `page.route`:
//
// - `serveHomes`: each Environment's `home` reaches its daemon through the
//   gate and the device session, and its lists are filled from the shell's
//   typed fixtures (`fixtures/shell/homes.ts`), because the daemon's home is
//   still the compiler's stub (no efforts, no Settled shelf) until ticket 47. The
//   daemon's own `now`, `environment` and `sidebarFolded` stay.
// - `speak`: an Environment's `hello` reaches its daemon, and its answer says
//   another protocol or Release version: a daemon too old for the page
//   ("needs a Release") or one behind another. The fixture has no
//   old-protocol daemon, so this is the option ticket 70 asked for. It also
//   says another Machine kind (ticket 27), or none (`machineKind:
//   undefined`, as a protocol-1 Environment serves none).
//
// - `serveDevices`: an Environment's `devices` reaches its daemon, and its
//   list is these rows (ticket 27: device names of every length beside their
//   chips and Revoke, at the Sidebar's width).
//
// An Environment that is gone (stopped, or torn down while the page still
// retries it) is unreachable to the page, as it would be.

import type { Page, Route } from "@playwright/test";
import type { DeviceView } from "../../../../web/src/generated/DeviceView.ts";
import type { Hello } from "../../../../web/src/generated/Hello.ts";
import type { Home } from "../../../../web/src/generated/Home.ts";
import type { TestEnvironment } from "../../fixture.ts";

/** Fills a daemon's home. */
export type Fill = (real: Home) => Home;

/**
 * Passes `route` on to its daemon and answers its daemon's response, rewritten
 * by `rewrite` when the daemon answered 2xx.
 */
export async function throughDaemon(
  route: Route,
  rewrite?: (body: unknown) => unknown,
): Promise<void> {
  let response: Awaited<ReturnType<Route["fetch"]>>;
  try {
    response = await route.fetch();
  } catch {
    return route.abort("connectionrefused");
  }
  if (rewrite === undefined || !response.ok()) return route.fulfill({ response });
  return route.fulfill({ response, json: rewrite(await response.json()) });
}

/** Serves each Environment's home through its daemon, its lists filled by `fills` (by Environment). */
export async function serveHomes(
  page: Page,
  fills: ReadonlyArray<readonly [TestEnvironment, Fill]>,
): Promise<void> {
  const byOrigin = new Map(fills.map(([environment, fill]) => [environment.address, fill]));
  await page.route(
    (url) => url.pathname === "/api/home",
    (route: Route) => {
      const fill = byOrigin.get(new URL(route.request().url()).origin);
      return throughDaemon(route, fill && ((body) => fill(body as Home)));
    },
  );
}

/**
 * Makes `environment`'s `hello` say `change` (a protocol, a Release version,
 * a Machine kind) over its daemon's own.
 */
export async function speak(
  page: Page,
  environment: TestEnvironment,
  change: Partial<Pick<Hello, "protocol" | "version" | "machineKind">>,
): Promise<void> {
  await page.route(
    (url) => url.origin === environment.address && url.pathname === "/api/hello",
    (route: Route) => throughDaemon(route, (body) => ({ ...(body as Hello), ...change })),
  );
}

/** Serves `environment`'s `devices` through its daemon, its list these rows. */
export async function serveDevices(
  page: Page,
  environment: TestEnvironment,
  devices: DeviceView[],
): Promise<void> {
  await page.route(
    (url) => url.origin === environment.address && url.pathname === "/api/devices",
    (route: Route) => throughDaemon(route, () => ({ devices })),
  );
}
