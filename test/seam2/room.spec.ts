// Seam 2, ticket 75: answering a room on the Board (ADR 0003, 0007, 0028;
// spec "The room"; User Stories 14 to 19, 21 and 22; VW-1, VW-4, VW-5,
// CHIP-5, CHIP-14), against the box's real daemon serving the world of
// `fixtures/room/world.ts` and the fake T3 showing each room's thread and
// taking each Send's `dispatchCommand`, in both colour schemes. One Card at a
// time with the dots and J/K; the own-words option; every action staged as a
// removable chip; staged items following between devices; the numbered Send
// and every state of its button; "Card changed since you staged this" with
// Keep or Drop; the credential block; read-only rooms; an Offline
// environment; images; the phone.
//
// Ported from matt-board's `test/seam2/20-room.spec.ts` (each ported test
// names its origin) and the changed-item cases of `24-room-context.spec.ts`.
// Changed in agent-flow: the own-words box is the Card's last lettered option
// (ADR 0028), staged by Enter or by leaving it; the working room unlocks
// after five minutes with a countdown, or at once when its T3 thread is idle
// (spec "The Send pipeline"); a Send to an offline room is queued in the Send
// log. Not ported here: threads, the Prototype and the "you are here" strip
// (ticket 76), the mermaid fence (ticket 77's).
//
// Elements are found by `data-*`: the page (`data-view="room"`), the Card
// (`data-card`, `data-card-option`, `data-card-own`, `data-chosen`,
// `data-card-accept`, `data-card-defer`, `data-card-explore`,
// `data-card-reopen`, `data-card-answer`, `data-card-staged-answer`,
// `data-card-refusal`), the dots (`data-dot`), the dock (`data-dock`,
// `data-staged-chip`, `data-wrap-up`, `data-send`, `data-dock-refusal`,
// `data-dock-read-only`), the changed items (`data-changed-item`,
// `data-changed-keep`, `data-changed-drop`) and the component chips'
// own attributes (CHIP-16).

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { threadRow, withFields } from "./fake-t3.ts";
import { BOX, expect, readStore } from "./fixture.ts";
import { goTo } from "./fixtures/cross-view/world.ts";
import {
  acceptDispatches,
  dispatchedTo,
  logSends,
  openRoom,
  patchRoom,
  ROOMS,
  room04Cards,
  roomIdle,
  roomPath,
  roomThread,
  sendLog,
  storedStaged,
  test,
  writeStaged,
} from "./fixtures/room/world.ts";

const page$ = (page: Page) => page.locator('[data-view="room"]');
const card = (page: Page) => page.locator("[data-card]");
const dot = (page: Page, id: string) => page.locator(`[data-room-dots] [data-dot="${id}"]`);
const dock = (page: Page) => page.locator("[data-dock]");
const chips = (page: Page) => dock(page).locator("[data-staged-chip] [data-staged-label]");
const sendButton = (page: Page) => dock(page).locator("[data-send]");
const wrapUp = (page: Page) => dock(page).locator("[data-wrap-up]");
const option = (page: Page, letter: string) => card(page).locator(`[data-card-option="${letter}"]`);
const ownWords = (page: Page) => card(page).locator("[data-card-own-text]");

/** Removes the staged chip keyed `key` (`4.1:answer`, `4.1:defer`, `wrap`). */
async function removeChip(page: Page, key: string): Promise<void> {
  await dock(page).locator(`[data-staged-chip="${key}"] [data-staged-remove]`).click();
}

/**
 * Holds every read of room `NN`'s view on `page` until the answer's release:
 * the page keeps showing what it last read (a device whose fetch is slow).
 */
async function holdRoomReads(page: Page, room: string): Promise<() => Promise<void>> {
  let release = (): void => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const reads = new RegExp(`/api/efforts/[^/]+/rooms/${room}$`);
  await page.route(reads, async (route) => {
    if (route.request().method() === "GET") await gate;
    await route.continue().catch(() => undefined);
  });
  return async () => {
    release();
    await page.unroute(reads);
  };
}

/**
 * Every read of room `NN`'s view on `page`, from now on. `hold` keeps each
 * later one from the daemon until `release`, and settles once each that
 * reached it is answered: no read sees a change made to the room meanwhile.
 * (`holdRoomReads` waits for no read already on its way.)
 */
async function gateRoomReads(
  page: Page,
  room: string,
): Promise<{ hold(): Promise<void>; release(): void }> {
  let gate = Promise.resolve();
  let release: (() => void) | undefined;
  const asked = new Set<Promise<unknown>>();
  await page.route(new RegExp(`/api/efforts/[^/]+/rooms/${room}$`), async (route) => {
    const request = route.request();
    if (request.method() === "GET") await gate;
    const answer = route
      .continue()
      .then(() => request.response())
      .catch(() => undefined);
    asked.add(answer);
    await answer;
    asked.delete(answer);
  });
  return {
    hold: async () => {
      // Held already: the reads waiting go on waiting for the one release.
      if (release === undefined) {
        gate = new Promise<void>((resolve) => {
          release = resolve;
        });
      }
      await Promise.all(asked);
    },
    release: () => {
      release?.();
      release = undefined;
    },
  };
}

/** Whether `el`'s computed `property` is the colour `token` resolves to on it. */
async function isColour(el: Locator, property: string, token: string): Promise<boolean> {
  return el.evaluate(
    (node, [prop, name]) => {
      const doc = (globalThis as unknown as { document: { createElement(tag: string): unknown } })
        .document;
      const view = globalThis as unknown as {
        getComputedStyle(el: unknown): { getPropertyValue(p: string): string; color: string };
      };
      const probe = doc.createElement("span") as { style: { color: string }; remove(): void };
      probe.style.color = `var(${name})`;
      (node as unknown as { append(child: unknown): void }).append(probe);
      const want = view.getComputedStyle(probe).color;
      probe.remove();
      return view.getComputedStyle(node).getPropertyValue(prop) === want;
    },
    [property, token] as const,
  );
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

/** `el`'s height in CSS px. */
async function heightOf(el: Locator): Promise<number> {
  const box = await el.boundingBox();
  if (box === null) throw new Error("not drawn");
  return box.height;
}

// from test/seam2/20-room.spec.ts "J/K and the dots move between Cards one at a time; every Card field and both chips render"
test("one Card at a time: the dots and J/K move between them, and every field of a Card renders", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await expect(page$(page)).toHaveAttribute("data-room", "04");

  // The first Card not yet answered, with every field.
  const c = card(page);
  await expect(c).toHaveCount(1);
  await expect(c).toHaveAttribute("data-card", "4.1");
  await expect(c.locator("[data-card-id]")).toHaveText("4.1");
  await expect(c.locator("[data-card-round]")).toHaveText("Round 1");
  await expect(c.locator("[data-card-title]")).toHaveText("How long do journals keep history?");
  await expect(c.locator("[data-card-body]")).toContainText("Journals grow with every write.");
  for (const [letter, text] of [
    ["A", "Forever"],
    ["B", "Thirty days"],
    ["C", "Compact every week"],
  ] as const) {
    await expect(option(page, letter)).toContainText(text);
  }
  // The recommendation sits in its option (ADR 0046): a 3 px fg left edge, the
  // neutral recommended Chip and the room's why; no block of its own.
  await expect(option(page, "B")).toHaveAttribute("data-recommended", "");
  await expect(option(page, "B").locator("[data-option-recommended]")).toHaveText("recommended");
  await expect(
    option(page, "B").locator('[data-option-recommended] [data-icon="thumbs-up"]'),
  ).toHaveCount(1);
  await expect(option(page, "B")).toContainText("Keeps a month of undo without unbounded growth.");
  await expect(option(page, "B")).toHaveCSS("border-left-width", "3px");
  expect(await isColour(option(page, "B"), "border-left-color", "--recommended-edge")).toBe(true);
  await expect(option(page, "A")).not.toHaveAttribute("data-recommended");
  await expect(option(page, "A")).toHaveCSS("border-left-width", "1px");
  // The own-words option is the last lettered option: D.
  await expect(card(page).locator("[data-card-own]")).toHaveAttribute("data-card-own", "D");
  await expect(c.locator("[data-card-recommendation]")).toHaveCount(0);
  await expect(c.locator("[data-card-updated]")).toHaveText("updated");
  await expect(c.locator("[data-card-durable]")).toHaveText("ADR-worthy");
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "open");

  // The dots: one per Card, the current one marked.
  await expect(page.locator("[data-room-dots] [data-dot]")).toHaveCount(3);
  await expect(page.locator("[data-round-start]")).toHaveCount(0);
  await expect(dot(page, "4.1")).toHaveAttribute("aria-current", "true");
  await expect(page.locator("[data-room-where]")).toHaveText("1 of 3");

  // K moves on, one Card at a time; the depends-on link goes back.
  await page.keyboard.press("k");
  await expect(c).toHaveAttribute("data-card", "4.2");
  await expect(card(page)).toHaveCount(1);
  await expect(dot(page, "4.2")).toHaveAttribute("aria-current", "true");
  await c.locator('[data-card-dep="4.1"]').click();
  await expect(c).toHaveAttribute("data-card", "4.1");
  // J at the first Card stays there; K twice reaches the last.
  await page.keyboard.press("j");
  await expect(c).toHaveAttribute("data-card", "4.1");
  await page.keyboard.press("k");
  await page.keyboard.press("k");
  await expect(c).toHaveAttribute("data-card", "4.3");
  await page.locator("[data-room-prev]").click();
  await expect(c).toHaveAttribute("data-card", "4.2");
  await page.locator("[data-room-next]").click();
  await expect(c).toHaveAttribute("data-card", "4.3");

  // An answer typed in the room's conversation shows on the Card, marked so, said once.
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "answered");
  // A recommendation naming no option keeps its own block.
  await expect(c.locator("[data-card-recommendation]")).toContainText("Recommendation: SQLite");
  await expect(c.locator("[data-card-recommendation]")).toContainText("Already on the box.");
  await expect(c.locator('[data-card-answer="conversation"]')).toContainText(
    "Plain files, no database",
  );
  await expect(c.locator("[data-via-conversation]")).toHaveText("via conversation");
  await expect(c.locator("[data-card-reopen]")).toBeVisible();
  await expect(c.locator("[data-card-accept]")).toHaveCount(0);
  await expect(c.locator("[data-card-own]")).toHaveCount(0);

  // The explore table the room filled sits inside its Card.
  await dot(page, "4.2").click();
  const table = c.locator("[data-card-explore-table]");
  await expect(table.locator("tbody tr")).toHaveCount(2);
  await expect(table.locator("tbody tr").nth(1)).toContainText("Two places.");
  await expect(c.locator("[data-card-explore]")).toHaveCount(0);

  // A dot goes straight to its Card; J and K typed in the own-words box are his words.
  await dot(page, "4.1").click();
  await ownWords(page).focus();
  await page.keyboard.type("jk");
  await expect(ownWords(page)).toHaveValue("jk");
  await expect(c).toHaveAttribute("data-card", "4.1");
});

