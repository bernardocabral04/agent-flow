// The asks fixture world (ticket 74): one effort on the box whose main has
// stopped on every kind of ask, for `asks.spec.ts`.
//
// Each world is a temp dir holding:
// - `repo/.scratch/e/`: the effort's scratch dir, with the round-3 packet
//   `ESCALATION-04-review.md` (a Document main lists with `documents`) and
//   `images/diff.png` (an image the consent ask's Card shows);
// - `state/efforts/asks-2026-12-12/status.jsonl`: main's Status Record, as
//   `crates/store/src/journal_write.rs` appends it (`{ v, at, effort, writer,
//   op }`): `open`, build ticket 04, the `documents` write, then the asks.
//
// | ask | kind | ticket | Card |
// |---|---|---|---|
// | 1 | consent | build:04 | Force-push: A allows (held), B, C; an image in its body |
// | 2 | fyi | none | The sync batch size: A Keep 50, B Take 200 |
// | 3 | secret | build:04 | The staging Redis password: one field |
// | 4 | hard-stop | build:04 | The round-3 Escalation: Waive, One more round, Re-scope, Cancel the ticket |
// | 5 | hard-stop | none | The ledger hard stop: Allow, Refuse |
// | 6 | pr | none | The PR: no options, no Send |
// | 7 | hard-stop | none | closed by main, answered "via conversation" |
//
// The fake T3 takes one `dispatchCommand` per `acceptDispatches` call's
// count: each answer the daemon dispatches to main needs one.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import type { FakeT3, TapeFrame } from "../../fake-t3.ts";
import { BOX, test as base, openPaired, type TestEnvironment } from "../../fixture.ts";

/** The effort. */
export const ASKS = "asks-2026-12-12";

/** The effort page's path. */
export const EFFORT_PATH = `/e/${BOX}/${ASKS}`;

/** Main's T3 thread. */
export const MAIN_THREAD = "t-main-asks";

/** The packet's file name, a Document of main's. */
export const PACKET = "ESCALATION-04-review.md";

/** A 1×1 PNG: an image the route serves. */
const PNG = Buffer.from(
  "89504e470d0a1a0a0000000d4948445200000001000000010806000000" +
    "1f15c4890000000d49444154789c6360000002000154a24f5d0000000049454e44ae426082",
  "hex",
);

/** One world. */
export interface AsksWorld {
  /** The box's state folder. */
  state: string;
  /** The effort's scratch dir. */
  scratch: string;
  /** Removes it. */
  dispose(): void;
}

