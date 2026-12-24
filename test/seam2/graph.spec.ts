// Seam 2, ticket 73: the swimlane graph and the node detail (spec "The
// effort page"; stories 51, 52, 53, 55, 62, 63; ADR 0007, 0028, 0033, 0036;
// CHIP-3, CHIP-4, CHIP-6, CHIP-8, CHIP-9, CHIP-12, CHIP-16, VW-5); ticket 18
// added the Type badge, its stripe, the top line's give-way and a closed
// ticket's model (ADR 0049; stories 85 to 92), against
// the box's test daemon serving real journals (`fixtures/graph/world.ts`),
// in both colour schemes. What the page draws is compared with what the
// effort route served at the same moment: the model is the source of truth,
// and the page draws it, never re-derives it.
//
// Ported from matt-board's `test/seam2/19-graph.spec.ts`. Not ported: the
// liveness marks of ADR 0008 (running, idle, Offline: the Mod retired, ADR
// 0030; an agent's liveness is now its LivenessChip in the detail), main's
// hard-stop flag (asks are "Main asks you", ticket 74) and the Effort
// preview (home's, ticket 71).
//
// Every element is found by its `data-*` attribute: a node by `data-node`,
// a chip inside it by `data-<name>` (CHIP-8, CHIP-16), an agent by
// `data-agent` and `data-role`, its provider by `data-provider` and its model
// by `data-agent-model`, the extra agents' chip by `data-more-agents`, a
// Ticket type by `data-ticket-type` (its badge also `data-type-badge`), a
// room's kind by `data-room-kind`, a node's stripe by `data-type-stripe`, a
// lane label by `data-lane`, an edge by `data-edge`.

import type { Page } from "@playwright/test";
import type { EffortModel } from "../../web/src/generated/EffortModel.ts";
import type { ModelNode } from "../../web/src/generated/ModelNode.ts";
import type { TicketNode } from "../../web/src/generated/TicketNode.ts";
import {
  JOIN,
  LABEL_JOIN,
  NEEDS_YOU,
  OTHER_PROVIDER_UNAVAILABLE,
  PR_CHECK_FAILED,
  PROVIDER_WORDS,
  ROLE_WORDS,
  TICKET_TYPE_WORDS,
} from "../../web/src/generated/words.ts";
import { BOX, expect, test } from "./fixture.ts";
import {
  clippedCounts,
  cutParts,
  detail,
  detailAgent,
  drawnAsChip,
  drawnEdges,
  drawnNodes,
  edgeMarkers,
  field,
  ghostNodes,
  graph,
  graphPositions,
  inside,
  laneOrder,
  nodeEl,
  openEffort,
  openNode,
  type Rect,
  reloadEffort,
  served,
  stripeOf,
  unitRects,
  viewRect,
} from "./fixtures/graph/graph.ts";
import {
  ADR_PATH,
  AGENTS,
  BROKEN,
  COLLAPSE,
  EARLY,
  graphWorld,
  LANES,
  MERGED,
  PR_URL,
  REPLAY,
  SHA,
  showAgentsThreads,
  UNAVAILABLE,
  WIDE,
} from "./fixtures/graph/world.ts";

const world = graphWorld();
test.afterAll(() => world.dispose());
test.use({ boxOptions: { state: world.box } });

/** A node's id, as the page keys it. */
const idOf = (n: ModelNode): string =>
  n.type === "ticket" || n.type === "placeholder" ? n.id : n.type;

/** The ticket `id` of `model`. */
function ticketOf(model: EffortModel, id: string): TicketNode {
  const node = model.nodes.find((n) => n.type === "ticket" && n.id === id);
  if (node?.type !== "ticket") throw new Error(`no ticket ${id}`);
  return node;
}

/**
 * Shows every thread of the agents effort idle on the fake T3, then opens its
 * page; answers the model once it reads main live (its model from T3).
 */
async function openAgents(
  page: Page,
  site: string,
  box: Parameters<typeof openEffort>[2],
): Promise<EffortModel> {
  await showAgentsThreads(box);
  let model = await openEffort(page, site, box, AGENTS);
  while (model.nodes[0]?.type !== "main" || model.nodes[0].agent === null) {
    model = await served(page, box, AGENTS);
  }
  return model;
}