// from test/seam2/20-room.spec.ts "each action stages a chip and each chip can be removed"
test("each action stages a chip the daemon stores, and each chip can be removed", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  const c = card(page);
  await expect(dock(page).locator("[data-dock-count]")).toHaveText("Nothing staged");
  await expect(sendButton(page)).toHaveAttribute("data-send", "send");
  await expect(sendButton(page)).toHaveText("Send #1");
  await expect(sendButton(page)).toBeDisabled();

  // Accept the recommendation: the chip names the recommended option, the Card shows it staged, the daemon stores it.
  await c.locator('[data-card-accept="recommendation"]').click();
  await expect(chips(page)).toHaveText(["4.1 · B"]);
  await expect(c.locator("[data-card-staged-answer]")).toContainText(
    "The recommendation, B: Thirty days",
  );
  await expect(option(page, "B")).toHaveAttribute("data-chosen", "");
  await expect(dot(page, "4.1")).toHaveAttribute("data-dot-state", "staged");
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "accept" });
  // The Card's own Unstage removes it, as the chip's × does.
  await c.locator("[data-card-unstage]").click();
  await expect(chips(page)).toHaveCount(0);
  await expect.poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"] ?? null).toBeNull();

  // Another option.
  await option(page, "C").click();
  await expect(chips(page)).toHaveText(["4.1 · C"]);
  await expect(option(page, "C")).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(option(page, "C"))).toBe(true);
  await removeChip(page, "4.1:answer");
  await expect(chips(page)).toHaveCount(0);

  // Defer and explore, as toggles.
  await c.locator("[data-card-defer]").click();
  await expect(chips(page)).toHaveText(["defer 4.1"]);
  await expect(c.locator("[data-card-defer]")).toHaveText("Undo defer");
  await removeChip(page, "4.1:defer");
  await c.locator("[data-card-explore]").click();
  await expect(chips(page)).toHaveText(["explore 4.1"]);
  await c.locator("[data-card-explore]").click();
  await expect(chips(page)).toHaveCount(0);

  // Reopen an answered Card.
  await dot(page, "4.3").click();
  await c.locator("[data-card-reopen]").click();
  await expect(chips(page)).toHaveText(["reopen 4.3"]);
  await removeChip(page, "4.3:reopen");

  // Wrap up takes the recommendation on every open Card.
  await wrapUp(page).click();
  await expect(chips(page)).toHaveText(["Wrap up · takes rec on 4.1, 4.2"]);
  await expect(wrapUp(page)).toHaveAttribute("aria-pressed", "true");
  await expect
    .poll(() => Object.keys(storedStaged(box, "04")?.items?.wrap?.cards ?? {}))
    .toEqual(["4.1", "4.2"]);
  await removeChip(page, "wrap");
  await expect.poll(() => storedStaged(box, "04")?.items?.wrap ?? null).toBeNull();

  // Several at once, in Card order, counted on the button.
  await dot(page, "4.2").click();
  await c.locator("[data-card-defer]").click();
  await dot(page, "4.1").click();
  await option(page, "A").click();
  await expect(chips(page)).toHaveText(["4.1 · A", "defer 4.2"]);
  await expect(dock(page).locator("[data-dock-count]")).toHaveText("2 staged");
  await expect(sendButton(page)).toHaveText("Send #1 (2 items)");
  await expect(sendButton(page)).toBeEnabled();
});

// from test/seam2/20-room.spec.ts "number keys pick an option or open the own-words box; Enter stages his words and leaves the box"
test("the own-words option grows with his words, Enter stages them and it turns lime; number keys pick", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  const c = card(page);
  const own = c.locator("[data-card-own]");

  // A accepts only a Resolution card: on 4.1 it stages nothing.
  await page.keyboard.press("a");
  await expect(dock(page).locator("[data-dock-count]")).toHaveText("Nothing staged");

  // 1..N pick the Card's options; a later pick replaces the earlier one.
  await page.keyboard.press("2");
  await expect(chips(page)).toHaveText(["4.1 · B"]);
  await page.keyboard.press("3");
  await expect(chips(page)).toHaveText(["4.1 · C"]);

  // N+1 goes to the own-words box, without typing the digit into it.
  await page.keyboard.press("4");
  await expect(ownWords(page)).toBeFocused();
  await expect(ownWords(page)).toHaveValue("");
  const oneLine = await heightOf(ownWords(page));
  // In the box, digits and J/K are his words; it grows with them.
  await page.keyboard.type("Keep 1 year");
  await page.keyboard.press("Shift+Enter");
  await page.keyboard.type("jk 2");
  await expect(ownWords(page)).toHaveValue("Keep 1 year\njk 2");
  expect(await heightOf(ownWords(page))).toBeGreaterThan(oneLine);
  await expect(chips(page)).toHaveText(["4.1 · C"]);
  await expect(c).toHaveAttribute("data-card", "4.1");
  // In use, the box takes the lime in place of C.
  await expect(own).toHaveAttribute("data-chosen", "");
  await expect(option(page, "C")).not.toHaveAttribute("data-chosen");

  // Enter stages his words and leaves the box, so K moves on at once; the box turns lime.
  await page.keyboard.press("Enter");
  await expect(chips(page)).toHaveText(["4.1 · “Keep 1 year jk 2”"]);
  await expect(ownWords(page)).not.toBeFocused();
  await expect(own).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(own)).toBe(true);
  await expect(option(page, "C")).not.toHaveAttribute("data-chosen");
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "text", text: "Keep 1 year\njk 2" });
  await page.keyboard.press("k");
  await expect(c).toHaveAttribute("data-card", "4.2");

  // A key past N+1 does nothing (4.2 has A and B: 3 is the box, 4 is nothing).
  await page.keyboard.press("4");
  await expect(ownWords(page)).not.toBeFocused();
  await page.keyboard.press("1");
  await expect(chips(page)).toHaveText(["4.1 · “Keep 1 year jk 2”", "4.2 · A"]);

  // His staged words come back in the box on his Card; emptying the box and leaving it unstages them.
  await page.keyboard.press("j");
  await expect(ownWords(page)).toHaveValue("Keep 1 year\njk 2");
  await ownWords(page).fill("");
  await ownWords(page).blur();
  await expect(chips(page)).toHaveText(["4.2 · A"]);
  await expect(own).not.toHaveAttribute("data-chosen");

  // Leaving the box stages too.
  await ownWords(page).fill("Ninety days");
  await dot(page, "4.2").click();
  await expect(chips(page)).toHaveText(["4.1 · “Ninety days”", "4.2 · A"]);

  // An answered Card has no options to pick and no box.
  await dot(page, "4.3").click();
  await page.keyboard.press("1");
  await expect(chips(page)).toHaveText(["4.1 · “Ninety days”", "4.2 · A"]);
});

// from test/seam2/20-room.spec.ts "a credential-looking answer shows the inline block and is never staged"
test("a credential-looking answer is refused on its Card and never staged; his words stay in the box", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await ownWords(page).fill("use sk-live-4f9a8b7c6d5e");
  await ownWords(page).press("Enter");
  const refusal = card(page).locator("[data-card-refusal]");
  await expect(refusal).toContainText("looks like a credential");
  await expect(refusal).toContainText("give it in a terminal");
  await expect(chips(page)).toHaveCount(0);
  await expect(ownWords(page)).toHaveValue("use sk-live-4f9a8b7c6d5e");
  await expect(card(page).locator("[data-card-own]")).not.toHaveAttribute("data-chosen");
  expect(JSON.stringify(storedStaged(box, "04") ?? {})).not.toContain("sk-live");
  // The next edit clears the line.
  await option(page, "A").click();
  await expect(refusal).toHaveCount(0);
  await expect(chips(page)).toHaveText(["4.1 · A"]);
});

// from test/seam2/20-room.spec.ts "an item staged on the phone appears live on the Mac, and the last edit wins"
test("an item staged on one device appears live on another, and the last edit wins", async ({
  page,
  site,
  box,
  context,
}) => {
  await openRoom(page, site, box, "04");
  const other = await context.newPage();
  await other.goto(`${site}${roomPath("04")}`);
  await expect(card(other)).toHaveAttribute("data-card", "4.1");

  await option(page, "A").click();
  await expect(chips(other)).toHaveText(["4.1 · A"]);
  await expect(option(other, "A")).toHaveAttribute("data-chosen", "");

  // The other device picks C: the last edit wins on both.
  await option(other, "C").click();
  await expect(chips(page)).toHaveText(["4.1 · C"]);
  await expect(chips(other)).toHaveText(["4.1 · C"]);
  await other.close();
});

// from test/seam2/20-room.spec.ts "Send on a live waiting room logs the numbered line, hands the Send to the room and clears the chips"
test("Send on a live waiting room logs Send #1, delivers it to the room's thread and clears the chips", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await dot(page, "4.2").click();
  await card(page).locator("[data-card-defer]").click();
  await expect(sendButton(page)).toHaveText("Send #1 (2 items)");
  await sendButton(page).click();

  // Logged, numbered, with every action; then delivered to the room's own thread.
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  const [line] = sendLog(box, "04").filter((l) => l.type === "send");
  expect(line?.n).toBe(1);
  expect(line?.actions).toEqual([
    { kind: "answer", card: "4.1", answer: { kind: "option", option: "A" } },
    { kind: "defer", card: "4.2" },
  ]);
  await expect.poll(() => dispatchedTo(box.t3, "04").length).toBe(1);
  expect(dispatchedTo(box.t3, "04")[0]).toMatch(/^SEND 1 · from Bernardo on the Board/);
  await expect.poll(() => sendLog(box, "04").some((l) => l.type === "delivered")).toBe(true);

  // The chips are cleared; the Cards it carried are locked until the room handles it.
  await expect(chips(page)).toHaveCount(0);
  await expect(sendButton(page)).toHaveAttribute("data-send", "working");
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  await expect(card(page).locator("[data-card-status]")).toHaveAttribute(
    "data-card-status",
    "sent",
  );
  await expect(card(page).locator('[data-card-foot="sent"]')).toHaveText(
    /^Send #1 · with the room since (\d\d [A-Z][a-z]{2} )?\d\d:\d\d$/,
  );
  await expect(card(page).locator("[data-card-defer]")).toHaveCount(0);
  // The recommended option he did not choose dims with the others, its edge too (ADR 0046).
  await dot(page, "4.1").click();
  await expect(option(page, "A")).toHaveAttribute("data-option-mark", "sent");
  await expect(option(page, "B")).toHaveAttribute("data-recommended", "");
  await expect(option(page, "B")).toHaveAttribute("data-dim", "");
  await expect.poll(() => isColour(option(page, "B"), "border-left-color", "--line")).toBe(true);
  expect(await isColour(option(page, "B"), "border-left-color", "--recommended-edge")).toBe(false);

  // The room handles it: its answers land on the Cards, and Send #2 is next.
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      {
        id: "4.1",
        status: "answered",
        answer: { choice: { kind: "option", option: "A" }, via: { kind: "send", n: 1 } },
      },
      { id: "4.2", status: "deferred" },
    ],
  });
  await expect(sendButton(page)).toHaveText("Send #2");
  // A deferred Card's dot is a dashed ring.
  await expect(dot(page, "4.2")).toHaveAttribute("data-dot-state", "deferred");
  await expect(dot(page, "4.2").locator("[data-dot-mark]")).toHaveCSS("border-top-style", "dashed");
  // A deferred Card is neutral, its options dimmed.
  await dot(page, "4.2").click();
  await expect(card(page).locator("[data-card-status]")).toHaveAttribute(
    "data-card-status",
    "deferred",
  );
  for (const letter of ["A", "B"]) {
    await expect(option(page, letter)).toHaveAttribute("data-dim", "");
  }
  await dot(page, "4.1").click();
  await expect(card(page).locator('[data-card-foot="taken-in"]')).toContainText(
    "Answered in Send #1 · taken in",
  );
  // Taken in, the recommended option he did not choose stays dimmed, its edge too.
  await expect(option(page, "A")).toHaveAttribute("data-option-mark", "taken-in");
  await expect(option(page, "B")).toHaveAttribute("data-dim", "");
  await expect.poll(() => isColour(option(page, "B"), "border-left-color", "--line")).toBe(true);
});

