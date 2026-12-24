// The efforts the names cases serve (ticket 23; ADR 0043, 0044): real
// journals for the box's test daemon, in the shape `effort/world.ts` writes
// them, each working in a worktree whose folder and hash must never name it.
// The fake T3's shell holds `synthetic-projects`' five projects (its default
// scenes), Lighthouse among them, so the daemon compiles each name itself:
//
// - `bakery-2026-12-12` ("Bakery Backend"), in a T3 worktree
//   (`~/.t3/worktrees/bakery/effort-backend-339657ab2088acf5`), its `open`
//   stamped with Lighthouse as T3 named it then ("Old Lighthouse"): T3 names
//   it now, so it reads `Lighthouse · Bakery Backend`;
// - `greenhouse-2026-12-12` ("Phone service"), in a Claude worktree
//   (`greenhouse/.claude/worktrees/phone-service`), unstamped: its Repo name,
//   `greenhouse · Phone service`;
// - `guest-2026-12-12` ("Guest app"), in another T3 worktree of Lighthouse,
//   Finished and settled: `Lighthouse · Guest app` on the Settled shelf.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BOX } from "../../fixture.ts";

/** The stamped effort in a T3 worktree. */
export const BAKERY = "bakery-2026-12-12";
/** The unstamped effort in a Claude worktree. */
export const GREENHOUSE = "greenhouse-2026-12-12";
/** The stamped, settled effort in another T3 worktree. */
export const GUEST = "guest-2026-12-12";

/** Each effort's name as the daemon compiles it. */
export const NAMES: Readonly<Record<string, string>> = {
  [BAKERY]: "Lighthouse · Bakery Backend",
  [GREENHOUSE]: "greenhouse · Phone service",
  [GUEST]: "Lighthouse · Guest app",
};

/** The worktree folders no name may carry. */
export const FOLDERS: readonly string[] = [
  "effort-backend",
  "339657ab2088acf5",
  "effort-bakery",
  "625f3048791e1227",
  "phone-service",
  "worktrees",
];

/** `synthetic-projects`' Lighthouse. */
const LIGHTHOUSE = "5a7e2c1d-0000-4000-8000-0000000015a2";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** The names world: the box's state folder, and its disposal. */
export interface NamedWorld {
  box: string;
  dispose(): void;
}

/** Writes `text` at `path`, its folders made. */
function put(path: string, text: string): void {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

/** Main's journal of `effort`: its `open` at `at`, then `ops` a second apart. */
function journal(effort: string, at: number, open: object, ops: object[] = []): string {
  return `${[open, ...ops]
    .map((op, i) => JSON.stringify({ v: 2, at: at + i * 1_000, effort, writer: "main", op }))
    .join("\n")}\n`;
}

/** The `open` write of `effort` in `repo`, titled `title`, stamped with `project` when given. */
function open(effort: string, repo: string, title: string, project?: object): object {
  return {
    verb: "open",
    repoRoot: repo,
    scratchDir: `${repo}/.scratch/e`,
    title,
    environment: BOX,
    main: { harness: "claude-t3", threadId: `t-main-${effort}` },
    ...(project === undefined ? {} : { project }),
  };
}

/** A new names world in a temp dir, stamped from `now`. */
export function namedWorld(now = Date.now()): NamedWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-named-"));
  const box = join(root, "box");
  const stamp = { id: LIGHTHOUSE, title: "Old Lighthouse" };
  put(
    join(box, "efforts", BAKERY, "status.jsonl"),
    journal(
      BAKERY,
      now - HOUR,
      open(
        BAKERY,
        "/home/b/.t3/worktrees/bakery/effort-backend-339657ab2088acf5",
        "Bakery Backend",
        stamp,
      ),
    ),
  );
  put(
    join(box, "efforts", GREENHOUSE, "status.jsonl"),
    journal(
      GREENHOUSE,
      now - 2 * HOUR,
      open(GREENHOUSE, "/home/b/greenhouse/.claude/worktrees/phone-service", "Phone service"),
    ),
  );
  const pr = "https://github.com/b/bakery/pull/9";
  put(
    join(box, "efforts", GUEST, "status.jsonl"),
    journal(
      GUEST,
      now - 4 * HOUR,
      open(
        GUEST,
        "/home/b/.t3/worktrees/bakery/effort-bakery-625f3048791e1227",
        "Guest app",
        stamp,
      ),
      [{ verb: "pr-open", url: pr }],
    ),
  );
  put(
    join(box, "efforts", GUEST, "pr.json"),
    JSON.stringify({ merged: { at: now - HOUR, url: pr }, checkFailed: null }),
  );
  put(
    join(box, "efforts", GUEST, "settled.json"),
    JSON.stringify({ settled: { at: now - 30 * MINUTE }, abandoned: null }),
  );
  return { box, dispose: () => rmSync(root, { recursive: true, force: true }) };
}
