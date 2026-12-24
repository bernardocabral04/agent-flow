// The phone's 44 px rule (DESIGN "Type" and "Components"; User Story 65;
// ADR 0007): every visible control at least 44 × 44 px.
//
// Ported from matt-board's `test/seam2/fixtures/touch.ts`. What a control is,
// and the exceptions:
// - a link, button, form control, `[role=button]` or tab stop that is drawn;
// - a control inside a `<label>` is measured by its label, the target a tap
//   lands on (the own-words field wraps its text box so);
// - an inline link inside running text is exempt (WCAG 2.5.8's inline
//   exception): a link in rendered Markdown (`[data-md]`), or an inline link
//   whose block holds more text than the link (a link inside a sentence).
//   Any other control in rendered Markdown (an image's open button, a
//   diagram's) is measured;
// - a frame is not a control: the Prototype's own page is the agent's.

import type { Page } from "@playwright/test";

/** A control as measured: its markup's start and its rounded size. */
export interface Control {
  readonly what: string;
  readonly w: number;
  readonly h: number;
}

const CONTROLS = `[...document.querySelectorAll(
    'a[href], button, input, select, textarea, [role="button"], [tabindex]:not([tabindex="-1"])'
  )]
  .filter((el) => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden")
  .filter((el) => el.closest('[inert]') === null)
  .filter((el) => {
    if (el.tagName === "A" && el.closest("[data-md]") !== null) return false;
    if (el.tagName !== "A" || getComputedStyle(el).display !== "inline") return true;
    const block = el.parentElement;
    return (block?.textContent ?? "").trim().length <= (el.textContent ?? "").trim().length;
  })
  .map((el) => {
    const target = el.closest("label") ?? el;
    const r = target.getBoundingClientRect();
    return { what: target.outerHTML.slice(0, 100), w: Math.round(r.width), h: Math.round(r.height) };
  })`;

/** Every visible control the rule applies to, with its size. */
export async function touchControls(page: Page): Promise<Control[]> {
  return (await page.evaluate(CONTROLS)) as Control[];
}

/** The controls under 44 px either way. */
export const underTouch = (controls: readonly Control[]): Control[] =>
  controls.filter((c) => c.w < 44 || c.h < 44);

/** How far the page runs past the phone's width, in px (0: it fits). */
export async function overflowX(page: Page): Promise<number> {
  return (await page.evaluate(`(() => {
    // The view's scroller: the nearest box around the view that scrolls.
    let scroller = document.querySelector("[data-view]");
    while (scroller !== null && getComputedStyle(scroller).overflowX === "visible") scroller = scroller.parentElement;
    scroller ??= document.documentElement;
    return Math.max(
      scroller.scrollWidth - scroller.clientWidth,
      document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
  })()`)) as number;
}