// New in agent-flow (ADR 0003: Wrap up and accepting the Resolution card are staged like any answer, all in one Send).
test("Wrap up and accepting the Resolution card go out together in one numbered Send", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "09");
  await wrapUp(page).click();
  await expect(chips(page)).toHaveText(["Wrap up · takes rec on 9.1, 9.2"]);
  await dot(page, "R").click();
  const resolution = card(page);
  await expect(resolution).toHaveAttribute("data-card-resolution", "");
  await expect(resolution.locator("[data-card-resolution-fields]")).toContainText(
    "Rooms are named after their ticket.",
  );
  await expect(resolution.locator("[data-card-resolution-adr]")).toHaveText("no ADR, terms only");
  await expect(resolution.locator("[data-card-defer]")).toHaveCount(0);
  // A accepts the Resolution card.
  await page.keyboard.press("a");
  await expect(chips(page)).toHaveText(["Resolution · accept", "Wrap up · takes rec on 9.1, 9.2"]);
  await expect(sendButton(page)).toHaveText("Send #1 (2 items)");
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "09").filter((l) => l.type === "send").length).toBe(1);
  expect(sendLog(box, "09")[0]?.actions).toEqual([
    { kind: "answer", card: "R", answer: { kind: "accept" } },
    { kind: "wrap-up", cards: ["9.1", "9.2"] },
  ]);
});

// from test/seam2/20-room.spec.ts "the button's states: working while listed running, unlocked when listed idle, #N queued though idle, Queue Send on an Offline room, then Send #N+1"
test("the Send button counts down a working room's unlock, unlocks when its thread is idle or after five minutes", async ({
  page,
  site,
  box,
}) => {
  // Room 07 has worked for a minute, its thread in a turn: locked, with the countdown.
  await openRoom(page, site, box, "07");
  await option(page, "B").click();
  await expect(chips(page)).toHaveText(["7.1 · B"]);
  await expect(sendButton(page)).toHaveAttribute("data-send", "working");
  await expect(sendButton(page)).toHaveText(/^Room is working · unlocks in [1-4]m$/);
  await expect(sendButton(page)).toBeDisabled();
  // Its thread goes idle: it ended its turn, and a Send is what wakes it.
  box.t3.setThread(roomIdle("07"));
  await expect(sendButton(page)).toHaveAttribute("data-send", "send");
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await expect(sendButton(page)).toBeEnabled();

  // Room 08 has worked for six minutes, its thread still in a turn: past the unlock.
  await page.goto(`${site}${roomPath("08")}`);
  await option(page, "A").click();
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await expect(sendButton(page)).toBeEnabled();
});

// from test/seam2/20-room.spec.ts (the queued half of "the button's states") and ADR 0003 "A Send to a room that is not running is logged … shown as queued"
test("a Send to an offline room is queued: Queue Send #1, then #1 queued, logged and not dispatched", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "05");
  await option(page, "A").click();
  await expect(sendButton(page)).toHaveAttribute("data-send", "queue");
  await expect(sendButton(page)).toHaveText("Queue Send #1 (1 item)");
  // Straight from the route's `queued` answer, before the room is read again.
  const release = await holdRoomReads(page, "05");
  await sendButton(page).click();
  await expect(sendButton(page)).toHaveAttribute("data-send", "queued");
  await expect(sendButton(page)).toHaveText("Offline · Send #1 queued");
  await release();
  await expect(sendButton(page)).toHaveText("Offline · Send #1 queued");
  await expect(sendButton(page)).toBeDisabled();
  await expect(card(page).locator("[data-card-status]")).toHaveAttribute(
    "data-card-status",
    "sent",
  );
  await expect(card(page).locator('[data-card-foot="sent"]')).toHaveText("Send #1 · queued");
  expect(sendLog(box, "05").map((l) => [l.type, l.n])).toEqual([["send", 1]]);
  expect(dispatchedTo(box.t3, "05")).toEqual([]);
  // Nothing more can be staged on the Card it carries.
  await expect(card(page).locator("[data-card-option]")).toHaveCount(2);
  await expect(card(page).locator("button[data-card-option]")).toHaveCount(0);
});

// from test/seam2/20-room.spec.ts (the offline half of "the button's states")
test("a room offline with a Send delivered and not handled reads Room is offline…", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "10");
  await expect(sendButton(page)).toHaveAttribute("data-send", "offline");
  await expect(sendButton(page)).toHaveText("Room is offline…");
  await expect(sendButton(page)).toBeDisabled();
  await expect(card(page).locator("[data-card-status]")).toHaveAttribute(
    "data-card-status",
    "sent",
  );
  await expect(card(page).locator('[data-card-foot="sent"]')).toHaveText(
    /^Send #1 · with the room since (\d\d [A-Z][a-z]{2} )?\d\d:\d\d$/,
  );
  await expect(card(page).locator("button[data-card-option]")).toHaveCount(0);
});

// from test/seam2/20-room.spec.ts review r1 "the Send button's states read as labels, not a faded button; a refused Send says why beside it"
test("a refused Send says why beside the button and keeps the staged items", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await expect(sendButton(page)).toBeEnabled();
  // The daemon's gate refuses it (as it would a room that has not handled an earlier Send).
  await page.route("**/api/efforts/*/rooms/04/send", (route) =>
    route.fulfill({
      status: 409,
      contentType: "application/json",
      body: JSON.stringify({ error: "the room has not handled Send #1 yet", code: "send-gate" }),
    }),
  );
  await sendButton(page).click();
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveText(
    "Not sent: the room has not handled Send #1 yet",
  );
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  expect(sendLog(box, "04")).toEqual([]);
  // The next edit clears the line.
  await option(page, "B").click();
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveCount(0);
});

// from test/seam2/20-room.spec.ts "after a Send whose room re-fetch fails, the next edit never stages the sent items again" (ADR 0003: staged items follow devices; a set built on items already sent is refused)
test("staging on top of items another device already sent is refused stale, and his words come back", async ({
  page,
  site,
  box,
  context,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "option", option: "A" });
  // This page reads nothing more: it still shows 4.1 · A staged.
  const release = await holdRoomReads(page, "04");

  // The other device sends it.
  const other = await context.newPage();
  await other.goto(`${site}${roomPath("04")}`);
  await expect(chips(other)).toHaveText(["4.1 · A"]);
  await sendButton(other).click();
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  await other.close();

  // Staging here builds on the sent set: refused, nothing written, his words back in the box.
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  await dot(page, "4.2").click();
  await ownWords(page).fill("Beside the repo");
  await ownWords(page).press("Enter");
  const refusal = card(page).locator("[data-card-refusal]");
  await expect(refusal).toContainText("What you saw was already sent");
  await expect(ownWords(page)).toHaveValue("Beside the repo");
  expect(JSON.stringify(storedStaged(box, "04")?.items ?? {})).not.toContain("Beside the repo");
  expect(sendLog(box, "04").filter((l) => l.type === "send")).toHaveLength(1);

  // Read again, the page shows nothing staged, and staging works on the new revision.
  await release();
  await expect(chips(page)).toHaveCount(0);
  await ownWords(page).press("Enter");
  await expect(chips(page)).toHaveText(["4.2 · “Beside the repo”"]);
});

// ADR 0003 "one Send in flight at a time": a double press makes one Send.
test("a double press on Send makes one numbered Send", async ({ page, site, box }) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await expect(sendButton(page)).toBeEnabled();
  await sendButton(page).dblclick();
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  await expect(chips(page)).toHaveCount(0);
  await page.waitForTimeout(1_000);
  expect(
    sendLog(box, "04")
      .filter((l) => l.type === "send")
      .map((l) => l.n),
  ).toEqual([1]);
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveCount(0);
});

/**
 * Presses Send on `page` in the very turn that hears its next edit answered:
 * the page has taken the answer in, and has not drawn since. Answers whether
 * it has pressed.
 */
async function pressOnceAnswered(page: Page): Promise<() => Promise<boolean>> {
  await page.evaluate(() => {
    const w = globalThis as unknown as {
      document: { querySelector(s: string): { click(): void } | null };
      Response: { prototype: { json(): Promise<unknown> } };
      pressed: boolean;
    };
    w.pressed = false;
    const { json } = w.Response.prototype;
    w.Response.prototype.json = async function (this: { url: string }) {
      const body = await json.call(this);
      if (/\/rooms\/04\/staged$/.test(this.url)) {
        void (async () => {
          // Behind every step the page takes on the answer, ahead of its next
          // task, the draw.
          for (let i = 0; i < 100; i++) await null;
          w.document.querySelector("[data-dock] [data-send]")?.click();
          w.pressed = true;
        })();
      }
      return body;
    };
  });
  return () => page.evaluate(() => (globalThis as unknown as { pressed: boolean }).pressed);
}

/** Another device of his stages option C on Card 4.1 of room 04: the last edit, stored. */
async function stageCElsewhere(
  page: Page,
  site: string,
  box: Parameters<typeof openRoom>[2],
): Promise<void> {
  const other = await page.context().newPage();
  await other.goto(`${site}${roomPath("04")}`);
  await option(other, "C").click();
  // Its page draws the edit before the daemon has it: closed only then.
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "option", option: "C" });
  await other.close();
}

const CHANGED_ELSEWHERE =
  "Your staged items changed on another device: check them, then Send again.";

// Ticket 59: Send named the revision of the last draw, so it was refused as if
// another device had changed the staged items.
test("pressing Send the moment his edit is stored, before the page draws again, sends that edit", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  const pressed = await pressOnceAnswered(page);
  await option(page, "A").click();
  await expect.poll(pressed).toBe(true);
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveCount(0);
  expect(sendLog(box, "04")[0]?.actions).toEqual([
    { kind: "answer", card: "4.1", answer: { kind: "option", option: "A" } },
  ]);
});

// Ticket 59: what the page still shows then is the refused edit, which no Send
// can carry; sending the set without it would send what he does not see.
test("pressing Send the moment his edit is refused, before the page draws again, sends nothing", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  const stored = page.waitForResponse(/\/rooms\/04\/staged$/);
  await option(page, "A").click();
  await stored;
  await dot(page, "4.2").click();
  await ownWords(page).fill("use sk-live-4f9a8b7c6d5e");
  const pressed = await pressOnceAnswered(page);
  await ownWords(page).press("Enter");
  await expect.poll(pressed).toBe(true);
  await expect(card(page).locator("[data-card-refusal]")).toContainText("looks like a credential");
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  expect(sendLog(box, "04")).toEqual([]);
  // Pressed again on what the page now shows, it goes.
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  expect(sendLog(box, "04")[0]?.actions).toEqual([
    { kind: "answer", card: "4.1", answer: { kind: "option", option: "A" } },
  ]);
});

// Ticket 59 (ADR 0003: the last edit wins, and he Sends what he sees).
test("a Send on items another device changed since this page's own edit is refused with its words, and sends nothing", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  // This page reads nothing more: it keeps showing its own edit.
  const release = await holdRoomReads(page, "04");
  const stored = page.waitForResponse(/\/rooms\/04\/staged$/);
  await option(page, "A").click();
  await stored;
  await stageCElsewhere(page, site, box);
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  await sendButton(page).click();
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveText(CHANGED_ELSEWHERE);
  expect(sendLog(box, "04")).toEqual([]);
  // Read again, the page shows the other device's edit, still staged.
  await release();
  await expect(chips(page)).toHaveText(["4.1 · C"]);
});