test.describe("Swimlanes and edges", () => {
  // from matt-board test/seam2/19-graph.spec.ts ("Swimlanes appear in the fixed order, only blocking edges are drawn, and every ticket is reachable from main")
  test("Swimlanes appear in the model's order, only blocking edges are drawn, and every ticket is reachable from main", async ({
    page,
    site,
    box,
  }) => {
    const model = await openEffort(page, site, box, LANES);
    await expect(graph(page)).toBeVisible();
    await expect(nodeEl(page, "main")).toBeVisible();

    expect(await laneOrder(page)).toEqual([
      "main",
      "research",
      "decisions",
      "spec",
      "group:Orch-A",
      "stage:Rollout",
      "build",
      "ship",
    ]);
    expect(await laneOrder(page)).toEqual(model.lanes.map((l) => l.key));

    // Every block is live here, so open: every node drawn, and exactly the model's edges.
    expect((await drawnNodes(page)).sort()).toEqual(model.nodes.map(idOf).sort());
    const key = ([from, to]: readonly [string, string]) => `${from}>${to}`;
    expect((await drawnEdges(page)).map(key).sort()).toEqual(
      model.edges.map((e) => key([e.from, e.to])).sort(),
    );

    // Rooted at main: walking the drawn edges from main reaches every ticket.
    const out = new Map<string, string[]>();
    for (const [from, to] of await drawnEdges(page)) out.set(from, [...(out.get(from) ?? []), to]);
    const seen = new Set(["main"]);
    const queue = ["main"];
    while (queue.length > 0) {
      for (const next of out.get(queue.shift() as string) ?? []) {
        if (!seen.has(next)) {
          seen.add(next);
          queue.push(next);
        }
      }
    }
    const tickets = model.nodes.filter((n) => n.type === "ticket").map(idOf);
    expect(tickets.length).toBe(7);
    expect(tickets.filter((id) => !seen.has(id))).toEqual([]);

    // An Orch is a label with its logo and model, never an edge or a node.
    expect((await drawnEdges(page)).flat().some((id) => id.includes("Orch"))).toBe(false);
    const orch = graph(page).locator('[data-lane="group:Orch-A"] [data-lane-orch="Orch-A"]');
    await expect(orch).toContainText("Orch-A");
    await expect(orch.locator("[data-provider]")).toHaveAttribute("data-provider", "anthropic");
    await expect(orch.locator("[data-agent-model]")).toHaveText(/Sonnet 5\.5/);
  });

  // from matt-board test/seam2/19-graph.spec.ts ("dashed placeholders stand for the build tickets and the PR before to-tickets")
  test("dashed placeholders stand for the build tickets and the PR before any build ticket", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, EARLY);
    for (const [id, text] of [
      ["placeholder:build", "Build tickets"],
      ["placeholder:pr", "Pull request"],
    ] as const) {
      await expect(nodeEl(page, id)).toContainText(text);
      await expect(nodeEl(page, id)).toHaveClass(/\bnode-placeholder\b/);
      expect(
        await nodeEl(page, id).evaluate(
          (el) =>
            (
              globalThis as unknown as {
                getComputedStyle(e: unknown): { borderTopStyle: string };
              }
            ).getComputedStyle(el).borderTopStyle,
        ),
      ).toBe("dashed");
    }
    expect(await laneOrder(page)).toEqual(["main", "decisions", "spec", "build", "ship"]);
  });
});

