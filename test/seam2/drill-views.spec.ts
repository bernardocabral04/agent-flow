// Seam 2, ticket 73: the drill on the graph (spec "The effort page", "The
// drill's rows"; stories 55, 58, 61; ADR 0019, 0033; CHIP-4, CHIP-6, CHIP-8,
// CHIP-16), against the box's test daemon serving real journals
// (`fixtures/graph/world.ts`), in both colour schemes: the diagnosis chip on
// a ticket's node and the drill's whole row in its detail; under the
// Scrubber, what main's drill record says, with no age and no action; none
// of it on a broken node.
//
// The live rows are the daemon's own: its watchdog (ticket 62) runs the
// drill over the live world's efforts once main is linked on the fake T3,
// and keeps them in `watchdog.json`; nothing here writes a row.
//
// Ported from matt-board's `test/seam2/39-drill-views.spec.ts`. Not ported
// here: main's live line (ticket 72's), the Drill late Banner and its rows
// (tickets 72 and 62), and the age ticking on the page's clock (an age is
// read on the serving daemon's clock, `model.at`, at each compile).
//
// Every element is found by its `data-*` attribute: a node by `data-node`,
// its diagnosis chip by `data-diagnosis` and its queued reason by
// `data-queued` (CHIP-16), the detail's drill row by `data-drill-row` and
// `data-drill-subject`, its fields by `data-detail-field`.

import type { Page } from "@playwright/test";
import type { DrillRowView } from "../../web/src/generated/DrillRowView.ts";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import { QUEUED_REASON_WORDS } from "../../web/src/generated/words.ts";
import { ageText } from "../../web/src/ui/time.ts";
import { BOX, expect, openPaired, type TestEnvironment, test } from "./fixture.ts";
import { detail, field, graph, nodeEl, openEffort, openNode } from "./fixtures/graph/graph.ts";
import {
  ASK,
  BROKEN,
  brokenDrilled,
  CAP,
  graphWorld,
  idleThread,
  liveWorld,
  OVERLAP,
  REPLAY,
  reachAnswers,
  SLOT,
  STALLED_REASON,
} from "./fixtures/graph/world.ts";

// A time as the page prints it (`timeText`): `14:02` on the page's today,
// `13 Dec 14:02` on another day. The world is stamped from now, so a moment
// shown here is yesterday's just after local midnight.
const CLOCK = String.raw`(?:\d{1,2} [A-Z][a-z]{2,3} )?\d{2}:\d{2}`;

const world = graphWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });

/** The detail's drill row for ticket `id` (its own, not its Reviewer's `reviewer:<id>`). */
const drillRow = (page: Page, id: string) =>
  detail(page).locator(`[data-drill-row][data-drill-subject="${id}"]`);

// from matt-board test/seam2/39-drill-views.spec.ts ("the chip shows its diagnosis and age on the node, in the detail …") and 47-drill-replays (scrubbed rows)
test("under the Scrubber the node shows main's recorded diagnosis with no age, and its detail the row as main recorded it; live shows none", async ({
  page,
  site,
  box,
}) => {
  const live = await openEffort(page, site, box, REPLAY);
  // Live: no watchdog row for B1 here, so no chip.
  expect(live.nodes.find((n) => n.type === "ticket" && n.id === "build:01")).toMatchObject({
    drill: null,
  });
  await expect(nodeEl(page, "build:01")).toBeVisible();
  await expect(graph(page).locator("[data-diagnosis]")).toHaveCount(0);

  const moment = await openEffort(page, site, box, REPLAY, world.replayEarly);
  const row = moment.nodes.find((n) => n.type === "ticket" && n.id === "build:01");
  expect(row?.type === "ticket" ? row.drill?.recordedAt : null).not.toBeNull();
  const chip = nodeEl(page, "build:01").locator("[data-diagnosis]");
  await expect(chip).toHaveText("STALLED");
  await expect(chip).toHaveAttribute("data-diagnosis", "STALLED");
  await expect(chip).toHaveClass(/\bnode-chip\b/);
  await expect(chip).toHaveAttribute("title", new RegExp(STALLED_REASON));

  await openNode(page, "build:01");
  await expect(drillRow(page, "build:01")).toHaveAttribute("data-drill-row", "STALLED");
  await expect(drillRow(page, "build:01").locator("[data-drill-heading]")).toHaveText(
    new RegExp(`^Drill · as main recorded it at ${CLOCK}$`),
  );
  await expect(drillRow(page, "build:01").locator("[data-diagnosis]")).toHaveText("STALLED");
  await expect(drillRow(page, "build:01").locator('[data-detail-field="ladder"]')).toHaveText(
    "rung 1",
  );
  await expect(drillRow(page, "build:01").locator("[data-drill-reason]")).toHaveText(
    STALLED_REASON,
  );
  // Scrubbed, a row asks main for nothing: no action.
  await expect(drillRow(page, "build:01").locator("[data-drill-action]")).toHaveCount(0);
});