// Ticket 59: the daemon answers an edit with the set stored by then, which is
// another device's when that one wrote right after it.
for (const [when, press] of [
  ["while his edit is being stored", "during"],
  ["the moment his edit is stored", "after"],
] as const) {
  test(`pressing Send ${when} is refused when another device changed the items right after it, and sends nothing`, async ({
    page,
    site,
    box,
  }) => {
    await openRoom(page, site, box, "04");
    await expect(card(page)).toHaveAttribute("data-card", "4.1");
    const pressed = press === "after" ? await pressOnceAnswered(page) : async () => true;
    // The page's edit is stored, and its answer waits until the other device's
    // is too: it then says what the daemon holds, as the daemon does.
    let answer = (): void => undefined;
    const elsewhere = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(/\/rooms\/04\/staged$/, async (route) => {
      if (route.request().method() !== "POST") return route.continue();
      const response = await route.fetch();
      await elsewhere;
      const { revision, items } = storedStaged(box, "04") ?? {};
      await route.fulfill({ response, json: { staged: { revision, items }, changed: [] } });
    });
    await option(page, "A").click();
    await expect.poll(() => storedStaged(box, "04")?.revision).toBe(1);
    // The page hears of the other device's edit, and still shows his own.
    const heard = page.waitForResponse(
      async (r) => /\/rooms\/04$/.test(r.url()) && (await r.text()).includes('"revision":2'),
    );
    await stageCElsewhere(page, site, box);
    await heard;
    await expect(chips(page)).toHaveText(["4.1 · A"]);
    if (press === "during") {
      await sendButton(page).click();
      await expect(sendButton(page)).toHaveText("Sending #1…");
    }
    answer();
    await expect.poll(pressed).toBe(true);
    await expect(dock(page).locator("[data-dock-refusal]")).toHaveText(CHANGED_ELSEWHERE);
    await expect(chips(page)).toHaveText(["4.1 · C"]);
    expect(sendLog(box, "04")).toEqual([]);
  });
}

// Review r1 "send-must-answer": words still in the own-words box when Send is pressed go in that Send.
test("pressing Send with his words still in the box stages them and sends them in the same Send", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await dot(page, "4.2").click();
  await ownWords(page).fill("Beside the repo");
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  expect(sendLog(box, "04")[0]?.actions).toEqual([
    { kind: "answer", card: "4.1", answer: { kind: "option", option: "A" } },
    { kind: "answer", card: "4.2", answer: { kind: "text", text: "Beside the repo" } },
  ]);
  await expect(chips(page)).toHaveCount(0);
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveCount(0);
});

// ADR 0007 "the credential block, as an inline error": a Send refused for a credential says it on the Card that holds it.
test("a Send refused for a credential says so on the Card whose text holds it", async ({
  page,
  site,
  box,
  world,
}) => {
  // A set stored before the matcher saw it (staging refuses one), written as
  // the daemon writes it: his own words on 4.1, and a credential on 4.2.
  const snapshot = (c: (typeof cards)[number] | undefined) => ({
    round: c?.round,
    title: c?.title,
    body: c?.body ?? "",
    options: c?.options ?? [],
    recommendation: c?.recommendation ?? null,
    status: "open",
    resolution: null,
  });
  const cards = room04Cards(world.scratch);
  const words = (text: string, c: (typeof cards)[number] | undefined) => ({
    answer: { choice: { kind: "text", text }, snapshot: snapshot(c) },
    defer: null,
    explore: null,
    reopen: null,
    replies: [],
  });
  writeStaged(box, "04", {
    revision: 1,
    items: {
      cards: {
        "4.1": words("Thirty days, no more", cards[0]),
        "4.2": words("use sk-live-4f9a8b7c6d5e", cards[1]),
      },
      proto: [],
      wrap: null,
    },
  });
  await openRoom(page, site, box, "04");
  await expect(chips(page)).toHaveCount(2);
  await dot(page, "4.3").click();
  await sendButton(page).click();
  // While another Card shows, the dock says it; nothing is logged.
  await expect(dock(page).locator("[data-dock-refusal]")).toContainText("looks like a credential");
  expect(sendLog(box, "04")).toEqual([]);
  // It is said on 4.2, whose words hold the credential, and not on 4.1.
  await dot(page, "4.1").click();
  await expect(card(page).locator("[data-card-refusal]")).toHaveCount(0);
  await dot(page, "4.2").click();
  await expect(card(page).locator("[data-card-refusal]")).toContainText("looks like a credential");
  await expect(dock(page).locator("[data-dock-refusal]")).toHaveCount(0);
});

// from test/seam2/20-room.spec.ts "the Send button's states read as labels, not a faded button"
test("Sending #N… shows while the Send is on its way", async ({ page, site, box }) => {
  await openRoom(page, site, box, "04");
  await option(page, "A").click();
  await expect(sendButton(page)).toBeEnabled();
  box.goSilent();
  await sendButton(page).click();
  await expect(sendButton(page)).toHaveAttribute("data-send", "sending");
  await expect(sendButton(page)).toHaveText("Sending #1…");
  await expect(sendButton(page)).toBeDisabled();
  // Nothing stages while it is on its way.
  await expect(option(page, "B")).toBeDisabled();
});

// from test/seam2/24-room-context.spec.ts (the changed items) and ADR 0007 "Card changed since you staged this"
test("an item staged on a Card that changed offers Keep or Drop, and Send resolves them first", async ({
  page,
  site,
  box,
  world,
}) => {
  await openRoom(page, site, box, "04");
  await card(page).locator('[data-card-accept="recommendation"]').click();
  await dot(page, "4.2").click();
  await option(page, "B").click();
  await expect(chips(page)).toHaveText(["4.1 · B", "4.2 · B"]);

  // The room changes 4.1's recommendation and takes option B off 4.2.
  const c42 = room04Cards(world.scratch)[1];
  patchRoom(box, "04", {
    cards: [
      {
        id: "4.1",
        recommendation: {
          option: "C",
          text: "Compact every week",
          why: "The journal stays small.",
        },
      },
      { id: "4.2", options: [c42?.options[0]], recommendation: c42?.recommendation },
    ],
  });
  await expect(dock(page).locator("[data-staged-chip][data-changed]")).toHaveCount(2);
  await expect(sendButton(page)).toHaveAttribute("data-send", "resolve");
  await expect(sendButton(page)).toHaveText("Resolve 2 changed items ›");

  // Resolve goes to the first: 4.1's accept, with what changed and the Card as it was.
  await dot(page, "4.3").click();
  await sendButton(page).click();
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  const changed41 = card(page).locator('[data-changed-item="4.1:answer"]');
  await expect(changed41).toBeFocused();
  await expect(changed41).toContainText("Card changed since you staged this");
  await expect(changed41.locator("[data-changed-label]")).toHaveText("4.1 · B");
  await expect(changed41.locator("[data-changed-fields]")).toHaveAttribute(
    "data-changed-fields",
    "recommendation",
  );
  await expect(changed41.locator('[data-changed-was="recommendation"]')).toContainText(
    "Thirty days",
  );
  // Keep restages it against the Card now: it now takes C.
  await changed41.locator("[data-changed-keep]").click();
  await expect(changed41).toHaveCount(0);
  await expect(chips(page)).toHaveText(["4.1 · C", "4.2 · B"]);
  await expect(sendButton(page)).toHaveText("Resolve 1 changed item ›");

  // 4.2 no longer offers B: Drop only.
  await sendButton(page).click();
  await expect(card(page)).toHaveAttribute("data-card", "4.2");
  const changed42 = card(page).locator('[data-changed-item="4.2:answer"]');
  await expect(changed42).toContainText("It no longer fits the Card");
  await expect(changed42.locator("[data-changed-keep]")).toHaveCount(0);
  await changed42.locator("[data-changed-drop]").click();
  await expect(changed42).toHaveCount(0);
  await expect(chips(page)).toHaveText(["4.1 · C"]);
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await expect(sendButton(page)).toBeEnabled();
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.snapshot?.recommendation)
    .toEqual({ option: "C", text: "Compact every week", why: "The journal stays small." });
});

// from test/seam2/37-images.spec.ts (an image on a Card) and ADR 0012
test("an image on a Card opens full size on a click and closes by keyboard", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  const open = card(page).locator("[data-md-image-open]");
  await expect(open).toHaveAttribute("aria-label", "Open image: The layout");
  await open.click();
  const viewer = page.locator("dialog[data-image-viewer]");
  await expect(viewer).toBeVisible();
  await expect(viewer.locator("[data-image-viewer-caption]")).toHaveText("The layout");
  // The room's keys stay with the viewer: K does not move the Card behind it.
  await page.keyboard.press("k");
  await page.keyboard.press("Escape");
  await expect(viewer).toHaveCount(0);
  await expect(open).toBeFocused();
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
});

// from test/seam2/20-room.spec.ts "a resolved room, and every room of a Finished effort while its Record says waiting, show no staging controls and the read-only note" and review r1 "a resolved room opens on its Resolution card"
test("a resolved room opens on its Resolution card, read-only: no staging controls, no Send, the note says why", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "06");
  await expect(card(page)).toHaveAttribute("data-card", "R");
  await expect(card(page).locator('[data-card-answer="send"]')).toContainText(
    "accepted the resolution",
  );
  await expect(dock(page).locator('[data-dock-read-only="resolved"]')).toContainText(
    "This room resolved. Its Cards are read-only.",
  );
  await expect(dock(page).locator("[data-read-only]")).toHaveAttribute(
    "data-read-only",
    "resolved",
  );
  await expect(sendButton(page)).toHaveCount(0);
  await expect(wrapUp(page)).toHaveCount(0);
  for (const id of ["R", "6.1"]) {
    await dot(page, id).click();
    await expect(card(page).locator("button[data-card-option]")).toHaveCount(0);
    await expect(card(page).locator("[data-card-own]")).toHaveCount(0);
    await expect(card(page).locator("[data-card-reopen]")).toHaveCount(0);
    await expect(card(page).locator("[data-card-accept]")).toHaveCount(0);
  }
});

// New in agent-flow (VW-4; ADR 0034): an Offline environment's room.
test("while the Environment is offline the room shows its last state with offline since, and nothing stages or sends", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  // The daemon stores the staged file before it answers, so the file alone
  // does not say the page has the answer: stopped in between, the write fails
  // on the page and nothing stays staged (seen under load, ticket 102). It
  // waits for the answer's body, not its headers (`waitForResponse`): the
  // page reads the body before the write counts.
  const written = page.waitForEvent(
    "requestfinished",
    (request) => request.method() === "POST" && request.url().endsWith("/rooms/04/staged"),
  );
  await option(page, "A").click();
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "option", option: "A" });
  expect((await (await written).response())?.status()).toBe(200);
  await expect(sendButton(page)).toBeEnabled();
  await box.stop();
  await expect(page.locator("[data-room-offline] [data-offline]")).toContainText("offline since");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await expect(sendButton(page)).toBeDisabled();
  await expect(wrapUp(page)).toBeDisabled();
  await expect(dock(page).locator("[data-staged-remove]")).toBeDisabled();
  await expect(card(page).locator("[data-card-defer]")).toBeDisabled();
  await expect(card(page).locator("[data-card-unstage]")).toBeDisabled();
  // An answer is prepared on this device instead (the next test), never staged.
  await expect(option(page, "B")).toBeEnabled();

  // A load while offline shows the last state this device saw.
  await page.reload();
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await expect(page.locator("[data-room-offline]")).toBeVisible();
  await expect(sendButton(page)).toBeDisabled();
});

