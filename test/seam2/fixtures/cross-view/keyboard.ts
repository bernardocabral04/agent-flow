// The keyboard sweep's helpers (ticket 80; DESIGN "Focus"; User Story 65): a
// Tab walk over a whole page that records every stop, checks each for the
// lime focus ring, and compares the stops with every clickable element the
// page shows.
//
// Ported from matt-board's `test/seam2/fixtures/27/keyboard.ts`. Changed in
// agent-flow: the ring is DESIGN's, a `box-shadow` (2 px gap of the card
// colour, 2 px lime, on light an outer charcoal edge) over a transparent
// outline that forced-colours mode paints (`web/src/styles/global.css`), so a
// stop's ring is read from its shadow, as `shell.spec.ts` reads it.
//
// "Clickable" is what a pointer can activate: links with an href, buttons,
// form controls, summaries, anything with an interactive role or a tabindex,
// and any other element the page draws with a pointer cursor (a click
// handler on a plain element, which the keyboard could never reach). A
// pointer-cursor element that holds a link (a bigger mouse target for the
// link inside it) counts as reached when its link is. Disabled controls,
// elements hidden from layout, everything outside an open modal dialog
// (inert behind it) and controls inside a cross-origin frame (the
// Prototype's own page) are not counted; the frame itself is.

import type { Page } from "@playwright/test";

/** The lime of the focus ring, as the browser computes it. */
export const LIME = "rgb(182, 240, 28)";

/** The focus ring's reach outside a control (DESIGN "Focus": 2 px gap, 2 px ring, 1.5 px edge). */
const RING_REACH = 5.5;

/** One Tab stop as the walk saw it. */
export interface Stop {
  readonly id: number;
  /** Its `data-*` attributes and label, or its markup's start: for messages. */
  readonly what: string;
  /** A native control the browser activates from the keyboard itself (button, a[href], input …). */
  readonly native: boolean;
  /** The lime layer's width beyond the gap, in px; 0 with no lime layer. */
  readonly lime: number;
  /** Its outline style (the forced-colours ring): never `none`. */
  readonly outline: string;
  /** Its box intersects the viewport once focused (the browser scrolled it in). */
  readonly onScreen: boolean;
  /** The edges (the screen's, or a clipping ancestor's) that cut into its ring. */
  readonly clippedBy: readonly string[];
}

/** One way a stop's ring falls short of DESIGN "Focus". */
export type RingFault = "no lime" | "no outline" | "off screen" | "clipped";

/**
 * How `stop`'s ring falls short: no lime layer 2 px wide, no outline (the
 * ring forced-colours mode paints), off screen, or cut by an edge. A frame is
 * not asked for one: its focus is drawn inside it, by its own page.
 */
export function ringFaults(stop: Stop): RingFault[] {
  if (stop.what.startsWith("iframe")) return [];
  const faults: RingFault[] = [];
  if (stop.lime < 2 - 0.01) faults.push("no lime");
  if (stop.outline === "none") faults.push("no outline");
  if (!stop.onScreen) faults.push("off screen");
  if (stop.clippedBy.length > 0) faults.push("clipped");
  return faults;
}

/** `stop` and its ring, for a message. */
export function ringLine(stop: Stop): string {
  return `${stop.what} (lime ${stop.lime}px, outline ${stop.outline}${stop.onScreen ? "" : ", off screen"}${
    stop.clippedBy.length === 0 ? "" : `, clipped by ${stop.clippedBy.join(" < ")}`
  })`;
}

export interface Walk {
  readonly stops: readonly Stop[];
  /** Focus came back round to the first stop (no trap held it; the walk did not just run out). */
  readonly wrapped: boolean;
  /** Clickable elements the walk never reached. */
  readonly missed: readonly string[];
  /**
   * Stops with no whole lime ring: no lime layer, under 2 px, no outline (the
   * ring forced-colours mode paints), off screen, or clipped. A frame is not
   * asked for one: its focus is drawn inside it, by its own page.
   */
  readonly noRing: readonly string[];
  /** Stops that are not native controls: each needs its own Enter/Space handling. */
  readonly custom: readonly string[];
}

