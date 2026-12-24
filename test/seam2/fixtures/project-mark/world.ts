// The Project mark's world (ticket 26; ADR 0043, 0045, 0047): the box's
// state, one effort stamped with each of `synthetic-projects`' five Projects,
// which the fake T3's shell holds by default, so the daemon serves each mark
// kind itself:
//
// - `atlas-2026-12-12` ("Icon fetch"): Atlas, no explicit icon, the 1 px PNG
//   T3 finds in its root: an image, by hash;
// - `lighthouse-2026-12-12` ("Rocket"): Lighthouse, Lucide `rocket`, violet;
// - `greenhouse-2026-12-12` ("Seedlings"): Greenhouse, the emoji 🌱;
// - `mill-2026-12-12` ("Grinder"): Mill Works, the monogram `MW`, teal;
// - `plain-2026-12-12` ("Bare"): Plain, no icon and none found: T3's derived
//   monogram;
// - `oddball-2026-12-12` ("Unknown icon"): stamped with ODDBALL, a Project
//   the shell holds only once a test adds it (`oddballRow`): Lucide `github`,
//   a brand icon this lucide-react does not know;
// - `long-2026-12-12`: Lighthouse again, with a title no phone header fits;
// - the Legacy effort `mod-int-2026-10-07`, matt-board's journal from Seam 1's
//   fixtures, placed where the Cutover moves matt-board's state: no Project,
//   so the folder.
//
// Journals are written as `fixtures/shell/named.ts` writes them.

import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Frame, projectRow, withFields } from "../../fake-t3.ts";
import { BOX } from "../../fixture.ts";
import { REPO } from "../../global-setup.ts";

/** An effort stamped with one of the shell's Projects. */
export interface Stamped {
  readonly effort: string;
  readonly title: string;
  readonly project: { readonly id: string; readonly name: string };
}

/** `synthetic-projects`' ids, and the one a test adds. */
const ID = {
  atlas: "5a7e2c1d-0000-4000-8000-0000000015a1",
  lighthouse: "5a7e2c1d-0000-4000-8000-0000000015a2",
  greenhouse: "5a7e2c1d-0000-4000-8000-0000000015a3",
  mill: "5a7e2c1d-0000-4000-8000-0000000015a4",
  plain: "5a7e2c1d-0000-4000-8000-0000000015a5",
  oddball: "5a7e2c1d-0000-4000-8000-0000000015a6",
} as const;

export const ATLAS: Stamped = {
  effort: "atlas-2026-12-12",
  title: "Icon fetch",
  project: { id: ID.atlas, name: "Atlas" },
};
export const LIGHTHOUSE: Stamped = {
  effort: "lighthouse-2026-12-12",
  title: "Rocket",
  project: { id: ID.lighthouse, name: "Lighthouse" },
};
export const GREENHOUSE: Stamped = {
  effort: "greenhouse-2026-12-12",
  title: "Seedlings",
  project: { id: ID.greenhouse, name: "Greenhouse" },
};
export const MILL: Stamped = {
  effort: "mill-2026-12-12",
  title: "Grinder",
  project: { id: ID.mill, name: "Mill Works" },
};
export const PLAIN: Stamped = {
  effort: "plain-2026-12-12",
  title: "Bare",
  project: { id: ID.plain, name: "Plain" },
};
export const ODDBALL: Stamped = {
  effort: "oddball-2026-12-12",
  title: "Unknown icon",
  project: { id: ID.oddball, name: "Oddball" },
};
/** An effort of Lighthouse's whose name never fits a phone's header. */
export const LONG: Stamped = {
  effort: "long-2026-12-12",
  title: "A title long enough that the phone header cuts it at its end",
  project: { id: ID.lighthouse, name: "Lighthouse" },
};
/** The Legacy effort: matt-board's journal, no Project. */
export const LEGACY = "mod-int-2026-10-07";

/** Every stamped effort, with the mark kind the page draws for it once loaded. */
export const KINDS: readonly (readonly [Stamped, string])[] = [
  [ATLAS, "image"],
  [LIGHTHOUSE, "lucide"],
  [GREENHOUSE, "emoji"],
  [MILL, "monogram"],
  [PLAIN, "monogram"],
];

/** The Oddball Project's row for the fake T3's shell: Lucide `github`, unknown to this lucide-react. */
export function oddballRow(): Frame {
  return withFields(projectRow(ID.oddball, "/srv/t3-fixture/oddball"), {
    title: "Oddball",
    projectIcon: { kind: "lucide", name: "github", color: "gray" },
  });
}

/** The world: the box's state folder, and its disposal. */
export interface ProjectMarkWorld {
  readonly box: string;
  dispose(): void;
}

const HOUR = 3_600_000;

function put(path: string, text: string): void {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

/** Main's `open` of `stamped`, stamped with its Project as T3 named it. */
function openLine(stamped: Stamped, at: number): string {
  const repo = `/home/b/${stamped.effort}`;
  const op = {
    verb: "open",
    repoRoot: repo,
    scratchDir: `${repo}/.scratch/e`,
    title: stamped.title,
    environment: BOX,
    main: { harness: "claude-t3", threadId: `t-main-${stamped.effort}` },
    project: { id: stamped.project.id, title: stamped.project.name },
  };
  return `${JSON.stringify({ v: 2, at, effort: stamped.effort, writer: "main", op })}\n`;
}

/** A new world in a temp dir, stamped from `now`. */
export function projectMarkWorld(now = Date.now()): ProjectMarkWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-mark-"));
  const box = join(root, "box");
  [ATLAS, LIGHTHOUSE, GREENHOUSE, MILL, PLAIN, ODDBALL, LONG].forEach((stamped, i) => {
    put(
      join(box, "efforts", stamped.effort, "status.jsonl"),
      openLine(stamped, now - (i + 1) * HOUR),
    );
  });
  cpSync(
    join(REPO, "crates", "cli", "tests", "seam1", "fixtures", "matt-board-journals", LEGACY),
    join(box, "matt-board", "efforts", LEGACY),
    { recursive: true },
  );
  return { box, dispose: () => rmSync(root, { recursive: true, force: true }) };
}