/** The room's offline line is gone: the Environment answers again. */
async function backOnline(page: Page): Promise<void> {
  await expect(page.locator("[data-room-offline]")).toHaveCount(0, { timeout: 45_000 });
}

/** The `room-answer` rows this browser keeps, by key (`<room>/<card>`). */
async function preparedRows(page: Page): Promise<Record<string, unknown>> {
  const rows = await readStore(page, "prepared");
  return Object.fromEntries(
    rows.filter((r) => r.route === "room-answer").map((r) => [String(r.ask), r.body]),
  );
}

// New in agent-flow (ADR 0034 "Answers prepared for an Offline environment … nothing leaves by itself"; BST-4; story 71).
test("offline, a Card's answer is prepared on this device: it survives a reload, nothing reaches the daemon by itself, and Stage it stages it", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await box.stop();
  await expect(page.locator("[data-room-offline]")).toBeVisible();

  // An option, then his own words on 4.2: each prepared, nothing staged.
  await option(page, "C").click();
  const prepared41 = card(page).locator('[data-card-prepared="offline"]');
  await expect(prepared41).toContainText("Option C: Compact every week");
  await expect(option(page, "C")).toHaveAttribute("data-chosen", "");
  await dot(page, "4.2").click();
  await ownWords(page).fill("Beside the repo");
  await ownWords(page).press("Enter");
  await expect(card(page).locator('[data-card-prepared="offline"]')).toContainText(
    "Beside the repo",
  );
  await expect(chips(page)).toHaveCount(0);

  // It survives a reload while offline.
  await page.reload();
  await expect(page.locator("[data-room-offline]")).toBeVisible();
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await expect(prepared41).toContainText("Option C: Compact every week");
  expect(Object.keys(await preparedRows(page)).sort()).toEqual(["04/4.1", "04/4.2"]);

  // Back online: the Card shows it ready, and nothing reaches the daemon by itself.
  const mark = box.passed().length;
  await box.restart();
  await page.reload();
  await backOnline(page);
  const ready = card(page).locator('[data-card-prepared="ready"]');
  await expect(ready).toContainText("Option C: Compact every week");
  await page.waitForTimeout(1_500);
  const writes = box
    .passed()
    .slice(mark)
    .filter((p) => p.method === "POST" && /\/rooms\/04\/(staged|send)$/.test(p.url));
  expect(writes).toEqual([]);
  expect(storedStaged(box, "04")).toBeNull();
  await expect(chips(page)).toHaveCount(0);

  // Stage it: staged, then the prepared copy goes.
  await ready.locator("[data-card-prepared-stage]").click();
  await expect(chips(page)).toHaveText(["4.1 · C"]);
  await expect(card(page).locator("[data-card-prepared]")).toHaveCount(0);
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.choice)
    .toEqual({ kind: "option", option: "C" });
  await expect.poll(async () => Object.keys(await preparedRows(page))).toEqual(["04/4.2"]);
  // His prepared words on 4.2 wait, and Discard forgets them.
  await dot(page, "4.2").click();
  await card(page).locator("[data-card-prepared-discard]").click();
  await expect(card(page).locator("[data-card-prepared]")).toHaveCount(0);
  await expect.poll(async () => Object.keys(await preparedRows(page))).toEqual([]);
  await expect(chips(page)).toHaveText(["4.1 · C"]);
});

// Review r2 (BST-4; ADR 0034 "nothing is lost"): while a retry reads `connecting`, nothing is prepared and his words stay.
test("while the Environment reconnects nothing is prepared or staged, and his words stay in the box", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await box.stop();
  await expect(page$(page)).toHaveAttribute("data-connection", "offline");
  await ownWords(page).focus();
  await page.keyboard.type("Keep a year");
  // The box answers its port again but never replies: the next retry stays `connecting`.
  box.goSilent();
  await box.restart();
  await expect(page$(page)).toHaveAttribute("data-connection", "connecting", { timeout: 60_000 });
  await expect(option(page, "A")).toBeDisabled();
  await expect(ownWords(page)).toHaveValue("Keep a year");
  expect(await preparedRows(page)).toEqual({});
  // Back for real: nothing was prepared or staged on its way.
  box.serve.silent = false;
  await page.reload();
  await backOnline(page);
  expect(storedStaged(box, "04")).toBeNull();
  expect(await preparedRows(page)).toEqual({});
});

// New in agent-flow (ADR 0034; ADR 0007 "Card changed since you staged this", for a prepared answer).
test("a Card that changed while its answer was prepared offline offers Keep or Drop", async ({
  page,
  site,
  box,
  world,
}) => {
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await box.stop();
  await expect(page.locator("[data-room-offline]")).toBeVisible();
  await option(page, "B").click();
  await dot(page, "4.2").click();
  await option(page, "B").click();
  await expect.poll(async () => Object.keys(await preparedRows(page)).length).toBe(2);

  // The room changes both Cards while the Environment is away.
  const c42 = room04Cards(world.scratch)[1];
  patchRoom(box, "04", {
    cards: [
      {
        id: "4.1",
        recommendation: {
          option: "C",
          text: "Compact every week",
          why: "The journal stays small.",
        },
      },
      { id: "4.2", options: [c42?.options[0]], recommendation: c42?.recommendation },
    ],
  });
  await box.restart();
  await page.reload();
  await backOnline(page);

  // 4.1: the recommendation changed; B still fits, so Keep stages it against the Card now.
  await dot(page, "4.1").click();
  const changed41 = card(page).locator('[data-card-prepared="changed"]');
  await expect(changed41).toContainText("Card changed since you prepared this");
  await expect(changed41.locator("[data-changed-fields]")).toHaveAttribute(
    "data-changed-fields",
    "recommendation",
  );
  await expect(changed41.locator('[data-changed-was="recommendation"]')).toHaveText("Thirty days");
  await changed41.locator("[data-changed-keep]").click();
  await expect(chips(page)).toHaveText(["4.1 · B"]);
  await expect(changed41).toHaveCount(0);
  await expect
    .poll(() => storedStaged(box, "04")?.items?.cards?.["4.1"]?.answer?.snapshot?.recommendation)
    .toEqual({ option: "C", text: "Compact every week", why: "The journal stays small." });

  // 4.2 no longer offers B: Drop only, and nothing is staged for it.
  await dot(page, "4.2").click();
  const changed42 = card(page).locator('[data-card-prepared="changed"]');
  await expect(changed42).toContainText("It no longer fits the Card");
  await expect(changed42.locator("[data-changed-keep]")).toHaveCount(0);
  await changed42.locator("[data-changed-drop]").click();
  await expect(changed42).toHaveCount(0);
  await expect(chips(page)).toHaveText(["4.1 · B"]);
  await expect.poll(async () => Object.keys(await preparedRows(page))).toEqual([]);
});

// from test/seam2/20-room.spec.ts "at 390 px the room shows one Card with its status in the header, dots only, staged items and Send, all at least 44 px"
test("at 390 px the room shows one Card, the dots only, the staged items and Send, every control at least 44 px", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveCount(1);
  await expect(page.locator("[data-room-prev]")).toHaveCount(0);
  await option(page, "A").click();
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  const controls = page.locator(
    '[data-view="room"] button:visible, [data-view="room"] [data-card-own]:visible',
  );
  const count = await controls.count();
  expect(count).toBeGreaterThan(5);
  for (let i = 0; i < count; i++) {
    const control = controls.nth(i);
    const box = await control.boundingBox();
    if (box === null) continue;
    // A link inside running prose is exempt; every control is 44 px each way.
    if ((await control.getAttribute("data-md-image-open")) !== null) continue;
    expect(
      Math.round(box.height),
      await control.evaluate((el) => el.outerHTML.slice(0, 120)),
    ).toBeGreaterThanOrEqual(44);
    expect(
      Math.round(box.width),
      await control.evaluate((el) => el.outerHTML.slice(0, 120)),
    ).toBeGreaterThanOrEqual(44);
  }
  // The dots are the only navigation; the dock stays on screen.
  await dot(page, "4.2").click();
  await expect(card(page)).toHaveAttribute("data-card", "4.2");
  await expect(sendButton(page)).toBeInViewport();
});

// ---------------------------------------------------------------------------
// A Sent Card (ADR 0046; user stories 68 to 84)

/** A time as the Card's foot prints it: `14:02` today, `11 Dec 14:02` before. */
const CLOCK = "(\\d\\d [A-Z][a-z]{2} )?\\d\\d:\\d\\d";

// New in agent-flow (ADR 0046; user stories 68 to 76, 79 and 83).
test("a Sent Card stays in place: blue while the room has it, both marks on a sent recommended option, teal once taken in", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  const c = card(page);
  const b = option(page, "B");
  await c.locator('[data-card-accept="recommendation"]').click();
  await expect(b).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(b)).toBe(true);
  await sendButton(page).click();

  // Sent: his option working blue with the send icon and its words, the
  // recommendation's mark kept; the others dimmed; the blue sent chip; locked.
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "sent");
  await expect(c.locator("[data-card-status]")).toHaveText("sent");
  await expect
    .poll(() => isColour(c.locator("[data-card-status]"), "color", "--working-text"))
    .toBe(true);
  await expect(b).toHaveAttribute("data-option-mark", "sent");
  await expect(b.locator('[data-option-mark-tag="sent"]')).toHaveText("your answer · sent");
  await expect(b.locator('[data-option-mark-tag="sent"] [data-icon="send"]')).toHaveCount(1);
  await expect(b.locator("[data-option-recommended]")).toHaveText("recommended");
  await expect(b).not.toHaveAttribute("data-chosen");
  await expect.poll(() => isPendingLime(b)).toBe(false);
  await expect.poll(() => isColour(b, "border-top-color", "--working-fill")).toBe(true);
  // It turned from lime to blue in 180 ms.
  await expect(b).toHaveAttribute("data-entering", "");
  await expect(b).toHaveCSS("animation-name", "card-option-sent");
  await expect(b).toHaveCSS("animation-duration", "0.18s");
  for (const letter of ["A", "C"]) {
    await expect(option(page, letter)).toHaveAttribute("data-dim", "");
  }
  await expect(c.locator("button[data-card-option]")).toHaveCount(0);
  await expect(c.locator("[data-card-accept]")).toHaveCount(0);
  await expect(c.locator("[data-card-own]")).toHaveCount(0);
  await expect(c.locator("[data-card-reopen]")).toHaveCount(0);
  // Where the Send stands, once T3 has it: with the room since then.
  await expect.poll(() => sendLog(box, "04").some((l) => l.type === "delivered")).toBe(true);
  await expect(c.locator('[data-card-foot="sent"]')).toHaveText(
    new RegExp(`^Send #1 · with the room since ${CLOCK}$`),
  );
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  // The Send's dots: blue, underlined together until the room handles it.
  await expect(dot(page, "4.1")).toHaveAttribute("data-dot-state", "sent");
  const underlined = page.locator('[data-room-dots] [data-dot-send="1"]');
  await expect(underlined).toHaveCount(1);
  await expect(underlined).toHaveCSS("background-image", /linear-gradient/);
  // The room's header keeps its status chip, saying where the Send stands, in blue.
  const status = page.locator("[data-room-header] [data-room-status]");
  await expect(status).toHaveAttribute("data-room-status", "waiting");
  await expect(status).toHaveAttribute("data-room-send", "with-the-room");
  await expect(status).toHaveText("Send #1 · with the room");
  await expect.poll(() => isColour(status, "color", "--working-text")).toBe(true);

  // Taken in: teal, "✓ your answer", the foot with Reopen; lime nowhere.
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      {
        id: "4.1",
        status: "answered",
        answer: { choice: { kind: "accept" }, via: { kind: "send", n: 1 } },
      },
    ],
  });
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "answered");
  await expect(c.locator('[data-card-status] [data-icon="check"]')).toHaveCount(1);
  await expect(b).toHaveAttribute("data-option-mark", "taken-in");
  await expect(b.locator('[data-option-mark-tag="taken-in"]')).toHaveText("your answer");
  await expect.poll(() => isColour(b, "border-top-color", "--done-fill")).toBe(true);
  await expect.poll(() => isPendingLime(b)).toBe(false);
  await expect(b.locator("[data-option-recommended]")).toHaveText("recommended");
  await expect(c.locator('[data-card-foot="taken-in"] [data-card-foot-line]')).toHaveText(
    new RegExp(`^Answered in Send #1 · taken in ${CLOCK}$`),
  );
  await expect(c.locator('[data-card-foot="taken-in"] [data-card-reopen]')).toBeVisible();
  await expect(dot(page, "4.1")).toHaveAttribute("data-dot-state", "answered");
  await expect(page.locator("[data-dot-send]")).toHaveCount(0);
  await expect(sendButton(page)).toHaveText("Send #2");
  // Handled, the room waits on him again: the header's amber waiting.
  await expect(status).not.toHaveAttribute("data-room-send");
  await expect(status).toHaveText("waiting");
  await expect.poll(() => isColour(status, "color", "--needs-text")).toBe(true);
});

