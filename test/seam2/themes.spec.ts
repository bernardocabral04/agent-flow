// Seam 2, ticket 80: both themes on every view (User Story 43; DESIGN
// "Themes", "Focus"; spec "Seam 2": "both themes"; VW-5, DS-5). Every spec
// runs in both colour schemes (`playwright.config.ts`'s `dark` and `light`
// projects); this one asks what only a cross-view sweep can: that each view
// of the cross-view world (`fixtures/cross-view/world.ts`) paints the
// device's theme whole, with no colour only the other theme has
// (`fixtures/cross-view/palette.ts`), and the focus ring its theme's way;
// that the Sidebar's switch repaints every view whole in the other theme;
// and that the theme is dark unless the device asks for light (read from the
// page's rules and its head's metas: Chromium cannot emulate no preference).
//
// New for agent-flow: matt-board had one theme. The switch itself (its
// three choices, kept per device) is `shell.spec.ts`'s; the theme on
// `<html>` before the first paint is `smoke.spec.ts`'s.

import type { Page } from "@playwright/test";
import { expect, test } from "./fixture.ts";
import { LIME } from "./fixtures/cross-view/keyboard.ts";
import { look, onlyIn, palettes, type Scheme, strays } from "./fixtures/cross-view/palette.ts";
import {
  crossWorld,
  openCross,
  PATHS,
  refuseTheDevice,
  type Settled,
  settled,
} from "./fixtures/cross-view/world.ts";

const world = crossWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box }, macOptions: { state: world.mac } });

/** The page colour of each theme (DESIGN "Surfaces"), as the browser computes it. */
const PAGE = { dark: "rgb(19, 21, 24)", light: "rgb(244, 245, 247)" } as const;
/** The light theme's outer edge on the focus ring (DESIGN "Focus": charcoal, 3:1 on white). */
const CHARCOAL = "rgb(28, 31, 36)";

/** A view, and what shows it settled (`SETTLED`). */
interface View {
  readonly name: string;
  readonly path: string;
  readonly ready: Settled;
  /** What shows it settled on the phone, when not `ready`. */
  readonly phoneReady?: Settled;
}

/** Every view. */
const VIEWS: readonly View[] = [
  { name: "home", path: PATHS.home, ready: "home" },
  { name: "the effort page", path: PATHS.effort, ready: "effort" },
  { name: "a room", path: PATHS.room("04"), ready: "room" },
  {
    name: "a Prototype room",
    path: PATHS.room("06"),
    ready: "prototype",
    phoneReady: "phonePrototype",
  },
  { name: "an Offline room", path: PATHS.remoteRoom, ready: "remoteRoom" },
  { name: "a Document", path: PATHS.document("CONTEXT.md"), ready: "document" },
  { name: "the Environments", path: PATHS.environments, ready: "environments" },
  { name: "the devices", path: PATHS.devices, ready: "devices" },
  { name: "the pairing page", path: PATHS.pair, ready: "pair" },
  { name: "Settings", path: PATHS.settings, ready: "settings" },
];

/** The other theme. */
const otherScheme = (scheme: Scheme): Scheme => (scheme === "dark" ? "light" : "dark");

/** The device's scheme of this project. */
function schemeOf(colorScheme: unknown): Scheme {
  return colorScheme === "light" ? "light" : "dark";
}

/** The view paints `scheme` whole: its page colour, and no colour only the other theme has. */
async function expectWhole(page: Page, scheme: Scheme, where: string): Promise<void> {
  await expect
    .poll(async () => (await look(page)).page, `${where}: the page colour`)
    .toBe(PAGE[scheme]);
  const other = otherScheme(scheme);
  const foreign = onlyIn(await palettes(page), other);
  expect(foreign.length, "the other theme has colours of its own").toBeGreaterThan(0);
  expect(await strays(page, foreign), `${where}: colours only the ${other} theme has`).toEqual([]);
}

/** The first Tab stop's focus ring: lime, and on light its charcoal outer edge. */
async function expectRing(page: Page, scheme: Scheme, where: string): Promise<void> {
  await page.evaluate(
    "document.activeElement instanceof HTMLElement && document.activeElement.blur()",
  );
  await page.keyboard.press("Tab");
  const shadow = (await page.evaluate(
    "document.activeElement === null ? '' : getComputedStyle(document.activeElement).boxShadow",
  )) as string;
  expect(shadow, `${where}: the ring`).toContain(LIME);
  if (scheme === "light")
    expect(shadow, `${where}: the ring's edge`).toContain(`${CHARCOAL} 0px 0px 0px 5.5px`);
  else expect(shadow, `${where}: no edge on dark`).toContain("rgba(0, 0, 0, 0) 0px 0px 0px 5.5px");
}

test("every view paints the device's theme whole, its focus ring included", async ({
  page,
  site,
  box,
  mac,
}, testInfo) => {
  const scheme = schemeOf(testInfo.project.use.colorScheme);
  for (const view of VIEWS) {
    await openCross(page, site, box, mac, view.path);
    await settled(page, view.ready);
    expect((await look(page)).theme, `${view.name}: no theme chosen`).toBeNull();
    await expectWhole(page, scheme, view.name);
    await expectRing(page, scheme, view.name);
  }
});