test.describe("agents on their tickets", () => {
  // new: ADR 0028, 0033, 0036 (provider logos and models; the speech bubble on a Sub-session);
  // ticket 18, ADR 0049 (the top line gives way by whole words)
  test("every agent shows on its node, its logo always; the top line gives way by whole words, the extras into +N first", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    for (const ticket of ["decision:01", "build:01", "build:02"]) {
      const node = nodeEl(page, ticket);
      const served = ticketOf(model, ticket).agents;
      const more = node.locator("[data-more-agents]");
      const folded = (await more.count()) === 0 ? "" : ((await more.getAttribute("title")) ?? "");
      for (const agent of served) {
        // Drawn with its provider's logo, or listed by name, kind and model in +N's tooltip.
        const drawn = node.locator(`[data-agent="${agent.name}"]`);
        if ((await drawn.count()) === 1) {
          await expect(drawn, agent.name).toHaveAttribute("data-role", agent.role);
          await expect(drawn.locator("[data-provider]"), agent.name).toHaveAttribute(
            "data-provider",
            agent.agent?.provider ?? "",
          );
          await expect(drawn.locator("[data-agent-model]"), agent.name).toHaveAttribute(
            "data-agent-model",
            agent.agent?.model ?? "",
          );
        } else {
          expect(folded, agent.name).toContain(
            `${agent.name}${JOIN}${ROLE_WORDS[agent.role]}${LABEL_JOIN}${agent.agent?.model}`,
          );
        }
      }
      // The order (ADR 0049): +N before the bubble goes, the bubble before the model word.
      const main = node.locator("[data-agent]").first();
      const bubble = await main.locator('[data-icon="message-square"]').count();
      const word = ((await main.locator("[data-agent-model]").textContent()) ?? "").trim();
      if (bubble === 0) expect(folded, ticket).not.toBe("");
      if (word === "") expect(bubble, ticket).toBe(0);
      // The lead the daemon serves comes first, and its mark's title says it all at every step.
      const lead = ticketOf(model, ticket).lead;
      await expect(main, ticket).toHaveAttribute("data-agent", lead?.agent.name ?? "");
      await expect(main.locator("[data-agent-model]"), ticket).toHaveAttribute(
        "title",
        `${PROVIDER_WORDS[lead?.agent.agent?.provider ?? "anthropic"]}${LABEL_JOIN}${lead?.agent.agent?.model}${JOIN}a Sub-session with a conversation`,
      );
      // Never a word cut: nothing overflows its line or its chip.
      expect(await node.locator("[data-give-way]").evaluate(cutParts), ticket).toEqual([]);
    }
    // Two agents never fit beside a lane's long model: the Reviewer folds into +1.
    const more = nodeEl(page, "build:01").locator("[data-more-agents]");
    await expect(more).toHaveText("+1");
    await expect(more).toHaveClass(/\bnode-chip\b/);
    await expect(more).toHaveAttribute(
      "title",
      `Reviewer-B1${JOIN}Reviewer${LABEL_JOIN}claude-opus-5-5`,
    );
    await expect(nodeEl(page, "decision:01").locator("[data-more-agents]")).toHaveAttribute(
      "title",
      `Helper-01${JOIN}helper${LABEL_JOIN}claude-haiku-5-5`,
    );
    // A research ticket's live helper is its lead, never folded behind the one it replaced.
    expect(ticketOf(model, "decision:03").lastWorker?.name).toBe("Research-03");
    expect(ticketOf(model, "decision:03").lead).toMatchObject({
      agent: { name: "Research-03b" },
      past: false,
    });
    const research = nodeEl(page, "decision:03").locator("[data-agent]");
    await expect(research).toHaveCount(1);
    await expect(research).toHaveAttribute("data-agent", "Research-03b");
    await expect(research).not.toHaveAttribute("data-last-worker");
    await expect(nodeEl(page, "decision:03").locator("[data-more-agents]")).toHaveCount(0);
    // A lone agent keeps its model and its bubble.
    const lane = nodeEl(page, "build:02").locator('[data-agent="Lane-B2"]');
    await expect(lane.locator("[data-agent-model]")).toContainText("gpt-6.2-sol");
    await expect(lane.locator('[data-icon="message-square"]')).toHaveAttribute(
      "aria-label",
      "Sub-session",
    );
    // A Reviewer shows under its ticket, beside the lane, never as a node of its own.
    await expect(graph(page).locator('[data-node*="Reviewer"]')).toHaveCount(0);
    // Main's own model on its node; its Orch on main and in its Group's label, never under a ticket.
    const main = nodeEl(page, "main").locator('[data-agent="main"]');
    await expect(main.locator("[data-provider]")).toHaveAttribute("data-provider", "anthropic");
    await expect(main.locator('[data-icon="message-square"]')).toHaveCount(0);
    await expect(graph(page).locator('[data-graph-world] [data-agent="Orch-A"]')).toHaveCount(0);
    await expect(
      graph(page).locator('[data-lane="group:Orch-A"] [data-agent-model="claude-sonnet-5-5"]'),
    ).toBeVisible();
  });

  // new: ticket 18, ADR 0049 (a closed ticket keeps its model, drawn as when live)
  test("a closed ticket draws the agent that did its work as when live: its logo, model and bubble", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    // [ticket, its last worker, its role, the model as drawn]
    for (const [ticket, name, role, drawn] of [
      ["build:03", "Lane-B3", "lane", "gpt-6.2-sol"],
      ["decision:02", "Room-02", "room", "Opus 5.5"],
    ] as const) {
      const served = ticketOf(model, ticket);
      expect(served.agents, ticket).toEqual([]);
      expect(served.lastWorker?.name, ticket).toBe(name);
      expect(served.lead, ticket).toMatchObject({ agent: { name }, past: true });
      const agent = nodeEl(page, ticket).locator(`[data-agent="${name}"]`);
      await expect(agent, ticket).toHaveAttribute("data-role", role);
      await expect(agent, ticket).toHaveAttribute("data-last-worker", "");
      await expect(agent.locator("[data-provider]"), ticket).toHaveAttribute(
        "data-provider",
        served.lastWorker?.agent?.provider ?? "",
      );
      await expect(agent.locator("[data-agent-model]"), ticket).toHaveText(drawn);
      await expect(agent.locator('[data-icon="message-square"]'), ticket).toHaveCount(1);
    }
  });

  // new: ADR 0028, 0033, 0036 (the node detail's agent kind, harness, launcher and branch)
  test("the node detail shows each agent's kind, harness, who launched it and its branch", async ({
    page,
    site,
    box,
  }) => {
    await openAgents(page, site, box);
    await openNode(page, "build:01");
    await expect(detail(page).locator("[data-detail-title]")).toHaveText(`B1${JOIN}Core`);
    // [agent, kind, harness, launcher, branch]
    const cases = [
      ["Lane-B1", "lane", "codex-t3", "main", "feat/lane-b1"],
      ["Reviewer-B1", "reviewer", "claude-t3", "main", null],
    ] as const;
    for (const [name, role, harness, launcher, branch] of cases) {
      const entry = detailAgent(page, name);
      await expect(entry.locator(`[data-role="${role}"]`)).toBeVisible();
      await expect(entry.locator(`[data-harness="${harness}"]`)).toBeVisible();
      await expect(entry.locator("[data-agent-launcher]")).toHaveText(launcher);
      await expect(entry.locator("[data-agent-branch]")).toHaveCount(branch === null ? 0 : 1);
      if (branch !== null) await expect(entry.locator("[data-agent-branch]")).toHaveText(branch);
      await expect(entry.locator('[data-icon="message-square"]')).toHaveCount(1);
    }
    // Lane-B2 was launched by its Orch, not by main.
    await openNode(page, "build:02");
    await expect(detailAgent(page, "Lane-B2").locator("[data-agent-launcher]")).toHaveText(
      "orch:Orch-A",
    );
    // A helper: its kind and harness, no branch, no speech bubble.
    await openNode(page, "decision:01");
    const helper = detailAgent(page, "Helper-01");
    await expect(helper.locator('[data-role="helper"]')).toBeVisible();
    await expect(helper.locator('[data-harness="claude-t3"]')).toBeVisible();
    await expect(helper.locator('[data-icon="message-square"]')).toHaveCount(0);
    await expect(helper.locator("[data-t3-link]")).toHaveCount(0);
    // Main's Orchs, in main's detail.
    await openNode(page, "main");
    await expect(detailAgent(page, "Orch-A").locator('[data-role="orch"]')).toBeVisible();
  });

  // new: ADR 0028, 0036 ("Open in T3", read-only for a lane, an Orch and a Reviewer)
  test("each agent's detail opens its thread in T3; a lane's, an Orch's and a Reviewer's are read-only, with where typing goes", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    const agents = model.nodes.flatMap((n) => (n.type === "ticket" ? n.agents : []));
    const main = model.nodes[0]?.type === "main" ? model.nodes[0] : null;
    const link = (name: string): string =>
      agents.find((a) => a.name === name)?.t3 ??
      main?.agents.find((a) => a.name === name)?.t3 ??
      "";
    // [node, agent, read-only, its launcher]
    const cases = [
      ["build:01", "Lane-B1", true, "main"],
      ["build:01", "Reviewer-B1", true, "main"],
      ["build:02", "Lane-B2", true, "orch:Orch-A"],
      ["decision:01", "Room-01", false, "main"],
      ["main", "Orch-A", true, "main"],
    ] as const;
    for (const [node, name, readOnly, launcher] of cases) {
      expect(link(name), `${name} has a T3 link`).toMatch(/^http:\/\/127\.0\.0\.1:\d+\//);
      await openNode(page, node);
      const t3 = detailAgent(page, name).locator(`[data-t3="${name}"]`);
      const a = t3.locator("a[data-t3-link]");
      await expect(a, name).toHaveAttribute("href", link(name));
      await expect(a, name).toHaveAttribute("target", "_blank");
      await expect(a, name).toHaveAttribute("rel", /noopener/);
      await expect(a, name).toHaveText("Open in T3");
      if (readOnly) {
        await expect(t3, name).toHaveAttribute("data-t3-read-only", "");
        await expect(t3.locator("[data-t3-lock]"), name).toHaveText("read-only");
        await expect(t3.locator("[data-t3-note]"), name).toHaveText(
          `Anything you type there goes to ${launcher} as a QUESTION.`,
        );
      } else {
        await expect(t3, name).not.toHaveAttribute("data-t3-read-only");
        await expect(t3.locator("[data-t3-lock], [data-t3-note]"), name).toHaveCount(0);
      }
    }
    // A helper has no thread of its own: no link.
    await openNode(page, "decision:01");
    await expect(detailAgent(page, "Helper-01").locator("[data-t3-link]")).toHaveCount(0);
    // Main's own thread: Bernardo may type there, so not read-only.
    await openNode(page, "main");
    const own = detail(page).locator('[data-t3="main"]');
    await expect(own.locator("a[data-t3-link]")).toHaveAttribute("href", main?.t3 ?? "");
    await expect(own).not.toHaveAttribute("data-t3-read-only");
  });

  // new: DESIGN.md (`--detail-w`, room 12's prototype)
  test("on the Mac the node detail is a side panel of --detail-w beside the view, hiding no node", async ({
    page,
    site,
    box,
  }) => {
    await openAgents(page, site, box);
    await openNode(page, "build:01");
    const panel = await detail(page).boundingBox();
    expect(panel?.width ?? 0).toBe(300);
    const view = await viewRect(page);
    expect(view.right).toBeLessThanOrEqual((panel?.x ?? 0) + 0.5);
  });

  // new: ADR 0036 ("other provider unavailable" on a ticket's verdict)
  test("a verdict whose Reviewer's other provider was unavailable says so on its node and in its detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    expect(ticketOf(model, "build:03").recorded?.otherProviderUnavailable).toBe(UNAVAILABLE);
    const chip = nodeEl(page, "build:03").locator("[data-other-provider-unavailable]");
    await expect(chip).toHaveText(OTHER_PROVIDER_UNAVAILABLE);
    await expect(chip).toHaveClass(/\bnode-chip\b/);
    await expect(chip).toHaveAttribute(
      "title",
      `${OTHER_PROVIDER_UNAVAILABLE}${LABEL_JOIN}${UNAVAILABLE}`,
    );
    // No other ticket carries it.
    await expect(
      graph(page).locator("[data-graph-world] [data-other-provider-unavailable]"),
    ).toHaveCount(1);
    await openNode(page, "build:03");
    await expect(field(page, "verdict").locator("[data-other-provider-unavailable]")).toHaveText(
      OTHER_PROVIDER_UNAVAILABLE,
    );
    await expect(field(page, "verdict").locator("[data-other-provider-reason]")).toHaveText(
      UNAVAILABLE,
    );
    await expect(field(page, "sha").locator("[data-sha]")).toHaveText(SHA.slice(0, 7));
  });

  // new: EXE-5 (the PR node's check line; spec "The effort page")
  test("the PR node says PR check failed: <reason> in plain text while set, and opens GitHub with no Send", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    const pr = model.nodes.find((n) => n.type === "pr");
    const reason = pr?.type === "pr" ? pr.pr?.checkFailed : null;
    expect(reason).toBeTruthy();
    const node = nodeEl(page, "pr");
    const line = node.locator("[data-pr-check-failed]");
    await expect(line).toHaveText(`${PR_CHECK_FAILED}${LABEL_JOIN}${reason}`);
    // Plain text: not a chip.
    await expect(line).not.toHaveClass(/\bchip\b/);
    expect(await line.evaluate(drawnAsChip)).toBe(false);
    const link = node.locator("a[data-pr-link]");
    await expect(link).toHaveAttribute("href", PR_URL);
    await expect(link).toHaveAttribute("target", "_blank");
    await expect(link).toHaveAttribute("rel", /noopener/);
    // Nothing here sends: no Send button on the node or in its detail.
    await expect(node.locator("button:not([data-node-body])")).toHaveCount(0);
    await openNode(page, "pr");
    await expect(detail(page).locator("[data-pr-check-failed]")).toHaveText(
      `${PR_CHECK_FAILED}${LABEL_JOIN}${reason}`,
    );
    await expect(detail(page).locator("a[data-pr-link]")).toHaveAttribute("href", PR_URL);
    await expect(
      detail(page).locator("button:not([data-detail-close]):not([data-ticket-ref])"),
    ).toHaveCount(0);
  });

  // new: EXE-5 (the line shows only while set)
  test("a PR with no failed check shows no PR check failed line, on the node or in its detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openEffort(page, site, box, MERGED);
    const pr = model.nodes.find((n) => n.type === "pr");
    // Not vacuous: the PR is drawn with its link, and no check of it failed.
    expect(pr?.type === "pr" ? pr.pr?.url : null).toBeTruthy();
    expect(pr?.type === "pr" ? pr.pr?.checkFailed : undefined).toBeNull();
    const node = nodeEl(page, "pr");
    await expect(node.locator("[data-pr-link]")).toBeVisible();
    await expect(node.locator("[data-pr-check-failed]")).toHaveCount(0);
    await openNode(page, "pr");
    await expect(detail(page).locator("[data-pr-link]")).toBeVisible();
    await expect(detail(page).locator("[data-pr-check-failed]")).toHaveCount(0);
  });
});

