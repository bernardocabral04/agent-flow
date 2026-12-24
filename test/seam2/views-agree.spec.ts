// Seam 2, ticket 80: the views agree (spec "Seam 2"; ADR 0028, 0031; CONTEXT
// "Requires attention"; VW-5, CHIP-16, BAN-9). One model, the daemon's, is
// what every view shows: the same items, in the same order, on home's cards,
// the effort page's Status band and
// graph, the room's strip, the phone's header, and `agent-flow show`; the
// same state words on the graph's node, its detail, the phone's list, the
// Sidebar's room rows and `show`; the same Banners in the same order on the
// effort page and in `show`; the same Environment chip on every card, page,
// room. Then a change reaches every view together. Next for you left the API
// and the Sidebar (ticket 22): home serves none, and the Sidebar lists none.
//
// Against the cross-view world (`fixtures/cross-view/world.ts`): the box's
// effort waits on rooms 04, 05 (offline) and 06 and on main's ask 1; the
// Mac's on room 03, the longest wait of all.
//
// Ported from matt-board's `test/seam2/27-views-agree.spec.ts`; each ported
// test names its origin. Changed in agent-flow: home is efforts first (ADR
// 0028), so the Requires-attention table and the phone's next item give way
// to each card's own items; the hard
// stops are main's asks; `show` prints text lines, not JSON; the phone's
// list opens a node's detail in place of linking its Document. Not ported:
// the re-spawned room's link (a room is its ticket's here, ADR 0034), the
// legend words (`graph.spec.ts`).
//
// Every element is found by its `data-*` attribute; a chip by its own
// (`data-environment-chip`, `data-node-state`, `data-needs-you`; CHIP-16), a
// Banner by `data-banner` (BAN-9).

import type { Page, Response } from "@playwright/test";
import type { AttentionItem } from "../../web/src/generated/AttentionItem.ts";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import type { Home } from "../../web/src/generated/Home.ts";
import type { TicketNode } from "../../web/src/generated/TicketNode.ts";
import { BANNER_TITLES } from "../../web/src/generated/words.ts";
import { BOX, expect, MAC, openPaired, type TestEnvironment, test } from "./fixture.ts";
import {
  CROSS,
  crossWorld,
  logSend,
  openCross,
  PATHS,
  patchRoom,
  REMOTE,
  settled,
  writeStatus,
} from "./fixtures/cross-view/world.ts";

const world = crossWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box }, macOptions: { state: world.mac } });

/** The items across both Environments, longest wait first (the world's `WAITED`). */
const ORDER = [
  `${MAC}/${REMOTE}/room/03`,
  `${BOX}/${CROSS}/room/05`,
  `${BOX}/${CROSS}/ask/1`,
  `${BOX}/${CROSS}/room/04`,
  `${BOX}/${CROSS}/room/06`,
];

/** The first 200 body `page` reads from `url`; a body the page navigated away from is skipped. */
async function served<T>(page: Page, url: string): Promise<T> {
  let body: T | undefined;
  await page.waitForResponse(async (r: Response) => {
    if (r.url() !== url || r.request().method() !== "GET" || r.status() !== 200) return false;
    try {
      body = (await r.json()) as T;
      return true;
    } catch (error) {
      if (String(error).includes("No resource with given identifier found")) return false;
      throw error;
    }
  });
  if (body === undefined) throw new Error(`${url}: no body`);
  return body;
}

/** An attribute of every match, in the page's order: one read, so always inside `expect.poll`. */
function attrs(page: Page, selector: string, name: string): Promise<(string | null)[]> {
  return page
    .locator(selector)
    .evaluateAll(
      (els, n) =>
        els.map((el) =>
          (el as unknown as { getAttribute(a: string): string | null }).getAttribute(n),
        ),
      name,
    );
}

