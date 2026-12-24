// Seam 2, ticket 76: a prototype room's Prototype beside its Cards (ADR
// 0001, 0003, 0005, 0007, 0012, 0034; spec "The room"; User Stories 14 and
// 17; VW-5), against the box's real daemon serving the world of
// `fixtures/room-context/world.ts` (room 07) and its Prototype listener, in
// both colour schemes. The Prototype fills the right half under its
// "AGENT-MADE · SANDBOXED" label, loaded by URL on a media ticket in a
// pinned sandboxed iframe; full screen and new tab work on the Mac and the
// phone; a version bump reloads it, a write without a bump does not;
// Prototype feedback is a thread staged like any other item and arrives in
// the Send.
//
// Ported from matt-board's `test/seam2/26-prototype.spec.ts` (each ported
// test names its origin). Changed in agent-flow: the frame's URL is the
// Prototype listener's, carrying a single-use media ticket (ADR 0034), so
// New tab asks a fresh ticket after the click and opens it in a tab whose
// opener is cut; the credential check is the daemon's refusal.
//
// Elements are found by `data-*`: the pane (`data-proto-pane`,
// `data-proto-label`, `data-proto-version`, `data-proto-note`,
// `data-proto-question`, `data-proto-frame`, `data-proto-full`,
// `data-proto-newtab`), the phone's row (`data-proto-row`), full screen
// (`data-proto-fullscreen`, `data-proto-close`), and the feedback
// (`data-feedback-toggle`, `data-feedback`, `data-feedback-entry`,
// `data-feedback-staged`, `data-feedback-input`, `data-feedback-stage`,
// `data-feedback-refusal`).

import type { Locator, Page } from "@playwright/test";
import { expect } from "./fixture.ts";
import {
  acceptDispatches,
  CONTEXT,
  dispatchedTo,
  openRoom,
  patchRoom,
  prototypeRequestsOf,
  sendLog,
  storedStaged,
  test,
} from "./fixtures/room-context/world.ts";

const pane = (page: Page) => page.locator("[data-proto-pane]");
const paneFrame = (page: Page) => pane(page).locator("iframe[data-proto-frame]");
const full = (page: Page) => page.locator("[data-proto-fullscreen]");
const fullFrame = (page: Page) => full(page).locator("iframe[data-proto-frame]");
const card = (page: Page) => page.locator("[data-card]");
const dock = (page: Page) => page.locator("[data-dock]");
const chips = (page: Page) => dock(page).locator("[data-staged-chip] [data-staged-label]");
const sendButton = (page: Page) => dock(page).locator("[data-send]");
const feedback = (page: Page) => page.locator("[data-feedback]");

/** The Prototype's path on the listener at `version`. */
const protoPath = (version: number) => `/p/${CONTEXT}/07/${version}`;

/** The sandbox contract: exactly these attributes, and no `allow`, no `srcdoc`. */
async function expectPinned(frame: Locator): Promise<void> {
  await expect(frame).toHaveAttribute("sandbox", "allow-scripts allow-forms");
  await expect(frame).toHaveAttribute("referrerpolicy", "no-referrer");
  expect(await frame.getAttribute("allow")).toBeNull();
  expect(await frame.getAttribute("srcdoc")).toBeNull();
}

/** The frame's URL: the Prototype listener's (its own origin), at `version`, on a ticket. */
async function expectListenerUrl(frame: Locator, site: string, api: string, version: number) {
  const src = await frame.getAttribute("src");
  expect(src).not.toBeNull();
  const url = new URL(src ?? "");
  expect(url.pathname).toBe(protoPath(version));
  expect(url.searchParams.get("ticket")).toMatch(/^[A-Za-z0-9_-]{16,}$/);
  expect(url.origin).not.toBe(new URL(site).origin);
  expect(url.origin).not.toBe(new URL(api).origin);
}

/** New tab in `scope` opens the Prototype at `version` on the listener, with no opener. */
async function expectNewTab(page: Page, scope: Locator, version: number): Promise<void> {
  const [tab] = await Promise.all([
    page.context().waitForEvent("page"),
    scope.locator("[data-proto-newtab]").click(),
  ]);
  await tab.waitForURL((url) => url.pathname === protoPath(version));
  await expect(tab.locator("#title")).toContainText("(script ran)");
  expect(await tab.evaluate("window.opener")).toBeNull();
  await tab.close();
}

