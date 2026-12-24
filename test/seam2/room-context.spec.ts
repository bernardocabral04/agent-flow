// Seam 2, ticket 76: a room's context on the Board (ADR 0003, 0007, 0028;
// spec "The room"; User Stories 17, 20 and 23; VW-1, VW-5, CHIP-14,
// CHIP-16), against the box's real daemon serving the world of
// `fixtures/room-context/world.ts`, in both colour schemes. The header with
// its status, type, provider logo, model and "Open in T3"; a Card's thread
// in the side panel that pushes the room aside, a reply staged and sent; the
// "you are here" strip and its jump; the phone.
//
// Ported from matt-board's `test/seam2/24-room-context.spec.ts` (each ported
// test names its origin). Changed in agent-flow: the header is the room's
// own (status, liveness, type, provider and model, "Open in T3",
// ADR 0028); a reply's credential check is the daemon's refusal (said in the
// panel, the draft given back); the jump is the one the daemon serves.
// Not ported here: the explore table, Keep and Drop and the Resolution card
// (ticket 75's `room.spec.ts`); the Prototype (`prototype.spec.ts`).
//
// Elements are found by `data-*`: the header (`data-room-header`,
// `data-room-label`, `data-room-title`, `data-room-t3`), the thread
// (`data-thread-toggle`, `data-thread`, `data-thread-entry`,
// `data-thread-staged`, `data-thread-input`, `data-thread-stage`,
// `data-thread-refusal`, `data-thread-close`), the strip (`data-strip`,
// `data-strip-blocker`, `data-strip-here`, `data-strip-unblock`,
// `data-strip-count`, `data-strip-jump`) and the component chips' own
// attributes (CHIP-16).

import type { Page } from "@playwright/test";
import { expect } from "./fixture.ts";
import {
  acceptDispatches,
  CONTEXT,
  dispatchedTo,
  mainIdle,
  OTHER,
  openRoom,
  patchRoom,
  roomPath,
  sendLog,
  servedRoom,
  showMainPrompt,
  storedStaged,
  test,
} from "./fixtures/room-context/world.ts";
import { expectNoArchive } from "./fixtures/shell/settled.ts";

const header = (page: Page) => page.locator("[data-room-header]");
const card = (page: Page) => page.locator("[data-card]");
const dock = (page: Page) => page.locator("[data-dock]");
const chips = (page: Page) => dock(page).locator("[data-staged-chip] [data-staged-label]");
const sendButton = (page: Page) => dock(page).locator("[data-send]");
const toggle = (page: Page) => page.locator("[data-thread-toggle]");
const thread = (page: Page) => page.locator("[data-thread]");
const strip = (page: Page) => dock(page).locator("[data-strip]");

// new: the room's header of ADR 0028 (matt-board's header held the status only)
test("the header shows the room's label, title, status, liveness, type, provider logo, model and Open in T3", async ({
  page,
  site,
  box,
}) => {
  // The daemon's own link: the fake T3 answers T3's Environment descriptor.
  const view = servedRoom(page, box, "04");
  await openRoom(page, site, box, "04");
  const link = (await view).t3 as string | null;
  expect(link).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/.+\/t-ctx-04$/);
  const h = header(page);
  await expect(h.locator("[data-room-label]")).toHaveText("04");
  await expect(h.locator("[data-room-title]")).toHaveText("Journal history");
  await expect(h.locator("[data-room-status]")).toHaveText("waiting");
  await expect(h.locator("[data-room-status]")).toHaveAttribute("title", "Waiting for your Send");
  await expect(h.locator("[data-liveness]")).toHaveAttribute("data-liveness", "idle");
  await expect(h.locator("[data-room-type]")).toHaveText("Technical");
  await expect(h.locator("[data-agent-model]")).toHaveAttribute(
    "data-agent-model",
    "claude-opus-5-5",
  );
  await expect(h.locator("[data-agent-model]")).toContainText("Opus 5.5");
  await expect(h.locator("[data-agent-model] [data-provider]")).toHaveAttribute(
    "data-provider",
    "anthropic",
  );
  const t3 = h.locator("[data-room-t3]");
  await expect(t3).toHaveText("Open in T3");
  await expect(t3).toHaveAttribute("href", link ?? "");
  await expect(t3).toHaveAttribute("target", "_blank");
  await expect(t3).toHaveAttribute("rel", "noopener noreferrer");

  // Inside a room the Sidebar folds to its strip (ADR 0007; the shell's default).
  await expect(page.locator("nav[data-sidebar]")).toHaveAttribute("data-folded", "true");

  // A room the room works on: its status follows the Record.
  patchRoom(box, "04", { status: "working" });
  await expect(h.locator("[data-room-status]")).toHaveText("working");
});