// New in agent-flow (ADR 0046; user stories 77 and 80).
test("a Card the room asked back on is amber open again with its trace and Thread (1 new); a followed-up Card says continued in", async ({
  page,
  site,
  box,
}) => {
  const at = Date.now() - 2 * 60_000;
  const address = { harness: "claude-t3", threadId: roomThread("04") };
  logSends(box, "04", [
    {
      type: "send",
      v: 2,
      n: 1,
      at,
      address,
      actions: [
        { kind: "answer", card: "4.1", answer: { kind: "option", option: "C" } },
        { kind: "answer", card: "4.2", answer: { kind: "option", option: "A" } },
      ],
    },
    { type: "delivered", v: 2, n: 1, at: at + 1000 },
  ]);
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      { id: "4.1", thread: [{ who: "agent", text: "Compact how often?" }] },
      {
        id: "4.2",
        status: "answered",
        answer: { choice: { kind: "option", option: "A" }, via: { kind: "send", n: 1 } },
      },
      { id: "4.4", round: 2, title: "Which folder name?", dependsOn: ["4.2"] },
    ],
  });
  await openRoom(page, site, box, "04");
  const c = card(page);
  await expect(c).toHaveAttribute("data-card", "4.1");
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "open");
  const mine = option(page, "C");
  await expect(mine).toHaveAttribute("data-option-mark", "asked-back");
  await expect(mine.locator('[data-option-mark-tag="asked-back"]')).toHaveText(
    "you sent this in #1",
  );
  await expect.poll(() => isPendingLime(mine)).toBe(false);
  for (const letter of ["A", "B", "C"]) {
    await expect(option(page, letter)).not.toHaveAttribute("data-dim");
  }
  await expect(c.locator('[data-card-foot="asked-back"]')).toHaveText(
    "Send #1 handled · the room asked back in the thread",
  );
  const toggle = page.locator("[data-thread-toggle]");
  await expect(toggle).toHaveText("Thread (1 new)");
  await expect(toggle).toHaveAttribute("data-thread-new", "1");
  await expect.poll(() => isColour(toggle, "border-top-color", "--needs-fill")).toBe(true);
  // It takes a new answer.
  await expect(c.locator("button[data-card-option]")).toHaveCount(3);

  // The Card the room followed up stays answered and says where it continues.
  await dot(page, "4.2").click();
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "answered");
  await expect(option(page, "A")).toHaveAttribute("data-option-mark", "taken-in");
  const continued = c.locator('[data-card-foot="continued-in"] [data-card-foot-line]');
  await expect(continued).toContainText("continued in");
  await expect(continued.locator('[data-card-continued="4.4"]')).toHaveText("4.4");
  await expect(page.locator("[data-thread-toggle]")).not.toHaveAttribute("data-thread-new");
  await c.locator('[data-card-continued="4.4"]').click();
  await expect(card(page)).toHaveAttribute("data-card", "4.4");
});

// New in agent-flow (ADR 0046 "Taken in"; ticket 34, finding C3).
test("a thread reply sent on an answered Card leaves it answered, with its taken-in marks and Reopen", async ({
  page,
  site,
  box,
}) => {
  const at = Date.now() - 2 * 60_000;
  const address = { harness: "claude-t3", threadId: roomThread("04") };
  logSends(box, "04", [
    {
      type: "send",
      v: 2,
      n: 1,
      at,
      address,
      actions: [{ kind: "answer", card: "4.1", answer: { kind: "option", option: "C" } }],
    },
    { type: "delivered", v: 2, n: 1, at: at + 1000 },
    // His thread reply on the Card the room already took in, not handled yet.
    {
      type: "send",
      v: 2,
      n: 2,
      at: at + 60_000,
      address,
      actions: [{ kind: "thread", card: "4.1", text: "Weekly is fine." }],
    },
  ]);
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      {
        id: "4.1",
        status: "answered",
        answer: { choice: { kind: "option", option: "C" }, via: { kind: "send", n: 1 } },
      },
    ],
  });
  await openRoom(page, site, box, "04");
  const c = card(page);
  await dot(page, "4.1").click();
  await expect(c).toHaveAttribute("data-card", "4.1");
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "answered");
  const mine = option(page, "C");
  await expect(mine).toHaveAttribute("data-option-mark", "taken-in");
  await expect(mine.locator('[data-option-mark-tag="taken-in"]')).toHaveText("your answer");
  await expect(c.locator('[data-card-foot="taken-in"] [data-card-foot-line]')).toHaveText(
    new RegExp(`^Answered in Send #1 · taken in ${CLOCK}$`),
  );
  await expect(c.locator('[data-card-foot="taken-in"] [data-card-reopen]')).toBeVisible();
  await expect(dot(page, "4.1")).toHaveAttribute("data-dot-state", "answered");
  // An answer that came by a Send is said by its option and the foot alone.
  await expect(c.locator("[data-card-answer]")).toHaveCount(0);
});

// New in agent-flow (ADR 0028, 0046; ticket 34, finding C4).
test("an answer given in the conversation or by Wrap up keeps saying so once the Card is continued or taken in", async ({
  page,
  site,
  box,
}) => {
  const at = Date.now() - 2 * 60_000;
  const address = { harness: "claude-t3", threadId: roomThread("04") };
  logSends(box, "04", [
    { type: "send", v: 2, n: 1, at, address, actions: [{ kind: "wrap-up", cards: ["4.1"] }] },
    { type: "delivered", v: 2, n: 1, at: at + 1000 },
  ]);
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      {
        id: "4.1",
        status: "answered",
        answer: { choice: { kind: "accept" }, via: { kind: "wrap-up", n: 1 } },
      },
      {
        id: "4.2",
        status: "answered",
        answer: { choice: { kind: "option", option: "A" }, via: { kind: "conversation" } },
      },
      { id: "4.4", round: 2, title: "Which folder name?", dependsOn: ["4.2"] },
    ],
  });
  await openRoom(page, site, box, "04");
  const c = card(page);
  // Wrap up answered 4.1 on the recommended option: taken in, and still by Wrap up.
  await dot(page, "4.1").click();
  await expect(c).toHaveAttribute("data-card", "4.1");
  await expect(option(page, "B")).toHaveAttribute("data-option-mark", "taken-in");
  await expect(c.locator('[data-card-foot="taken-in"]')).toBeVisible();
  await expect(c.locator('[data-card-answer="wrap-up"]')).toContainText(
    "Answered by Wrap up in Send #1",
  );
  // 4.2 was answered in the conversation and followed up: still via conversation.
  await dot(page, "4.2").click();
  await expect(c).toHaveAttribute("data-card", "4.2");
  await expect(option(page, "A")).toHaveAttribute("data-option-mark", "taken-in");
  await expect(c.locator('[data-card-foot="continued-in"]')).toBeVisible();
  await expect(c.locator('[data-card-answer="conversation"]')).toContainText("option A");
  await expect(c.locator("[data-via-conversation]")).toHaveText("via conversation");
});

// New in agent-flow (ADR 0046; user story 74; DESIGN "Motion").
test("with reduced motion a queued Send's option turns blue at once", async ({
  page,
  site,
  box,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await openRoom(page, site, box, "05");
  await option(page, "A").click();
  await expect.poll(() => isPendingLime(option(page, "A"))).toBe(true);
  await sendButton(page).click();
  await expect(sendButton(page)).toHaveText("Offline · Send #1 queued");
  const a = option(page, "A");
  await expect(a).toHaveAttribute("data-option-mark", "sent");
  await expect(a).toHaveCSS("animation-name", "none");
  await expect.poll(() => isColour(a, "border-top-color", "--working-fill")).toBe(true);
  await expect(card(page).locator('[data-card-foot="sent"]')).toHaveText("Send #1 · queued");
  await expect(card(page).locator('[data-card-foot="sent"] [data-icon="clock"]')).toHaveCount(1);
  const status = page.locator("[data-room-header] [data-room-status]");
  await expect(status).toHaveAttribute("data-room-send", "queued");
  await expect(status).toHaveText("Send #1 queued");
  await expect(status.locator('[data-icon="clock"]')).toHaveCount(1);
});

// New in agent-flow (ADR 0046; user story 79).
test("the room's header says working on Send #N while the room works on a Send of his", async ({
  page,
  site,
  box,
}) => {
  const at = Date.now() - 30_000;
  // Logged while the room works on something else: queued, not yet the room's.
  logSends(box, "07", [
    {
      type: "send",
      v: 2,
      n: 1,
      at,
      address: { harness: "claude-t3", threadId: roomThread("07") },
      actions: [{ kind: "defer", card: "7.1" }],
    },
  ]);
  await openRoom(page, site, box, "07");
  const status = page.locator("[data-room-header] [data-room-status]");
  await expect(status).toHaveAttribute("data-room-status", "working");
  await expect(status).toHaveAttribute("data-room-send", "queued");
  await expect(status).toHaveText("Send #1 queued");
  // Delivered, the room works on it.
  logSends(box, "07", [{ type: "delivered", v: 2, n: 1, at: at + 1000 }]);
  await expect(status).toHaveAttribute("data-room-send", "working");
  await expect(status).toHaveText("working on Send #1");
  await expect.poll(() => isColour(status, "color", "--working-text")).toBe(true);
});

// New in agent-flow (ADR 0046; user story 84).
test("at 390 px a Sent Card shows whole, its foot and marks, every control at least 44 px", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "10");
  const c = card(page);
  await expect(c.locator("[data-card-status]")).toHaveAttribute("data-card-status", "sent");
  await expect(option(page, "A")).toHaveAttribute("data-option-mark", "sent");
  await expect(option(page, "A").locator("[data-option-recommended]")).toHaveText("recommended");
  await expect(option(page, "B")).toHaveAttribute("data-dim", "");
  const foot = c.locator('[data-card-foot="sent"]');
  await foot.scrollIntoViewIfNeeded();
  await expect(foot).toBeVisible();
  await expect(foot).toHaveText(new RegExp(`^Send #1 · with the room since ${CLOCK}$`));
  const width = await c.evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(width).toBe(0);
  const controls = page.locator('[data-view="room"] button:visible');
  const count = await controls.count();
  for (let i = 0; i < count; i++) {
    const target = await controls.nth(i).boundingBox();
    if (target === null) continue;
    const html = await controls.nth(i).evaluate((el) => el.outerHTML.slice(0, 120));
    expect(Math.round(target.height), html).toBeGreaterThanOrEqual(44);
    expect(Math.round(target.width), html).toBeGreaterThanOrEqual(44);
  }
});