/** What `show` prints for `effort`, line by line. */
function show(environment: TestEnvironment, effort: string): string[] {
  const ran = environment.run(["show", effort]);
  expect(ran.code, ran.stderr).toBe(0);
  return ran.stdout.split("\n").filter((line) => line !== "");
}

/** The `<what>: ` lines of a `show`, without their key. */
const linesOf = (shown: readonly string[], what: string): string[] =>
  shown.filter((line) => line.startsWith(`${what}: `)).map((line) => line.slice(what.length + 2));

/** How `show` opens an item's line (`snapshot.rs`'s `attention_text`). */
function showHead(item: AttentionItem): string {
  switch (item.subject.kind) {
    case "room":
      return `Room ${item.subject.room.label} · `;
    case "ask":
      return `Main asks: ask ${item.subject.ask}, `;
    default:
      throw new Error(`no ${item.subject.kind} item in this world`);
  }
}

/** The ticket nodes of a model. */
const tickets = (model: EffortModel): TicketNode[] =>
  model.nodes.filter((n): n is Extract<typeof n, { type: "ticket" }> => n.type === "ticket");

const sidebar = (page: Page) => page.locator("[data-sidebar]");
const statusItems = '[data-status-cell="attention"] [data-attention]';
/** The graph's nodes that say "needs you", by id, sorted. */
async function needsYou(page: Page, within: string): Promise<string[]> {
  const ids = await page
    .locator(`${within} [data-node]`)
    .filter({ has: page.locator("[data-needs-you]") })
    .evaluateAll((els) =>
      els.map((el) =>
        (el as unknown as { getAttribute(a: string): string | null }).getAttribute("data-node"),
      ),
    );
  return (ids as string[]).sort();
}

// from matt-board test/seam2/27-views-agree.spec.ts ("one attention set: the graph, the Status band, the strip, home, the phone's next item and Also waiting, and the Sidebar agree")
test("one set of items: home's cards, the Status band, the graph, the room's strip and `show` agree, and the Sidebar lists none", async ({
  page,
  site,
  box,
  mac,
}) => {
  const homes = Promise.all([
    served<Home>(page, `${box.address}/api/home`),
    served<Home>(page, `${mac.address}/api/home`),
  ]);
  await openCross(page, site, box, mac, PATHS.home);
  const [boxHome, macHome] = await homes;
  expect(boxHome).not.toHaveProperty("nextForYou");
  expect(macHome).not.toHaveProperty("nextForYou");
  const boxItems = boxHome.efforts.flatMap((card) => card.waiting);
  const all = [
    ...boxItems.map((item) => ({ environment: BOX, item })),
    ...macHome.efforts.flatMap((card) => card.waiting).map((item) => ({ environment: MAC, item })),
  ].sort((a, b) => a.item.since - b.item.since);
  expect(all.map(({ environment, item }) => `${environment}/${item.id}`)).toEqual(ORDER);

  // Home: each card holds its own items, longest waiting first.
  await expect(page.locator("[data-home-item]")).toHaveCount(ORDER.length);
  await expect
    .poll(() =>
      attrs(page, `[data-home-effort="${BOX}/${CROSS}"] [data-home-item]`, "data-home-item"),
    )
    .toEqual(ORDER.filter((id) => id.startsWith(`${BOX}/`)));
  await expect
    .poll(() =>
      attrs(page, `[data-home-effort="${MAC}/${REMOTE}"] [data-home-item]`, "data-home-item"),
    )
    .toEqual(ORDER.filter((id) => id.startsWith(`${MAC}/`)));
  const cross = boxHome.efforts.find((card) => card.effort === CROSS);
  expect(cross?.waiting.map((item) => item.id)).toEqual(boxItems.map((item) => item.id));

  // The Sidebar lists no items; each effort counts its own.
  await expect(sidebar(page).locator("[data-next-for-you], [data-next-item]")).toHaveCount(0);
  await expect(
    sidebar(page).locator(`[data-sidebar-effort="${BOX}/${CROSS}"] [data-count]`),
  ).toHaveAttribute("data-count", "4");
  await expect(
    sidebar(page).locator(`[data-sidebar-effort="${MAC}/${REMOTE}"] [data-count]`),
  ).toHaveAttribute("data-count", "1");

  // The effort page: the Status band lists the effort's items in the same order; the graph marks their nodes.
  const effortModel = served<EffortModel>(page, `${box.address}/api/efforts/${CROSS}`);
  await page.locator(`[data-home-open][href="${PATHS.effort}"]`).click();
  const model = await effortModel;
  expect(model.attention.map((item) => item.id)).toEqual(boxItems.map((i) => i.id));
  await expect(page.locator('[data-status-cell="attention"] h2 [data-count]')).toHaveAttribute(
    "data-count",
    String(model.attention.length),
  );
  await expect
    .poll(() => attrs(page, statusItems, "data-attention"))
    .toEqual(model.attention.map((item) => item.id));
  await expect
    .poll(() => needsYou(page, "[data-effort-graph]"))
    .toEqual(["build:01", "decision:04", "decision:05", "decision:06"]);

  // The room's strip: every other item of this Environment counts; the jump is this effort's next item (room 05).
  await page.locator(`[data-sidebar-room="04"]`).click();
  await expect(page.locator("[data-strip-count]")).toHaveText(
    `${boxItems.length - 1} more require attention`,
  );
  await expect(page.locator("[data-strip-jump]")).toHaveAttribute("href", PATHS.room("05"));

  // `show`: the same items in the same order.
  const shown = linesOf(show(box, CROSS), "attention");
  expect(shown).toHaveLength(model.attention.length);
  model.attention.forEach((item, i) => {
    expect(shown[i], `show's item ${i + 1}`).toMatch(
      new RegExp(`^${showHead(item).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`),
    );
  });
});