/** Every control in `scope` at least 44 px each way. */
async function expectTouchSized(scope: Locator): Promise<void> {
  const controls = scope.locator("button:visible, a:visible");
  const n = await controls.count();
  expect(n).toBeGreaterThan(0);
  for (let i = 0; i < n; i++) {
    const b = await controls.nth(i).boundingBox();
    const what = await controls.nth(i).evaluate((el) => el.outerHTML.slice(0, 100));
    expect(Math.round(b?.height ?? 0), what).toBeGreaterThanOrEqual(44);
    expect(Math.round(b?.width ?? 0), what).toBeGreaterThanOrEqual(44);
  }
}

// from test/seam2/26-prototype.spec.ts "the Prototype fills the right half under its label, embedded by URL with the pinned sandbox attributes"
test("the Prototype fills the right half under its label, loaded by URL on a ticket with the pinned sandbox attributes", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  await expect(card(page)).toHaveAttribute("data-card", "7.1");
  await expect(pane(page)).toBeVisible();
  await expect(pane(page).locator("[data-proto-label]")).toHaveText("AGENT-MADE · SANDBOXED");
  await expect(pane(page).locator("[data-proto-version]")).toHaveText("Prototype v1");
  await expect(pane(page).locator("[data-proto-note]")).toHaveText("Three states.");
  // What the room asks of it, beside Feedback (n), so his feedback answers it.
  await expect(pane(page).locator("[data-proto-question]")).toHaveText(
    "How does the Send button read?",
  );

  // The right half: about half the room's width, ending at its right edge.
  const body = await page.locator("[data-room-body]").boundingBox();
  const box2 = await pane(page).boundingBox();
  if (body === null || box2 === null) throw new Error("the room or the pane has no box");
  expect(box2.width / body.width).toBeGreaterThan(0.4);
  expect(box2.width / body.width).toBeLessThan(0.55);
  expect(box2.x).toBeGreaterThan(body.x + body.width / 3);

  // Loaded by URL from the Prototype listener, never srcdoc, with the pinned attributes.
  await expect(paneFrame(page)).toHaveCount(1);
  await expectPinned(paneFrame(page));
  await expectListenerUrl(paneFrame(page), site, box.address, 1);
  // It really loads and runs the agent's script (the listener serves it, the sandbox allows scripts).
  await expect(
    page.frameLocator("[data-proto-pane] iframe[data-proto-frame]").locator("#title"),
  ).toContainText("(script ran)");
  // The listener was asked for it with no Referer.
  const asked = prototypeRequestsOf(box).filter((r) => new URL(r.url).pathname === protoPath(1));
  expect(asked.length).toBeGreaterThan(0);
  expect(asked.map((r) => r.referer)).toEqual(asked.map(() => null));
});

// from test/seam2/26-prototype.spec.ts "full screen opens the Prototype at full size and Close returns; a new tab opens the same URL with no opener"
test("full screen opens the Prototype at full size and Close returns; New tab opens it on the listener with no opener", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  const fullScreen = pane(page).locator("[data-proto-full]");
  await fullScreen.click();
  await expect(full(page)).toBeVisible();
  await expectPinned(fullFrame(page));
  await expectListenerUrl(fullFrame(page), site, box.address, 1);
  await expect(full(page).locator("[data-proto-label]")).toHaveText("AGENT-MADE · SANDBOXED");
  await expect(full(page).locator("[data-proto-version]")).toHaveText("Prototype v1");
  const question = full(page).locator("[data-proto-question]");
  await expect(question).toHaveText("How does the Send button read?");
  await expect(question).toHaveAttribute("title", "How does the Send button read?");
  await expect(full(page)).toContainText("Esc to close");
  // Full screen covers the viewport.
  const size = page.viewportSize();
  const fb = await full(page).boundingBox();
  expect(fb !== null && size !== null && Math.round(fb.width) >= size.width - 1).toBe(true);

  // New tab, from full screen and from the pane.
  await expectNewTab(page, full(page), 1);

  // Neither the frames nor the new tab sent a Referer.
  const asked = prototypeRequestsOf(box).filter((r) => new URL(r.url).pathname === protoPath(1));
  expect(asked.length).toBeGreaterThanOrEqual(3);
  expect(asked.map((r) => r.referer)).toEqual(asked.map(() => null));

  // Close returns to the room, the keyboard on Full screen.
  await full(page).locator("[data-proto-close]").click();
  await expect(full(page)).toHaveCount(0);
  await expect(fullScreen).toBeFocused();
  await expectNewTab(page, pane(page), 1);
});