// Runs in the page: give each element a stable number (an expando, never a DOM attribute).
const SETUP = `(() => {
  if (window.__kb) return;
  const ids = new WeakMap();
  let next = 1;
  const idOf = (el) => { if (!ids.has(el)) ids.set(el, next++); return ids.get(el); };
  const label = (el) => {
    const data = el.getAttributeNames()
      .filter((n) => n.startsWith("data-") || n === "aria-label")
      .map((n) => n + "=" + el.getAttribute(n))
      .join(" ");
    const text = (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 40);
    return el.tagName.toLowerCase() + (data === "" ? "" : " [" + data + "]") + ' "' + text + '"';
  };
  const NATIVE = "a[href], button, input, select, textarea, summary, iframe";
  const CLICKABLE = [
    "a[href]", "button", "input", "select", "textarea", "summary", "iframe",
    "[role=button]", "[role=link]", "[role=tab]", "[role=checkbox]", "[role=radio]", "[role=switch]",
    "[role=menuitem]", "[role=option]", "[role=slider]", "[tabindex]:not([tabindex='-1'])", "[onclick]",
  ].join(", ");
  const shown = (el) => {
    if (el.getClientRects().length === 0) return false;
    const s = getComputedStyle(el);
    return s.visibility !== "hidden" && s.display !== "none";
  };
  const disabled = (el) => el.matches(":disabled") || el.closest("[inert]") !== null;
  window.__kb = {
    idOf,
    label,
    native: (el) => el.matches(NATIVE),
    clickables: () => {
      // An open modal dialog (a <dialog>, or the phone's drawer) makes the rest of the page inert: only what it holds counts.
      const drawer = [...document.querySelectorAll('[aria-modal="true"]')].find(shown);
      const scope = document.querySelector("dialog:modal") ?? drawer ?? document.body;
      const out = new Set();
      for (const el of scope.querySelectorAll(CLICKABLE)) if (shown(el) && !disabled(el)) out.add(el);
      // A pointer cursor on an element no clickable contains: a click handler the keyboard cannot reach.
      for (const el of scope.querySelectorAll("*")) {
        if (out.has(el) || !shown(el) || getComputedStyle(el).cursor !== "pointer") continue;
        if (el.closest(CLICKABLE) !== null || el.closest("label") !== null) continue;
        if (el.parentElement !== document.body && getComputedStyle(el.parentElement).cursor === "pointer") continue;
        out.add(el);
      }
      return [...out].map((el) => ({
        id: idOf(el),
        what: label(el),
        // A mouse shortcut for the links it holds: reached through them.
        via: el.matches(CLICKABLE) ? [] : [...el.querySelectorAll("a[href]")].filter(shown).map(idOf),
      }));
    },
  };
})()`;

