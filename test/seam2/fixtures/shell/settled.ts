// The Settled rename on the page (ticket 21; ADR 0044, user story 50): no
// "Archive" word and no `archive` attribute is left on the page. T3's own
// "archived thread" words stay (Main down's reason, a thread's liveness),
// and the Settled shelf keeps the Archive's glyph, so the glyph's own
// element (`data-icon="archive"`, Lucide's `lucide-archive` class) is the one
// place `archive` is allowed.

import type { Page } from "@playwright/test";
import { expect } from "../../fixture.ts";

/** T3's own words for a thread archived in T3, which keep their word. */
const T3_WORDS = /main's thread is archived|or it is archived or missing/gi;

/** What on the page still says Archive: each word or attribute, in one line. */
async function archiveLeft(page: Page): Promise<string[]> {
  const text = ((await page.locator("body").textContent()) ?? "").replace(T3_WORDS, "");
  const words = (text.match(/\barchiv\w*/gi) ?? []).map((word) => `text: ${word}`);
  const attributes = await page.locator("body, body *").evaluateAll((els) =>
    els.flatMap((el) => {
      const { attributes } = el as unknown as {
        attributes: ArrayLike<{ name: string; value: string }>;
      };
      const all = Array.from(attributes);
      // The glyph itself (its `data-icon` and Lucide's own class) is kept.
      if (all.some(({ name, value }) => name === "data-icon" && value === "archive")) return [];
      return all.flatMap(({ name, value }) => {
        if (/archiv/i.test(name)) return [`attribute: ${name}`];
        if (/archiv/i.test(value)) return [`${name}="${value}"`];
        return [];
      });
    }),
  );
  return [...words, ...attributes];
}

/** The page says Settled, never Archive. */
export async function expectNoArchive(page: Page): Promise<void> {
  await expect.poll(() => archiveLeft(page)).toEqual([]);
}