// from test/seam2/26-prototype.spec.ts "a version bump reloads the Prototype with its note; a Record write without a bump does not"
test("a version bump reloads the Prototype with its note; a Record write without a bump does not", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  const inner = page.frameLocator("[data-proto-pane] iframe[data-proto-frame]");
  // His place inside the Prototype: a submit the loaded document counts.
  await inner.locator("button[type=submit]").click();
  await expect(inner.locator("#submits")).toHaveText("submits: 1");
  const src = await paneFrame(page).getAttribute("src");

  // A note change without a bump: the bar shows the new note; the frame is untouched.
  patchRoom(box, "07", { prototype: { note: "Three states, now with queued." } });
  await expect(pane(page).locator("[data-proto-note]")).toHaveText(
    "Three states, now with queued.",
  );
  await expect(paneFrame(page)).toHaveAttribute("src", src ?? "");
  await expect(inner.locator("#submits")).toHaveText("submits: 1");

  // A bump: the frame reloads at the new version on a fresh ticket, with its note.
  patchRoom(box, "07", { prototype: { version: 2, note: "Now four states." } });
  await expect(pane(page).locator("[data-proto-version]")).toHaveText("Prototype v2");
  await expect(pane(page).locator("[data-proto-note]")).toHaveText("Now four states.");
  await expect(paneFrame(page)).toHaveAttribute("data-proto-frame", "2");
  // A fresh ticket for v2: the spent v1 ticket never reaches the new frame.
  await expect
    .poll(async () => new URL((await paneFrame(page).getAttribute("src")) ?? "x:").pathname)
    .toBe(protoPath(2));
  expect(await paneFrame(page).getAttribute("src")).not.toBe(src);
  await expectListenerUrl(paneFrame(page), site, box.address, 2);
  await expect(inner.locator("#submits")).toHaveText("submits: 0");
});

// from test/seam2/26-prototype.spec.ts "Prototype feedback stages a chip and arrives in the Send"
test("Prototype feedback shows the room's notes, stages a chip and arrives in the Send", async ({
  page,
  site,
  box,
}) => {
  acceptDispatches(box.t3, 1);
  await openRoom(page, site, box, "07");
  const toggle = pane(page).locator("[data-feedback-toggle]");
  await expect(toggle).toHaveText("Feedback (1)");
  await toggle.click();
  const panel = feedback(page);
  await expect(panel).toHaveAttribute("aria-label", "Feedback on the Prototype");
  await expect(panel).toHaveAttribute("data-thread-variant", "panel");
  await expect(panel.locator("[data-feedback-entry]")).toHaveCount(1);
  await expect(panel.locator('[data-feedback-entry="agent"]')).toContainText("room-07");
  await expect(panel.locator('[data-feedback-entry="agent"] strong')).toHaveText("wrong");

  // The credential check: refused by the daemon, said here, the words kept.
  const input = panel.locator("[data-feedback-input]");
  await input.fill("the key is sk-livetoken1234567890");
  await panel.locator("[data-feedback-stage]").click();
  await expect(panel.locator("[data-feedback-refusal]")).toContainText("sk-");
  await expect(input).toHaveValue("the key is sk-livetoken1234567890");
  await expect(chips(page)).toHaveCount(0);

  await input.fill("Make the queued state louder.");
  await panel.locator("[data-feedback-stage]").click();
  await expect(chips(page)).toHaveText(["prototype note"]);
  await expect(input).toHaveValue("");
  await expect(panel.locator("[data-feedback-staged]")).toContainText(
    "Make the queued state louder.",
  );
  await expect(toggle).toHaveText("Feedback (2)");
  await expect
    .poll(() => storedStaged(box, "07")?.items?.proto)
    .toEqual(["Make the queued state louder."]);

  await expect(sendButton(page)).toHaveText("Send #1 (1 item)");
  await sendButton(page).click();
  await expect.poll(() => sendLog(box, "07").filter((l) => l.type === "send").length).toBe(1);
  const [line] = sendLog(box, "07").filter((l) => l.type === "send");
  expect(line?.actions).toEqual([
    { kind: "prototype-feedback", text: "Make the queued state louder." },
  ]);
  await expect.poll(() => dispatchedTo(box.t3, "07").length).toBe(1);
  await expect(chips(page)).toHaveCount(0);
});

