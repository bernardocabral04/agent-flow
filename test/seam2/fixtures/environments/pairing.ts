// Pairing as ticket 78's specs drive it: a Pairing code link from
// `agent-flow pair` on a test Environment, opened on the test's page origin,
// and the devices the Environment keeps in its pairing sessions file.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type TestEnvironment } from "../../fixture.ts";

/** A fresh Pairing code link from `agent-flow pair` on `environment`. */
export function pairLink(environment: TestEnvironment): string {
  const ran = environment.run(["pair"]);
  expect(ran.code, ran.stderr).toBe(0);
  return ran.stdout.trim();
}

/** `link` opened on the test's page origin: its path and its `#`, as on the real one. */
export function onSite(site: string, link: string): string {
  const url = new URL(link);
  return `${site}${url.pathname}${url.hash}`;
}

/** The code of a pairing link: after the last `&` of its `#`. */
export function codeOf(link: string): string {
  const hash = new URL(link).hash;
  return hash.slice(hash.lastIndexOf("&") + 1);
}

/** The devices `environment` keeps in its pairing sessions file. */
export function pairedOn(environment: TestEnvironment): { name: string; pushes: boolean }[] {
  const file = JSON.parse(readFileSync(join(environment.stateDir, "pairing.json"), "utf8")) as {
    devices: { name: string; pushes: boolean }[];
  };
  return file.devices;
}