test.describe("the Type badge", () => {
  // new: ticket 18, ADR 0049 (stories 85, 86, 88)
  test("each ticket's Type badge sits before its id, its word its accessible name and tooltip, with a stripe in its hue", async ({
    page,
    site,
    box,
  }) => {
    const lanes = await openEffort(page, site, box, LANES);
    // [ticket, its Ticket type, the type's icon]: research from its header, technical from its
    // room's Record, experience from the header's `prototype (experience)`, build for a build ticket.
    const cases = [
      ["decision:01", "research", "telescope"],
      ["decision:02", "technical", "code-xml"],
      ["decision:03", "experience", "palette"],
      ["build:01", "build", "hammer"],
      ["build:04", "build", "hammer"],
    ] as const;
    const hues = new Map<string, string>();
    for (const [ticket, type, icon] of cases) {
      expect(ticketOf(lanes, ticket).typeBadge, ticket).toBe(type);
      const node = nodeEl(page, ticket);
      const word = TICKET_TYPE_WORDS[type];
      const badge = node.locator("[data-type-badge]");
      await expect(badge, ticket).toHaveAttribute("data-ticket-type", type);
      await expect(badge, ticket).toHaveAttribute("title", word);
      await expect(node.getByRole("img", { name: word, exact: true }), ticket).toBeVisible();
      await expect(badge, ticket).toHaveText("");
      await expect(badge.locator(`[data-icon="${icon}"]`), ticket).toHaveCount(1);
      // Before the id, first in the top line.
      expect(
        await node
          .locator("[data-give-way]")
          .evaluate((top) => top.firstElementChild?.hasAttribute("data-type-badge")),
        ticket,
      ).toBe(true);
      // The stripe: 3 px down the left edge, in the badge's hue.
      await expect(node, ticket).toHaveAttribute("data-type-stripe", type);
      const stripe = await node.evaluate(stripeOf);
      expect(stripe.width, ticket).toBe("3px");
      expect(stripe.colour, ticket).toBe(stripe.badge);
      hues.set(type, stripe.colour);
    }
    // Each type its own hue.
    expect(new Set(hues.values()).size).toBe(hues.size);
    // No badge and no stripe on main, the spec or the PR.
    for (const id of ["main", "spec", "pr"]) {
      await expect(nodeEl(page, id).locator("[data-ticket-type]"), id).toHaveCount(0);
      await expect(nodeEl(page, id), id).not.toHaveAttribute("data-type-stripe");
    }
  });

  // new: ticket 18, ADR 0049 (the detail's Type row)
  test("the node detail's Type row shows the full tag, icon and word, and the room's kind chip", async ({
    page,
    site,
    box,
  }) => {
    const agents = await openAgents(page, site, box);
    expect(ticketOf(agents, "decision:01").roomKind).toBe("grilling");
    await openNode(page, "decision:01");
    const tag = field(page, "type").locator("[data-ticket-type]");
    await expect(tag).toHaveAttribute("data-ticket-type", "technical");
    await expect(tag).toHaveText("Technical");
    await expect(tag).toHaveAttribute("title", /how it is built/);
    await expect(tag.locator('[data-icon="code-xml"]')).toHaveCount(1);
    await expect(field(page, "type").locator("[data-type-badge]")).toHaveCount(0);
    const kind = field(page, "type").locator("[data-room-kind]");
    await expect(kind).toHaveAttribute("data-room-kind", "grilling");
    await expect(kind).toHaveText("Grilling");
    await expect(kind.locator('[data-icon="circle-question-mark"]')).toHaveCount(1);
    // The header's free-text line is in neither the node nor the detail.
    await expect(field(page, "type")).not.toContainText("grilling");
    // A research ticket: the tag, no kind.
    await openEffort(page, site, box, LANES);
    await openNode(page, "decision:01");
    await expect(field(page, "type").locator("[data-ticket-type]")).toHaveText("Research");
    await expect(field(page, "type").locator("[data-room-kind]")).toHaveCount(0);
  });
});

