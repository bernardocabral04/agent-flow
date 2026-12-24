// Seam 2, ticket 74: "Main asks you" on the effort page (ADR 0028, 0030,
// 0036; spec "The effort page", User Stories 24 to 41; VW-4, VW-5, BST-4),
// against the box's real daemon serving the world of `fixtures/asks/world.ts`
// and the fake T3 taking each answer's `dispatchCommand`, in both colour
// schemes.
//
// matt-board's Board never showed main's asks (they stayed in the terminal:
// `test/seam2/23-home.spec.ts`, "an ask row shows no content"), so it has no
// ask, consent-hold or secret spec to port. The own-words cases port
// `test/seam2/20-room.spec.ts`'s own-words box (its accessible name
// included); each such test names its origin. The rest is new in agent-flow.
//
// Elements are found by `data-*`: the section (`data-main-asks`), each ask
// (`data-ask`, `data-expanded`, `data-ask-waits`, `data-ask-toggle`), its
// options (`data-ask-option`, `data-ask-own`, `data-chosen`), its Send
// (`data-ask-send`, `data-ask-hold`, `data-ask-prepare`), the Secret Card
// (`data-secret-*`) and the markdown and image viewer's own attributes.

import { writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { type FakeT3, scene } from "./fake-t3.ts";
import { BOX, expect, openPaired, readStore } from "./fixture.ts";
import {
  ASKS,
  acceptDispatches,
  askWrites,
  dispatchedTexts,
  EFFORT_PATH,
  openAsks,
  PACKET,
  reachAnswers,
  test,
} from "./fixtures/asks/world.ts";

/** Lime, `#b6f01c`, as the page computes it (DESIGN "Lime"). */
const LIME = "rgb(182, 240, 28)";

const section = (page: Page) => page.locator("[data-main-asks]");
const ask = (page: Page, n: number) => section(page).locator(`[data-ask="${n}"]`);
const option = (page: Page, n: number, letter: string) =>
  ask(page, n).locator(`[data-ask-option="${letter}"]`);
const holdButton = (page: Page, n: number) => ask(page, n).locator("[data-ask-hold]");
const sendButton = (page: Page, n: number) => ask(page, n).locator("[data-ask-send]");
const answeredList = (page: Page) => section(page).locator('[data-ask-list="answered"]');
/** The link-style button that shows and hides the answered asks. */
const pastToggle = (page: Page) => section(page).locator("[data-ask-past-toggle]");

/** Opens ask `n`'s Card when it is folded. */
async function expand(page: Page, n: number): Promise<void> {
  if ((await ask(page, n).getAttribute("data-expanded")) === null) {
    await ask(page, n).locator("[data-ask-toggle]").click();
  }
  await expect(ask(page, n)).toHaveAttribute("data-expanded", "");
}

/** Shows the past asks, when they are behind their button. */
async function showPast(page: Page): Promise<void> {
  if ((await pastToggle(page).getAttribute("aria-expanded")) !== "true") {
    await pastToggle(page).click();
  }
  await expect(answeredList(page)).toBeVisible();
}

/** `el`'s computed style properties, read in the page. */
async function computed(el: Locator, names: readonly string[]): Promise<Record<string, string>> {
  return el.evaluate((node, props) => {
    const view = globalThis as unknown as {
      getComputedStyle(el: unknown): Record<string, string>;
    };
    const style = view.getComputedStyle(node);
    return Object.fromEntries(props.map((name) => [name, style[name] ?? ""]));
  }, names);
}

/** Whether `el`'s background is `--pending-chosen-bg`, the pending action's lime. */
async function isPendingLime(el: Locator): Promise<boolean> {
  return el.evaluate((node) => {
    const doc = (globalThis as unknown as { document: { createElement(tag: string): unknown } })
      .document;
    const view = globalThis as unknown as {
      getComputedStyle(el: unknown): { backgroundColor: string };
    };
    const probe = doc.createElement("span") as {
      style: { background: string };
      remove(): void;
    };
    probe.style.background = "var(--pending-chosen-bg)";
    (node as unknown as { append(child: unknown): void }).append(probe);
    const lime = view.getComputedStyle(probe).backgroundColor;
    probe.remove();
    return view.getComputedStyle(node).backgroundColor === lime;
  });
}

/** Presses the pointer on `button` for `ms`, then lets go. */
async function pressFor(page: Page, button: Locator, ms: number): Promise<void> {
  const box = await button.boundingBox();
  if (box === null) throw new Error("the button is not drawn");
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect(button).toHaveAttribute("data-hold", "holding");
  await page.waitForTimeout(ms);
  await page.mouse.up();
}

/** Holds `key` down on the focused hold button for `ms`, then lets go. */
async function holdKey(page: Page, button: Locator, key: string, ms: number): Promise<void> {
  await page.keyboard.down(key);
  await expect(button).toHaveAttribute("data-hold", "holding");
  await page.waitForTimeout(ms);
  await page.keyboard.up(key);
}

/** Nothing reached the ask routes over `ms` (an early release, a tap on a hold). */
async function expectNoWriteFor(page: Page, box: Parameters<typeof askWrites>[0], ms: number) {
  await page.waitForTimeout(ms);
  expect(askWrites(box)).toEqual([]);
}

test("Main asks you: the count, the oldest waiting ask expanded, the rest folded, the answered ones under them", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  await expect(section(page).locator("[data-count]")).toHaveAttribute("data-count", "6");
  const waiting = section(page).locator('[data-ask-list="waiting"] > [data-ask]');
  await expect(waiting).toHaveCount(6);
  expect(await waiting.evaluateAll((els) => els.map((el) => el.getAttribute("data-ask")))).toEqual([
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
  ]);
  // The oldest is expanded, every other folds to its line.
  await expect(ask(page, 1)).toHaveAttribute("data-expanded", "");
  for (const n of [2, 3, 4, 5, 6, 7])
    await expect(ask(page, n)).not.toHaveAttribute("data-expanded");
  await expect(ask(page, 1).locator("[data-ask-kind]")).toHaveAttribute("data-ask-kind", "consent");
  await expect(ask(page, 1).locator("[data-ask-stops]")).toHaveText("stops build:04");
  await expect(ask(page, 2).locator("[data-ask-stops]")).toHaveText("stops every new dispatch");

  // The answered one is behind a link-style button with its count, hidden by default.
  const answered = section(page).locator('[data-ask-list="answered"] > [data-ask]');
  await expect(pastToggle(page)).toHaveText("Show past asks (1)");
  await expect(answeredList(page)).toBeHidden();
  await expect(ask(page, 7)).toBeHidden();
  await pastToggle(page).click();
  await expect(answered).toHaveCount(1);
  await expect(answered.first()).toHaveAttribute("data-ask", "7");
  await expect(ask(page, 7)).toBeVisible();
  await expect(ask(page, 7)).not.toHaveAttribute("data-ask-waits");
  await expect(ask(page, 7).locator('[data-ask-answer="text"]')).toHaveText(
    "“Frankfurt, as last time”",
  );
  await expect(ask(page, 7).locator("[data-via-conversation]")).toHaveText("via conversation");

  // A folded line opens on a click, and closes again.
  await ask(page, 2).locator("[data-ask-toggle]").click();
  await expect(ask(page, 2)).toHaveAttribute("data-expanded", "");
  await expect(option(page, 2, "B")).toContainText("Take 200");
  await ask(page, 2).locator("[data-ask-toggle]").click();
  await expect(ask(page, 2)).not.toHaveAttribute("data-expanded");

  // The PR has no options and no Send: its link goes to GitHub.
  await expand(page, 6);
  await expect(ask(page, 6).locator("[data-ask-send], [data-ask-hold]")).toHaveCount(0);
  await expect(ask(page, 6).locator("[data-ask-own]")).toHaveCount(0);
  await expect(ask(page, 6).locator("[data-ask-pr]")).toBeVisible();
  await expect(ask(page, 6).locator('a[data-md-link="external"]')).toHaveAttribute(
    "href",
    "https://github.com/acme/asks/pull/7",
  );
});

