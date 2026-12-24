// Seam 2, ticket 77: the Document view (spec "Documents and images"; ADR 0002,
// 0012, 0025; VW-1, VW-5, DS-6), against the box's real daemon serving the
// world of `fixtures/document/world.ts`, in both colour schemes. Ported from
// matt-board's `test/seam2/21-document.spec.ts`; each test names its origin.
//
// A Document opens read-only, rendered from the daemon's safe tree as
// elements (never an HTML string): the live file while it exists, the newest
// copy once it is gone, and an unparseable Document as its error line.
// Document links stay inside the Board; external links open a new tab with
// no referrer. A Mermaid fence is drawn in the token colours of the active
// theme, and drawn again on a theme switch. It reads at 390 px.
//
// Every element is found by its `data-*` attribute: the view (`data-view`),
// its article, meta line and source (`data-document-*`), the prose
// (`data-md`, `data-md-link`, `data-md-fields`, `data-md-code`,
// `data-md-table`) and the
// diagram (`data-mermaid*`).

import { rmSync } from "node:fs";
import { join } from "node:path";
import type { Page, Route } from "@playwright/test";
import { BOX, expect } from "./fixture.ts";
import { documentPath, goTo, openDocument, test } from "./fixtures/document/world.ts";

/** The few page globals these tests touch (the test tree compiles without the DOM library). */
interface PageGlobals {
  document: {
    documentElement: { scrollWidth: number; clientWidth: number };
    body: {
      scrollWidth: number;
      append(node: unknown): void;
    };
    createElement(tag: string): { style: Record<string, string>; remove(): void };
  };
  getComputedStyle(element: unknown): { color: string };
}

const view = (page: Page) => page.locator('main[data-view="document"]');
const article = (page: Page) => view(page).locator("[data-document-article]");
const meta = (page: Page) => article(page).locator("[data-document-meta]");
const prose = (page: Page) => article(page).locator("[data-md]");

/** Marks the document, so a later check can tell the page was never reloaded. */
async function markDocument(page: Page): Promise<void> {
  await page.evaluate("window.__afNoReload = true");
}
async function expectNotReloaded(page: Page): Promise<void> {
  expect(await page.evaluate("window.__afNoReload === true"), "the page was never reloaded").toBe(
    true,
  );
}

/** The shared body rendered as elements, not as its Markdown characters. */
async function expectBodyRendered(page: Page): Promise<void> {
  const md = prose(page);
  await expect(md.locator("h2", { hasText: "Shape" })).toBeVisible();
  await expect(md.locator("pre code").first()).toHaveText("const answer: number = 42;");
  await expect(md.locator("p code").first()).toHaveText("crates/daemon/src/api/document.rs");
  await expect(md.locator("ul > li")).toHaveText(["first point", "second point"]);
  await expect(md.locator("ol > li")).toHaveText(["step one", "step two"]);
  await expect(md.locator("table th")).toHaveText(["Option", "Verdict"]);
  await expect(md.locator("table td")).toHaveText(["A", "rejected", "B", "chosen"]);
  await expect(md.getByText("```")).toHaveCount(0);
  await expect(md.getByText("| --- |")).toHaveCount(0);
  // Raw HTML and an image from another host arrive as their own source text:
  // shown as characters, never as elements (ADR 0012). No HTML string is injected.
  await expect(
    md.getByText("Markup stays text: <b>x</b> and ![i](https://example.com/x.png).", {
      exact: true,
    }),
  ).toBeVisible();
  expect(await md.locator("b, img, iframe, script").count()).toBe(0);
}