test.describe("a ticket's chips", () => {
  // from matt-board test/seam2/19-graph.spec.ts ("the ADR label, the merge SHA and the Orch in its Group's label …")
  test("a ticket's node shows its Type badge, its SHA, its ADR and needs you, each by its data attribute", async ({
    page,
    site,
    box,
  }) => {
    const lanes = await openEffort(page, site, box, LANES);
    // The Type badge, read from the header's `prototype (experience)` before any room.
    expect(ticketOf(lanes, "decision:03").typeBadge).toBe("experience");
    const type = nodeEl(page, "decision:03").locator("[data-ticket-type]");
    await expect(type).toHaveAttribute("data-ticket-type", "experience");
    await expect(type).toHaveText("");
    // The merge SHA, cut to seven, the whole SHA in its title.
    const sha = nodeEl(page, "build:03").locator("[data-sha]");
    await expect(sha).toHaveText(SHA.slice(0, 7));
    await expect(sha).toHaveAttribute("title", SHA);
    await expect(sha).toHaveClass(/\bnode-chip\b/);

    const agents = await openAgents(page, site, box);
    // The ADR its room resolved into, by its file's name while it has no title.
    expect(ticketOf(agents, "decision:02").adr?.path).toBe(ADR_PATH);
    const adr = nodeEl(page, "decision:02").locator("[data-adr]");
    await expect(adr).toHaveText(`ADR${JOIN}0003-store.md`);
    await expect(adr).toHaveClass(/\bnode-chip\b/);
    // Waiting on Bernardo, in words after the recorded state (CHIP-12).
    expect(ticketOf(agents, "decision:01").stateText).toBe(`claimed${JOIN}${NEEDS_YOU}`);
    const one = nodeEl(page, "decision:01");
    await expect(one.locator("[data-node-state]")).toHaveText("claimed");
    await expect(one.locator("[data-needs-you]")).toHaveText(NEEDS_YOU);
    await expect(one.locator("[data-node-words]")).toContainText(`claimed${JOIN}${NEEDS_YOU}`);
  });
});