// from matt-board test/seam2/27-views-agree.spec.ts ("a node's one state word: the graph node, its detail, the phone's list and `matt-board show` agree, and a waiting room says needs you")
test("a node's one state: the graph's node, its detail, the Sidebar's room rows and `show` agree", async ({
  page,
  site,
  box,
  mac,
}) => {
  const effortModel = served<EffortModel>(page, `${box.address}/api/efforts/${CROSS}`);
  await openCross(page, site, box, mac, PATHS.effort);
  const model = await effortModel;
  const nodes = tickets(model);
  expect(nodes.map((t) => t.id).sort()).toEqual([
    "build:01",
    "decision:04",
    "decision:05",
    "decision:06",
    "decision:07",
  ]);
  const shown = linesOf(show(box, CROSS), "ticket");

  for (const t of nodes) {
    const node = page.locator(`[data-effort-graph] [data-node="${t.id}"]`);
    // The graph's node: its words, titled with the model's state text.
    await expect(node.locator("[data-node-words]"), `graph ${t.id}`).toHaveAttribute(
      "title",
      t.stateText,
    );
    await expect(node.locator("[data-needs-you]"), `graph ${t.id} needs you`).toHaveCount(
      t.needsYou ? 1 : 0,
    );
    // Its detail: the state chip reads the same text.
    await node.locator("[data-node-body]").press("Enter");
    const detail = page.locator(`[data-node-detail="${t.id}"]`);
    await expect(detail.locator('[data-detail-field="state"] [data-node-state]')).toHaveText(
      t.stateText,
    );
    await expect(detail.locator('[data-detail-field="state"] [data-node-state]')).toHaveAttribute(
      "data-node-state",
      t.stateWord,
    );
    // `show`: `<label> · <title> · <state text>`.
    expect(
      shown.some((line) => line.startsWith(`${t.label} · ${t.title} · ${t.stateText}`)),
      `show ${t.label}: ${shown.join(" | ")}`,
    ).toBe(true);
  }
  // A waiting room's ticket needs Bernardo, everywhere: in the Sidebar its
  // room row's amber dot, named by the node's state text (CHIP-17).
  for (const nn of ["04", "05", "06"]) {
    const t = nodes.find((n) => n.id === `decision:${nn}`);
    expect(t?.needsYou, `decision:${nn}`).toBe(true);
    const dot = sidebar(page).locator(`[data-sidebar-room="${nn}"] [data-dot]`);
    await expect(dot).toHaveAccessibleName(t?.stateText ?? "");
    await expect(dot).toHaveAttribute("data-dot", "waiting");
  }
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  // from matt-board test/seam2/27-views-agree.spec.ts (its phone half: "the phone's next item and Also waiting")
  test("the header has no count; the list's nodes say the same states as the Mac's graph", async ({
    page,
    site,
    box,
    mac,
  }) => {
    const effortModel = served<EffortModel>(page, `${box.address}/api/efforts/${CROSS}`);
    await openCross(page, site, box, mac, PATHS.effort);
    const model = await effortModel;
    // Next for you's count and jump left the header (ticket 22).
    await expect(page.locator("[data-appbar]")).toBeVisible();
    await expect(page.locator("[data-next-for-you-count]")).toHaveCount(0);
    await expect
      .poll(() => needsYou(page, "[data-graph-phone]"))
      .toEqual(["build:01", "decision:04", "decision:05", "decision:06"]);
    for (const t of tickets(model)) {
      await expect(
        page.locator(`[data-graph-phone] [data-node="${t.id}"] [data-node-words]`),
        `phone ${t.id}`,
      ).toHaveAttribute("title", t.stateText);
    }
    await expect(page.locator(statusItems)).toHaveCount(model.attention.length);
  });
});