// from test/seam2/26-prototype.spec.ts "the feedback side panel: opening focuses it, Escape closes it and returns focus to Feedback (n)"
test("the feedback side panel: opening moves the keyboard into it, Escape closes it and gives it back to Feedback (n)", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  const toggle = pane(page).locator("[data-feedback-toggle]");
  await toggle.click();
  await expect(feedback(page).locator("[data-feedback-input]")).toBeFocused();
  // K in the box is his words, not the next Card.
  await page.keyboard.type("k");
  await expect(card(page)).toHaveAttribute("data-card", "7.1");
  await page.keyboard.press("Escape");
  await expect(feedback(page)).toHaveCount(0);
  await expect(toggle).toBeFocused();
  // His draft is kept for the next opening.
  await toggle.click();
  await expect(feedback(page).locator("[data-feedback-input]")).toHaveValue("k");
});

// from test/seam2/26-prototype.spec.ts "full screen traps keys and returns focus: K never moves the Card behind it, even with focus on the body; Close returns to Full screen"
test("full screen keeps the keys: K never moves the Card behind it, even with focus on the body; Escape closes it", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  await expect(card(page)).toHaveAttribute("data-card", "7.1");
  const fullScreen = pane(page).locator("[data-proto-full]");
  await fullScreen.click();
  await expect(full(page)).toBeVisible();
  await page.keyboard.press("k");
  await expect(card(page)).toHaveAttribute("data-card", "7.1");
  // Nor with the focus dropped to the body while full screen is open.
  await page.evaluate("document.activeElement && document.activeElement.blur()");
  await page.keyboard.press("k");
  await page.keyboard.press("2");
  await expect(card(page)).toHaveAttribute("data-card", "7.1");
  await expect(chips(page)).toHaveCount(0);

  // Feedback over the full-screen Prototype, staged from there.
  await full(page).locator("[data-feedback-toggle]").click();
  const panel = full(page).locator("[data-feedback]");
  await expect(panel).toHaveAttribute("data-thread-variant", "overlay");
  await panel.locator("[data-feedback-input]").fill("Louder.");
  await panel.locator("[data-feedback-stage]").click();
  await expect(panel.locator("[data-feedback-staged]")).toContainText("Louder.");

  // Escape closes full screen and gives the keyboard back; then K moves the Card again.
  await page.keyboard.press("Escape");
  await expect(full(page)).toHaveCount(0);
  await expect(fullScreen).toBeFocused();
  await expect(chips(page)).toHaveText(["prototype note"]);
  await page.keyboard.press("k");
  await expect(card(page)).toHaveAttribute("data-card", "7.2");
});

