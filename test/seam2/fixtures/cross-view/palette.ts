// The themes' palettes, read from the page itself (ticket 80; DESIGN
// "Themes": "Light is a full theme … every token below has both values";
// DS-1, DS-5): what each colour token of `web/src/styles/tokens.css`
// resolves to under each theme, and every colour a view paints that belongs
// only to the theme not shown.
//
// A token's colour is read by a probe element painted `var(--token)` while
// `<html data-theme>` names one theme then the other, then put back, all in
// one task, so nothing is painted in between. A colour "only the other theme
// has" is one some token resolves to under that theme and no token resolves
// to under the shown one: a view that paints it is stuck on the other theme
// (a colour that does not follow `light-dark()`).

import type { Page } from "@playwright/test";

export type Scheme = "dark" | "light";

/** Each theme's colours: every colour token's computed value, by token. */
export type Palettes = Record<Scheme, Record<string, string>>;

const PALETTES = `(() => {
  const names = new Set();
  for (const sheet of document.styleSheets) {
    let rules;
    try { rules = sheet.cssRules; } catch { continue; }
    for (const rule of rules) {
      if (!(rule instanceof CSSStyleRule) || !rule.selectorText.startsWith(":root")) continue;
      for (const name of rule.style) if (name.startsWith("--")) names.add(name);
    }
  }
  const root = document.documentElement;
  const before = root.getAttribute("data-theme");
  const probe = document.createElement("div");
  document.body.append(probe);
  const out = {};
  for (const scheme of ["dark", "light"]) {
    root.setAttribute("data-theme", scheme);
    const colours = {};
    for (const name of names) {
      probe.style.backgroundColor = "";
      probe.style.backgroundColor = "var(" + name + ")";
      const value = getComputedStyle(probe).backgroundColor;
      // Not a colour (a size, a font) leaves the initial value: transparent.
      if (value !== "rgba(0, 0, 0, 0)") colours[name] = value;
    }
    out[scheme] = colours;
  }
  probe.remove();
  if (before === null) root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", before);
  return out;
})()`;

/** Each theme's colour tokens, as this page resolves them. */
export async function palettes(page: Page): Promise<Palettes> {
  return (await page.evaluate(PALETTES)) as Palettes;
}

/** The colours only `scheme` has: some token's under it, no token's under the other theme. */
export function onlyIn(p: Palettes, scheme: Scheme): string[] {
  const other = new Set(Object.values(p[scheme === "dark" ? "light" : "dark"]));
  return [...new Set(Object.values(p[scheme]))].filter((colour) => !other.has(colour));
}

/** One colour a view paints that belongs only to the other theme. */
export interface Stray {
  readonly what: string;
  readonly property: string;
  readonly colour: string;
}

const STRAYS = `((foreign) => {
  const wanted = new Set(foreign);
  const out = [];
  const label = (el) => {
    const data = el.getAttributeNames().filter((n) => n.startsWith("data-")).map((n) => n + "=" + el.getAttribute(n)).join(" ");
    return el.tagName.toLowerCase() + (el.className && typeof el.className === "string" ? "." + el.className.split(" ")[0] : "") + (data === "" ? "" : " [" + data + "]");
  };
  for (const el of document.querySelectorAll("body *")) {
    if (el.getClientRects().length === 0) continue;
    const s = getComputedStyle(el);
    if (s.visibility === "hidden" || s.display === "none") continue;
    const painted = [["color", s.color], ["background-color", s.backgroundColor]];
    for (const side of ["Top", "Right", "Bottom", "Left"]) {
      if (parseFloat(s["border" + side + "Width"]) > 0 && s["border" + side + "Style"] !== "none") {
        painted.push(["border-" + side.toLowerCase() + "-color", s["border" + side + "Color"]]);
      }
    }
    if (el instanceof SVGElement) painted.push(["fill", s.fill], ["stroke", s.stroke]);
    for (const [property, colour] of painted) {
      if (wanted.has(colour)) out.push({ what: label(el), property, colour });
    }
  }
  return out;
})`;

/** Every colour the page paints now that only `foreign` (the other theme's colours) holds. */
export async function strays(page: Page, foreign: readonly string[]): Promise<Stray[]> {
  return (await page.evaluate(`${STRAYS}(${JSON.stringify(foreign)})`)) as Stray[];
}

/** The page's colour and theme attribute, as the browser has them. */
export async function look(page: Page): Promise<{ theme: string | null; page: string }> {
  return (await page.evaluate(
    `({ theme: document.documentElement.getAttribute("data-theme"), page: getComputedStyle(document.body).backgroundColor })`,
  )) as { theme: string | null; page: string };
}