// new: BAN-9 (Seam 2 selects `[data-banner]` and asserts the stacking order); `show` prints one line per Banner (BAN-7)
test("the Banners: the effort page stacks the model's Banners in its order, and `show` lists the same", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.effort);
  await expect(page.locator('[data-banner="main-down"]')).toBeVisible();
  // The daemon serves Harness unverified once its reach has read T3's descriptor: read the model the page shows now.
  const effortModel = served<EffortModel>(page, `${box.address}/api/efforts/${CROSS}`);
  await page.reload();
  const model = await effortModel;
  expect(model.banners.length).toBeGreaterThan(0);
  expect(model.banners[0]?.kind).toBe("main-down");
  await expect(page.locator('[data-view="effort"] [data-banner]')).toHaveCount(
    model.banners.length,
  );
  await expect
    .poll(() => attrs(page, '[data-view="effort"] [data-banner]', "data-banner"))
    .toEqual(model.banners.map((b) => b.kind));
  const shown = linesOf(show(box, CROSS), "banner");
  expect(shown.map((line) => line.split(" · ")[0])).toEqual(
    model.banners.map((b) => BANNER_TITLES[b.kind]),
  );
});

test.describe("the Environment chip", () => {
  // new: ADR 0031 ("on its card, on its page, in its rooms"); CHIP-16
  test("names each effort's Environment on its home card", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.home);
    await expect(page.locator("[data-home-item]")).toHaveCount(ORDER.length);
    for (const [environment, effort, name] of [
      [BOX, CROSS, box.name],
      [MAC, REMOTE, mac.name],
    ] as const) {
      const chip = page.locator(
        `[data-home-effort="${environment}/${effort}"] [data-environment-chip]`,
      );
      await expect(chip).toHaveAttribute("data-environment-chip", environment);
      await expect(chip).toHaveText(name);
    }
  });

  // new: ADR 0031, the Chip on the effort's page. Asserts only that the Chip
  // is drawn, the finding's one fault: its text is the shared EnvironmentChip's,
  // held by the cards above.
  test("names the effort's Environment on its page", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.effort);
    await settled(page, "effort");
    const chip = page.locator(`[data-view="effort"] [data-environment-chip="${BOX}"]`);
    await expect(chip).toHaveCount(1, { timeout: 5_000 });
  });

  // new: ADR 0031, the Chip in its rooms. Asserts only that the Chip is drawn,
  // the finding's one fault (its text: see above).
  test("names the room's Environment in the room", async ({ page, site, box, mac }) => {
    await openCross(page, site, box, mac, PATHS.remoteRoom);
    await settled(page, "remoteRoom");
    const chip = page.locator(`[data-room-header] [data-environment-chip="${MAC}"]`);
    await expect(chip).toHaveCount(1, { timeout: 5_000 });
  });
});

