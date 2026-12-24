// Home's fixture world (ticket 71): real journals for the two test daemons,
// written as `crates/store/src/journal_write.rs` appends them
// (`{ v, at, effort, writer, op }`), stamped relative to `now` because the
// daemons run on the real clock (no test clock in Seam 2), so every age the
// page prints is a few minutes or hours.
//
// - The box (`state.box`):
//   - `waits-2026-12-12` ("rate limiter"): decision tickets 04 and 06, each
//     with its room waiting on Cards, room 06 since 50 min and room 04 since
//     20 min; main's NEXT with a bold word.
//   - `works-2026-12-12` ("exporters"): one decision ticket whose room works;
//     nothing waits; main's NEXT.
//   - `orphan-2026-12-12`: a room Record and no Status Record: broken.
// - The Mac (`state.mac`): `older-2026-12-12` ("sync"), its room 05 waiting
//   since 3 h: the longest wait across both Environments.
//
// `placeLegacy` puts a real matt-board effort under an Environment's
// matt-board state directory, where the Cutover leaves them: Seam 1's
// `mod-int-2026-10-07` (main's Status Record, rooms 02 to 05 and its board
// file), read by the daemon as a Legacy effort.

import { appendFileSync, cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BOX, MAC, type TestEnvironment } from "../../fixture.ts";
import { REPO } from "../../global-setup.ts";

/** The box's effort with two rooms waiting. */
export const WAITS = "waits-2026-12-12";
/** The box's working effort. */
export const WORKS = "works-2026-12-12";
/** The box's broken effort. */
export const ORPHAN = "orphan-2026-12-12";
/** The Mac's effort, waiting longest. */
export const OLDER = "older-2026-12-12";
/** The Legacy effort `placeLegacy` places. */
export const LEGACY = "mod-int-2026-10-07";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** How long each room has waited when the world is written. */
export const WAITED = { older05: 3 * HOUR, waits06: 50 * MINUTE, waits04: 20 * MINUTE } as const;

/** One world: a state folder per Environment. */
export interface HomeWorld {
  /** The box's state folder (`boxOptions.state`). */
  box: string;
  /** The Mac's state folder (`macOptions.state`). */
  mac: string;
  /** When it was written. */
  now: number;
  dispose(): void;
}

type Op = Record<string, unknown>;

/** A journal of `ops` by `writer`, each at its own time. */
function journal(effort: string, writer: string, ops: [number, Op][]): string {
  return `${ops.map(([at, op]) => JSON.stringify({ v: 2, at, effort, writer, op })).join("\n")}\n`;
}