// from matt-board test/seam2/19-graph.spec.ts ("a Group with nothing live starts collapsed, one with a working lane starts open, and Bernardo's choice survives a reload")
test("a Group with nothing live starts collapsed, one with a working lane starts open, and this device's choice survives a reload", async ({
  page,
  site,
  box,
}) => {
  const model = await openEffort(page, site, box, COLLAPSE);
  expect(model.groups.map((g) => [g.orch, g.collapsed])).toEqual([
    ["Orch-A", true],
    ["Orch-B", false],
  ]);
  const blockA = graph(page).locator('[data-block="group:Orch-A"]');
  await expect(blockA).toBeVisible();
  await expect(blockA).toContainText("1 ticket");
  await expect(nodeEl(page, "build:01")).toHaveCount(0);
  await expect(nodeEl(page, "build:02")).toBeVisible();
  await expect(graph(page).locator('[data-block="group:Orch-B"]')).toHaveCount(0);
  // The decisions block, all done, starts collapsed too.
  await expect(graph(page).locator('[data-block="decisions"]')).toBeVisible();

  // Open A and close B by choice: this device's display state, so a reload keeps both.
  const sent = page.waitForRequest(
    (r) => r.method() === "POST" && r.url().endsWith("/api/display"),
  );
  await graph(page).locator('[data-lane-toggle="group:Orch-A"]').click();
  expect((await sent).postDataJSON()).toEqual({
    kind: "collapse",
    effort: COLLAPSE,
    key: "group:Orch-A",
    collapsed: false,
  });
  await expect(nodeEl(page, "build:01")).toBeVisible();
  await expect(blockA).toHaveCount(0);
  // Drawn at once: the daemon has the choice only when it answers.
  const kept = page.waitForResponse(
    (r) => r.url().endsWith("/api/display") && r.request().postDataJSON()?.key === "group:Orch-B",
  );
  await graph(page).locator('[data-lane-toggle="group:Orch-B"]').click();
  await expect(nodeEl(page, "build:02")).toHaveCount(0);
  expect((await kept).status()).toBe(200);
  await expect
    .poll(async () =>
      (await reloadEffort(page, box, COLLAPSE)).groups.map((g) => [g.orch, g.collapsed]),
    )
    .toEqual([
      ["Orch-A", false],
      ["Orch-B", true],
    ]);
  await expect(nodeEl(page, "build:01")).toBeVisible();
  await expect(graph(page).locator('[data-block="group:Orch-B"]')).toBeVisible();

  // Closing A again matches its default, so the choice is cleared (null) rather than stored.
  const cleared = page.waitForRequest(
    (r) => r.method() === "POST" && r.url().endsWith("/api/display"),
  );
  await graph(page).locator('[data-lane-toggle="group:Orch-A"]').click();
  expect((await cleared).postDataJSON()).toEqual({
    kind: "collapse",
    effort: COLLAPSE,
    key: "group:Orch-A",
    collapsed: null,
  });
  await expect(blockA).toBeVisible();
  // Pressing a collapsed block opens it.
  await graph(page).locator('[data-block="group:Orch-B"] [data-block-body]').click();
  await expect(nodeEl(page, "build:02")).toBeVisible();
});

