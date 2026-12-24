// The room-context fixture world (ticket 76): two efforts on the box whose
// rooms carry what the room's context draws, for `room-context.spec.ts`,
// `prototype.spec.ts` and `room-types.spec.ts`.
//
// Each world is a temp dir holding, as `crates/store/src/journal_write.rs`
// appends them (`{ v, at, effort, writer, op }`):
// - `repo/.scratch/ctx/`: CONTEXT's scratch dir, with a ticket file per
//   decision ticket and `proto/send-button.html`, the Prototype;
// - `state/efforts/<effort>/status.jsonl`: main's Status Record, `open` on
//   main's own thread, then the tickets (and 03 resolved);
// - `state/efforts/<effort>/rooms/NN/record.jsonl`: each room's Record,
//   `create` then patches, each on its own thread `t-ctx-NN`.
//
// CONTEXT (`context-2026-12-13`): 03 → 04 → 05, and 06, 07, 08 apart.
//
// | room | type | agent | Record | Cards |
// |---|---|---|---|---|
// | 03 | — | — | (no room: the ticket is resolved, terms only) | — |
// | 04 | technical | Claude, claude-opus-5-5 | waiting | 4.1 (a thread of two), 4.2 (none), R (the Resolution card) |
// | 06 | domain | OpenAI, gpt-6.2-sol, Codex in T3 | waiting | 6.1 |
// | 07 | experience, prototype | Claude, claude-sonnet-5-5 | waiting, Prototype v1 with one feedback entry | 7.1, 7.2 |
// | 08 | none | Claude, claude-opus-5-5 | waiting | 8.1 |
//
// OTHER (`other-2026-12-13`): room 09 waiting, the oldest wait of all.
//
// So from room 04, the strip counts 06, 07, 08 and OTHER's 09, and its jump
// goes to 06 (this effort first, the longest waiting of its own).
//
// A world's times are relative to when it is made.