// new: OpenAI's mark, and "Open in T3" on the daemon's own link
test("a room on OpenAI shows OpenAI's mark, its model, and Open in T3 to its thread", async ({
  page,
  site,
  box,
}) => {
  const view = servedRoom(page, box, "06");
  await openRoom(page, site, box, "06");
  const link = (await view).t3 as string | null;
  expect(link).toMatch(/\/t-ctx-06$/);
  const h = header(page);
  await expect(h.locator("[data-room-label]")).toHaveText("06");
  await expect(h.locator("[data-agent-model]")).toHaveText("gpt-6.2-sol");
  await expect(h.locator("[data-agent-model] [data-provider]")).toHaveAttribute(
    "data-provider",
    "openai",
  );
  await expect(h.locator("[data-room-type]")).toHaveText("Domain");
  await expect(h.locator("[data-room-t3]")).toHaveAttribute("href", link ?? "");
});

// new: no "Open in T3" when the daemon has no link (a thread T3 does not list)
test("a room whose thread T3 does not list gets no link from the daemon, and its header draws no Open in T3", async ({
  page,
  site,
  box,
}) => {
  const view = servedRoom(page, box, "08");
  await openRoom(page, site, box, "08", { unlisted: ["08"] });
  expect((await view).t3).toBeNull();
  const h = header(page);
  await expect(h.locator("[data-room-label]")).toHaveText("08");
  await expect(h.locator("[data-room-t3]")).toHaveCount(0);
});

// new: review r1 "stale-reply": a Record write publishes both its room's and home's topic, so an
// open room is asked for twice; a slower older reply never overwrites a newer one
test("a slow older reply of the room view never overwrites a newer one: the page ends on the newest state", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  const status = header(page).locator("[data-room-status]");
  await expect(status).toHaveText("waiting");

  // Hold the next read's answer, taken from the daemon when asked (so it is the state of then).
  const reads = new RegExp(`/api/efforts/${CONTEXT}/rooms/04$`);
  let asked = 0;
  let release = (): void => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  let heldAsked = (): void => undefined;
  const held = new Promise<void>((resolve) => {
    heldAsked = resolve;
  });
  await page.route(reads, async (route) => {
    if (route.request().method() !== "GET") return route.continue();
    asked += 1;
    const n = asked;
    // A read still in flight when the test ends meets a stopped daemon: dropped, not a failure.
    const response = await route.fetch().catch(() => null);
    if (response === null) return route.abort().catch(() => undefined);
    if (n === 1) {
      heldAsked();
      await gate;
    }
    await route.fulfill({ response }).catch(() => undefined);
  });

  // The room goes to work: its read is asked, answered "working", and held.
  patchRoom(box, "04", { status: "working" });
  await held;
  // It waits again while that answer is held: a newer state the page must end on.
  patchRoom(box, "04", { status: "waiting" });
  // Long enough for the change to reach the page and any read it asks to come back.
  await page.waitForTimeout(1_000);
  release();
  await expect(status).toHaveText("waiting");
  await page.waitForTimeout(500);
  await expect(status).toHaveText("waiting");
  // The page asked again after the held read, and ended on that newer answer.
  expect(asked).toBeGreaterThanOrEqual(2);
});