test("a ticket, its RESOLVED file, its ADR, CONTEXT.md and the spec open read-only with headings, code, lists and tables", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("a ticket, an ADR, CONTEXT.md and the spec open read-only …")
  const cases = [
    { ticket: "main", document: "CONTEXT.md", heading: "Glossary", kind: "context" },
    { ticket: "main", document: "spec.md", heading: "Spec", kind: "spec" },
    { ticket: "04", document: "04-which.md", heading: "Which layout?", kind: "ticket" },
    { ticket: "04", document: "RESOLVED-04.md", heading: "ROOM-04 RESOLVED", kind: "resolved" },
    {
      ticket: "04",
      document: "0007-board-layout.md",
      heading: "The Board is a sidebar, an attention table and swimlanes",
      kind: "adr",
    },
  ];
  await openDocument(page, site, box, documentPath("CONTEXT.md"));
  for (const c of cases) {
    await goTo(page, documentPath(c.document, c.ticket));
    await expect(view(page)).toHaveAttribute("data-environment", BOX);
    await expect(prose(page).locator("h1")).toHaveText(c.heading);
    await expect(meta(page).locator("[data-document-read-only]")).toHaveText("Read-only");
    await expect(meta(page).locator("[data-document-kind]")).toHaveAttribute(
      "data-document-kind",
      c.kind,
    );
    await expect(meta(page).locator("[data-document-source]")).toHaveAttribute(
      "data-document-source",
      "live",
    );
    await expect(meta(page).locator("[data-document-source]")).toHaveText("Live file");
    if (c.kind === "context" || c.kind === "spec") await expectBodyRendered(page);
    // Read-only: nothing to type into or press on the Document itself.
    await expect(
      article(page).locator("button, input, textarea, select, [contenteditable]"),
    ).toHaveCount(0);
  }
});

test("after the live file is deleted the page shows the copy", async ({
  page,
  site,
  box,
  world,
}) => {
  // from test/seam2/21-document.spec.ts ("after the live file is deleted the page shows the copy")
  await openDocument(page, site, box, documentPath("CONTEXT.md"));
  await expect(meta(page).locator("[data-document-source]")).toHaveAttribute(
    "data-document-source",
    "live",
  );
  rmSync(join(world.scratch, "CONTEXT.md"));
  // Shown again: the view asks the daemon afresh.
  await goTo(page, documentPath("spec.md"));
  await expect(prose(page).locator("h1")).toHaveText("Spec");
  await goTo(page, documentPath("CONTEXT.md"));
  const source = meta(page).locator("[data-document-source]");
  await expect(source).toHaveAttribute("data-document-source", "copy");
  await expect(source).toHaveText("Newest copy (the live file is gone)");
  await expect(prose(page).locator("h1")).toHaveText("Glossary");
  await expect(prose(page).getByText("the one web UI.")).toBeVisible();
});

test("a Document the effort does not list reads as No such Document, with the way back", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("an empty Document says so; … one not listed offers the way back")
  await openDocument(page, site, box, documentPath("missing.md"));
  const missing = view(page).locator("[data-document-missing]");
  await expect(missing).toContainText("No such Document");
  await expect(article(page)).toHaveCount(0);
  await markDocument(page);
  await missing.locator("[data-document-back]").click();
  await expect(page).toHaveURL(`${site}/e/${BOX}/docs-2026-12-12`);
  await expectNotReloaded(page);
});

test("a Document the effort stops listing while it is open reads as No such Document", async ({
  page,
  site,
  box,
  world,
}) => {
  // from test/seam2/21-document.spec.ts ("a Document the effort stops listing while it is open …")
  await openDocument(page, site, box, documentPath("CONTEXT.md"));
  await expect(prose(page).locator("h1")).toHaveText("Glossary");
  await markDocument(page);
  // Main's latest `documents` write no longer names it.
  const wrote = box.run([
    "status",
    "--effort",
    "docs-2026-12-12",
    "--as",
    "main",
    "documents",
    join(world.scratch, "spec.md"),
  ]);
  expect(wrote.code, wrote.stderr).toBe(0);
  await expect(view(page).locator("[data-document-missing]")).toContainText("No such Document");
  await expect(article(page)).toHaveCount(0);
  await expectNotReloaded(page);
});