// from matt-board test/seam2/27-views-agree.spec.ts ("… every view drops the queued item together")
test("a change reaches every view together: room 04 working leaves home, the Sidebar's Count, the Status band, the graph, the strip and `show`", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.home);
  const item = `${BOX}/${CROSS}/room/04`;
  await expect(page.locator(`[data-home-item="${item}"]`)).toBeVisible();
  const effort = await page.context().newPage();
  await openPaired(effort, site, PATHS.effort, [box, mac]);
  await expect(effort.locator(`${statusItems}[data-attention="${CROSS}/room/04"]`)).toBeVisible();
  const room = await page.context().newPage();
  await openPaired(room, site, PATHS.room("06"), [box, mac]);
  await expect(room.locator("[data-strip-count]")).toHaveText("3 more require attention");

  // Room 04 takes Bernardo's answers and works.
  patchRoom(box, "04", { status: "working" });

  await expect(page.locator(`[data-home-item="${item}"]`)).toHaveCount(0);
  await expect(
    page.locator(`[data-sidebar] [data-sidebar-effort="${BOX}/${CROSS}"] [data-count]`),
  ).toHaveAttribute("data-count", "3");
  await expect(effort.locator(`${statusItems}[data-attention="${CROSS}/room/04"]`)).toHaveCount(0);
  await expect
    .poll(() => needsYou(effort, "[data-effort-graph]"))
    .toEqual(["build:01", "decision:05", "decision:06"]);
  await expect(room.locator("[data-strip-count]")).toHaveText("2 more require attention");
  expect(linesOf(show(box, CROSS), "attention").some((line) => line.startsWith("Room 04 · "))).toBe(
    false,
  );
});