test("the switch to the other theme repaints every view whole", async ({
  page,
  site,
  box,
  mac,
}, testInfo) => {
  const scheme = schemeOf(testInfo.project.use.colorScheme);
  const other = otherScheme(scheme);
  await openCross(page, site, box, mac, PATHS.home);
  await page.locator(`[data-sidebar] [data-theme-choice="${other}"]`).click();
  await expect.poll(async () => (await look(page)).theme).toBe(other);
  for (const view of VIEWS) {
    await openCross(page, site, box, mac, view.path);
    await settled(page, view.ready);
    expect((await look(page)).theme, `${view.name}: the choice kept`).toBe(other);
    await expectWhole(page, other, `${view.name}, switched`);
    await expectRing(page, other, `${view.name}, switched`);
  }
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("every view and the drawer paint the device's theme whole", async ({
    page,
    site,
    box,
    mac,
  }, testInfo) => {
    const scheme = schemeOf(testInfo.project.use.colorScheme);
    for (const view of VIEWS) {
      await openCross(page, site, box, mac, view.path);
      await settled(page, view.phoneReady ?? view.ready);
      await expectWhole(page, scheme, `phone ${view.name}`);
    }
    await page.locator("[data-menu-button]").tap();
    await expect(page.locator("[data-phone-menu] [data-sidebar]")).toBeVisible();
    await expectWhole(page, scheme, "the drawer");
  });
});

// The Forbidden view needs a page the gate refuses from its first request on
// (`forbidden.spec.ts`'s refusal), so it is a case of its own.
test("the Forbidden view paints the device's theme whole, and the other theme once chosen", async ({
  page,
  site,
  box,
  mac,
}, testInfo) => {
  const scheme = schemeOf(testInfo.project.use.colorScheme);
  const other = otherScheme(scheme);
  refuseTheDevice(box);
  await openCross(page, site, box, mac, PATHS.effort);
  await settled(page, "forbidden");
  await expectWhole(page, scheme, "the Forbidden view");
  await expectRing(page, scheme, "the Forbidden view");
  // The other theme, as the switch stores it (BST-1; the switch itself is shell.spec.ts's).
  await page.evaluate(`localStorage.setItem("agent-flow:theme", ${JSON.stringify(other)})`);
  await page.reload();
  await settled(page, "forbidden");
  expect((await look(page)).theme).toBe(other);
  await expectWhole(page, other, "the Forbidden view, switched");
  await expectRing(page, other, "the Forbidden view, switched");
});

// DESIGN "Themes": "With no device preference, dark." This checks the rule,
// not the paint: Chromium emulates `no-preference` as light, so no context
// can show the paint. It reads every color-scheme the page's own rules give
// :root, html or body, in any grouping rule (@media, @supports, @layer,
// nesting): unconditionally dark, and light only under the device's light query.
test("the device's theme is dark unless the device asks for light", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.home);
  await settled(page, "home");
  const rules = (await page.evaluate(`(() => {
    const out = [];
    const ROOTS = [":root", "html", "body"];
    const walk = (list, conditions) => {
      for (const rule of list) {
        let inner = conditions;
        if (rule instanceof CSSStyleRule) {
          const selectors = rule.selectorText.split(",").map((s) => s.trim());
          if (selectors.some((s) => ROOTS.includes(s)) && rule.style.colorScheme !== "") {
            out.push({ conditions, scheme: rule.style.colorScheme });
          }
        } else if (rule instanceof CSSConditionRule) {
          inner = [...conditions, rule.conditionText];
        }
        if (rule.cssRules !== undefined) walk(rule.cssRules, inner);
      }
    };
    for (const sheet of document.styleSheets) {
      let list;
      try { list = sheet.cssRules; } catch { continue; }
      walk(list, sheet.media.length === 0 ? [] : [sheet.media.mediaText]);
    }
    return out;
  })()`)) as { conditions: string[]; scheme: string }[];
  expect(
    rules.filter((rule) => rule.conditions.length === 0).map((rule) => rule.scheme),
    "the unconditional color-scheme of :root, html and body",
  ).toEqual(["dark"]);
  expect(
    rules.filter((rule) => rule.conditions.length > 0),
    "every color-scheme of :root, html and body under a condition",
  ).toEqual([{ conditions: ["(prefers-color-scheme: light)"], scheme: "light" }]);
});

// DESIGN "Themes", before the CSS loads: the head's metas, as the page holds
// them once store/theme.ts has run with no stored theme (System). Read, not
// painted, for the reason above.
test("the head's metas are dark unless the device asks for light", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.home);
  await settled(page, "home");
  const head = (await page.evaluate(`(() => ({
    colorScheme: document.querySelector('meta[name="color-scheme"]')?.getAttribute("content") ?? null,
    themeColor: [...document.querySelectorAll('meta[name="theme-color"]')].map((meta) => ({
      scheme: meta.dataset.scheme ?? null,
      media: meta.getAttribute("media"),
    })),
  }))()`)) as {
    colorScheme: string | null;
    themeColor: { scheme: string | null; media: string | null }[];
  };
  // The UA takes the device's stated preference, else the first: dark.
  expect(head.colorScheme, "meta color-scheme").toBe("dark light");
  expect(head.themeColor, "the theme-color metas").toEqual([
    { scheme: "dark", media: "not (prefers-color-scheme: light)" },
    { scheme: "light", media: "(prefers-color-scheme: light)" },
  ]);
});