test("while its Environment is offline a Document shows the last state seen, said so", async ({
  page,
  site,
  box,
}) => {
  // New for ticket 77 (VW-4): matt-board had one machine and no offline state.
  await openDocument(page, site, box, documentPath("CONTEXT.md"));
  await expect(prose(page).locator("h1")).toHaveText("Glossary");
  await expect(meta(page).locator("[data-offline]")).toHaveCount(0);
  await box.stop();
  await expect(meta(page).locator("[data-offline]")).toBeVisible();
  await expect(prose(page).locator("h1")).toHaveText("Glossary");
});

test("a Document that did not load says why and offers Try again", async ({ page, site, box }) => {
  // from test/seam2/21-document.spec.ts ("… one that did not load offers Try again …")
  let failing = true;
  await page.route(
    (url) => url.pathname.startsWith("/api/efforts/docs-2026-12-12/documents/"),
    async (route: Route) => {
      if (!failing) return route.fallback();
      const response = await route.fetch();
      return route.fulfill({
        response,
        status: 500,
        json: { error: "the file could not be read", code: "internal" },
      });
    },
  );
  await openDocument(page, site, box, documentPath("NOTES.md"));
  const notice = view(page).locator("[data-document-refused]");
  await expect(notice).toContainText("Document did not load: the file could not be read");
  await expect(notice).toHaveAttribute("role", "alert");
  await expect(article(page)).toHaveCount(0);
  // The daemon answers again: Try again shows the Document, with no reload.
  await markDocument(page);
  failing = false;
  await notice.locator("[data-document-retry]").click();
  await expect(prose(page).locator("h1")).toHaveText("Notes");
  await expect(notice).toHaveCount(0);
  await expectNotReloaded(page);
});

test("an unparseable Document shows its error, an empty one says so, never a blank page", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("an unparseable Document shows its error, never a blank page")
  await openDocument(page, site, box, documentPath("broken.md"));
  await expect(article(page).locator("[data-document-error]")).toBeVisible();
  await expect(article(page).locator("[data-document-error]")).not.toHaveText("");
  await expect(meta(page).locator("[data-document-read-only]")).toBeVisible();
  await expect(prose(page)).toHaveCount(0);
  await goTo(page, documentPath("empty.md"));
  await expect(article(page).locator("[data-document-empty]")).toHaveText(
    "This Document is empty.",
  );
  await expect(prose(page)).toHaveCount(0);
});

test("an internal link navigates within the Board; an external link opens a new tab with no referrer", async ({
  page,
  site,
  box,
  context,
}) => {
  // from test/seam2/21-document.spec.ts ("an internal link navigates within the Board; …")
  let referer: string | undefined = "unset";
  await context.route("https://example.com/**", (route) => {
    referer = route.request().headers().referer;
    return route.fulfill({
      contentType: "text/html",
      body: "<!doctype html><title>outside</title><p>outside</p>",
    });
  });
  const glossary = documentPath("CONTEXT.md");
  await openDocument(page, site, box, glossary);
  await markDocument(page);
  const links = prose(page).locator('[data-md-link="document"]');
  await links.filter({ hasText: "the spec" }).click();
  await expect(page).toHaveURL(`${site}${documentPath("spec.md")}`);
  await expect(prose(page).locator("h1")).toHaveText("Spec");
  await prose(page).locator('[data-md-link="document"]', { hasText: "the glossary" }).click();
  await expect(page).toHaveURL(`${site}${glossary}`);
  await expect(prose(page).locator("h1")).toHaveText("Glossary");
  await links.filter({ hasText: "ticket 04" }).click();
  await expect(page).toHaveURL(`${site}${documentPath("04-which.md", "04")}`);
  await page.goBack();
  await expect(page).toHaveURL(`${site}${glossary}`);
  await expectNotReloaded(page);

  const external = prose(page).locator('[data-md-link="external"]', {
    hasText: "the outside docs",
  });
  await expect(external).toHaveAttribute("target", "_blank");
  await expect(external).toHaveAttribute("rel", /\bnoreferrer\b/);
  await expect(external).toHaveAttribute("referrerpolicy", "no-referrer");
  const [tab] = await Promise.all([context.waitForEvent("page"), external.click()]);
  await tab.waitForLoadState();
  expect(tab.url()).toBe("https://example.com/docs?x=1");
  expect(referer).toBeUndefined();
  expect(await tab.evaluate("document.referrer")).toBe("");
  expect(await tab.evaluate("window.opener === null")).toBe(true);
  expect(page.url()).toBe(`${site}${glossary}`);
  await tab.close();
  await expectNotReloaded(page);
});

