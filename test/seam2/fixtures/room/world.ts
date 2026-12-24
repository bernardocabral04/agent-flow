// The room fixture world (ticket 75): one effort on the box whose rooms
// stand in every state the room view draws, for `room.spec.ts`.
//
// Each world is a temp dir holding:
// - `repo/.scratch/e/`: the effort's scratch dir, with a decision ticket's
//   file per room and `images/layout.png` (a Card body's image);
// - `state/efforts/rooms-2026-12-13/status.jsonl`: main's Status Record, as
//   `crates/store/src/journal_write.rs` appends it (`{ v, at, effort, writer,
//   op }`): `open` on main's thread and decision tickets 04 to 09;
// - `state/efforts/rooms-2026-12-13/rooms/NN/record.jsonl`: each room's
//   Record, `create` then patches, each on its own thread `t-room-NN`.
//
// | room | Record | its thread (shown by the test) | Cards |
// |---|---|---|---|
// | 04 | waiting | idle | 4.1 (A B C, rec B, ADR-worthy, updated, an image), 4.2 (A B, rec A, depends on 4.1), 4.3 (answered via conversation) |
// | 05 | waiting | none: the room is offline | 5.1 (A B, rec A) |
// | 06 | resolved | idle | 6.1 answered in Send #1, the Resolution card accepted in Send #1 |
// | 07 | working since a minute before the world | running | 7.1 (A B, rec A) |
// | 08 | working since six minutes before the world | running | 8.1 (A B, rec A) |
// | 09 | waiting | idle | 9.1 (A B, rec A), 9.2 (rec B), the Resolution card (terms only) |
// | 10 | waiting, Send #1 delivered and not handled | none: the room is offline | 10.1 (A B, rec A) |
//
// Card 4.2 also carries the pros/cons table an explore asked for. Room 10's
// Send log (`sends.jsonl`, as `store::send_log` writes it) holds Send #1 and
// its `delivered` line.
//
// A world's times are relative to when it is made, so room 07 is still
// within its five-minute unlock while a test runs and room 08 is past it.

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
import type { Page } from "@playwright/test";
import { type FakeT3, type Frame, type TapeFrame, threadRow, withFields } from "../../fake-t3.ts";
import { BOX, test as base, openPaired, type TestEnvironment } from "../../fixture.ts";

/** The effort. */
export const ROOMS = "rooms-2026-12-13";

/** Main's T3 thread. */
export const MAIN_THREAD = "t-main-rooms";

/** Room `NN`'s T3 thread. */
export const roomThread = (room: string): string => `t-room-${room}`;

/** Room `NN`'s page path. */
export const roomPath = (room: string): string => `/e/${BOX}/${ROOMS}/rooms/${room}`;

const MINUTE = 60_000;

/** A 1×1 PNG: an image the route serves. */
const PNG = Buffer.from(
  "89504e470d0a1a0a0000000d4948445200000001000000010806000000" +
    "1f15c4890000000d49444154789c6360000002000154a24f5d0000000049454e44ae426082",
  "hex",
);

/** One world. */
export interface RoomWorld {
  /** The box's state folder, copied into the daemon's state dir. */
  state: string;
  /** The effort's scratch dir. */
  scratch: string;
  /** When it was made: its times count back from here. */
  now: number;
  /** Removes it. */
  dispose(): void;
}

const option = (letter: string, text: string) => ({ letter, text });

/** The rooms' ticket titles, by number. */
const TICKETS: Readonly<Record<string, string>> = {
  "04": "How long do journals keep history?",
  "05": "Which transport?",
  "06": "How are rooms named?",
  "07": "How wide is the Sidebar?",
  "08": "Does the Sidebar fold?",
  "09": "Which store?",
  "10": "Which clock?",
};

/** Room 04's first Round. */
export function room04Cards(scratch: string): Frame[] {
  return [
    {
      id: "4.1",
      round: 1,
      title: "How long do journals keep history?",
      body: `Journals grow with every write.\n\n![The layout](${join(scratch, "images", "layout.png")})`,
      options: [
        option("A", "Forever"),
        option("B", "Thirty days"),
        option("C", "Compact every week"),
      ],
      recommendation: {
        option: "B",
        text: "Thirty days",
        why: "Keeps a month of undo without unbounded growth.",
      },
      durable: true,
      updated: true,
    },
    {
      id: "4.2",
      round: 1,
      title: "Where do the backups live?",
      options: [option("A", "Beside the journal"), option("B", "In the state directory")],
      recommendation: { option: "A", text: "Beside the journal", why: "One folder to back up." },
      dependsOn: ["4.1"],
      explore: {
        rows: [
          { option: "Beside the journal", pros: "One folder to back up.", cons: "" },
          { option: "In the state directory", pros: "Apart from the repo.", cons: "Two places." },
        ],
      },
    },
    {
      id: "4.3",
      round: 1,
      title: "Which store?",
      recommendation: { option: null, text: "SQLite", why: "Already on the box." },
      status: "answered",
      answer: {
        choice: { kind: "text", text: "Plain files, no database" },
        via: { kind: "conversation" },
      },
    },
  ];
}