test("the Escalation and ledger Cards render their fixed options and bodies; the packet link points at its Document", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  // The round-3 Escalation: a one-line diagnosis, the table of rounds, the packet.
  await expand(page, 4);
  const escalation = ask(page, 4);
  await expect(escalation.locator("[data-ask-toggle]")).toContainText(
    "build:04 — the gate does not converge (round 3)",
  );
  await expect(escalation.locator("[data-ask-option]")).toHaveText([
    "AWaive",
    "BOne more round",
    "CRe-scope",
    "DCancel the ticket",
  ]);
  await expect(escalation.locator('[data-ask-own="E"]')).toBeVisible();
  const prose = escalation.locator("[data-ask-card] > [data-md]").first();
  await expect(prose.locator("p").first()).toHaveText(
    "Reviewer drift: each round raises a new style finding.",
  );
  await expect(prose.locator("table tr")).toHaveCount(3);
  await expect(prose.locator("table tr").nth(1).locator("td")).toHaveText(["1", "2", "3", "5"]);
  const packet = prose.locator('a[data-md-link="document"]');
  await expect(packet).toHaveText("The full packet");
  await expect(packet).toHaveAttribute("href", `/e/${BOX}/${ASKS}/documents/main/${PACKET}`);

  // The ledger hard stop: Allow or Refuse, on a tap; the ledger, entries, rules and reason.
  await expand(page, 5);
  const ledger = ask(page, 5);
  await expect(ledger.locator("[data-ask-option]")).toHaveText(["AAllow", "BRefuse"]);
  const body = ledger.locator("[data-ask-card] > [data-md]").first();
  await expect(body).toContainText("docs/agents/ledgers/C1.txt");
  await expect(body.locator("li")).toHaveCount(2);
  await expect(body).toContainText("Rules: DS-1");
  await expect(body).toContainText("The lane's reason: the vendored widget ships its own colours.");
  await option(page, 5, "A").click();
  await expect(sendButton(page, 5)).toBeEnabled();
  await expect(holdButton(page, 5)).toHaveCount(0);
});