// from test/seam2/24-room-context.spec.ts "a thread opens in the push-aside panel with the Card still visible; a thread message stages a chip and arrives in the Send"
test("a thread opens in the side panel beside the Card; a reply stages a chip and arrives in the Send", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "04");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");
  await expect(toggle(page)).toHaveText("Thread (2)");
  await expect(thread(page)).toHaveCount(0);
  await toggle(page).click();
  const panel = thread(page);
  await expect(panel).toHaveAttribute("data-thread", "4.1");
  await expect(panel).toHaveAttribute("aria-label", "Thread · 4.1");
  await expect(toggle(page)).toHaveAttribute("aria-expanded", "true");

  // The room's messages, from their trees, and who wrote each.
  const entries = panel.locator("[data-thread-entry]");
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0)).toHaveAttribute("data-thread-entry", "agent");
  await expect(entries.nth(0)).toContainText("room-04");
  await expect(entries.nth(0).locator("strong")).toHaveText("30 days");
  await expect(entries.nth(1)).toHaveAttribute("data-thread-entry", "user");
  await expect(entries.nth(1)).toContainText("You");
  await expect(entries.nth(1)).toContainText("Fine for v1?");

  // The panel pushes the room aside: the Card stays whole, left of it.
  const cardBox = await card(page).boundingBox();
  const panelBox = await panel.boundingBox();
  expect(cardBox !== null && panelBox !== null).toBe(true);
  if (cardBox !== null && panelBox !== null) {
    expect(cardBox.x + cardBox.width).toBeLessThanOrEqual(panelBox.x);
  }
  await expect(card(page)).toBeInViewport({ ratio: 1 });

  // Opening moved the keyboard into the composer; J and K there are his words.
  const input = panel.locator("[data-thread-input]");
  await expect(input).toBeFocused();
  await page.keyboard.type("jk");
  await expect(input).toHaveValue("jk");
  await expect(card(page)).toHaveAttribute("data-card", "4.1");

  // A credential-looking reply: the daemon refuses it, the panel says so and keeps the words.
  await input.fill("the token is sk-live-1234567890abcdef");
  await panel.locator("[data-thread-stage]").click();
  await expect(panel.locator("[data-thread-refusal]")).toContainText("sk-");
  await expect(input).toHaveValue("the token is sk-live-1234567890abcdef");
  await expect(chips(page)).toHaveCount(0);
  expect(JSON.stringify(storedStaged(box, "04") ?? {})).not.toContain("sk-live");

  // A clean reply stages a chip, shows in the thread as staged, and the box empties.
  await input.fill("Thirty days, but keep blame for tagged releases.");
  await panel.locator("[data-thread-stage]").click();
  await expect(chips(page)).toHaveText(["reply on 4.1"]);
  await expect(input).toHaveValue("");
  await expect(panel.locator("[data-thread-refusal]")).toHaveCount(0);
  await expect(panel.locator("[data-thread-staged]")).toContainText(
    "Thirty days, but keep blame for tagged releases.",
  );
  await expect(toggle(page)).toHaveText("Thread (3)");
  await expect
    .poll(() =>
      (storedStaged(box, "04")?.items?.cards?.["4.1"]?.replies ?? []).map(
        (r: { text: string }) => r.text,
      ),
    )
    .toEqual(["Thirty days, but keep blame for tagged releases."]);

  // The panel follows the Card (K from outside the composer); Escape closes it and gives focus back.
  await input.blur();
  await page.keyboard.press("k");
  await expect(card(page)).toHaveAttribute("data-card", "4.2");
  await expect(thread(page)).toHaveAttribute("data-thread", "4.2");
  await expect(thread(page).locator("[data-thread-empty]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(thread(page)).toHaveCount(0);
  await expect(toggle(page)).toBeFocused();
  await expect(toggle(page)).toHaveText("Thread (0)");

  // It arrives in the Send, delivered to the room's thread.
  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "04").filter((l) => l.type === "send").length).toBe(1);
  const [line] = sendLog(box, "04").filter((l) => l.type === "send");
  expect(line?.actions).toEqual([
    { kind: "thread", card: "4.1", text: "Thirty days, but keep blame for tagged releases." },
  ]);
  await expect.poll(() => dispatchedTo(box.t3, "04").length).toBe(1);
  await expect(chips(page)).toHaveCount(0);

  // Sent and not yet handled: the thread shows, without a composer.
  await page.keyboard.press("j");
  await toggle(page).click();
  await expect(thread(page)).toHaveAttribute("data-thread", "4.1");
  await expect(thread(page).locator("[data-thread-input]")).toHaveCount(0);
});