// from matt-board test/seam2/39-drill-views.spec.ts ("a broken node shows no chip …; its detail still shows the drill's row, the diagnosis as a word and no chip")
test("a broken node shows no drill chip, and its detail shows the row with the diagnosis as a word", async ({
  page,
  site,
  box,
}) => {
  await openEffort(page, site, box, BROKEN, brokenDrilled(world.now));
  const node = nodeEl(page, "build:01");
  await expect(node.locator("[data-broken]")).toBeVisible();
  await expect(node.locator("[data-diagnosis]")).toHaveCount(0);
  await openNode(page, "build:01");
  await expect(drillRow(page, "build:01")).toHaveAttribute("data-drill-row", "STALLED");
  await expect(drillRow(page, "build:01").locator("[data-diagnosis-word]")).toHaveText("STALLED");
  await expect(drillRow(page, "build:01").locator("[data-diagnosis]")).toHaveCount(0);
  await expect(drillRow(page, "build:01").locator("[data-drill-reason]")).toHaveText(
    STALLED_REASON,
  );
});

// ---------------------------------------------------------------------------
// Live: the daemon's own rows, through its watchdog.

test.describe("the live drill", () => {
  const live = liveWorld();
  test.afterAll(() => live.dispose());
  test.use({ boxOptions: { state: live.box } });

  /**
   * Shows every main and lane of the live world idle on the fake T3, once the
   * box reaches T3 (main linked: the watchdog drills), then opens `effort`'s
   * page. Answers a reader of the latest body the page was served.
   */
  async function openLive(
    page: Page,
    site: string,
    box: TestEnvironment,
    effort: string,
  ): Promise<() => EffortModel> {
    await reachAnswers(box);
    for (const thread of live.threads) box.t3.setThread(idleThread(thread));
    let latest: EffortModel | undefined;
    page.on("response", async (r) => {
      if (r.url() !== `${box.address}/api/efforts/${effort}` || r.status() !== 200) return;
      latest = (await r.json().catch(() => undefined)) ?? latest;
    });
    await openPaired(page, site, `/e/${BOX}/${effort}`, [box]);
    return () => {
      if (latest === undefined) throw new Error(`${effort}: no body served yet`);
      return latest;
    };
  }

  /** The row the latest body served for ticket `id`. */
  function rowOf(model: EffortModel, id: string): DrillRowView | null {
    const node = model.nodes.find((n) => n.type === "ticket" && n.id === id);
    return node?.type === "ticket" ? node.drill : null;
  }

  // new: story 55, ADR 0033 (the OpenAI lane slot, in the chip and the detail)
  test("a ticket pinned to OpenAI while another OpenAI lane runs shows the OpenAI lane slot in its chip and its detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openLive(page, site, box, SLOT);
    const chip = nodeEl(page, "build:02").locator("[data-queued]");
    await expect(chip).toHaveAttribute("data-queued", "openai-slot");
    await expect(chip).toHaveText(QUEUED_REASON_WORDS["openai-slot"]);
    await expect(chip).toHaveClass(/\bnode-chip\b/);
    const row = rowOf(model(), "build:02");
    expect(row).toMatchObject({ diagnosis: "QUEUED", queued: "openai-slot", recordedAt: null });
    // Queued work asks main for nothing yet: no diagnosis chip, only its reason.
    await expect(nodeEl(page, "build:02").locator("[data-diagnosis]")).toHaveCount(0);

    await openNode(page, "build:02");
    await expect(drillRow(page, "build:02")).toHaveAttribute("data-drill-row", "QUEUED");
    await expect(drillRow(page, "build:02").locator("[data-queued]")).toHaveText(
      QUEUED_REASON_WORDS["openai-slot"],
    );
    await expect(drillRow(page, "build:02").locator("[data-drill-reason]")).toHaveText(
      row?.reason ?? "",
    );
    await expect(drillRow(page, "build:02").locator("[data-drill-reason]")).toContainText(
      "waiting for the OpenAI lane slot",
    );
  });

  // new: story 55, ADR 0033 (the Sub-session cap, in the chip and the detail)
  test("a ticket ready to start while every Sub-session of the cap is open shows the cap in its chip and its detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openLive(page, site, box, CAP);
    const chip = nodeEl(page, "build:11").locator("[data-queued]");
    await expect(chip).toHaveAttribute("data-queued", "cap");
    await expect(chip).toHaveText(QUEUED_REASON_WORDS.cap);
    expect(model().subSessions).toEqual({ open: 10, cap: 10 });
    const row = rowOf(model(), "build:11");
    expect(row).toMatchObject({ diagnosis: "QUEUED", queued: "cap" });

    await openNode(page, "build:11");
    await expect(drillRow(page, "build:11")).toHaveAttribute("data-drill-row", "QUEUED");
    await expect(drillRow(page, "build:11").locator("[data-queued]")).toHaveText(
      QUEUED_REASON_WORDS.cap,
    );
    await expect(drillRow(page, "build:11").locator("[data-drill-reason]")).toContainText(
      "waiting for a free Sub-session: 10 of 10 open",
    );
  });

  // new: story 55, ADR 0033 (an overlap and an ask, in the chip and the detail)
  for (const { effort, id, reason, why, title } of [
    {
      effort: OVERLAP,
      id: "build:02",
      reason: "overlap",
      why: "overlaps B1, which has a lane: core/api.ts",
      title: "a ticket whose owned files overlap a running lane's shows the overlap",
    },
    {
      effort: ASK,
      id: "build:02",
      reason: "ask",
      why: "stops every dispatch",
      title: "a ticket ready to start while an ask that names no ticket is open shows the ask",
    },
  ] as const) {
    test(`${title} in its chip and its detail`, async ({ page, site, box }) => {
      const model = await openLive(page, site, box, effort);
      const chip = nodeEl(page, id).locator("[data-queued]");
      await expect(chip).toHaveAttribute("data-queued", reason);
      await expect(chip).toHaveText(QUEUED_REASON_WORDS[reason]);
      await expect(chip).toHaveClass(/\bnode-chip\b/);
      const row = rowOf(model(), id);
      expect(row).toMatchObject({ diagnosis: "QUEUED", queued: reason, recordedAt: null });

      await openNode(page, id);
      await expect(drillRow(page, id)).toHaveAttribute("data-drill-row", "QUEUED");
      await expect(drillRow(page, id).locator("[data-queued]")).toHaveText(
        QUEUED_REASON_WORDS[reason],
      );
      await expect(drillRow(page, id).locator("[data-drill-reason]")).toHaveText(row?.reason ?? "");
      await expect(drillRow(page, id).locator("[data-drill-reason]")).toContainText(why);
    });
  }

  // from matt-board test/seam2/39-drill-views.spec.ts ("the chip shows its diagnosis and age on the node, in the detail …")
  test("a row that asks main for an action shows its diagnosis and age on the node and the drill's whole row in the detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openLive(page, site, box, SLOT);
    const chip = nodeEl(page, "build:03").locator("[data-diagnosis]");
    await expect(chip).toHaveAttribute("data-diagnosis", "READY-UNREVIEWED");
    const served = model();
    const row = rowOf(served, "build:03");
    expect(row?.since).not.toBeNull();
    expect(row?.askingSince).not.toBeNull();
    expect(row?.action).not.toBeNull();
    const text = `READY-UNREVIEWED ${ageText(served.at - (row?.since ?? 0))}`;
    await expect(chip).toHaveText(text);
    await expect(chip).toHaveText(/^READY-UNREVIEWED \d+m$/);
    await expect(chip).toHaveClass(/\bnode-chip\b/);
    await expect(chip).toHaveAttribute("title", new RegExp(`${row?.action}$`));
    // While the chip shows, the SHA is read in the detail.
    await expect(nodeEl(page, "build:03").locator("[data-sha]")).toHaveCount(0);

    await openNode(page, "build:03");
    await expect(drillRow(page, "build:03")).toHaveAttribute("data-drill-row", "READY-UNREVIEWED");
    await expect(drillRow(page, "build:03").locator("[data-drill-heading]")).toHaveText("Drill");
    await expect(drillRow(page, "build:03").locator("[data-diagnosis]")).toHaveText(text);
    await expect(drillRow(page, "build:03").locator("[data-drill-reason]")).toHaveText(
      row?.reason ?? "",
    );
    await expect(drillRow(page, "build:03").locator("[data-drill-action]")).toHaveText(
      row?.action ?? "",
    );
    await expect(field(page, "sha").locator("[data-sha]")).toBeVisible();
  });

  test.describe("on the phone", () => {
    test.use({ viewport: { width: 390, height: 844 } });

    // from matt-board test/seam2/39-drill-views.spec.ts ("The phone's list draws the same chip.")
    test("the phone's list draws the same queued and diagnosis chips", async ({
      page,
      site,
      box,
    }) => {
      await openLive(page, site, box, SLOT);
      await expect(nodeEl(page, "build:02").locator("[data-queued]")).toHaveText(
        QUEUED_REASON_WORDS["openai-slot"],
      );
      await expect(nodeEl(page, "build:03").locator("[data-diagnosis]")).toHaveText(
        /^READY-UNREVIEWED \d+m$/,
      );
      await expect(graph(page).locator("[data-graph-phone]")).toBeVisible();
    });
  });
});