// The focused element as a stop. Its ring: the lime layer of its box-shadow
// (each layer \`<color> 0px 0px 0px <spread>\`), beyond the layer drawn before it.
const ACTIVE = `((reach, lime) => {
  const el = document.activeElement;
  if (el === null || el === document.body || el === document.documentElement) return null;
  const s = getComputedStyle(el);
  const layersOf = (node) => {
    const shadow = getComputedStyle(node).boxShadow;
    return (shadow === "none" ? [] : shadow.split(/,(?![^(]*\\))/)).map((l) => {
      const color = (l.match(/rgba?\\([^)]*\\)/) || [""])[0];
      const px = (l.match(/-?[\\d.]+px/g) || []).map(parseFloat);
      return { color, spread: px[3] || 0, inset: l.includes("inset") };
    });
  };
  // The lime layer's width beyond the layers drawn under it (an inset ring counts too).
  const limeOf = (layers) => {
    let width = 0;
    layers.forEach((layer, i) => {
      if (layer.color !== lime) return;
      const under = layers.slice(0, i).filter((l) => l.inset === layer.inset).reduce((m, l) => Math.max(m, l.spread), 0);
      width = Math.max(width, layer.spread - under);
    });
    return width;
  };
  // The element that draws the ring: the focused one, or the field wrapping a
  // text box, whose :focus-within ring stands for it (DESIGN "Focus").
  let holder = el;
  for (let a = el.parentElement, up = 0; up < 2 && limeOf(layersOf(holder)) === 0 && a !== null; a = a.parentElement, up++) {
    if (limeOf(layersOf(a)) > 0) holder = a;
  }
  const layers = layersOf(holder);
  const limeWidth = limeOf(layers);
  const r = holder.getBoundingClientRect();
  const out = layers.some((l) => l.inset && l.color === lime) ? 0 : reach;
  const ring = { l: r.left - out, t: r.top - out, r: r.right + out, b: r.bottom + out };
  const slack = 0.5;
  const clippedBy = [];
  if (ring.l < -slack || ring.t < -slack || ring.r > innerWidth + slack || ring.b > innerHeight + slack) {
    clippedBy.push("the screen");
  }
  for (let a = holder.parentElement; a !== null && a !== document.documentElement; a = a.parentElement) {
    if (a.matches(":modal, :popover-open")) break;
    const as = getComputedStyle(a);
    if (as.overflowX === "visible" && as.overflowY === "visible") continue;
    const ar = a.getBoundingClientRect();
    const l = ar.left + a.clientLeft;
    const t = ar.top + a.clientTop;
    const cut =
      (as.overflowY !== "visible" && (ring.t < t - slack || ring.b > t + a.clientHeight + slack)) ||
      (as.overflowX !== "visible" && (ring.l < l - slack || ring.r > l + a.clientWidth + slack));
    if (cut) clippedBy.push(a.tagName.toLowerCase() + (a.className ? "." + String(a.className).split(" ")[0] : ""));
  }
  return {
    id: window.__kb.idOf(el),
    what: window.__kb.label(el),
    native: window.__kb.native(el),
    iframe: el.tagName === "IFRAME",
    lime: limeWidth,
    outline: s.outlineStyle,
    onScreen: r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth,
    clippedBy,
  };
})`;

type Active = Stop & { readonly iframe: boolean };

/**
 * Walks the page with Tab from its start until focus wraps round, then
 * compares the stops with the page's clickable elements.
 */
export async function tabWalk(page: Page, max = 300): Promise<Walk> {
  await page.evaluate(SETUP);
  // Start from the top of the document.
  await page.evaluate(
    "(document.activeElement instanceof HTMLElement && document.activeElement.blur(), window.getSelection()?.removeAllRanges(), 0)",
  );
  const clickables = (await page.evaluate("window.__kb.clickables()")) as {
    id: number;
    what: string;
    via: number[];
  }[];
  const stops: Stop[] = [];
  let first: number | null = null;
  let previous: number | null = null;
  let wrapped = false;
  for (let i = 0; i < max; i++) {
    await page.keyboard.press("Tab");
    const a = (await page.evaluate(
      `${ACTIVE}(${RING_REACH}, ${JSON.stringify(LIME)})`,
    )) as Active | null;
    if (a === null) continue;
    // Inside a frame the parent's active element stays the frame: keep tabbing through it.
    if (a.id === previous && a.iframe) continue;
    previous = a.id;
    if (a.id === first) {
      wrapped = true;
      break;
    }
    first ??= a.id;
    if (stops.some((s) => s.id === a.id)) continue;
    const { iframe: _, ...stop } = a;
    stops.push(stop);
  }
  const reached = new Set(stops.map((s) => s.id));
  return {
    stops,
    wrapped,
    missed: clickables
      .filter((c) => !reached.has(c.id) && !c.via.some((v) => reached.has(v)))
      .map((c) => c.what),
    noRing: stops.filter((s) => ringFaults(s).length > 0).map(ringLine),
    custom: stops.filter((s) => !s.native).map((s) => s.what),
  };
}