// from matt-board test/seam2/19-graph.spec.ts ("a ticket two Records claim shows ⚠ broken with both claims, on the node and in its detail")
test("a ticket two Records claim shows broken with both claims and none of a ticket's ordinary chips, on the node and in its detail", async ({
  page,
  site,
  box,
}) => {
  const model = await openEffort(page, site, box, BROKEN);
  expect(ticketOf(model, "build:01").broken?.claims.length).toBe(2);
  const node = nodeEl(page, "build:01");
  const broken = node.locator("[data-broken]");
  await expect(broken).toHaveText("broken");
  await expect(broken).toHaveClass(/\bnode-chip\b/);
  await expect(node).toHaveClass(/\bnode-broken-box\b/);
  await expect(node.locator("[data-claims]")).toContainText("main working");
  await expect(node.locator("[data-claims]")).toContainText(`orch:Orch-X ready ${SHA.slice(0, 7)}`);
  // CHIP-6: no state word, no SHA, no drill chip, no Type badge and no model on a broken node.
  expect(ticketOf(model, "build:01").agents.map((a) => a.name)).toEqual(["Lane-B1"]);
  await expect(
    node.locator(
      "[data-node-state], [data-sha], [data-adr], [data-ticket-type], [data-diagnosis], [data-queued], [data-agent], [data-more-agents]",
    ),
  ).toHaveCount(0);
  await expect(node).not.toHaveAttribute("data-type-stripe");
  await openNode(page, "build:01");
  await expect(detail(page).locator("[data-broken]")).toHaveText("broken");
  await expect(detail(page).locator("[data-claim]")).toHaveText([
    "main working",
    `orch:Orch-X ready ${SHA.slice(0, 7)}`,
  ]);
});

test.describe("Fit at a 13-inch Mac viewport", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  // from matt-board test/seam2/19-graph.spec.ts ("the scale stays at least 0.8, the right-most live node and every Requires-attention node are in view, and clipped sides carry their counts")
  test("the scale stays at least 0.8, every Requires-attention node and the live edge are in view, and clipped sides carry their counts", async ({
    page,
    site,
    box,
  }) => {
    const model = await openEffort(page, site, box, WIDE);
    expect(model.nodes.filter((n) => n.attention).map(idOf)).toEqual(["decision:06"]);
    await expect(nodeEl(page, "build:04")).toBeVisible();

    const scale = Number(await graph(page).locator("[data-scale]").getAttribute("data-scale"));
    expect(scale).toBeGreaterThanOrEqual(0.8);
    const view = await viewRect(page);
    const rects = await unitRects(page);
    const clipped = clippedCounts(rects, view);
    // Not vacuous: this effort is wider than the view.
    expect(clipped.left + clipped.right).toBeGreaterThan(0);
    const want = Object.fromEntries(Object.entries(clipped).filter(([, n]) => n > 0));
    expect(await edgeMarkers(page)).toEqual(want);
    expect(inside(rects["decision:06"] as Rect, view), "the Requires-attention node").toBe(true);
    // A marker names its side's count in words.
    for (const side of Object.keys(want)) {
      const marker = graph(page).locator(`[data-edge-marker="${side}"]`);
      await expect(marker).toHaveText(/^\d+ more$/);
      // A Chip, not a pill of its own (CHIP-9).
      await expect(marker).toHaveClass(/\bchip\b/);
    }
  });
});

// from matt-board test/seam2/19-graph.spec.ts ("at an earlier moment, ghosts sit where their tickets end up and every node is where it is live")
test("at an earlier moment, ghosts sit where their tickets end up, every node is where it is live, and no live chip shows", async ({
  page,
  site,
  box,
}) => {
  await openEffort(page, site, box, REPLAY);
  await expect(nodeEl(page, "pr")).toBeVisible();
  await expect(graph(page)).toHaveAttribute("data-live", "true");
  const live = await graphPositions(page);
  expect(await ghostNodes(page)).toEqual([]);

  const then = served(page, box, REPLAY, world.replayEarly);
  await page.goto(`${site}/e/${BOX}/${REPLAY}?at=${world.replayEarly}`);
  const moment = await then;
  const ghosts = moment.nodes.filter((n) => n.ghost).map(idOf);
  expect(ghosts.sort()).toEqual(["build:02", "decision:03", "pr"]);
  await expect(graph(page)).toHaveAttribute("data-live", "false");
  await expect(graph(page).locator("[data-graph-world] [data-node][data-ghost]")).toHaveCount(
    ghosts.length,
  );
  expect((await ghostNodes(page)).sort()).toEqual(ghosts.sort());
  for (const id of ghosts) {
    await expect(nodeEl(page, id)).toHaveClass(/\bnode-ghost\b/);
    if (id !== "pr") await expect(nodeEl(page, id)).toContainText("not recorded yet");
    // CHIP-6: none of a ticket's ordinary chips on a ghost.
    await expect(
      nodeEl(page, id).locator(
        "[data-ticket-type], [data-sha], [data-agent], [data-more-agents], [data-diagnosis]",
      ),
    ).toHaveCount(0);
    await expect(nodeEl(page, id)).not.toHaveAttribute("data-type-stripe");
  }
  expect(await graphPositions(page)).toEqual(live);
  // No live chips: no liveness, no "Open in T3".
  await openNode(page, "build:01");
  await expect(detail(page).locator("[data-liveness]")).toHaveCount(0);
  await expect(detail(page).locator("[data-t3-link]")).toHaveCount(0);
  await expect(detail(page)).toContainText("You are looking at a past moment.");
});