test("each ask has its own Send, lime once an answer is chosen, which reaches main at once and alone", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  // An answer chosen on ask 1 is not sent with ask 2's.
  await option(page, 1, "C").click();
  await expand(page, 2);
  await expect(sendButton(page, 2)).toBeDisabled();
  expect((await computed(sendButton(page, 2), ["backgroundColor"])).backgroundColor).not.toBe(LIME);
  await option(page, 2, "B").click();
  await expect(option(page, 2, "B")).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(option(page, 2, "B"))).toBe(true);
  await expect(sendButton(page, 2)).toHaveAttribute("data-ready", "");
  await expect
    .poll(async () => (await computed(sendButton(page, 2), ["backgroundColor"])).backgroundColor)
    .toBe(LIME);
  await sendButton(page, 2).click();

  await expect
    .poll(() => askWrites(box))
    .toEqual([
      {
        url: `/api/efforts/${ASKS}/asks/2/answer`,
        body: { answer: { kind: "option", option: "B" } },
      },
    ]);
  await expect.poll(() => dispatchedTexts(box.t3).length).toBe(1);
  expect(dispatchedTexts(box.t3)[0]).toMatch(/^ANSWER 2 · from Bernardo on the Board · /);
  // Ask 2 moves under the fold: the fold stays shut and focus goes to its button.
  await expect(pastToggle(page)).toHaveText("Show past asks (2)");
  await expect(pastToggle(page)).toBeFocused();
  await expect(ask(page, 2)).toBeHidden();
  await pastToggle(page).click();
  // It says what it sent; ask 1 keeps its choice.
  await expect(ask(page, 2).locator('[data-ask-status="sent"]')).toBeVisible();
  await expect(ask(page, 2).locator('[data-ask-answer="B"]')).toContainText("Take 200");
  await expect(section(page).locator('[data-ask-list="answered"] > [data-ask="2"]')).toHaveCount(1);
  await expect(section(page).locator("[data-count]")).toHaveAttribute("data-count", "5");
  await expect(option(page, 1, "C")).toHaveAttribute("data-chosen", "");
  // Answered, its Card is read only: nothing more to send from it.
  await expect(ask(page, 2)).toHaveAttribute("data-expanded", "");
  await expect(
    ask(page, 2).locator("[data-ask-send], [data-ask-hold], [data-ask-own]"),
  ).toHaveCount(0);
  await expect(option(page, 2, "A")).toBeDisabled();
});

/** A box's vertical extent and left/right edges. */
type Rect = { top: number; bottom: number; left: number; right: number };

/**
 * The boxes of `selectors` under `root`, in their order, read in one layout
 * pass. A selector with no box under `root` fails the test, naming it.
 */
async function rects<const S extends readonly string[]>(
  root: Locator,
  selectors: S,
): Promise<{ [K in keyof S]: Rect }> {
  const found = await root.evaluate((node, sels) => {
    const el = node as unknown as {
      querySelector(s: string): { getBoundingClientRect(): Rect } | null;
    };
    return sels.map((sel) => {
      const r = el.querySelector(sel)?.getBoundingClientRect();
      return r === undefined
        ? null
        : { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
    });
  }, selectors);
  return found.map((r, i) => {
    if (r === null) throw new Error(`no box for ${selectors[i]} under the root`);
    return r;
  }) as { [K in keyof S]: Rect };
}

/** Whether two boxes share a line: their vertical extents overlap. */
const shareALine = (a: Rect, b: Rect): boolean => a.top < b.bottom && b.top < a.bottom;

test("a long option's text stays beside its letter, the title beside its id, and the hold note beside its button", async ({
  page,
  site,
  box,
}) => {
  // The rows wrap; an item with a zero basis stays beside what leads it (DESIGN
  // "lettered options (letter in mono)"), and what follows it wraps instead.
  await openAsks(page, site, box);
  await expect(ask(page, 1)).toHaveAttribute("data-expanded", "");
  // On the desktop page the hold note shares the foot's row with its button
  // (choosing the allowing option shows the button).
  await option(page, 1, "A").click();
  await expect(holdButton(page, 1)).toBeVisible();
  await expect
    .poll(async () => {
      const [note, hold] = await rects(ask(page, 1), ["[data-ask-hold-note]", "[data-ask-hold]"]);
      return shareALine(note, hold);
    })
    .toBe(true);

  // On a phone, option A's text is wider than the room beside its letter: it
  // wraps there, its top level with the letter's, and its tags go under it.
  await page.setViewportSize({ width: 360, height: 800 });
  await expect
    .poll(async () => {
      const [letter, text, tags] = await rects(option(page, 1, "A"), [
        ".ask-option-letter",
        ".ask-option-text",
        ".ask-option-tags",
      ]);
      return {
        topsAlign: Math.abs(text.top - letter.top) <= 2,
        besideLetter: text.left >= letter.right,
        wraps: text.bottom - text.top > 1.5 * (letter.bottom - letter.top),
        tagsUnder: tags.top >= text.bottom - 1,
      };
    })
    .toEqual({ topsAlign: true, besideLetter: true, wraps: true, tagsUnder: true });
  // The open ask's title stays on its id's line, its meta under it.
  await expect
    .poll(async () => {
      const [id, title, stops] = await rects(ask(page, 1).locator("[data-ask-toggle]"), [
        ".ask-id",
        ".ask-title",
        "[data-ask-stops]",
      ]);
      return {
        titleBesideId: shareALine(id, title) && title.left >= id.right,
        metaUnder: stops.top >= title.bottom - 1,
      };
    })
    .toEqual({ titleBesideId: true, metaUnder: true });
});

test("the own-words option grows with the text, turns lime and sends his words", async ({
  page,
  site,
  box,
}) => {
  // from test/seam2/20-room.spec.ts ("each action stages a chip …": own words, by the box's name)
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  await expand(page, 2);
  const own = ask(page, 2).locator("[data-ask-own]");
  await expect(own).toHaveAttribute("data-ask-own", "C");
  const box_ = own.getByRole("textbox", { name: "Answer in your own words" });
  await expect(box_).toHaveAttribute("placeholder", "Your own answer…");
  expect(await isPendingLime(own)).toBe(false);
  const before = await box_.evaluate((el) => el.getBoundingClientRect().height);

  const words = "Neither: keep 100,\nthen measure again\nand tell me what changed.";
  await box_.fill(words);
  await expect(own).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(own)).toBe(true);
  const after = await box_.evaluate((el) => el.getBoundingClientRect().height);
  expect(after).toBeGreaterThan(before * 2);
  // The whole text shows: the box grew, it does not scroll.
  expect(await box_.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);

  // Choosing an option leaves his words in the box, unchosen; typing chooses them again.
  await option(page, 2, "A").click();
  await expect(own).not.toHaveAttribute("data-chosen");
  await box_.focus();
  await expect(own).toHaveAttribute("data-chosen", "");
  await expect(option(page, 2, "A")).not.toHaveAttribute("data-chosen");

  await sendButton(page, 2).click();
  await expect
    .poll(() => askWrites(box))
    .toEqual([
      {
        url: `/api/efforts/${ASKS}/asks/2/answer`,
        body: { answer: { kind: "text", text: words } },
      },
    ]);
  await expect(ask(page, 2).locator('[data-ask-answer="text"]')).toContainText("Neither: keep 100");
});