test("a ticket's header lines, plain or bold, read as a field list, not one run-on line", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("a ticket's Type / Status / Blocked by lines read as a field list …")
  await openDocument(page, site, box, documentPath("04-which.md", "04"));
  const fields = prose(page).locator("[data-md-fields]");
  await expect(fields).toHaveCount(2);
  // This repo's own ticket header, in bold keys (ADR 0015).
  await expect(fields.nth(0).locator("dt")).toHaveText(["Size", "Follows"]);
  await expect(fields.nth(0).locator("dd")).toHaveText(["M", "VW-1, VW-5"]);
  await expect(fields.nth(1).locator("dt")).toHaveText(["Type", "Status", "Blocked by"]);
  await expect(fields.nth(1).locator("dd")).toHaveText(["grilling", "open", "none"]);
  await expect(
    prose(page).locator("p", { hasText: "Note: one line like this stays a paragraph." }),
  ).toHaveCount(1);
});

test("a code box that scrolls takes focus; one that does not stays out of the Tab order", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("a code box that scrolls takes focus; …")
  await openDocument(page, site, box, documentPath("NOTES.md"));
  const pres = prose(page).locator("[data-md-code]");
  await expect(pres).toHaveCount(2);
  await expect(pres.nth(0)).toHaveAttribute("tabindex", "0");
  await expect(pres.nth(1)).not.toHaveAttribute("tabindex", "0");
});

/** What `--fg` and `--card` resolve to on the page right now. */
async function tokenColors(page: Page): Promise<{ fg: string; card: string }> {
  return page.evaluate(() => {
    const { document, getComputedStyle } = globalThis as unknown as PageGlobals;
    const probe = document.createElement("span");
    document.body.append(probe);
    const resolve = (token: string) => {
      probe.style.color = `var(${token})`;
      return getComputedStyle(probe).color;
    };
    const colors = { fg: resolve("--fg"), card: resolve("--card") };
    probe.remove();
    return colors;
  });
}

/** The drawn diagram's SVG text and its URL. */
async function drawn(page: Page): Promise<{ src: string; svg: string }> {
  const img = prose(page).locator("[data-mermaid-diagram]");
  const src = (await img.getAttribute("src")) ?? "";
  const svg = await page.evaluate(async (url) => (await fetch(url)).text(), src);
  return { src, svg };
}

test("a Mermaid diagram takes its colours from the tokens, and draws again on a theme switch", async ({
  page,
  site,
  box,
}, testInfo) => {
  // New for ticket 77 (DS-6; ticket 25's note): matt-board drew in one theme only.
  await openDocument(page, site, box, documentPath("NOTES.md"));
  const img = prose(page).locator("[data-mermaid-diagram]");
  await expect(img).toBeVisible();
  await expect
    .poll(() => img.evaluate((el: { naturalWidth: number }) => el.naturalWidth))
    .toBeGreaterThan(0);
  const before = await tokenColors(page);
  const first = await drawn(page);
  expect(first.svg).toContain(`--fg:${before.fg}`);
  expect(first.svg).toContain(`--bg:${before.card}`);
  expect(first.svg).not.toContain("fonts.googleapis.com");

  // Switch to the other theme: the diagram is drawn again in its colours.
  const other = testInfo.project.use.colorScheme === "light" ? "dark" : "light";
  await page.locator(`[data-theme-choice="${other}"]`).click();
  await expect(img).not.toHaveAttribute("src", first.src);
  const after = await tokenColors(page);
  expect(after.fg).not.toBe(before.fg);
  const second = await drawn(page);
  expect(second.svg).toContain(`--fg:${after.fg}`);
  expect(second.svg).toContain(`--bg:${after.card}`);
});