// New in agent-flow (ADR 0046; user story 74): the 180 ms change follows his
// answer however it was staged: Wrap up's recommendation, or his own words.
test("on Send his answer turns from lime to blue in 180 ms whether Wrap up or his own words staged it", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 2);
  // Wrap up takes 9.1's recommendation, A: lime until the Send, then blue.
  await openRoom(page, site, box, "09");
  await wrapUp(page).click();
  await expect(chips(page)).toHaveText(["Wrap up · takes rec on 9.1, 9.2"]);
  const a = option(page, "A");
  await expect(card(page)).toHaveAttribute("data-card", "9.1");
  await expect(a).toHaveAttribute("data-chosen", "");
  await expect.poll(() => isPendingLime(a)).toBe(true);
  await sendButton(page).click();
  await expect(a).toHaveAttribute("data-option-mark", "sent");
  await expect(a).toHaveAttribute("data-entering", "");
  await expect(a).toHaveCSS("animation-name", "card-option-sent");
  await expect(a).toHaveCSS("animation-duration", "0.18s");
  await expect.poll(() => isColour(a, "border-top-color", "--working-fill")).toBe(true);

  // His own words on 4.1: the lime box, then his sent words in blue.
  await page.goto(`${site}${roomPath("04")}`);
  await ownWords(page).fill("Ninety days");
  await ownWords(page).press("Enter");
  await expect(card(page).locator("[data-card-own]")).toHaveAttribute("data-chosen", "");
  await expect(chips(page)).toHaveCount(1);
  await sendButton(page).click();
  const mine = card(page).locator('[data-card-mine="sent"]');
  await expect(mine).toContainText("your answer · sent");
  await expect(mine).toContainText("Ninety days");
  await expect(mine).toHaveAttribute("data-entering", "");
  await expect(mine).toHaveCSS("animation-name", "card-option-sent");
  await expect(mine).toHaveCSS("animation-duration", "0.18s");
  await expect.poll(() => isColour(mine, "border-top-color", "--working-fill")).toBe(true);
  for (const letter of ["A", "B", "C"]) {
    await expect(option(page, letter)).toHaveAttribute("data-dim", "");
  }
  // The recommended option dims with the others, its edge too.
  await expect.poll(() => isColour(option(page, "B"), "border-left-color", "--line")).toBe(true);
});

// New in agent-flow (ADR 0046: lime is only what he has not sent, and the
// recommendation is never lime): an accept naming no option was never lime,
// so on Send it shows blue at once, with no lime-to-blue change.
test("accepting the Resolution card turns blue with no lime-to-blue change", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "09");
  await dot(page, "R").click();
  await card(page).locator('[data-card-accept="resolution"]').click();
  await expect(chips(page)).toHaveText(["Resolution · accept"]);
  await sendButton(page).click();
  const mine = card(page).locator('[data-card-mine="sent"]');
  await expect(mine).toContainText("your answer · sent");
  await expect(mine).not.toHaveAttribute("data-entering");
  await expect(mine).toHaveCSS("animation-name", "none");
  await expect.poll(() => isPendingLime(mine)).toBe(false);
  await expect.poll(() => isColour(mine, "border-top-color", "--working-fill")).toBe(true);
});

// New in agent-flow (ADR 0046): Wrap up on a Card whose recommendation names
// no option sends the recommendation, which was never lime.
test("Wrap up on a recommendation naming no option turns blue with no lime-to-blue change", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "09");
  await wrapUp(page).click();
  await expect(chips(page)).toHaveText(["Wrap up · takes rec on 9.1, 9.2"]);
  await dot(page, "9.2").click();
  await expect(card(page)).toHaveAttribute("data-card", "9.2");
  await expect(card(page).locator("[data-chosen]")).toHaveCount(0);
  await sendButton(page).click();
  const mine = card(page).locator('[data-card-mine="sent"]');
  await expect(mine).toContainText("your answer · sent");
  await expect(mine).not.toHaveAttribute("data-entering");
  await expect(mine).toHaveCSS("animation-name", "none");
  await expect.poll(() => isPendingLime(mine)).toBe(false);
  await expect.poll(() => isColour(mine, "border-top-color", "--working-fill")).toBe(true);
});

// Ticket 42 (investigation 40's cause 7; VW-2, VW-4, BST-3): a room the page
// does not show while its Record changes is never drawn from its old state as
// if current when he enters it.

const sidebar = (page: Page) => page.locator("nav[data-sidebar]");
const roomStatus = (page: Page) => page.locator("[data-room-header] [data-room-status]");

/**
 * The Count of `effort` in the Sidebar: what waits on him there, 0 with none
 * drawn. Read at one moment: a Count may go between two asks of the page.
 */
async function waitingCount(page: Page, effort = ROOMS): Promise<number> {
  const counts = await sidebar(page)
    .locator(`[data-sidebar-effort$="/${effort}"] [data-count]`)
    .evaluateAll((all) =>
      all.map((el) =>
        Number((el as unknown as { getAttribute(a: string): string }).getAttribute("data-count")),
      ),
    );
  return counts[0] ?? 0;
}

/**
 * Records, from now on, every state of room 04's Send the page draws: the
 * header's `data-room-send` and the Send button's words, at each change of
 * the page. `seen` answers them.
 */
async function recordSendStates(page: Page): Promise<{ seen(): Promise<string[]> }> {
  await page.evaluate(() => {
    const w = globalThis as unknown as {
      document: {
        body: unknown;
        querySelector(
          s: string,
        ): { getAttribute(a: string): string | null; textContent: string } | null;
      };
      MutationObserver: new (
        cb: () => void,
      ) => { observe(node: unknown, options: Record<string, boolean>): void };
      sendStates: string[];
    };
    w.sendStates = [];
    const note = (): void => {
      const status = w.document.querySelector("[data-room-header] [data-room-status]");
      const button = w.document.querySelector("[data-dock] [data-send]");
      if (status !== null)
        w.sendStates.push(`status:${status.getAttribute("data-room-send") ?? ""}`);
      if (button !== null) w.sendStates.push(`button:${button.textContent}`);
    };
    new w.MutationObserver(note).observe(w.document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      characterData: true,
    });
  });
  return {
    seen: () => page.evaluate(() => (globalThis as unknown as { sendStates: string[] }).sendStates),
  };
}

/** In room 04: his Send #1 delivered and with the room. */
async function sendTo04(page: Page, site: string, box: Parameters<typeof openRoom>[2]) {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await card(page).locator('[data-card-accept="recommendation"]').click();
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "04").some((l) => l.type === "delivered")).toBe(true);
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  await expect(roomStatus(page)).toHaveAttribute("data-room-send", "with-the-room");
}

/** The room takes Send #1 in: handled, its Card answered. */
function takeIn04(box: Parameters<typeof openRoom>[2]): void {
  patchRoom(box, "04", {
    status: "waiting",
    handled: 1,
    cards: [
      {
        id: "4.1",
        status: "answered",
        answer: { choice: { kind: "accept" }, via: { kind: "send", n: 1 } },
      },
    ],
  });
}

/**
 * The room takes Send #1 in while `page` shows home, which has the Send first
 * (rooms 05 and 09 wait on him, 04 no more), then the change (04 waits again).
 */
async function takeIn04AtHome(page: Page, box: Parameters<typeof openRoom>[2]): Promise<void> {
  await expect.poll(() => waitingCount(page)).toBe(2);
  takeIn04(box);
  await expect.poll(() => waitingCount(page)).toBe(3);
}

/**
 * Entering room 04 with its reads held: the loading state, never Send #1's,
 * then, released, the room's new state; at no change of the page Send #1's.
 */
async function entersFresh(
  page: Page,
  reads: Awaited<ReturnType<typeof gateRoomReads>>,
): Promise<void> {
  const states = await recordSendStates(page);
  await reads.hold();
  await goTo(page, roomPath("04"));
  await expect(page$(page)).toHaveAttribute("data-room", "04");
  await expect(page.locator('[data-room-notice="loading"]')).toBeVisible();
  await expect(sendButton(page)).toHaveCount(0);
  reads.release();
  await expect(sendButton(page)).toHaveText("Send #2");
  await expect(roomStatus(page)).toHaveText("waiting");
  const seen = await states.seen();
  expect(seen).not.toContain("button:Send #1 · with the room");
  expect(seen).not.toContain("status:with-the-room");
}

test("a room whose Record changed while the page showed home never draws its old Send state on entry", async ({
  page,
  site,
  box,
}) => {
  const reads = await gateRoomReads(page, "04");
  await sendTo04(page, site, box);
  // Held from before the page leaves, as in the offline case below: a read
  // the Send asked for would otherwise see the change, and draw it at once.
  await reads.hold();
  await goTo(page, "/");
  await expect(page$(page)).toHaveCount(0);
  await takeIn04AtHome(page, box);
  await entersFresh(page, reads);
});

test("after a fresh load on home, a room whose Record changed never draws its stored snapshot on entry", async ({
  page,
  site,
  box,
}) => {
  const reads = await gateRoomReads(page, "04");
  await sendTo04(page, site, box);
  await page.goto(`${site}/`);
  await takeIn04AtHome(page, box);
  await entersFresh(page, reads);
});

test("a room of the effort the page shows is fetched while hidden and draws its new state at once on entry", async ({
  page,
  site,
  box,
}) => {
  await sendTo04(page, site, box);
  await goTo(page, roomPath("06"));
  await expect(page$(page)).toHaveAttribute("data-room", "06");
  // A read of room 04 that saw Send #1 handled: the page fetched it hidden.
  const fetched = page.waitForResponse(
    async (r) =>
      r.request().method() === "GET" &&
      /\/rooms\/04$/.test(r.url()) &&
      (await r.text()).includes('"handled":1'),
  );
  takeIn04(box);
  await fetched;
  // Its read on entry never lands: what it draws is what it fetched hidden.
  const states = await recordSendStates(page);
  await holdRoomReads(page, "04");
  await goTo(page, roomPath("04"));
  await expect(page$(page)).toHaveAttribute("data-room", "04");
  await expect(sendButton(page)).toHaveText("Send #2");
  await expect(roomStatus(page)).toHaveText("waiting");
  expect(await states.seen()).not.toContain("button:Send #1 · with the room");
});