test("a Consent ask's allowing answer needs a one-second hold by the pointer; letting go early cancels", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  // Another answer on the Consent ask is a tap's Send; the allowing one is held.
  await option(page, 1, "B").click();
  await expect(sendButton(page, 1)).toBeEnabled();
  await expect(holdButton(page, 1)).toHaveCount(0);
  await option(page, 1, "A").click();
  await expect(sendButton(page, 1)).toHaveCount(0);
  await expect(holdButton(page, 1)).toContainText("Hold to allow");
  await expect(ask(page, 1).locator("[data-ask-hold-note]")).toContainText(
    "letting go early cancels",
  );

  // A tap sends nothing.
  await holdButton(page, 1).click();
  await expectNoWriteFor(page, box, 1_300);
  // Let go early: cancelled, and the fill sweeps only while held.
  const fill = holdButton(page, 1).locator("[data-hold-fill]");
  const button = holdButton(page, 1);
  const bounds = await button.boundingBox();
  if (bounds === null) throw new Error("the hold button is not drawn");
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
  await page.mouse.down();
  await expect(button).toHaveAttribute("data-hold", "holding");
  expect((await computed(fill, ["animationName"])).animationName).toBe("ask-hold-fill");
  await page.waitForTimeout(300);
  await page.mouse.up();
  await expect(button).toHaveAttribute("data-hold", "idle");
  await expectNoWriteFor(page, box, 1_300);
  // The pointer leaving the button cancels too, though it is still pressed.
  await page.mouse.down();
  await expect(button).toHaveAttribute("data-hold", "holding");
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y - bounds.height * 3);
  await expect(button).toHaveAttribute("data-hold", "idle");
  await expectNoWriteFor(page, box, 1_300);
  await page.mouse.up();

  // Held a full second: allowed through `ask-allow`.
  await pressFor(page, holdButton(page, 1), 1_400);
  await expect
    .poll(() => askWrites(box))
    .toEqual([{ url: `/api/efforts/${ASKS}/asks/1/allow`, body: { option: "A" } }]);
  await expect.poll(() => dispatchedTexts(box.t3).length).toBe(1);
  expect(dispatchedTexts(box.t3)[0]).toMatch(/^ANSWER 1 · from Bernardo on the Board · /);
  await showPast(page);
  await expect(ask(page, 1).locator('[data-ask-answer="A"]')).toBeVisible();
});

test("a Consent ask's other answer sends on a tap through ask-answer", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  await option(page, 1, "C").click();
  await sendButton(page, 1).click();
  await expect
    .poll(() => askWrites(box))
    .toEqual([
      {
        url: `/api/efforts/${ASKS}/asks/1/answer`,
        body: { answer: { kind: "option", option: "C" } },
      },
    ]);
});

for (const [key, other] of [
  ["Enter", "Space"],
  ["Space", "Enter"],
] as const) {
  test(`the hold by ${key} held a second allows; ${other} let go early cancels`, async ({
    page,
    site,
    box,
  }) => {
    acceptDispatches(box.t3, 1);
    await openAsks(page, site, box);
    await option(page, 1, "A").click();
    await holdButton(page, 1).focus();
    await holdKey(page, holdButton(page, 1), other, 300);
    await expect(holdButton(page, 1)).toHaveAttribute("data-hold", "idle");
    await holdKey(page, holdButton(page, 1), key, 300);
    await expect(holdButton(page, 1)).toHaveAttribute("data-hold", "idle");
    await expectNoWriteFor(page, box, 1_300);
    await holdKey(page, holdButton(page, 1), key, 1_400);
    await expect
      .poll(() => askWrites(box))
      .toEqual([{ url: `/api/efforts/${ASKS}/asks/1/allow`, body: { option: "A" } }]);
  });
}

test("with reduced motion the hold's fill shows without animating, and the hold still takes its second", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await openAsks(page, site, box);
  await option(page, 1, "A").click();
  const button = holdButton(page, 1);
  const fill = button.locator("[data-hold-fill]");
  const bounds = await button.boundingBox();
  if (bounds === null) throw new Error("the hold button is not drawn");
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
  await page.mouse.down();
  await expect(button).toHaveAttribute("data-hold", "holding");
  expect(await computed(fill, ["animationName", "transform"])).toEqual({
    animationName: "none",
    transform: "none",
  });
  await page.waitForTimeout(500);
  expect(askWrites(box)).toEqual([]);
  await page.waitForTimeout(900);
  await page.mouse.up();
  await expect
    .poll(() => askWrites(box))
    .toEqual([{ url: `/api/efforts/${ASKS}/asks/1/allow`, body: { option: "A" } }]);
});