// from test/seam2/26-prototype.spec.ts "when the click that opened full screen focused nothing (Mac Safari), Escape still returns focus to Full screen"
test("when the click that opened full screen focused nothing (Mac Safari), Escape still gives the keyboard back to Full screen", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  const fullScreen = pane(page).locator("[data-proto-full]");
  // A click with no focus move, as Safari on the Mac clicks a button.
  await page.evaluate("document.activeElement && document.activeElement.blur()");
  await fullScreen.dispatchEvent("click");
  await expect(full(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(full(page)).toHaveCount(0);
  await expect(fullScreen).toBeFocused();
});

// new: × on the feedback over full screen gives the keyboard to full screen's own Feedback (n)
test("closing the feedback over full screen gives the keyboard to full screen's Feedback (n)", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  await pane(page).locator("[data-proto-full]").click();
  const toggle = full(page).locator("[data-feedback-toggle]");
  await toggle.click();
  await expect(full(page).locator("[data-feedback-input]")).toBeFocused();
  await full(page).locator("[data-feedback-close]").click();
  await expect(full(page).locator("[data-feedback]")).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

// from test/seam2/26-prototype.spec.ts "at 390 px the Prototype is a labelled row opening full screen with a Feedback panel"
test("at 390 px the Prototype is a labelled row opening full screen with its Feedback panel, every control 44 px", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "07");
  await expect(pane(page)).toHaveCount(0);
  const row = page.locator("[data-proto-row]");
  await expect(row).toBeVisible();
  await expect(row.locator("[data-proto-label]")).toHaveText("AGENT-MADE · SANDBOXED");
  await expect(row.locator("[data-proto-version]")).toHaveText("Prototype v1");
  await expect(row).toContainText("Three states.");
  expect((await row.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
  // The row sits above the dots.
  const rowBox = await row.boundingBox();
  const dotsBox = await page.locator("[data-room-dots]").boundingBox();
  if (rowBox !== null && dotsBox !== null) {
    expect(rowBox.y + rowBox.height).toBeLessThanOrEqual(dotsBox.y);
  }

  await row.click();
  await expect(full(page)).toBeVisible();
  await expectPinned(fullFrame(page));
  await expect(full(page).locator("[data-proto-question]")).toHaveText(
    "How does the Send button read?",
  );
  await expectNewTab(page, full(page), 1);
  await full(page).locator("[data-feedback-toggle]").click();
  const panel = full(page).locator("[data-feedback]");
  await expect(panel).toBeVisible();
  await expectTouchSized(full(page));
  await panel.locator("[data-feedback-input]").fill("Bigger tap target.");
  await panel.locator("[data-feedback-stage]").click();
  await expect.poll(() => storedStaged(box, "07")?.items?.proto).toEqual(["Bigger tap target."]);

  // Close returns the keyboard to the row; the note is a chip in the dock.
  await full(page).locator("[data-proto-close]").click();
  await expect(full(page)).toHaveCount(0);
  await expect(row).toBeFocused();
  await expect(chips(page)).toHaveText(["prototype note"]);
  expect(await page.evaluate("document.documentElement.scrollWidth")).toBeLessThanOrEqual(390);
});

// from test/seam2/26-prototype.spec.ts "at 390 px the row and full screen follow the version"
test("at 390 px the row and full screen follow the version: a bump shows the new version and reloads the frame", async ({
  page,
  site,
  box,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openRoom(page, site, box, "07");
  const row = page.locator("[data-proto-row]");
  await row.click();
  const inner = page.frameLocator("[data-proto-fullscreen] iframe[data-proto-frame]");
  await inner.locator("button[type=submit]").click();
  await expect(inner.locator("#submits")).toHaveText("submits: 1");
  patchRoom(box, "07", { prototype: { note: "Louder queued state." } });
  await expect(row).toContainText("Louder queued state.");
  await expect(inner.locator("#submits")).toHaveText("submits: 1");

  patchRoom(box, "07", { prototype: { version: 2, note: "Now four states." } });
  await expect(full(page).locator("[data-proto-version]")).toHaveText("Prototype v2");
  await expect(fullFrame(page)).toHaveAttribute("data-proto-frame", "2");
  await expect(inner.locator("#submits")).toHaveText("submits: 0");
  await full(page).locator("[data-proto-close]").click();
  await expect(row.locator("[data-proto-version]")).toHaveText("Prototype v2");
  await expect(row).toContainText("Now four states.");
});

// new: an Offline environment has no ticket to ask (VW-4)
test("while the Environment is offline the pane says the Prototype loads once it is back", async ({
  page,
  site,
  box,
}) => {
  await openRoom(page, site, box, "07");
  await expect(paneFrame(page)).toHaveCount(1);
  await box.stop();
  await expect(page.locator("[data-room-offline]")).toBeVisible();
  await expect(pane(page).locator('[data-proto-missing="offline"]')).toHaveText(
    "The Prototype loads once its Environment is back.",
  );
  await expect(pane(page).locator("[data-proto-newtab]")).toBeDisabled();
});