test("offline, entering a room whose Record changed while hidden draws its last known state", async ({
  page,
  site,
  box,
}) => {
  const reads = await gateRoomReads(page, "04");
  await sendTo04(page, site, box);
  // The Send's changes may have asked for one more read of the room, which the
  // page makes once it has left: held, so it never sees the change below.
  await reads.hold();
  await goTo(page, "/");
  await expect(page$(page)).toHaveCount(0);
  await takeIn04AtHome(page, box);
  await box.stop();
  reads.release();
  await goTo(page, roomPath("04"));
  await expect(page.locator("[data-room-offline] [data-offline]")).toContainText("offline since");
  // The last state this device saw: Send #1 with the room.
  await expect(roomStatus(page)).toHaveAttribute("data-room-send", "with-the-room");
  await expect(sendButton(page)).toBeDisabled();
  // And it stays drawn through the page's next retry: its `hello` held, the
  // page stays `connecting` until the probe gives up.
  await page.route(/\/api\/hello$/, () => undefined);
  await page.evaluate(() => {
    const w = globalThis as unknown as {
      document: {
        body: unknown;
        querySelector(s: string): { getAttribute(a: string): string | null } | null;
      };
      MutationObserver: new (
        cb: () => void,
      ) => { observe(node: unknown, options: Record<string, boolean>): void };
      retry: { connecting: boolean; roomGone: boolean };
    };
    w.retry = { connecting: false, roomGone: false };
    new w.MutationObserver(() => {
      const view = w.document.querySelector('[data-view="room"]');
      if (view?.getAttribute("data-connection") === "connecting") w.retry.connecting = true;
      if (w.document.querySelector("[data-room-header] [data-room-status]") === null) {
        w.retry.roomGone = true;
      }
    }).observe(w.document.body, { childList: true, subtree: true, attributes: true });
  });
  await page.waitForFunction(
    () => (globalThis as unknown as { retry: { connecting: boolean } }).retry.connecting,
    undefined,
    { timeout: 30_000 },
  );
  await expect(page$(page)).toHaveAttribute("data-connection", "offline", { timeout: 30_000 });
  expect(
    await page.evaluate(() => (globalThis as unknown as { retry: { roomGone: boolean } }).retry),
  ).toEqual({ connecting: true, roomGone: false });
  // Back online, it keeps drawing the room until its fetch answers with the new state.
  await page.unroute(/\/api\/hello$/);
  await box.restart();
  await expect(sendButton(page)).toContainText("Send #2", { timeout: 60_000 });
  expect(
    await page.evaluate(() => (globalThis as unknown as { retry: { roomGone: boolean } }).retry),
  ).toEqual({ connecting: true, roomGone: false });
});

test("a change on home's topic only neither fetches a hidden room nor makes it load on entry", async ({
  page,
  site,
  box,
}) => {
  // Another effort beside this one, its main's thread shown in T3, both
  // from the start: the first thread T3 shows is a fact every effort reads,
  // and a new effort folder sets every page reading again.
  box.t3.setThread(withFields(threadRow("dispatch"), { id: "t-main-beside" }));
  const beside = "beside-2026-12-13";
  const besideDir = join(box.stateDir, "efforts", beside);
  mkdirSync(besideDir, { recursive: true });
  const open = {
    verb: "open",
    repoRoot: "/home/b/beside",
    scratchDir: "/home/b/beside/.scratch/e",
    title: "beside",
    environment: BOX,
    main: { harness: "claude-t3", threadId: "t-main-beside" },
  };
  writeFileSync(
    join(besideDir, "status.jsonl"),
    `${JSON.stringify({ v: 2, at: Date.now(), effort: beside, writer: "main", op: open })}\n`,
  );
  // That effort's main asks for something in T3, or stops asking: T3's facts
  // move, and this room's effort does not, which publishes home alone. (A
  // thread no effort names moves nothing: ticket 43.) The page has the move
  // once that effort's Count says so.
  const moveBeside = async (asks: boolean): Promise<void> => {
    const row = threadRow(asks ? "permission-prompt" : "dispatch");
    box.t3.setThread(withFields(row, { id: "t-main-beside" }));
    await expect.poll(() => waitingCount(page, beside)).toBe(asks ? 1 : 0);
  };
  await sendTo04(page, site, box);
  // The Send moves room 04 itself, and its changes reach the page for a while
  // after it: a fresh page on home holds no room to read on them. It has the
  // second move by its event stream alone, behind all of the Send's changes.
  await page.goto(`${site}/`);
  await moveBeside(true);
  await moveBeside(false);
  // Then room 04's state is one read on entry, answered before the page leaves.
  await goTo(page, roomPath("04"));
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  await goTo(page, roomPath("06"));
  await expect(page$(page)).toHaveAttribute("data-room", "06");
  const reads04: string[] = [];
  page.on("request", (r) => {
    if (r.method() === "GET" && /\/rooms\/04$/.test(r.url())) reads04.push(r.url());
  });
  await moveBeside(true);
  await moveBeside(false);
  expect(reads04).toEqual([]);
  // Entering it draws what it holds at once: no loading state, even with its read held.
  await page.evaluate(() => {
    const w = globalThis as unknown as {
      document: { body: unknown; querySelector(s: string): unknown };
      MutationObserver: new (
        cb: () => void,
      ) => { observe(node: unknown, options: Record<string, boolean>): void };
      loaded: { loading: boolean };
    };
    w.loaded = { loading: false };
    new w.MutationObserver(() => {
      if (w.document.querySelector('[data-room-notice="loading"]') !== null) {
        w.loaded.loading = true;
      }
    }).observe(w.document.body, { childList: true, subtree: true });
  });
  await holdRoomReads(page, "04");
  await goTo(page, roomPath("04"));
  await expect(page$(page)).toHaveAttribute("data-room", "04");
  await expect(sendButton(page)).toHaveText("Send #1 · with the room");
  expect(
    await page.evaluate(() => (globalThis as unknown as { loaded: { loading: boolean } }).loaded),
  ).toEqual({ loading: false });
});

// Ticket 46: room 08's Resolution card put whole sentences in its chips, and
// on a narrow window they ran past the card and the page scrolled sideways.
const LONG_ADR =
  "locale-formats-0008: Dates, times and numbers follow the reader's locale on the Board, and an e-mail's formats are fixed by its template";
const LONG_TERMS = [
  "E-mail formats (CONTEXT.md amended): the fixed date, time and number formats an e-mail's template carries, whatever the reader's locale",
  "Reader's locale: the language and region the reader's browser reports, which the Board follows for every date, time and number it shows",
];

/** A chip or one of its parts, as the page measures it (the specs hold no DOM lib). */
interface ChipPart {
  readonly scrollWidth: number;
  readonly clientWidth: number;
  readonly parentElement: { readonly style: { width: string } } | null;
  querySelectorAll(selector: string): Iterable<ChipPart>;
}

/** The page's globals these cases read. */
interface ChipWindow {
  getComputedStyle(part: ChipPart): { textOverflow: string; overflowX: string };
  readonly document: { readonly documentElement: { readonly scrollWidth: number } };
  readonly innerWidth: number;
}

/** How far the page scrolls sideways: above 0 when something draws past it. */
function sidewaysScroll(page: Page): Promise<number> {
  return page.evaluate(() => {
    const w = globalThis as unknown as ChipWindow;
    return w.document.documentElement.scrollWidth - w.innerWidth;
  });
}

/** Holds the chip's container `px` wide. */
async function holdNarrow(chip: Locator, px: number): Promise<void> {
  await chip.evaluate((el: unknown, width) => {
    const parent = (el as ChipPart).parentElement;
    if (parent !== null) parent.style.width = `${width}px`;
  }, px);
}

/** Room 06's Resolution card, its ADR title and terms as long as room 08's. */
function longResolution(box: Parameters<typeof patchRoom>[0]): void {
  patchRoom(box, "06", {
    cards: [
      {
        id: "R",
        resolution: {
          decision: "Rooms are named after their ticket.",
          adr: { kind: "adr", title: LONG_ADR },
          terms: LONG_TERMS,
          assumptions: [],
        },
      },
    ],
  });
}

for (const width of [360, 390]) {
  test(`at ${width} px a Resolution card's long ADR and Terms chips wrap inside the card, whole, and nothing scrolls sideways`, async ({
    page,
    site,
    box,
  }) => {
    await page.setViewportSize({ width, height: 844 });
    longResolution(box);
    await openRoom(page, site, box, "06");
    const c = card(page);
    await expect(c).toHaveAttribute("data-card", "R");
    const adr = c.locator("[data-card-resolution-adr] .chip");
    await expect(adr).toHaveText(`ADR · ${LONG_ADR}`);
    const terms = c.locator('[aria-label="Terms"] .chip');
    await expect(terms).toHaveText(LONG_TERMS);
    const cardBox = await c.boundingBox();
    if (cardBox === null) throw new Error("no card box");
    for (const chip of [adr, terms.nth(0), terms.nth(1)]) {
      const b = await chip.boundingBox();
      if (b === null) throw new Error("no chip box");
      // Inside the card, on more than one line, every word drawn inside its box.
      expect(b.x + b.width).toBeLessThanOrEqual(cardBox.x + cardBox.width);
      expect(b.height).toBeGreaterThan(20);
      const cut = await chip.evaluate((el: unknown) => {
        const w = globalThis as unknown as ChipWindow;
        const chipPart = el as ChipPart;
        return [chipPart, ...chipPart.querySelectorAll("*")].some(
          (p) =>
            p.scrollWidth > p.clientWidth + 0.5 ||
            w.getComputedStyle(p).textOverflow === "ellipsis",
        );
      });
      expect(cut).toBe(false);
    }
    // A short chip still looks as it does today: one line at the chip height.
    const head = c.locator("[data-card-id]");
    expect((await head.boundingBox())?.height).toBe(20);
    expect(await sidewaysScroll(page)).toBeLessThanOrEqual(0);
  });
}

test("a chip outside the Resolution card longer than its box keeps to one line with an ellipsis, its full text in its title", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 360, height: 844 });
  await openRoom(page, site, box, "06");
  const head = card(page).locator("[data-card-id]");
  await expect(head).toHaveText("Resolution card");
  // Its box is held narrower than its text.
  await holdNarrow(head, 60);
  const b = await head.boundingBox();
  expect(b?.height).toBe(20);
  expect(b?.width).toBeLessThanOrEqual(60);
  const ellipsis = await head.evaluate((el: unknown) => {
    const w = globalThis as unknown as ChipWindow;
    const chipPart = el as ChipPart;
    return [chipPart, ...chipPart.querySelectorAll("*")].some(
      (p) =>
        w.getComputedStyle(p).textOverflow === "ellipsis" &&
        w.getComputedStyle(p).overflowX === "hidden" &&
        p.scrollWidth > p.clientWidth,
    );
  });
  expect(ellipsis).toBe(true);
  await head.hover();
  await expect(head).toHaveAttribute("title", "Resolution card");
  expect(await sidewaysScroll(page)).toBeLessThanOrEqual(0);
});

test("at 390 px the Resolution card's short chips still keep to one line at the chip height", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "09");
  await dot(page, "R").click();
  const c = card(page);
  const adr = c.locator("[data-card-resolution-adr] .chip");
  const term = c.locator('[aria-label="Terms"] .chip');
  await expect(adr).toHaveText("no ADR, terms only");
  await expect(term).toHaveText("Room name");
  for (const chip of [adr, term]) expect((await chip.boundingBox())?.height).toBe(20);
});

test("a cut chip with a title of its own shows its full text first in that title", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 360, height: 844 });
  await openRoom(page, site, box, "04");
  const updated = card(page).locator("[data-card-updated]");
  await expect(updated).toHaveText("updated");
  await updated.hover();
  await expect(updated).toHaveAttribute(
    "title",
    "The recommendation changed since you last looked",
  );
  await holdNarrow(updated, 40);
  await page.mouse.move(0, 0);
  await updated.hover();
  await expect(updated).toHaveAttribute(
    "title",
    "updated\nThe recommendation changed since you last looked",
  );
});
