// The effort page's fixture world (ticket 72): real journals for the box's
// test daemon, written as `crates/store/src/journal_write.rs` appends them
// (`{ v, at, effort, writer, op }`), stamped relative to `now` because the
// daemons run on the real clock (no test clock in Seam 2), with the facts the
// daemon keeps beside them (`pr.json`, `settled.json`) in the shapes
// `agent_flow_store` reads (Seam 1's `fixtures/finished/merged.json`).
//
// The box (`state`):
// - `chrome-2026-12-12` ("rate limiter"), working: decision ticket 04 whose
//   room waits on a Card, a build ticket, main's NEXT with a bold word and
//   one open FYI ask (so "Main asks you" shows), and its writes spread over
//   the last two hours, so the Scrubber has moments to stop at. Its main's thread
//   (`t-main-chrome-2026-12-12`) is not in the fake T3, so it reads Main down
//   (missing) until a test shows it (`mainIdle`).
// - `merged-2026-12-12` ("exporters"): Finished (its PR merged 10 min ago),
//   nothing requires attention, so the merged Banner offers Settle.
// - `stored-2026-12-12` ("sync"): Finished and settled: its page offers
//   Un-settle.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Frame } from "../../fake-t3.ts";
import { threadRow, withFields } from "../../fake-t3.ts";
import { BOX } from "../../fixture.ts";

/** The working effort, Main down until a test shows its main. */
export const CHROME = "chrome-2026-12-12";
/** The Finished effort, Settle offered. */
export const MERGED = "merged-2026-12-12";
/** The Finished effort on the Settled shelf. */
export const STORED = "stored-2026-12-12";
/** The merged effort's PR. */
export const PR_URL = "https://github.com/b/ledger/pull/7";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** One world: the box's state folder and when it was written. */
export interface EffortWorld {
  /** The box's state folder (`boxOptions.state`). */
  box: string;
  /** When it was written. */
  now: number;
  /** When each of `CHROME`'s writes landed, oldest first. */
  chromeWrites: number[];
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

/** The `open` write of `effort`. */
function open(effort: string, repo: string, words: string): Op {
  return {
    verb: "open",
    repoRoot: `/home/b/${repo}`,
    scratchDir: `/home/b/${repo}/.scratch/e`,
    title: words,
    environment: BOX,
    main: { harness: "claude-t3", threadId: mainThread(effort) },
  };
}

/** Main's thread id of `effort`. */
export function mainThread(effort: string): string {
  return `t-main-${effort}`;
}

/** Decision ticket `NN`. */
function decision(repo: string, nn: string, title: string): Op {
  return {
    verb: "ticket",
    path: `/home/b/${repo}/.scratch/e/issues/${nn}-${nn}.md`,
    id: `decision:${nn}`,
    title,
    type: "grilling",
    blockers: [],
  };
}

/** Build ticket `NN`. */
function build(repo: string, nn: string, title: string): Op {
  return {
    verb: "ticket",
    path: `/home/b/${repo}/.scratch/e/build-issues/${nn}-${nn}.md`,
    id: `build:${nn}`,
    title,
    type: null,
    blockers: [],
  };
}

/** The merged fact of `effort`, at `at`. */
function merged(state: string, effort: string, at: number, url: string): void {
  put(
    join(state, "efforts", effort, "pr.json"),
    JSON.stringify({ merged: { at, url }, checkFailed: null }),
  );
}

/** A new world in a temp dir, stamped from `now`. */
export function effortWorld(now = Date.now()): EffortWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-effort-"));
  const box = join(root, "box");

  // The working effort: its writes two hours, an hour, 50 and 20 minutes ago.
  const opened = now - 2 * HOUR;
  const chromeWrites = [
    opened,
    now - HOUR,
    now - 50 * MINUTE,
    now - 30 * MINUTE,
    now - 25 * MINUTE,
  ];
  put(
    join(box, "efforts", CHROME, "status.jsonl"),
    journal(CHROME, "main", [
      [chromeWrites[0] ?? opened, open(CHROME, "orchard", "rate limiter")],
      [chromeWrites[1] ?? opened, decision("orchard", "04", "Which store?")],
      [chromeWrites[2] ?? opened, build("orchard", "01", "Core")],
      [chromeWrites[3] ?? opened, { verb: "next", line: "read **this** before room 04" }],
      [
        chromeWrites[4] ?? opened,
        {
          verb: "ask-open",
          kind: "fyi",
          card: {
            title: "The sync batch size",
            body: "The spec says 50; the probe ran best at 200.",
            options: [
              { letter: "A", text: "Keep 50" },
              { letter: "B", text: "Take 200" },
            ],
          },
        },
      ],
    ]),
  );
  const roomAt = now - 20 * MINUTE;
  chromeWrites.push(roomAt - 1_000, roomAt);
  const address = { harness: "claude-t3", threadId: `t-${CHROME}-04` };
  put(
    join(box, "efforts", CHROME, "rooms", "04", "record.jsonl"),
    journal(CHROME, "room:04", [
      [
        roomAt - 1_000,
        {
          verb: "create",
          address,
          agent: { provider: "anthropic", model: "claude-opus-5-5" },
          ticket: "decision:04",
          name: "room-04",
          kind: "grilling",
          type: "technical",
          resolvedPath: "/home/b/orchard/.scratch/e/RESOLVED-04.md",
        },
      ],
      [
        roomAt,
        {
          verb: "patch",
          address,
          patch: { status: "waiting", cards: [{ id: "1.1", round: 1, title: "Pick the store" }] },
        },
      ],
    ]),
  );

  // The Finished effort: opened 3 h ago, its PR merged 10 min ago.
  const mergedOpened = now - 3 * HOUR;
  put(
    join(box, "efforts", MERGED, "status.jsonl"),
    journal(MERGED, "main", [
      [mergedOpened, open(MERGED, "ledger", "exporters")],
      [mergedOpened + 1_000, build("ledger", "01", "Core")],
      [mergedOpened + 2_000, { verb: "pr-open", url: PR_URL }],
    ]),
  );
  merged(box, MERGED, now - 10 * MINUTE, PR_URL);

  // The settled effort: Finished an hour ago, settled 30 min ago.
  const storedOpened = now - 4 * HOUR;
  const storedPr = "https://github.com/b/notes/pull/3";
  put(
    join(box, "efforts", STORED, "status.jsonl"),
    journal(STORED, "main", [
      [storedOpened, open(STORED, "notes", "sync")],
      [storedOpened + 1_000, { verb: "pr-open", url: storedPr }],
    ]),
  );
  merged(box, STORED, now - HOUR, storedPr);
  put(
    join(box, "efforts", STORED, "settled.json"),
    JSON.stringify({ settled: { at: now - 30 * MINUTE }, abandoned: null }),
  );

  chromeWrites.sort((a, b) => a - b);
  return {
    box,
    now,
    chromeWrites,
    dispose: () => rmSync(root, { recursive: true, force: true }),
  };
}

/** `effort`'s main, idle on the fake T3: the recorded `dispatch` thread row under its id (as Seam 1 shows main). */
export function mainIdle(effort: string): Frame {
  return withFields(threadRow("dispatch"), { id: mainThread(effort) });
}