test.describe("the node detail", () => {
  // from matt-board test/seam2/19-graph.spec.ts ("it shows state, type, agent, blockers, unblocks, SHA and Documents; a blocker selects that node; Open room lands on the room")
  test("it shows state, type, agents, blockers, unblocks and SHA; a blocker selects that node; Escape closes it; Open room lands on the room", async ({
    page,
    site,
    box,
  }) => {
    await openEffort(page, site, box, LANES);
    await openNode(page, "build:04");
    await expect(detail(page).locator("[data-detail-title]")).toHaveText(`B4${JOIN}Wire`);
    await expect(field(page, "state").locator("[data-node-state]")).toHaveText("next");
    await expect(field(page, "type").locator("[data-ticket-type]")).toHaveText("Build");
    await expect(field(page, "type").locator("[data-room-kind]")).toHaveCount(0);
    await expect(field(page, "blocked-by")).toContainText(`B1${JOIN}Core`);
    await expect(field(page, "blocked-by")).toContainText(`B3${JOIN}Docs`);
    await expect(field(page, "unblocks")).toHaveText("nothing yet");
    await expect(detail(page)).toContainText("none attached");
    await expect(nodeEl(page, "build:04").locator("[data-node-body]")).toHaveAttribute(
      "aria-pressed",
      "true",
    );

    // A blocker selects its node.
    await field(page, "blocked-by").locator('[data-ticket-ref="build:03"]').click();
    await expect(detail(page).locator("[data-detail-title]")).toHaveText(`B3${JOIN}Docs`);
    await expect(field(page, "state").locator("[data-node-state]")).toHaveText("merged");
    await expect(field(page, "sha")).toHaveText(SHA.slice(0, 7));
    await expect(field(page, "unblocks")).toContainText(`B4${JOIN}Wire`);
    await expect(nodeEl(page, "build:03").locator("[data-node-body]")).toHaveAttribute(
      "aria-pressed",
      "true",
    );

    await page.keyboard.press("Escape");
    await expect(detail(page)).toHaveCount(0);

    await openNode(page, "decision:02");
    await expect(detailAgent(page, "Room-02").locator('[data-role="room"]')).toBeVisible();
    await detail(page).locator("[data-room-link]").click();
    await expect(page).toHaveURL(`${site}/e/${BOX}/${LANES}/rooms/02`);
  });
});

test.describe("on the phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  // from matt-board test/seam2/39-drill-views.spec.ts (the phone's list) and 22-effort-chrome.spec.ts (the phone's flat list)
  test("the graph is a list of the same nodes, each row at least 44 px, its Type badge and every agent in full, and a row opens its detail", async ({
    page,
    site,
    box,
  }) => {
    const model = await openAgents(page, site, box);
    const rows = graph(page).locator("[data-graph-phone] [data-node]");
    await expect(rows).toHaveCount(model.nodes.length);
    for (const row of await rows.all()) {
      const size = await row.locator("[data-node-body]").boundingBox();
      expect(size?.height ?? 0).toBeGreaterThanOrEqual(44);
    }
    // Every agent in full: the phone's rows wrap and never give way (ADR 0049).
    // [ticket, agent, role, provider, model as drawn, a Sub-session]
    const cases = [
      ["decision:01", "Room-01", "room", "anthropic", "Opus 5.5", true],
      ["decision:01", "Helper-01", "helper", "anthropic", "Haiku 5.5", false],
      ["build:01", "Lane-B1", "lane", "openai", "gpt-6.2-sol", true],
      ["build:01", "Reviewer-B1", "reviewer", "anthropic", "Opus 5.5", true],
      ["build:02", "Lane-B2", "lane", "openai", "gpt-6.2-sol", true],
    ] as const;
    for (const [ticket, name, role, provider, drawn, sub] of cases) {
      const agent = nodeEl(page, ticket).locator(`[data-agent="${name}"]`);
      await expect(agent, name).toHaveAttribute("data-role", role);
      await expect(agent.locator("[data-provider]"), name).toHaveAttribute(
        "data-provider",
        provider,
      );
      await expect(agent.locator("[data-agent-model]"), name).toContainText(drawn);
      await expect(agent.locator('[data-icon="message-square"]'), name).toHaveCount(sub ? 1 : 0);
    }
    await expect(rows.locator("[data-more-agents]")).toHaveCount(0);
    // The same Type badge, with no word, and the stripe.
    const badge = nodeEl(page, "build:01").locator("[data-type-badge]");
    await expect(badge).toHaveAttribute("data-ticket-type", "build");
    await expect(badge).toHaveText("");
    await expect(nodeEl(page, "build:01").getByRole("img", { name: "Build" })).toBeVisible();
    expect((await nodeEl(page, "build:01").evaluate(stripeOf)).width).toBe("3px");
    await openNode(page, "build:01");
    await expect(detailAgent(page, "Lane-B1").locator('[data-role="lane"]')).toBeVisible();
    await expect(detailAgent(page, "Reviewer-B1").locator('[data-role="reviewer"]')).toBeVisible();
    // The detail opens under its row, as wide as the row: never the Mac's fixed side panel.
    const row = await nodeEl(page, "build:01").boundingBox();
    const panel = await detail(page).boundingBox();
    expect(Math.abs((panel?.width ?? 0) - (row?.width ?? 0))).toBeLessThanOrEqual(2);
    expect(panel?.width ?? 0).not.toBe(300);
    // Its controls are at least 44 px: "Open in T3" and the close button.
    const links = detail(page).locator("[data-t3-link], [data-detail-close]");
    expect(await links.count()).toBeGreaterThan(1);
    for (const control of await links.all()) {
      expect((await control.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
    }
  });
});