// New in agent-flow (ADR 0046; CHIP-17; user story 78): a Send of Bernardo's
// the room has not handled leaves every "needs you" of that room. Room 05 is
// offline, so the Send stays queued.
test("an outstanding Send: the room's node works in blue with Send queued, and no view says needs you of it", async ({
  page,
  site,
  box,
  mac,
}) => {
  await openCross(page, site, box, mac, PATHS.home);
  const item = `${BOX}/${CROSS}/room/05`;
  await expect(page.locator(`[data-home-item="${item}"]`)).toBeVisible();
  const effort = await page.context().newPage();
  await openPaired(effort, site, PATHS.effort, [box, mac]);
  const node = effort.locator('[data-effort-graph] [data-node="decision:05"]');
  await expect(node).toHaveAttribute("data-phase", "waiting");

  logSend(box, "05", 1, "5.1");

  // The graph: working, the blue edge (never amber), its word, no "needs you".
  await expect(node).toHaveAttribute("data-phase", "working");
  await expect(node.locator("[data-node-words]")).toHaveAttribute("title", "Send queued");
  await expect(node.locator("[data-needs-you]")).toHaveCount(0);
  /** The node's edge as `working`, `needs` or something else, once its border settles. */
  const edgeOf = () =>
    node.evaluate((el) => {
      const view = globalThis as unknown as {
        getComputedStyle(el: unknown): { borderTopColor: string; color: string };
      };
      const doc = (globalThis as unknown as { document: { createElement(t: string): unknown } })
        .document;
      const probe = doc.createElement("span") as { style: { color: string }; remove(): void };
      const colour = (name: string): string => {
        probe.style.color = `var(${name})`;
        (el as unknown as { append(c: unknown): void }).append(probe);
        const got = view.getComputedStyle(probe).color;
        probe.remove();
        return got;
      };
      const edge = view.getComputedStyle(el).borderTopColor;
      return edge === colour("--working-fill")
        ? "working"
        : edge === colour("--needs-fill")
          ? "needs"
          : edge;
    });
  await expect.poll(edgeOf).toBe("working");
  // Its word is said in the working blue too (ADR 0046).
  const wordIsBlue = () =>
    node.locator("[data-node-state]").evaluate((el) => {
      const view = globalThis as unknown as {
        getComputedStyle(el: unknown): { color: string };
      };
      const doc = (globalThis as unknown as { document: { createElement(t: string): unknown } })
        .document;
      const probe = doc.createElement("span") as { style: { color: string }; remove(): void };
      probe.style.color = "var(--working-text)";
      (el as unknown as { append(c: unknown): void }).append(probe);
      const blue = view.getComputedStyle(probe).color;
      probe.remove();
      return view.getComputedStyle(el).color === blue;
    });
  await expect(node.locator("[data-node-state]")).toHaveText("Send queued");
  await expect(node.locator("[data-node-state]")).toHaveAttribute("data-node-send", "");
  await expect.poll(wordIsBlue).toBe(true);
  await expect
    .poll(() => needsYou(effort, "[data-effort-graph]"))
    .toEqual(["build:01", "decision:04", "decision:06"]);
  await node.locator("[data-node-body]").press("Enter");
  await expect(
    effort.locator(
      '[data-node-detail="decision:05"] [data-detail-field="state"] [data-node-state]',
    ),
  ).toHaveAttribute("data-node-state", "Send queued");
  await expect(effort.locator(`${statusItems}[data-attention="${CROSS}/room/05"]`)).toHaveCount(0);

  // Home and the Sidebar: its item leaves, the Count drops by one, its row needs nothing.
  await expect(page.locator(`[data-home-item="${item}"]`)).toHaveCount(0);
  await expect(
    page.locator(`[data-sidebar] [data-sidebar-effort="${BOX}/${CROSS}"] [data-count]`),
  ).toHaveAttribute("data-count", "3");
  const dot = effort.locator('[data-sidebar] [data-sidebar-room="05"] [data-dot]');
  await expect(dot).toHaveAttribute("data-dot", "sent");
  await expect(dot).toHaveAccessibleName("Send queued");
  // `show` says the same.
  const shown = show(box, CROSS);
  expect(linesOf(shown, "attention").some((line) => line.startsWith("Room 05 · "))).toBe(false);
  expect(
    linesOf(shown, "ticket").some((line) => line.startsWith("05 · Which transport? · Send queued")),
    linesOf(shown, "ticket").join(" | "),
  ).toBe(true);
});

// from matt-board test/seam2/27-views-agree.spec.ts ("a ticket with no room opens the same Document page from the phone's list as from the graph's node detail")
test("a ticket with no room links the same Document from the graph's node detail as from the phone's list", async ({
  page,
  site,
  box,
  mac,
  browser,
}, testInfo) => {
  await openCross(page, site, box, mac, PATHS.effort);
  await page.locator('[data-effort-graph] [data-node="decision:07"] [data-node-body]').click();
  const link = page.locator('[data-node-detail="decision:07"] [data-document]');
  await expect(link).toHaveCount(1);
  const href = await link.getAttribute("href");
  if (href === null) throw new Error("ticket 07's Document has no link");
  // A ticket with a room links its room too.
  await page.locator('[data-effort-graph] [data-node="decision:04"] [data-node-body]').click();
  await expect(
    page.locator('[data-node-detail="decision:04"] [data-room-link="04"]'),
  ).toHaveAttribute("href", PATHS.room("04"));

  const phone = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
    colorScheme: testInfo.project.use.colorScheme,
  });
  try {
    const p = await phone.newPage();
    await openCross(p, site, box, mac, PATHS.effort);
    await p.locator('[data-graph-phone] [data-node="decision:07"] [data-node-body]').tap();
    const phoneLink = p.locator('[data-node-detail="decision:07"] [data-document]');
    await expect(phoneLink).toHaveAttribute("href", href);
    await phoneLink.tap();
    await expect(p).toHaveURL(`${site}${href}`);
    await expect(p.locator("[data-document-article]")).toContainText("Which clock?");
  } finally {
    await phone.close();
  }
});