test("a tall diagram draws at its own size; Expand fits it in a panel that never scrolls, Source shows its code", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/21-document.spec.ts ("a tall diagram draws at its own size in the Document; Expand …")
  await openDocument(page, site, box, documentPath("NOTES.md"));
  const figure = prose(page).locator("[data-mermaid]");
  const img = figure.locator("[data-mermaid-diagram]");
  await expect
    .poll(() => img.evaluate((el: { naturalWidth: number }) => el.naturalWidth))
    .toBeGreaterThan(0);
  const fit = await img.evaluate(
    (el: {
      naturalWidth: number;
      clientWidth: number;
      parentElement: { clientWidth: number } | null;
    }) => ({
      scale: el.clientWidth / el.naturalWidth,
      full: el.clientWidth >= (el.parentElement?.clientWidth ?? 0) - 32,
    }),
  );
  // Its own size, or as wide as the column when it is wider: never squeezed into a short box.
  expect(fit.scale >= 0.99 || fit.full).toBe(true);

  await figure.locator("[data-mermaid-view]").click();
  const overlay = page.locator("[data-mermaid-overlay]");
  await expect(overlay).toBeVisible();
  const panel = overlay.locator("[data-mermaid-panel]");
  const scroll = await panel.evaluate((el) => ({
    x: el.scrollWidth - el.clientWidth,
    y: el.scrollHeight - el.clientHeight,
    right: el.getBoundingClientRect().right,
    vw: (globalThis as unknown as PageGlobals).document.documentElement.clientWidth,
  }));
  expect(scroll.x).toBeLessThanOrEqual(0);
  expect(scroll.y).toBeLessThanOrEqual(0);
  expect(scroll.right).toBeLessThanOrEqual(scroll.vw);
  await expect(overlay.locator("[data-mermaid-close]")).toBeFocused();
  // Escape closes it, and focus goes back to the diagram.
  await page.keyboard.press("Escape");
  await expect(overlay).toHaveCount(0);
  await expect(figure.locator("[data-mermaid-view]")).toBeFocused();
  await figure.locator("[data-mermaid-expand]").click();
  await overlay.locator("[data-mermaid-close]").click();
  await expect(overlay).toHaveCount(0);

  // Source shows the fence as its code block.
  await figure.locator("[data-mermaid-source]").click();
  await expect(figure.locator("[data-mermaid-source]")).toHaveAttribute("aria-pressed", "true");
  await expect(figure.locator("pre code")).toContainText("graph TD");
  await expect(img).toHaveCount(0);
});