test("the Secret Card sends alone and never shows its value again", async ({
  page,
  site,
  box,
  world,
}) => {
  acceptDispatches(box.t3, 2);
  const value = "s3cr3t-Redis-pw-7f2a";
  const replaced = "r3placed-Redis-pw-91c0";
  await openAsks(page, site, box);
  // An answer waiting on another ask is not sent with the secret.
  await option(page, 1, "B").click();
  await expand(page, 3);
  const card = ask(page, 3);
  const field = card.locator("[data-secret-field]");
  // Masked, but never a password field a browser would offer to save.
  const masking = async () => (await computed(field, ["webkitTextSecurity"])).webkitTextSecurity;
  await expect(field).toHaveAttribute("type", "text");
  await expect(field).toHaveAttribute("data-masked", "");
  expect(await masking()).toBe("disc");
  await expect(card.locator("[data-ask-own], [data-ask-option]")).toHaveCount(0);
  await expect(card.locator("[data-secret-send]")).toBeDisabled();
  await field.fill(value);
  await card.locator("[data-secret-show]").click();
  await expect(field).not.toHaveAttribute("data-masked");
  expect(await masking()).toBe("none");
  await card.locator("[data-secret-show]").click();
  await expect(field).toHaveAttribute("data-masked", "");
  expect(await masking()).toBe("disc");
  await card.locator("[data-secret-send]").click();

  await expect
    .poll(() => askWrites(box))
    .toEqual([{ url: `/api/efforts/${ASKS}/asks/3/secret`, body: { value } }]);
  await showPast(page);
  await expect(card.locator("[data-secret-stored]")).toBeVisible();
  await expect(card.locator("[data-secret-field]")).toHaveCount(0);
  await expectNeverShown(page, value);
  await expect(option(page, 1, "B")).toHaveAttribute("data-chosen", "");

  // Main takes it: the Card says deleted, and when.
  const taken = box.run([
    "secret",
    "take",
    "3",
    "--effort",
    ASKS,
    "--to",
    `${world.scratch}/taken`,
  ]);
  expect(taken.code, taken.stderr).toBe(0);
  await expect(card.locator("[data-secret-deleted]")).toContainText(/Deleted \S/);

  // Replace stores a new value through secret-replace, never showing either.
  await card.locator("[data-secret-replace]").click();
  await expect(card.locator("[data-secret-field]")).toHaveValue("");
  await card.locator("[data-secret-field]").fill(replaced);
  await card.locator("[data-secret-send]").click();
  await expect
    .poll(() => askWrites(box).at(-1))
    .toEqual({ url: `/api/efforts/${ASKS}/asks/3/secret-replace`, body: { value: replaced } });
  await expect(card.locator("[data-secret-stored]")).toBeVisible();
  await expectNeverShown(page, value);
  await expectNeverShown(page, replaced);
  expect(askWrites(box)).toHaveLength(2);
});

/** `value` is nowhere in the page: not its markup, not a field, not the browser's store. */
async function expectNeverShown(page: Page, value: string): Promise<void> {
  expect(await page.content()).not.toContain(value);
  const fields = await page
    .locator("input, textarea")
    .evaluateAll((els) => els.map((el) => (el as unknown as { value: string }).value));
  expect(fields.join("\n")).not.toContain(value);
  for (const store of ["snapshots", "prepared"]) {
    expect(JSON.stringify(await readStore(page, store))).not.toContain(value);
  }
}

test("an image on an ask Card opens full size on a click and closes by keyboard", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  const open = ask(page, 1).locator("[data-md-image-open]");
  await expect(open).toHaveAttribute("aria-label", "Open image: The rebased diff");
  await open.click();
  const viewer = page.locator("dialog[data-image-viewer]");
  await expect(viewer).toBeVisible();
  await expect(viewer.locator("[data-image-viewer-caption]")).toHaveText("The rebased diff");
  await page.keyboard.press("Escape");
  await expect(viewer).toHaveCount(0);
  await expect(open).toBeFocused();
});

test("for an Offline environment an answer is prepared on this device and sent only by Bernardo; a prepared consent still needs the hold", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  await expect(ask(page, 1)).toHaveAttribute("data-expanded", "");
  // The effort's last state is on this device before the box goes away.
  await expect
    .poll(async () =>
      (await readStore(page, "snapshots")).some(
        (row) => row.environment === BOX && row.route === "effort",
      ),
    )
    .toBe(true);
  await box.stop();
  await page.reload();
  await expect(section(page).locator("[data-offline]")).toBeVisible();

  // Every send is disabled; an answer is prepared instead, the consent one too.
  await option(page, 1, "A").click();
  await expect(holdButton(page, 1)).toHaveCount(0);
  await expect(sendButton(page, 1)).toHaveCount(0);
  await ask(page, 1).locator("[data-ask-prepare]").click();
  await expect(ask(page, 1).locator("[data-ask-prepared]")).toBeVisible();
  await expand(page, 2);
  await option(page, 2, "B").click();
  await ask(page, 2).locator("[data-ask-prepare]").click();
  await expect(ask(page, 2).locator("[data-ask-prepared]")).toBeVisible();
  // A Secret Card's value is never prepared.
  await expand(page, 3);
  await expect(ask(page, 3).locator("[data-secret-field]")).toBeDisabled();
  await expect(ask(page, 3).locator("[data-secret-offline]")).toBeVisible();
  const prepared = async () =>
    (await readStore(page, "prepared"))
      .map((row) => ({ ask: row.ask, route: row.route, body: row.body, effort: row.effort }))
      .sort((a, b) => String(a.ask).localeCompare(String(b.ask)));
  expect(await prepared()).toEqual([
    { ask: "1", route: "ask-allow", body: { option: "A" }, effort: ASKS },
    {
      ask: "2",
      route: "ask-answer",
      body: { answer: { kind: "option", option: "B" } },
      effort: ASKS,
    },
  ]);

  // Kept across a reload.
  await page.reload();
  await expect(section(page).locator("[data-offline]")).toBeVisible();
  await expect(option(page, 1, "A")).toHaveAttribute("data-chosen", "");
  await expect(ask(page, 1).locator("[data-ask-prepared]")).toBeVisible();

  // Back online, nothing leaves by itself.
  await box.restart();
  box.t3.replay(scene("shell-subscribe"));
  acceptDispatches(box.t3, 2);
  await reachAnswers(box);
  await page.reload();
  await expect(section(page).locator("[data-offline]")).toHaveCount(0);
  await expect(holdButton(page, 1)).toBeEnabled();
  await expect(ask(page, 1).locator("[data-ask-prepared]")).toBeVisible();
  await expectNoWriteFor(page, box, 2_000);

  // The prepared consent still needs the hold: a tap sends nothing.
  await holdButton(page, 1).click();
  await expectNoWriteFor(page, box, 1_300);
  await expect(holdButton(page, 1)).toBeEnabled();
  await pressFor(page, holdButton(page, 1), 1_400);
  await expect
    .poll(() => askWrites(box))
    .toEqual([{ url: `/api/efforts/${ASKS}/asks/1/allow`, body: { option: "A" } }]);
  // Ask 1 answered, ask 2 is the oldest waiting: the page opens it by itself.
  // A click on its line here would fold it again when it came after that.
  await expect(ask(page, 2)).toHaveAttribute("data-expanded", "");
  await expect(option(page, 2, "B")).toHaveAttribute("data-chosen", "");
  await sendButton(page, 2).click();
  await expect
    .poll(() => askWrites(box).at(-1))
    .toEqual({
      url: `/api/efforts/${ASKS}/asks/2/answer`,
      body: { answer: { kind: "option", option: "B" } },
    });
  await expect.poll(prepared).toEqual([]);
});