// from matt-board test/seam2/27-views-agree.spec.ts ("several hard stops: one row each naming its ticket, in every view; each ticket reads needs you; closing one leaves the others")
test("two hard stops: one row each in every view, each naming its ticket; closing one leaves the other", async ({
  page,
  site,
  box,
  mac,
}) => {
  writeStatus(box, {
    verb: "ask-open",
    kind: "hard-stop",
    ticket: "decision:07",
    card: {
      title: "Which clock?",
      body: "The scheduler needs one.",
      options: [
        { letter: "A", text: "UTC" },
        { letter: "B", text: "Local time" },
      ],
    },
  });
  const asks = [`${CROSS}/ask/1`, `${CROSS}/ask/2`];
  const askItems = async (p: Page, selector: string, name: string) =>
    (await attrs(p, selector, name)).filter((id) => id?.includes("/ask/"));

  await openCross(page, site, box, mac, PATHS.effort);
  // Main asks you: one each, naming the ticket it stops.
  await expect(page.locator('[data-ask="1"] [data-ask-stops]')).toHaveText("stops build:01");
  await expect(page.locator('[data-ask="2"] [data-ask-stops]')).toHaveText("stops decision:07");
  // The Status band: one row each; each stopped ticket needs Bernardo.
  await expect.poll(() => askItems(page, statusItems, "data-attention")).toEqual(asks);
  await expect
    .poll(() => needsYou(page, "[data-effort-graph]"))
    .toEqual(["build:01", "decision:04", "decision:05", "decision:06", "decision:07"]);
  // Home: the same rows; the Sidebar lists none.
  const home = await page.context().newPage();
  await openPaired(home, site, PATHS.home, [box, mac]);
  await expect
    .poll(() =>
      askItems(home, `[data-home-effort="${BOX}/${CROSS}"] [data-home-item]`, "data-home-item"),
    )
    .toEqual(asks.map((id) => `${BOX}/${id}`));
  await expect(home.locator("[data-sidebar] [data-next-item]")).toHaveCount(0);
  // `show`: both asks open, both items.
  const before = show(box, CROSS);
  expect(linesOf(before, "ask").filter((line) => line.includes(" · open · "))).toHaveLength(2);
  expect(
    linesOf(before, "attention").filter((line) => line.startsWith("Main asks: ")),
  ).toHaveLength(2);

  // Main records ask 1's answer: its row goes from every view, ask 2's stays.
  writeStatus(box, {
    verb: "ask-closed",
    ask: 1,
    answer: { kind: "text", text: "eu-west" },
    via: { kind: "conversation" },
  });
  await expect.poll(() => askItems(page, statusItems, "data-attention")).toEqual([asks[1]]);
  await expect
    .poll(() =>
      askItems(home, `[data-home-effort="${BOX}/${CROSS}"] [data-home-item]`, "data-home-item"),
    )
    .toEqual([`${BOX}/${asks[1]}`]);
  await expect
    .poll(() => needsYou(page, "[data-effort-graph]"))
    .toEqual(["decision:04", "decision:05", "decision:06", "decision:07"]);
  const after = linesOf(show(box, CROSS), "attention").filter((line) =>
    line.startsWith("Main asks: "),
  );
  expect(after).toHaveLength(1);
  expect(after[0]).toMatch(/^Main asks: ask 2, /);
});