/** Writes `text` at `path`, its folders made. */
function put(path: string, text: string): void {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

/** An effort's main Status Record: `open`, then `rest`. */
function status(
  state: string,
  effort: string,
  environment: string,
  repo: string,
  words: string,
  opened: number,
  rest: [number, Op][],
): void {
  const open: Op = {
    verb: "open",
    repoRoot: `/home/b/${repo}`,
    scratchDir: `/home/b/${repo}/.scratch/e`,
    title: words,
    environment,
    main: { harness: "claude-t3", threadId: `t-main-${effort}` },
  };
  put(
    join(state, "efforts", effort, "status.jsonl"),
    journal(effort, "main", [[opened, open], ...rest]),
  );
}

/** Decision ticket `NN`. */
function ticket(repo: string, nn: string, title: string): Op {
  return {
    verb: "ticket",
    path: `/home/b/${repo}/.scratch/e/issues/${nn}-${nn}.md`,
    id: `decision:${nn}`,
    title,
    type: "grilling",
    blockers: [],
  };
}

/** Room `NN`'s Record: created at `created`, then `status` at `at` with `cards`. */
function room(
  state: string,
  effort: string,
  repo: string,
  nn: string,
  created: number,
  at: number,
  status: "waiting" | "working",
  cards: string[],
): void {
  const address = { harness: "claude-t3", threadId: `t-${effort}-${nn}` };
  const create: Op = {
    verb: "create",
    address,
    agent: { provider: "anthropic", model: "claude-opus-5-5" },
    ticket: `decision:${nn}`,
    name: `room-${nn}`,
    kind: "grilling",
    type: "technical",
    resolvedPath: `/home/b/${repo}/.scratch/e/RESOLVED-${nn}.md`,
  };
  const patch: Op = {
    verb: "patch",
    address,
    patch: {
      status,
      cards: cards.map((title, i) => ({ id: `1.${i + 1}`, round: 1, title })),
    },
  };
  put(
    join(state, "efforts", effort, "rooms", nn, "record.jsonl"),
    journal(effort, `room:${nn}`, [
      [created, create],
      [at, patch],
    ]),
  );
}

/** A new world in a temp dir, stamped from `now`. */
export function homeWorld(now = Date.now()): HomeWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-home-"));
  const box = join(root, "box");
  const mac = join(root, "mac");

  const waitsOpened = now - 2 * HOUR;
  status(box, WAITS, BOX, "orchard", "rate limiter", waitsOpened, [
    [waitsOpened + 1_000, ticket("orchard", "04", "Which store?")],
    [waitsOpened + 2_000, ticket("orchard", "06", "Which naming?")],
    [waitsOpened + 3_000, { verb: "next", line: "read **this** before room 04" }],
  ]);
  room(box, WAITS, "orchard", "06", waitsOpened + 4_000, now - WAITED.waits06, "waiting", [
    "Pick the naming",
  ]);
  room(box, WAITS, "orchard", "04", waitsOpened + 5_000, now - WAITED.waits04, "waiting", [
    "Pick the store",
    "Then the keys",
  ]);

  const worksOpened = now - HOUR;
  status(box, WORKS, BOX, "ledger", "exporters", worksOpened, [
    [worksOpened + 1_000, ticket("ledger", "02", "Which format?")],
    [worksOpened + 2_000, { verb: "next", line: "wait for room 02" }],
  ]);
  room(box, WORKS, "ledger", "02", worksOpened + 3_000, worksOpened + 4_000, "working", [
    "Pick the format",
  ]);

  // Records and no Status Record: no manifest, so a broken effort.
  room(box, ORPHAN, "orphan", "04", now - HOUR, now - HOUR + 1_000, "working", ["Lost?"]);

  const olderOpened = now - 5 * HOUR;
  status(mac, OLDER, MAC, "notes", "sync", olderOpened, [
    [olderOpened + 1_000, ticket("notes", "05", "Which transport?")],
  ]);
  room(mac, OLDER, "notes", "05", olderOpened + 2_000, now - WAITED.older05, "waiting", [
    "Pick the transport",
  ]);

  return { box, mac, now, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

/** Puts the Legacy effort under `environment`'s matt-board state directory. */
export function placeLegacy(environment: TestEnvironment): void {
  const from = join(REPO, "crates", "cli", "tests", "seam1", "fixtures", "matt-board-journals");
  const to = join(environment.home, ".local", "state", "matt-board", "efforts", LEGACY);
  cpSync(join(from, LEGACY), to, { recursive: true });
}

/**
 * Logs Send `n` of Bernardo's to room `NN` of `effort` on `environment` (its
 * Send log, as `store::send_log` writes it): queued, its room's thread not in
 * T3, until the room handles it.
 */
export function logSend(environment: TestEnvironment, effort: string, nn: string, n: number): void {
  const line = {
    type: "send",
    v: 2,
    n,
    at: Date.now(),
    address: { harness: "claude-t3", threadId: `t-${effort}-${nn}` },
    actions: [{ kind: "defer", card: "1.1" }],
  };
  appendFileSync(
    join(environment.stateDir, "efforts", effort, "rooms", nn, "sends.jsonl"),
    `${JSON.stringify(line)}\n`,
  );
}