/** What the test does with each `hello` the page asks the box. */
type Hello = "refuse" | "hold" | "answer";

/**
 * Opens the effort page with the box out of the page's reach (each `hello`
 * refused, so it draws its last known state), and answers the control over
 * the `hello` of its next retries: `held` settles once one is in flight with
 * no answer (the client is `connecting`), and `release` ends it.
 */
async function openOutOfReach(page: Page, site: string, box: Parameters<typeof askWrites>[0]) {
  await openAsks(page, site, box);
  await expect(ask(page, 1)).toHaveAttribute("data-expanded", "");
  await expect
    .poll(async () =>
      (await readStore(page, "snapshots")).some(
        (row) => row.environment === BOX && row.route === "effort",
      ),
    )
    .toBe(true);
  let now: Hello = "refuse";
  let waiting: ((then: Hello) => void) | undefined;
  await page.route("**/api/hello", async (route) => {
    const then = now === "hold" ? await new Promise<Hello>((tell) => (waiting = tell)) : now;
    // A `hello` held past the page's own timeout is gone: ending it does nothing.
    await (then === "answer" ? route.continue() : route.abort("connectionrefused")).catch(
      () => undefined,
    );
  });
  await page.reload();
  await expect(section(page).locator("[data-offline]")).toBeVisible();
  return {
    async held(): Promise<void> {
      now = "hold";
      await expect.poll(() => waiting !== undefined, { intervals: [20] }).toBe(true);
    },
    release(then: "refuse" | "answer"): void {
      now = then;
      waiting?.(then);
      waiting = undefined;
    },
  };
}

const prepareButton = (page: Page, n: number) => ask(page, n).locator("[data-ask-prepare]");

// new: ticket 57: a retry's `hello` in flight is not an answer
test("while the page asks an Offline environment again, an answer is still prepared: the tap says so, and is kept", async ({
  page,
  site,
  box,
}) => {
  const hello = await openOutOfReach(page, site, box);
  await option(page, 1, "A").click();
  await expand(page, 3);

  await hello.held();
  // Read at once: a retrying assertion would wait the `hello` out.
  expect(await section(page).locator("[data-offline]").count()).toBe(1);
  expect(await ask(page, 3).locator("[data-secret-offline]").count()).toBe(1);
  await prepareButton(page, 1).click();
  // It works on it, and takes no second tap nor another choice meanwhile.
  await expect(prepareButton(page, 1)).toHaveText("Preparing…");
  await expect(prepareButton(page, 1)).toHaveAttribute("aria-busy", "true");
  await expect(prepareButton(page, 1)).toBeDisabled();
  await expect(option(page, 1, "B")).toBeDisabled();
  await expect(ask(page, 1).locator("[data-ask-own-text]")).toBeDisabled();
  expect(await readStore(page, "prepared")).toEqual([]);

  hello.release("refuse");
  await expect(ask(page, 1).locator("[data-ask-prepared]")).toBeVisible();
  await expect(prepareButton(page, 1)).toHaveText("Prepare again");
  await expect(prepareButton(page, 1)).toBeEnabled();
  await expect(ask(page, 1).locator("[data-ask-refusal]")).toHaveCount(0);
  expect(await readStore(page, "prepared")).toEqual([
    expect.objectContaining({ ask: "1", route: "ask-allow", body: { option: "A" } }),
  ]);
  expect(askWrites(box)).toEqual([]);
});

// new: ticket 57: the Environment comes back while an answer waits to be prepared
test("an Environment back while an answer is being prepared keeps the choice, says why it was not prepared and offers Send", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  const hello = await openOutOfReach(page, site, box);
  await option(page, 1, "B").click();

  await hello.held();
  await prepareButton(page, 1).click();
  await expect(prepareButton(page, 1)).toHaveText("Preparing…");
  hello.release("answer");

  await expect(ask(page, 1).locator("[data-ask-refusal]")).toHaveText(
    "Not prepared: the Environment is not offline now. Send it instead.",
  );
  await expect(section(page).locator("[data-offline]")).toHaveCount(0);
  await expect(option(page, 1, "B")).toHaveAttribute("data-chosen", "");
  await expect(option(page, 1, "B")).toBeEnabled();
  await expect(prepareButton(page, 1)).toHaveCount(0);
  await expect(sendButton(page, 1)).toBeEnabled();
  // Neither kept nor sent by itself.
  expect(await readStore(page, "prepared")).toEqual([]);
  expect(askWrites(box)).toEqual([]);

  await sendButton(page, 1).click();
  await expect
    .poll(() => askWrites(box))
    .toEqual([
      {
        url: `/api/efforts/${ASKS}/asks/1/answer`,
        body: { answer: { kind: "option", option: "B" } },
      },
    ]);
});