// new: review S3.6: a refusal that lands late never writes over words typed since
test("a reply refused after he typed again leaves his new words in the box", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await toggle(page).click();
  const panel = thread(page);
  const input = panel.locator("[data-thread-input]");
  // The staged write reaches the box only once he has typed again.
  let release = (): void => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(/\/api\/efforts\/[^/]+\/rooms\/04\/staged$/, async (route) => {
    if (route.request().method() === "POST") await gate;
    await route.continue().catch(() => undefined);
  });
  await input.fill("the token is sk-live-1234567890abcdef");
  await panel.locator("[data-thread-stage]").click();
  await expect(input).toHaveValue("");
  await input.fill("Thirty days is fine.");
  release();
  await expect(panel.locator("[data-thread-refusal]")).toContainText("sk-");
  await expect(input).toHaveValue("Thirty days is fine.");
  await expect(chips(page)).toHaveCount(0);
});

// from test/seam2/24-room-context.spec.ts "the Resolution card ... A thread message on it asks the room to revise"
test("a reply on the Resolution card is staged like any reply, named Resolution", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  await page.locator('[data-room-dots] [data-dot="R"]').click();
  await toggle(page).click();
  await expect(thread(page)).toHaveAttribute("aria-label", "Thread · Resolution");
  await thread(page).locator("[data-thread-input]").fill("Say why not a year.");
  await thread(page).locator("[data-thread-stage]").click();
  await expect(chips(page)).toHaveText(["reply on Resolution"]);
});

// from test/seam2/24-room-context.spec.ts "the strip names the ticket, blockers, unblocks and the attention count; the jump skips terminal-only items and prefers the same effort"
test("the strip names the ticket, its blockers and what it unblocks; it counts every item, and its jump skips what is answered in T3 and goes this effort first", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "04");
  const s = strip(page);
  await expect(s).toContainText("You are here");
  await expect(s.locator("[data-strip-blocker]")).toHaveText(["03"]);
  await expect(s.locator('[data-strip-blocker="decision:03"]')).toHaveAttribute(
    "data-phase",
    "done",
  );
  await expect(s.locator('[data-strip-blocker="decision:03"] [data-icon="check"]')).toHaveCount(1);
  await expect(s.locator("[data-strip-here]")).toContainText("04");
  await expect(s.locator("[data-strip-here]")).toContainText("Journal history");
  await expect(s.locator("[data-strip-unblock]")).toHaveText(["05"]);

  // 06, 07, 08 and OTHER's 09: the jump goes to 06, this effort's longest wait.
  const count = s.locator("[data-strip-count]");
  const jump = s.locator("[data-strip-jump]");
  await expect(count).toHaveText("4 more require attention");
  await expect(jump).toContainText("Room 06 · Backup place");
  await expect(jump).toHaveAttribute("href", roomPath("06"));
  // The room page says Settled, never Archive (user story 50).
  await expectNoArchive(page);

  // This effort's main waits on a permission prompt in T3: counted, live, never the jump.
  showMainPrompt(box, CONTEXT);
  await expect(count).toHaveText("5 more require attention");
  await expect(jump).toHaveAttribute("href", roomPath("06"));

  // This effort's other rooms go to work: the jump skips its prompt for OTHER's 09, and lands there.
  for (const nn of ["06", "07", "08"]) patchRoom(box, nn, { status: "working" });
  await expect(count).toHaveText("2 more require attention");
  await expect(jump).toContainText("Room 09 · Beta question");
  await expect(jump).toHaveAttribute("href", roomPath("09", OTHER));
  await jump.click();
  await expect(page).toHaveURL(new RegExp(`${roomPath("09", OTHER)}$`));
  await expect(page.locator('[data-view="room"]')).toHaveAttribute("data-effort", OTHER);
  await expect(card(page)).toHaveAttribute("data-card", "9.1");
  await expect(jump).toHaveAttribute("href", roomPath("04"));

  // Only the prompt is left: counted, no jump, and the strip says where it waits.
  patchRoom(box, "04", { status: "working" });
  await expect(count).toHaveText("1 more requires attention · none on the Board");
  await expect(jump).toHaveCount(0);

  // Nothing else waits.
  box.t3.setThread(mainIdle(CONTEXT));
  await expect(count).toHaveText("Nothing else requires attention");
});