/** A one-option-pair Card `id` recommending A. */
function simpleCard(id: string, title: string): Frame {
  return {
    id,
    round: 1,
    title,
    options: [option("A", "Yes"), option("B", "No")],
    recommendation: { option: "A", text: "Yes", why: "It is simpler." },
  };
}

/** A new world in a temp dir. */
export function roomWorld(): RoomWorld {
  const now = Date.now();
  const root = mkdtempSync(join(tmpdir(), "af-seam2-room-"));
  const repo = join(root, "repo");
  const scratch = join(repo, ".scratch", "e");
  mkdirSync(join(scratch, "images"), { recursive: true });
  mkdirSync(join(scratch, "issues"), { recursive: true });
  writeFileSync(join(scratch, "images", "layout.png"), PNG);

  const state = join(root, "state");
  const effortDir = join(state, "efforts", ROOMS);
  mkdirSync(effortDir, { recursive: true });
  const ops: unknown[] = [
    {
      verb: "open",
      repoRoot: repo,
      scratchDir: scratch,
      title: "rooms",
      environment: BOX,
      main: { harness: "claude-t3", threadId: MAIN_THREAD },
    },
  ];
  for (const [nn, title] of Object.entries(TICKETS)) {
    const path = join(scratch, "issues", `${nn}-room.md`);
    writeFileSync(path, `# ${nn}: ${title}\n`);
    ops.push({ verb: "ticket", path, id: `decision:${nn}`, title, type: "grilling", blockers: [] });
  }
  const start = now - 20 * MINUTE;
  const lines = ops.map((op, i) =>
    JSON.stringify({ v: 2, at: start + i * 1000, effort: ROOMS, writer: "main", op }),
  );
  writeFileSync(join(effortDir, "status.jsonl"), `${lines.join("\n")}\n`);

  const resolution = {
    id: "R",
    round: 2,
    title: "Resolution",
    resolution: {
      decision: "Rooms are named after their ticket.",
      adr: { kind: "terms-only" },
      terms: ["Room name"],
      assumptions: [],
    },
  };
  const rooms: Record<string, { at: number; patch: Frame }[]> = {
    "04": [{ at: start + MINUTE, patch: { status: "waiting", cards: room04Cards(scratch) } }],
    "05": [
      {
        at: start + MINUTE,
        patch: { status: "waiting", cards: [simpleCard("5.1", "Which transport?")] },
      },
    ],
    "06": [
      {
        at: start + MINUTE,
        patch: {
          status: "waiting",
          cards: [
            {
              ...simpleCard("6.1", "Named after the ticket?"),
              status: "answered",
              answer: { choice: { kind: "accept" }, via: { kind: "send", n: 1 } },
            },
            {
              ...resolution,
              status: "answered",
              answer: { choice: { kind: "accept" }, via: { kind: "send", n: 1 } },
            },
          ],
        },
      },
      {
        at: start + 2 * MINUTE,
        patch: { status: "resolved", handled: 1, resolution: { kind: "terms-only" } },
      },
    ],
    "07": [
      {
        at: start + MINUTE,
        patch: { status: "waiting", cards: [simpleCard("7.1", "Is 232 px enough?")] },
      },
      { at: now - MINUTE, patch: { status: "working" } },
    ],
    "08": [
      {
        at: start + MINUTE,
        patch: { status: "waiting", cards: [simpleCard("8.1", "Fold inside a room?")] },
      },
      { at: now - 6 * MINUTE, patch: { status: "working" } },
    ],
    "10": [
      {
        at: start + MINUTE,
        patch: { status: "waiting", cards: [simpleCard("10.1", "UTC everywhere?")] },
      },
    ],
    "09": [
      {
        at: start + MINUTE,
        patch: {
          status: "waiting",
          cards: [
            simpleCard("9.1", "One file per room?"),
            {
              id: "9.2",
              round: 1,
              title: "Keep the old files?",
              recommendation: { option: null, text: "No", why: "The journal holds them." },
            },
            resolution,
          ],
        },
      },
    ],
  };
  for (const [nn, patches] of Object.entries(rooms)) {
    const address = { harness: "claude-t3", threadId: roomThread(nn) };
    const roomOps = [
      {
        at: start,
        op: {
          verb: "create",
          address,
          agent: { provider: "anthropic", model: "claude-opus-5-5" },
          ticket: `decision:${nn}`,
          name: `room-${nn}`,
          kind: "grilling",
          type: "technical",
          resolvedPath: join(scratch, `RESOLVED-${nn}.md`),
        },
      },
      ...patches.map(({ at, patch }) => ({ at, op: { verb: "patch", address, patch } })),
    ];
    const dir = join(effortDir, "rooms", nn);
    mkdirSync(dir, { recursive: true });
    if (nn === "10") {
      const sent = [
        {
          type: "send",
          v: 2,
          n: 1,
          at: start + 2 * MINUTE,
          address,
          actions: [{ kind: "answer", card: "10.1", answer: { kind: "accept" } }],
        },
        { type: "delivered", v: 2, n: 1, at: start + 2 * MINUTE + 1000 },
      ];
      writeFileSync(join(dir, "sends.jsonl"), `${sent.map((l) => JSON.stringify(l)).join("\n")}\n`);
    }
    writeFileSync(
      join(dir, "record.jsonl"),
      `${roomOps.map(({ at, op }) => JSON.stringify({ v: 2, at, effort: ROOMS, writer: `room:${nn}`, op })).join("\n")}\n`,
    );
  }

  return { state, scratch, now, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

// ---------------------------------------------------------------------------
// The running daemon's files

/** Room `NN`'s directory in `box`'s state. */
function roomDir(box: TestEnvironment, room: string): string {
  return join(box.stateDir, "efforts", ROOMS, "rooms", room);
}

/** The room patches a room makes now: one Record line on its own thread, appended as the command does. */
export function patchRoom(box: TestEnvironment, room: string, patch: Frame): void {
  const address = { harness: "claude-t3", threadId: roomThread(room) };
  const line = {
    v: 2,
    at: Date.now(),
    effort: ROOMS,
    writer: `room:${room}`,
    op: { verb: "patch", address, patch },
  };
  appendFileSync(join(roomDir(box, room), "record.jsonl"), `${JSON.stringify(line)}\n`);
}

/** Appends `lines` to room `NN`'s Send log, as `store::send_log` writes them. */
export function logSends(box: TestEnvironment, room: string, lines: Frame[]): void {
  appendFileSync(
    join(roomDir(box, room), "sends.jsonl"),
    lines.map((line) => `${JSON.stringify(line)}\n`).join(""),
  );
}

/** One line of a room's Send log. */
export interface SendLogLine {
  type: string;
  n: number;
  actions?: unknown[];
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

/** Room `NN`'s staged items as the daemon stores them (the Board's display state); null while none. */
export function storedStaged(box: TestEnvironment, room: string): Frame | null {
  try {
    return JSON.parse(
      readFileSync(join(box.stateDir, "staged", ROOMS, `${room}.json`), "utf8"),
    ) as Frame;
  } catch {
    return null;
  }
}

/** Writes room `NN`'s staged items straight into the daemon's file, in its shape (`store::staged`): a set the routes would refuse. */
export function writeStaged(box: TestEnvironment, room: string, file: Frame): void {
  const dir = join(box.stateDir, "staged", ROOMS);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${room}.json`), JSON.stringify(file));
}

// ---------------------------------------------------------------------------
// The fake T3

/** Main's thread, idle: the recorded `dispatch` thread row under its id. */
export function mainIdle(): Frame {
  return withFields(threadRow("dispatch"), { id: MAIN_THREAD });
}

/** Room `NN`'s thread, idle (`completed`). */
export function roomIdle(room: string): Frame {
  return withFields(threadRow("dispatch"), { id: roomThread(room) });
}

/** Room `NN`'s thread in a turn (`running`). */
export function roomRunning(room: string): Frame {
  return withFields(threadRow("permission-prompt"), {
    id: roomThread(room),
    pendingRuntimeRequest: null,
  });
}

/** The fake T3 takes `count` more `dispatchCommand` requests, each answered with success. */
export function acceptDispatches(t3: FakeT3, count: number): void {
  const frames: TapeFrame[] = [];
  for (let i = 0; i < count; i++) {
    const id = `room-dispatch-${Date.now()}-${i}`;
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

/** Waits until `box`'s daemon reaches the fake T3 (its log starts afresh on each start). */
export async function reachAnswers(box: TestEnvironment): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (!box.daemonLogs().includes("t3 reach answers")) {
    if (Date.now() > deadline) throw new Error(`the box never reached T3:\n${box.daemonLogs()}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/**
 * Shows main idle and each room's thread as the world's table says (room 05
 * none: offline), once the box reaches T3, then opens room `NN`'s page paired
 * with the box.
 */
export async function openRoom(
  page: Page,
  site: string,
  box: TestEnvironment,
  room: string,
): Promise<void> {
  await reachAnswers(box);
  box.t3.setThread(mainIdle());
  for (const nn of ["04", "06", "09"]) box.t3.setThread(roomIdle(nn));
  for (const nn of ["07", "08"]) box.t3.setThread(roomRunning(nn));
  await openPaired(page, site, roomPath(room), [box]);
}

/** Seam 2's fixtures, with a fresh world each test and the box's state the world's. */
export const test = base.extend<{ world: RoomWorld }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright's fixture signature.
  world: async ({}, use) => {
    const world = roomWorld();
    await use(world);
    world.dispose();
  },
  boxOptions: async ({ world }, use) => {
    await use({ state: world.state });
  },
});