/** A new world in a temp dir. */
export function asksWorld(): AsksWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-asks-"));
  const repo = join(root, "repo");
  const scratch = join(repo, ".scratch", "e");
  mkdirSync(join(scratch, "images"), { recursive: true });
  mkdirSync(join(scratch, "issues"), { recursive: true });
  writeFileSync(join(scratch, "images", "diff.png"), PNG);
  writeFileSync(join(scratch, "issues", "04-redis.md"), "# 04: Redis token bucket\n");
  const packet = join(scratch, PACKET);
  writeFileSync(
    packet,
    "# build:04 — the review gate does not converge\n\n" +
      "## Diagnosis\n\nReviewer drift: each round raises a new style finding.\n",
  );

  const state = join(root, "state");
  const effortDir = join(state, "efforts", ASKS);
  mkdirSync(effortDir, { recursive: true });
  const option = (letter: string, text: string) => ({ letter, text });
  const ops: unknown[] = [
    {
      verb: "open",
      repoRoot: repo,
      scratchDir: scratch,
      title: "asks",
      environment: BOX,
      main: { harness: "claude-t3", threadId: MAIN_THREAD },
    },
    {
      verb: "ticket",
      path: join(scratch, "issues", "04-redis.md"),
      id: "build:04",
      title: "Redis token bucket",
      type: null,
      blockers: [],
    },
    { verb: "documents", paths: [packet] },
    {
      verb: "ask-open",
      kind: "consent",
      ticket: "build:04",
      card: {
        title: "Allow a force-push of feat/b4-redis?",
        body: `B4's lane rebased onto main. Pushing it replaces 3 commits on the remote.\n\n![The rebased diff](${join(scratch, "images", "diff.png")})`,
        options: [
          option("A", "Allow: main force-pushes the rebased branch"),
          option("B", "Don't: main merges main into the branch instead"),
          option("C", "Stop B4 until I look at it"),
        ],
        recommendation: { option: "A", text: "Allow it", why: "The lease guards the remote." },
        consent: "A",
      },
    },
    {
      verb: "ask-open",
      kind: "fyi",
      card: {
        title: "The sync batch size",
        body: "The spec says 50; the probe ran best at 200.",
        options: [option("A", "Keep 50"), option("B", "Take 200")],
      },
    },
    {
      verb: "ask-open",
      kind: "secret",
      ticket: "build:04",
      card: {
        title: "The staging Redis password",
        body: "B4's integration test logs in to `redis-staging.internal`.",
        options: [],
      },
    },
    {
      verb: "ask-open",
      kind: "hard-stop",
      ticket: "build:04",
      card: {
        title: "build:04 — the gate does not converge (round 3)",
        body:
          "Reviewer drift: each round raises a new style finding.\n\n" +
          "| Round | Own findings | Reviewer's findings | Fixed |\n" +
          "|---|---|---|---|\n" +
          "| 1 | 2 | 3 | 5 |\n" +
          "| 2 | 0 | 2 | 2 |\n\n" +
          `[The full packet](${packet})`,
        options: [
          option("A", "Waive"),
          option("B", "One more round"),
          option("C", "Re-scope"),
          option("D", "Cancel the ticket"),
        ],
      },
    },
    {
      verb: "ask-open",
      kind: "hard-stop",
      card: {
        title: "The conformance ledger grew",
        body:
          "Ledger `docs/agents/ledgers/C1.txt` grew by 2 entries.\n\n" +
          "- `web/src/views/x.css: #fff`\n- `web/src/views/y.css: #000`\n\n" +
          "Rules: DS-1\n\nThe lane's reason: the vendored widget ships its own colours.",
        options: [option("A", "Allow"), option("B", "Refuse")],
      },
    },
    {
      verb: "ask-open",
      kind: "pr",
      card: {
        title: "Merge the PR",
        body: "[PR #7](https://github.com/acme/asks/pull/7) is ready.",
        options: [],
      },
    },
    {
      verb: "ask-open",
      kind: "hard-stop",
      card: {
        title: "Which region?",
        body: "The deploy needs a region.",
        options: [option("A", "eu-west"), option("B", "us-east")],
      },
    },
    {
      verb: "ask-closed",
      ask: 7,
      answer: { kind: "text", text: "Frankfurt, as last time" },
      via: { kind: "conversation" },
    },
  ];
  const lines = ops.map((op, i) =>
    JSON.stringify({ v: 2, at: 1765500000000 + i * 60_000, effort: ASKS, writer: "main", op }),
  );
  writeFileSync(join(effortDir, "status.jsonl"), `${lines.join("\n")}\n`);

  return { state, scratch, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

/** The fake T3 takes `count` more `dispatchCommand` requests, each answered with success. */
export function acceptDispatches(t3: FakeT3, count: number): void {
  const frames: TapeFrame[] = [];
  for (let i = 0; i < count; i++) {
    const id = `asks-dispatch-${Date.now()}-${i}`;
    frames.push(
      {
        dir: "out",
        frame: { _tag: "Request", id, tag: "orchestration.dispatchCommand", payload: {} },
      },
      {
        dir: "in",
        frame: { _tag: "Exit", requestId: id, exit: { _tag: "Success", value: { sequence: i } } },
      },
    );
  }
  t3.replay(frames);
}

/** The text of each answer dispatched to main's thread, in order. */
export function dispatchedTexts(t3: FakeT3): string[] {
  return t3
    .requestsOf("orchestration.dispatchCommand")
    .filter((frame) => frame.payload?.threadId === MAIN_THREAD)
    .map((frame) => String(frame.payload?.text ?? ""));
}

/** The writes the page sent the box on its ask routes: path and JSON body. */
export function askWrites(box: TestEnvironment): { url: string; body: unknown }[] {
  return box
    .passed()
    .filter((p) => p.method === "POST" && /\/api\/efforts\/[^/]+\/asks\//.test(p.url))
    .map((p) => ({ url: p.url, body: p.body === "" ? null : JSON.parse(p.body) }));
}

/**
 * Waits until `box`'s daemon reaches the fake T3: before then an answer is
 * refused `unavailable` ("T3 does not answer"), as it should be, and nothing
 * is logged. Its log starts afresh on each start of the daemon.
 */
export async function reachAnswers(box: TestEnvironment): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (!box.daemonLogs().includes("t3 reach answers")) {
    if (Date.now() > deadline) throw new Error(`the box never reached T3:\n${box.daemonLogs()}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** Opens the effort page paired with `box`, once its daemon reaches T3. */
export async function openAsks(page: Page, site: string, box: TestEnvironment): Promise<void> {
  await reachAnswers(box);
  await openPaired(page, site, EFFORT_PATH, [box]);
}

/** Seam 2's fixtures, with a fresh world each test and the box's state the world's. */
export const test = base.extend<{ world: AsksWorld }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright's fixture signature.
  world: async ({}, use) => {
    const world = asksWorld();
    await use(world);
    world.dispose();
  },
  boxOptions: async ({ world }, use) => {
    await use({ state: world.state });
  },
});