import {
  appendFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { BrowserContext, Page, Route } from "@playwright/test";
import { type FakeT3, type Frame, type TapeFrame, threadRow, withFields } from "../../fake-t3.ts";
import { BOX, test as base, openPaired, type TestEnvironment } from "../../fixture.ts";
import { ALLOWED_DEVICE, serveHeaders } from "../../whois.ts";

/** The effort whose rooms the specs open. */
export const CONTEXT = "context-2026-12-13";
/** The other effort, holding the oldest wait. */
export const OTHER = "other-2026-12-13";

/** Each effort's main thread. */
export const mainThread = (effort: string): string => `t-main-${effort.slice(0, 5)}`;
/** Room `NN`'s T3 thread (rooms are numbered apart across both efforts). */
export const roomThread = (room: string): string => `t-ctx-${room}`;
/** Room `NN`'s page path. */
export const roomPath = (room: string, effort = CONTEXT): string =>
  `/e/${BOX}/${effort}/rooms/${room}`;

const MINUTE = 60_000;

/**
 * The Prototype: a page whose script marks its title (so a spec sees it ran)
 * and counts its own submits (so a spec sees whether the frame reloaded).
 */
export const PROTOTYPE_HTML = `<!doctype html>
<html><head><meta charset="utf-8"><title>Send button</title></head>
<body>
<h1 id="title">Send button</h1>
<form id="f"><button type="submit">Submit</button></form>
<p id="submits">submits: 0</p>
<script>
document.getElementById("title").textContent += " (script ran)";
let n = 0;
document.getElementById("f").addEventListener("submit", (e) => {
  e.preventDefault();
  n++;
  document.getElementById("submits").textContent = "submits: " + n;
});
</script>
</body></html>
`;

/** One world. */
export interface ContextWorld {
  /** The box's state folder, copied into the daemon's state dir. */
  state: string;
  /** CONTEXT's scratch dir. */
  scratch: string;
  /** When it was made. */
  now: number;
  dispose(): void;
}

const option = (letter: string, text: string) => ({ letter, text });

/** A Card `id` with options A and B, recommending A. */
function simpleCard(id: string, title: string): Frame {
  return {
    id,
    round: 1,
    title,
    options: [option("A", "Yes"), option("B", "No")],
    recommendation: { option: "A", text: "Yes", why: "It is simpler." },
  };
}

/** Room 04's Cards. */
export function room04Cards(): Frame[] {
  return [
    {
      id: "4.1",
      round: 1,
      title: "How long do journals keep history?",
      options: [option("A", "Forever"), option("B", "Thirty days")],
      recommendation: { option: "B", text: "Thirty days", why: "A month of undo." },
      thread: [
        { who: "agent", text: "Compaction loses blame older than **30 days**." },
        { who: "user", text: "Fine for v1?" },
      ],
    },
    {
      id: "4.2",
      round: 1,
      title: "Where do the backups live?",
      options: [option("A", "Beside the journal"), option("B", "In the state directory")],
      recommendation: { option: "A", text: "Beside the journal", why: "One folder to back up." },
    },
    {
      id: "R",
      round: 1,
      title: "Resolution",
      resolution: {
        decision: "Journals keep thirty days.",
        adr: { kind: "terms-only" },
        terms: ["Journal"],
        assumptions: [],
      },
    },
  ];
}

/** One room as the world writes it. */
interface RoomSpec {
  effort: string;
  ticket: string;
  title: string;
  ticketType: string;
  kind: "grilling" | "prototype";
  type: string | null;
  harness: "claude-t3" | "codex-t3";
  agent: { provider: string; model: string };
  since: number;
  patch: Frame;
}

/** Writes one Status Record. */
function writeStatus(state: string, effort: string, ops: unknown[], start: number): void {
  const dir = join(state, "efforts", effort);
  mkdirSync(dir, { recursive: true });
  const lines = ops.map((op, i) =>
    JSON.stringify({ v: 2, at: start + i * 1000, effort, writer: "main", op }),
  );
  writeFileSync(join(dir, "status.jsonl"), `${lines.join("\n")}\n`);
}

/** A new world in a temp dir. */
export function contextWorld(): ContextWorld {
  const now = Date.now();
  const root = mkdtempSync(join(tmpdir(), "af-seam2-ctx-"));
  const repo = join(root, "repo");
  const scratch = join(repo, ".scratch", "ctx");
  const otherScratch = join(repo, ".scratch", "other");
  for (const dir of [
    join(scratch, "issues"),
    join(scratch, "proto"),
    join(otherScratch, "issues"),
  ]) {
    mkdirSync(dir, { recursive: true });
  }
  const proto = join(scratch, "proto", "send-button.html");
  writeFileSync(proto, PROTOTYPE_HTML);
  const state = join(root, "state");
  const start = now - 60 * MINUTE;

  const ticket = (dir: string, nn: string, title: string, type: string, blockers: string[]) => {
    const path = join(dir, "issues", `${nn}.md`);
    writeFileSync(path, `# ${nn}: ${title}\n`);
    return { verb: "ticket", path, id: `decision:${nn}`, title, type, blockers };
  };
  const open = (effort: string, dir: string, title: string) => ({
    verb: "open",
    repoRoot: repo,
    scratchDir: dir,
    title,
    environment: BOX,
    main: { harness: "claude-t3", threadId: mainThread(effort) },
  });

  writeStatus(
    state,
    CONTEXT,
    [
      open(CONTEXT, scratch, "room context"),
      ticket(scratch, "03", "Question three", "grilling", []),
      ticket(scratch, "04", "Journal history", "grilling", ["decision:03"]),
      ticket(scratch, "05", "Question five", "grilling", ["decision:04"]),
      ticket(scratch, "06", "Backup place", "grilling", []),
      ticket(scratch, "07", "Send button", "prototype", []),
      ticket(scratch, "08", "Untyped question", "grilling", []),
      {
        verb: "state",
        ticket: "decision:03",
        state: "resolved",
        resolution: { kind: "terms-only" },
      },
    ],
    start,
  );
  writeStatus(
    state,
    OTHER,
    [
      open(OTHER, otherScratch, "other work"),
      ticket(otherScratch, "09", "Beta question", "grilling", []),
    ],
    start - 30 * MINUTE,
  );

  const claude = { provider: "anthropic", model: "claude-opus-5-5" };
  const rooms: Record<string, RoomSpec> = {
    "04": {
      effort: CONTEXT,
      ticket: "04",
      title: "Journal history",
      ticketType: "grilling",
      kind: "grilling",
      type: "technical",
      harness: "claude-t3",
      agent: claude,
      since: start + 10 * MINUTE,
      patch: { status: "waiting", cards: room04Cards() },
    },
    "06": {
      effort: CONTEXT,
      ticket: "06",
      title: "Backup place",
      ticketType: "grilling",
      kind: "grilling",
      type: "domain",
      harness: "codex-t3",
      agent: { provider: "openai", model: "gpt-6.2-sol" },
      since: start + 11 * MINUTE,
      patch: { status: "waiting", cards: [simpleCard("6.1", "Beside the journal?")] },
    },
    "07": {
      effort: CONTEXT,
      ticket: "07",
      title: "Send button",
      ticketType: "prototype",
      kind: "prototype",
      type: "experience",
      harness: "claude-t3",
      agent: { provider: "anthropic", model: "claude-sonnet-5-5" },
      since: start + 12 * MINUTE,
      patch: {
        status: "waiting",
        cards: [
          simpleCard("7.1", "Does the Send button read right?"),
          simpleCard("7.2", "A second card"),
        ],
        prototype: {
          question: "How does the Send button read?",
          branch: "UI",
          file: proto,
          version: 1,
          note: "Three states.",
          feedback: [{ who: "agent", text: "Tell me what reads **wrong**." }],
        },
      },
    },
    "08": {
      effort: CONTEXT,
      ticket: "08",
      title: "Untyped question",
      ticketType: "grilling",
      kind: "grilling",
      type: null,
      harness: "claude-t3",
      agent: claude,
      since: start + 13 * MINUTE,
      patch: { status: "waiting", cards: [simpleCard("8.1", "Which?")] },
    },
    "09": {
      effort: OTHER,
      ticket: "09",
      title: "Beta question",
      ticketType: "grilling",
      kind: "grilling",
      type: null,
      harness: "claude-t3",
      agent: claude,
      since: start - 20 * MINUTE,
      patch: { status: "waiting", cards: [simpleCard("9.1", "Beta?")] },
    },
  };
  for (const [nn, room] of Object.entries(rooms)) {
    const address = { harness: room.harness, threadId: roomThread(nn) };
    const ops = [
      {
        at: room.since - MINUTE,
        op: {
          verb: "create",
          address,
          agent: room.agent,
          ticket: `decision:${room.ticket}`,
          name: `room-${nn}`,
          kind: room.kind,
          ...(room.type === null ? {} : { type: room.type }),
          resolvedPath: join(room.effort === CONTEXT ? scratch : otherScratch, `RESOLVED-${nn}.md`),
        },
      },
      { at: room.since, op: { verb: "patch", address, patch: room.patch } },
    ];
    const dir = join(state, "efforts", room.effort, "rooms", nn);
    mkdirSync(dir, { recursive: true });
    writeFileSync(
      join(dir, "record.jsonl"),
      `${ops.map(({ at, op }) => JSON.stringify({ v: 2, at, effort: room.effort, writer: `room:${nn}`, op })).join("\n")}\n`,
    );
  }

  return { state, scratch, now, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

// ---------------------------------------------------------------------------
// The running daemon's files

/** Which effort room `NN` is in. */
const effortOf = (room: string): string => (room === "09" ? OTHER : CONTEXT);

/** Room `NN`'s directory in `box`'s state. */
function roomDir(box: TestEnvironment, room: string): string {
  return join(box.stateDir, "efforts", effortOf(room), "rooms", room);
}

/** A patch room `NN` makes now: one Record line on its own thread. */
export function patchRoom(box: TestEnvironment, room: string, patch: Frame): void {
  const address = { harness: room === "06" ? "codex-t3" : "claude-t3", threadId: roomThread(room) };
  const line = {
    v: 2,
    at: Date.now(),
    effort: effortOf(room),
    writer: `room:${room}`,
    op: { verb: "patch", address, patch },
  };
  appendFileSync(join(roomDir(box, room), "record.jsonl"), `${JSON.stringify(line)}\n`);
}

/** One line of a room's Send log. */
export interface SendLogLine {
  type: string;
  n: number;
  actions?: Frame[];
}

/** Room `NN`'s Send log, line by line; empty while there is none. */
export function sendLog(box: TestEnvironment, room: string): SendLogLine[] {
  let text: string;
  try {
    text = readFileSync(join(roomDir(box, room), "sends.jsonl"), "utf8");
  } catch {
    return [];
  }
  return text
    .split("\n")
    .filter((line) => line.trim() !== "")
    .map((line) => JSON.parse(line) as SendLogLine);
}

/** Room `NN`'s staged items as the daemon stores them; null while none. */
export function storedStaged(box: TestEnvironment, room: string): Frame | null {
  try {
    return JSON.parse(
      readFileSync(join(box.stateDir, "staged", effortOf(room), `${room}.json`), "utf8"),
    ) as Frame;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// The fake T3

/** The fake T3 takes `count` more `dispatchCommand` requests, each answered with success. */
export function acceptDispatches(t3: FakeT3, count: number): void {
  const frames: TapeFrame[] = [];
  for (let i = 0; i < count; i++) {
    const id = `ctx-dispatch-${Date.now()}-${i}`;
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

/** The text of each Send dispatched to room `NN`'s thread, in order. */
export function dispatchedTo(t3: FakeT3, room: string): string[] {
  return t3
    .requestsOf("orchestration.dispatchCommand")
    .filter((frame) => frame.payload?.threadId === roomThread(room))
    .map((frame) => String(frame.payload?.text ?? ""));
}

/** Waits until `box`'s daemon reaches the fake T3. */
async function reachAnswers(box: TestEnvironment): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (!box.daemonLogs().includes("t3 reach answers")) {
    if (Date.now() > deadline) throw new Error(`the box never reached T3:\n${box.daemonLogs()}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** A thread idle (`completed`), under `id`. */
const idle = (id: string): Frame => withFields(threadRow("dispatch"), { id });

/** `effort`'s main thread, idle. */
export const mainIdle = (effort: string): Frame => idle(mainThread(effort));

/**
 * Shows `effort`'s main waiting on a person in T3 (a permission prompt): an
 * item Bernardo answers in T3, never on the Board.
 */
export function showMainPrompt(box: TestEnvironment, effort: string): void {
  box.t3.setThread(
    withFields(threadRow("permission-prompt"), {
      id: mainThread(effort),
      pendingRuntimeRequest: {
        id: "runtime-request:seam2-ctx",
        kind: "command",
        createdAt: new Date().toISOString(),
        blocking: true,
      },
    }),
  );
}

/** The port `tailscale serve` puts the Prototype listener on (`PROTOTYPE_SERVE_PORT`, ADR 0034). */
const PROTOTYPE_SERVE_PORT = 8447;

/**
 * Stands in for `tailscale serve` in front of `box`'s Prototype listener, for
 * every page of `context` (the frame, full screen, a new tab): a request to
 * the Prototype URL the daemon hands out (the API's host on 8447) reaches
 * the listener's own port with what serve adds for ALLOWED_DEVICE, and its
 * answer, headers and all, comes back. The common fixture's serve stand-in
 * fronts only the API, and 8447 cannot be bound by parallel workers.
 */
/** Each request that reached the Prototype listener through serve, per Environment: its URL and Referer. */
const prototypeRequests = new WeakMap<TestEnvironment, { url: string; referer: string | null }[]>();

/** Every request the page and its tabs sent to `box`'s Prototype listener so far. */
export function prototypeRequestsOf(
  box: TestEnvironment,
): { url: string; referer: string | null }[] {
  return [...(prototypeRequests.get(box) ?? [])];
}

export async function servePrototypes(
  context: BrowserContext,
  box: TestEnvironment,
): Promise<void> {
  const seen = prototypeRequests.get(box) ?? [];
  prototypeRequests.set(box, seen);
  const origin = new URL(box.address);
  origin.port = String(PROTOTYPE_SERVE_PORT);
  // The listener's port: the fixture keeps it private, as the daemon's env names it.
  const listener = (box as unknown as { ports: { prototype: number } }).ports.prototype;
  await context.route(`${origin.origin}/**`, async (route: Route) => {
    seen.push({ url: route.request().url(), referer: route.request().headers().referer ?? null });
    const url = new URL(route.request().url());
    url.port = String(listener);
    const headers = { ...route.request().headers(), ...serveHeaders(ALLOWED_DEVICE) };
    try {
      const response = await route.fetch({ url: url.toString(), headers });
      await route.fulfill({ response });
    } catch {
      await route.abort().catch(() => undefined);
    }
  });
}

/**
 * Shows both mains and every room's thread idle once the box reaches T3 (but
 * the rooms in `unlisted`, whose threads the fake T3 never lists), then opens
 * room `NN`'s page paired with the box. The fake T3 answers T3's Environment
 * descriptor, so the daemon serves each listed thread's "Open in T3" link.
 */
export async function openRoom(
  page: Page,
  site: string,
  box: TestEnvironment,
  room: string,
  { unlisted = [] }: { unlisted?: readonly string[] } = {},
): Promise<void> {
  await reachAnswers(box);
  for (const effort of [CONTEXT, OTHER]) box.t3.setThread(idle(mainThread(effort)));
  for (const nn of ["04", "06", "07", "08", "09"]) {
    if (!unlisted.includes(nn)) box.t3.setThread(idle(roomThread(nn)));
  }
  await servePrototypes(page.context(), box);
  await openPaired(page, site, roomPath(room, effortOf(room)), [box]);
}

/** The box's room view of room `NN`, the next time the page reads it (200). */
export function servedRoom(page: Page, box: TestEnvironment, room: string): Promise<Frame> {
  const path = `${box.address}/api/efforts/${effortOf(room)}/rooms/${room}`;
  return page
    .waitForResponse(
      (r) => r.url() === path && r.request().method() === "GET" && r.status() === 200,
    )
    .then((r) => r.json() as Promise<Frame>);
}

/** Seam 2's fixtures, with a fresh world each test and the box's state the world's. */
export const test = base.extend<{ world: ContextWorld }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright's fixture signature.
  world: async ({}, use) => {
    const world = contextWorld();
    await use(world);
    world.dispose();
  },
  boxOptions: async ({ world }, use) => {
    await use({ state: world.state });
  },
});