// new: ticket 57: "Remove from this device" while an answer waits to be prepared (BST-6)
test("an Environment removed while an answer is being prepared leaves nothing of it on this device", async ({
  page,
  site,
  box,
}) => {
  const hello = await openOutOfReach(page, site, box);
  await option(page, 1, "A").click();
  const line = page.locator(`[data-sidebar-environment="${BOX}"]`);
  await line.locator("[data-environment-toggle]").click();
  await line.locator("[data-environment-remove]").click();

  await hello.held();
  await prepareButton(page, 1).click();
  await expect(prepareButton(page, 1)).toHaveText("Preparing…");
  await line.locator("[data-environment-remove-confirm]").click();
  await expect(line).toHaveCount(0);
  hello.release("refuse");
  // Time for the wait to end, and for what it would have kept to be written.
  await page.waitForTimeout(500);
  for (const store of ["environments", "keys", "prepared"]) {
    expect(await readStore(page, store), store).toEqual([]);
  }
});

/** The fake T3 refuses the next `dispatchCommand`, as a T3 that cannot take it now. */
function refuseDispatch(t3: FakeT3): void {
  const id = `asks-refuse-${Date.now()}`;
  t3.replay([
    {
      dir: "out",
      frame: { _tag: "Request", id, tag: "orchestration.dispatchCommand", payload: {} },
    },
    {
      dir: "in",
      frame: {
        _tag: "Exit",
        requestId: id,
        exit: {
          _tag: "Failure",
          cause: [
            {
              _tag: "Fail",
              error: { _tag: "OrchestrationDispatchCommandError", message: "the thread is busy" },
            },
          ],
        },
      },
    },
  ]);
}

// new: review S3.4: `#ask-<n>` (home's cards, the Status band) names its ask
test("a link to #ask-<n> opens that ask, on arrival and on a move within the page", async ({
  page,
  site,
  box,
}) => {
  await reachAnswers(box);
  await openPaired(page, site, `${EFFORT_PATH}#ask-2`, [box]);
  await expect(ask(page, 2)).toHaveAttribute("data-expanded", "");
  await expect(ask(page, 2)).toHaveAttribute("id", "ask-2");
  await expect(ask(page, 1)).not.toHaveAttribute("data-expanded");

  // The Status band's row of ask 4 moves the page to it.
  await page.locator(`[data-status-band] [data-attention="${ASKS}/ask/4"]`).click();
  await expect(page).toHaveURL(`${site}${EFFORT_PATH}#ask-4`);
  await expect(ask(page, 4)).toHaveAttribute("data-expanded", "");
  await expect(ask(page, 4)).toBeInViewport();
});

// new: ticket 37: the answered asks fold behind one link-style button
test("the answered asks hide behind a button that shows and hides them", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  const toggle = pastToggle(page);
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveText("Show past asks (1)");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  const controlled = (await toggle.getAttribute("aria-controls")) ?? "";
  expect(controlled).not.toBe("");
  await expect(answeredList(page)).toHaveAttribute("id", controlled);
  await expect(toggle.evaluate((el) => el.tagName)).resolves.toBe("BUTTON");

  // By keyboard.
  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(toggle).toHaveText("Hide past asks");
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(answeredList(page)).toBeVisible();
  await expect(ask(page, 7)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(toggle).toHaveText("Show past asks (1)");
  await expect(answeredList(page)).toBeHidden();

  // A quiet text link: no box, no new colour.
  const style = await computed(toggle, ["backgroundColor", "textDecorationLine"]);
  expect(style.backgroundColor).toBe("rgba(0, 0, 0, 0)");
  expect(style.textDecorationLine).toBe("underline");
});

test("with no waiting ask the section keeps its header and the button, and no empty list", async ({
  page,
  site,
  box,
}) => {
  await openAsks(page, site, box);
  for (const n of [1, 2, 3, 4, 5, 6]) {
    const closed = box.run([
      "status",
      "--effort",
      ASKS,
      "--as",
      "main",
      "ask-closed",
      String(n),
      "--log",
      "1",
    ]);
    expect(closed.code, closed.stderr).toBe(0);
  }
  await expect(pastToggle(page)).toHaveText("Show past asks (7)");
  await expect(section(page).locator("#main-asks-label")).toHaveText("Main asks you");
  await expect(section(page).locator('[data-ask-list="waiting"]')).toHaveCount(0);
  await expect(section(page).locator("[data-count]")).toHaveAttribute("data-count", "0");
});

// new: ticket 37: an answered ask a `#ask-<n>` names opens the fold and itself
test("a link to #ask-<n> naming an answered ask shows the past asks and that ask", async ({
  page,
  site,
  box,
}) => {
  await reachAnswers(box);
  await openPaired(page, site, `${EFFORT_PATH}#ask-7`, [box]);
  await expect(pastToggle(page)).toHaveText("Hide past asks");
  await expect(answeredList(page)).toBeVisible();
  await expect(ask(page, 7)).toHaveAttribute("data-expanded", "");
  await expect(ask(page, 7)).toBeInViewport();
});