// from test/seam2/24-room-context.spec.ts "at 390 px the compact strip line shows above the staged items, and the thread opens inline"
test("at 390 px the strip is one line above the staged items, the thread opens inline under the Card, and every control is 44 px", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "04");
  const s = strip(page);
  await expect(s).toBeInViewport();
  await expect(s.locator("[data-strip-here]")).toHaveText("04");
  await expect(s.locator("[data-strip-jump]")).toHaveAttribute("href", roomPath("06"));
  await card(page).locator('[data-card-option="A"]').click();
  await expect(chips(page)).toHaveText(["4.1 · A"]);
  const stripBox = await s.boundingBox();
  const chipsBox = await dock(page).locator("[data-staged-chips]").boundingBox();
  expect(stripBox !== null && chipsBox !== null).toBe(true);
  if (stripBox !== null && chipsBox !== null) {
    expect(stripBox.y + stripBox.height).toBeLessThanOrEqual(chipsBox.y);
  }

  // The thread opens inline under the Card.
  await toggle(page).click();
  const panel = thread(page);
  await expect(panel).toHaveAttribute("data-thread-variant", "inline");
  const cardBox = await card(page).boundingBox();
  const panelBox = await panel.boundingBox();
  if (cardBox !== null && panelBox !== null) {
    expect(panelBox.y).toBeGreaterThanOrEqual(cardBox.y + cardBox.height);
  }
  await expect(panel.locator("[data-thread-entry]")).toHaveCount(2);
  await panel.locator("[data-thread-input]").fill("From the phone.");
  await panel.locator("[data-thread-stage]").click();
  await expect(chips(page)).toHaveText(["4.1 · A", "reply on 4.1"]);

  // Nothing wider than the screen; every control at least 44 px each way.
  expect(await page.evaluate("document.documentElement.scrollWidth")).toBeLessThanOrEqual(390);
  const controls = page.locator(
    '[data-view="room"] button:visible, [data-view="room"] a:visible, [data-view="room"] [data-thread-input]:visible',
  );
  const count = await controls.count();
  for (let i = 0; i < count; i++) {
    const control = controls.nth(i);
    const b = await control.boundingBox();
    if (b === null) continue;
    // A link inside running prose and an image's open button are exempt.
    if ((await control.getAttribute("data-md-image-open")) !== null) continue;
    if ((await control.evaluate((el) => el.closest("[data-md]") !== null)) === true) continue;
    const what = await control.evaluate((el) => el.outerHTML.slice(0, 120));
    expect(Math.round(b.height), what).toBeGreaterThanOrEqual(44);
    expect(Math.round(b.width), what).toBeGreaterThanOrEqual(44);
  }
});