test("headings step down, and prose keeps a reading measure", async ({ page, site, box }) => {
  // from test/seam2/21-document.spec.ts ("headings step down, list items sit close, prose keeps a reading measure")
  await openDocument(page, site, box, documentPath("NOTES.md"));
  const size = (selector: string) =>
    prose(page)
      .locator(selector)
      .first()
      .evaluate((el) =>
        Number.parseFloat(
          (
            globalThis as unknown as { getComputedStyle(e: unknown): { fontSize: string } }
          ).getComputedStyle(el).fontSize,
        ),
      );
  expect(await size("h1")).toBeGreaterThan(await size("h3"));
  const line = await prose(page)
    .locator(":scope > p")
    .first()
    .evaluate(
      (el: {
        firstChild: { textContent: string | null } | null;
        ownerDocument: {
          createRange(): {
            setStart(n: unknown, o: number): void;
            setEnd(n: unknown, o: number): void;
            getBoundingClientRect(): { top: number };
          };
        };
      }) => {
        // The characters on the first line, counted where the text breaks: it
        // holds for any font, where a width in em depends on its glyphs.
        const node = el.firstChild;
        const length = node?.textContent?.length ?? 0;
        const range = el.ownerDocument.createRange();
        const top = (i: number) => {
          range.setStart(node, i);
          range.setEnd(node, i + 1);
          return Math.round(range.getBoundingClientRect().top);
        };
        const first = top(0);
        let n = 1;
        while (n < length && top(n) === first) n++;
        return { first: n, wraps: n < length };
      },
    );
  expect(line.wraps).toBe(true);
  // The measure (`--measure`, 66 ch: about 85 characters of Geist's prose),
  // well short of the 760 px column, which holds about 110.
  expect(line.first).toBeGreaterThan(40);
  expect(line.first).toBeLessThanOrEqual(90);
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("the page works at 390 px", async ({ page, site, box }) => {
    // from test/seam2/21-document.spec.ts ("the page works at 390 px")
    await openDocument(page, site, box, documentPath("NOTES.md"));
    await expect(prose(page).locator("h1")).toHaveText("Notes");
    await expect(prose(page).locator("[data-mermaid-diagram]")).toBeVisible();
    // The diagram's controls are touch-sized, its overlay's Close too.
    const figure = prose(page).locator("[data-mermaid]");
    for (const name of ["source", "expand"]) {
      const control = await figure.locator(`[data-mermaid-${name}]`).boundingBox();
      expect(control?.height ?? 0, name).toBeGreaterThanOrEqual(44);
    }
    await figure.locator("[data-mermaid-expand]").click();
    const close = await page.locator("[data-mermaid-overlay] [data-mermaid-close]").boundingBox();
    expect(close?.height ?? 0, "close").toBeGreaterThanOrEqual(44);
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-mermaid-overlay]")).toHaveCount(0);
    const widths = (await page.evaluate(`(() => {
      const pre = document.querySelector("[data-md-code]");
      const article = document.querySelector("[data-document-article]");
      return {
        doc: document.documentElement.scrollWidth,
        article: article.getBoundingClientRect().right,
        preScroll: pre.scrollWidth, preClient: pre.clientWidth, preRight: pre.getBoundingClientRect().right,
      };
    })()`)) as Record<"doc" | "article" | "preScroll" | "preClient" | "preRight", number>;
    expect(widths.doc).toBeLessThanOrEqual(390);
    expect(widths.article).toBeLessThanOrEqual(390);
    expect(widths.preRight).toBeLessThanOrEqual(390);
    expect(widths.preScroll).toBeGreaterThan(widths.preClient);

    await goTo(page, documentPath("CONTEXT.md"));
    await expect(prose(page).locator("h1")).toHaveText("Glossary");
    const table = await page.evaluate(
      `document.querySelector("[data-md-table]").getBoundingClientRect().right`,
    );
    expect(table).toBeLessThanOrEqual(390);
    expect(await page.evaluate("document.documentElement.scrollWidth")).toBeLessThanOrEqual(390);
  });

  // new: review S3.8 (DESIGN "Accessibility floor"): a tiny image's open button is still a target
  test("an image in running text opens from a target 44 px each way", async ({
    page,
    site,
    box,
  }) => {
    await openDocument(page, site, box, documentPath("DESIGN.md"));
    const open = prose(page).locator('[data-md-image-open][aria-label="Open image: The mark"]');
    await expect(open).toBeVisible();
    const size = await open.boundingBox();
    expect(size?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(size?.height ?? 0).toBeGreaterThanOrEqual(44);
  });
});