// new: ticket 37: an ask a `#ask-<n>` names that is answered from here moves under the fold, shut
test("an ask answered from here under its own #ask-<n> leaves the fold shut and focuses its button", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await reachAnswers(box);
  await openPaired(page, site, `${EFFORT_PATH}#ask-2`, [box]);
  await expect(ask(page, 2)).toHaveAttribute("data-expanded", "");
  await option(page, 2, "B").click();
  await sendButton(page, 2).click();
  await expect(pastToggle(page)).toHaveText("Show past asks (2)");
  await expect(pastToggle(page)).toBeFocused();
  await expect(answeredList(page)).toBeHidden();

  // Moving to another ask and back to that answered one shows the past asks.
  await page.locator(`[data-status-band] [data-attention="${ASKS}/ask/4"]`).click();
  await expect(ask(page, 4)).toHaveAttribute("data-expanded", "");
  await page.evaluate(() => {
    (globalThis as unknown as { location: { hash: string } }).location.hash = "#ask-2";
  });
  await expect(pastToggle(page)).toHaveText("Hide past asks");
  await expect(ask(page, 2)).toBeVisible();
});

// new: review S3.5: the ask log took the answer, T3 did not: it can go again
test("an answer logged but refused by T3 stays with its refusal, and the same answer goes again", async ({
  page,
  site,
  box,
}) => {
  refuseDispatch(box.t3);
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  await expand(page, 2);
  await option(page, 2, "B").click();
  // The page reads the effort again once the ask log holds the answer.
  const logged = page.waitForResponse(async (r) => {
    if (r.url() !== `${box.address}/api/efforts/${ASKS}` || r.request().method() !== "GET") {
      return false;
    }
    try {
      const model = (await r.json()) as { asks: { ask: number; status: { kind: string } }[] };
      return model.asks.find((a) => a.ask === 2)?.status.kind === "sent";
    } catch {
      return false;
    }
  });
  await sendButton(page, 2).click();
  await logged;
  await expect.poll(() => dispatchedTexts(box.t3).length).toBe(1);
  await page.waitForTimeout(500);
  const refusal = ask(page, 2).locator("[data-ask-refusal]");
  await expect(refusal).toContainText("T3 did not take it");
  await expect(ask(page, 2).locator('[data-ask-status="sent"]')).toHaveCount(0);
  await expect(sendButton(page, 2)).toBeEnabled();

  // Again: the same answer, its same log line, now dispatched.
  await sendButton(page, 2).click();
  await expect.poll(() => dispatchedTexts(box.t3).length).toBe(2);
  await showPast(page);
  await expect(ask(page, 2).locator('[data-ask-status="sent"]')).toBeVisible();
  await expect(refusal).toHaveCount(0);
  const write = {
    url: `/api/efforts/${ASKS}/asks/2/answer`,
    body: { answer: { kind: "option", option: "B" } },
  };
  expect(askWrites(box)).toEqual([write, write]);
});

// new: review R2: a refusal that says the ask takes no answer here (its effort
// Finished, S1.5) ends the wait the refused dispatch kept (S3.5): the Card shows
// the Environment's state, with no Send
test("an answer sent again on an effort Finished meanwhile is refused and the ask stops waiting", async ({
  page,
  site,
  box,
}) => {
  refuseDispatch(box.t3);
  await openAsks(page, site, box);
  await expand(page, 2);
  await option(page, 2, "B").click();
  await sendButton(page, 2).click();
  await expect.poll(() => dispatchedTexts(box.t3).length).toBe(1);
  await expect(ask(page, 2).locator("[data-ask-refusal]")).toContainText("T3 did not take it");
  await expect(sendButton(page, 2)).toBeEnabled();

  // The PR merged meanwhile: the effort is Finished and takes no answer.
  writeFileSync(
    join(box.stateDir, "efforts", ASKS, "pr.json"),
    JSON.stringify({
      merged: { at: Date.now(), url: "https://github.com/acme/asks/pull/7" },
      checkFailed: null,
    }),
  );
  const refused = page.waitForResponse(
    (r) => r.url() === `${box.address}/api/efforts/${ASKS}/asks/2/answer` && r.status() === 409,
  );
  await sendButton(page, 2).click();
  await refused;
  await expect(section(page).locator('[data-ask-list="answered"] > [data-ask="2"]')).toHaveCount(1);
  await expect(ask(page, 2)).not.toHaveAttribute("data-ask-waits");
  await expect(sendButton(page, 2)).toHaveCount(0);
  expect(dispatchedTexts(box.t3)).toHaveLength(1);
});

// new: review S3.9: a closed Secret Card takes no value, so it offers no Replace
test("a Secret Card main closed offers no Replace", async ({ page, site, box }) => {
  acceptDispatches(box.t3, 1);
  await openAsks(page, site, box);
  await expand(page, 3);
  const card = ask(page, 3);
  await card.locator("[data-secret-field]").fill("s3cr3t-closed-9b1e");
  await card.locator("[data-secret-send]").click();
  await showPast(page);
  await expect(card.locator("[data-secret-stored]")).toBeVisible();
  await expect(card.locator("[data-secret-replace]")).toBeVisible();

  const closed = box.run([
    "status",
    "--effort",
    ASKS,
    "--as",
    "main",
    "ask-closed",
    "3",
    "--log",
    "1",
  ]);
  expect(closed.code, closed.stderr).toBe(0);
  await expect(card.locator('[data-ask-status="closed"]')).toBeVisible();
  await expand(page, 3);
  await expect(card.locator("[data-ask-card]")).toBeVisible();
  await expect(card.locator("[data-secret-replace]")).toHaveCount(0);
  await expect(card.locator("[data-secret-field]")).toHaveCount(0);
});
