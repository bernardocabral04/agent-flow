// The Document fixture world (ticket 77): one effort on the box whose repo
// holds real Documents, for `document.spec.ts` and `images.spec.ts`.
//
// Each world is a temp dir holding:
// - `repo/.scratch/e/`: a copy of `./scratch/` (CONTEXT.md, spec.md, NOTES.md,
//   DESIGN.md, empty.md, ticket 04's file, room 04's RESOLVED file and its
//   ADR), plus `broken.md` (a NUL byte)
//   and `images/{a,b}.png` (1200×900, larger than any slot) and
//   `images/mark.png` (1×1), written here;
// - `state/efforts/docs-2026-12-12/status.jsonl`: main's Status Record, as
//   `crates/store/src/journal_write.rs` appends it (`{ v, at, effort, writer,
//   op }`): `open` with the repo, ticket 04, and a `documents` write naming
//   every Document above;
// - `state/efforts/docs-2026-12-12/rooms/04/record.jsonl`: room 04's Record,
//   created and resolved with its ADR, so `RESOLVED-04.md` and
//   `adr/0007-board-layout.md` are ticket 04's Documents.
//
// A spec passes `state` as the box's state folder (`fixture.ts`), so the box's
// daemon serves the effort's Documents from the live files, and its copies
// once a live file is gone.

import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, deflateSync } from "node:zlib";
import type { Page } from "@playwright/test";
import { BOX, test as base, openPaired, type TestEnvironment } from "../../fixture.ts";

/** The effort. */
export const DOCS = "docs-2026-12-12";

/** A 1×1 PNG: an image the route serves. */
export const PNG = Buffer.from(
  "89504e470d0a1a0a0000000d4948445200000001000000010806000000" +
    "1f15c4890000000d49444154789c6360000002000154a24f5d0000000049454e44ae426082",
  "hex",
);

/** The size of the large images: wider and taller than any slot a Document gives an image. */
export const LARGE = { width: 1200, height: 900 } as const;

/** A PNG of one colour, `width` × `height`, RGB 8-bit. */
function solidPng(width: number, height: number, rgb: [number, number, number]): Buffer {
  const row = Buffer.alloc(1 + width * 3);
  for (let x = 0; x < width; x++) row.set(rgb, 1 + x * 3);
  const raw = Buffer.concat(Array.from({ length: height }, () => row));
  const chunk = (type: string, data: Buffer): Buffer => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(data.length, 0);
    head.write(type, 4, "ascii");
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
    return Buffer.concat([head, data, crc]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** Every Document main's `documents` write names, by file name under the scratch dir. */
export const LISTED = ["CONTEXT.md", "spec.md", "NOTES.md", "DESIGN.md", "broken.md", "empty.md"];

/** One world. */
export interface DocumentWorld {
  /** The box's state folder. */
  state: string;
  /** The effort's scratch dir, `<repo>/.scratch/e`. */
  scratch: string;
  /** The image id (ADR 0012) of `images/<name>`: the base64url of its absolute path. */
  imageId(name: string): string;
  /** Removes it. */
  dispose(): void;
}

/** A new world in a temp dir. */
export function documentWorld(): DocumentWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-docs-"));
  const repo = join(root, "repo");
  const scratch = join(repo, ".scratch", "e");
  cpSync(fileURLToPath(new URL("./scratch", import.meta.url)), scratch, { recursive: true });
  writeFileSync(join(scratch, "broken.md"), Buffer.from([0x23, 0x20, 0x47, 0x00, 0x0a]));
  mkdirSync(join(scratch, "images"));
  writeFileSync(
    join(scratch, "images", "a.png"),
    solidPng(LARGE.width, LARGE.height, [64, 128, 160]),
  );
  writeFileSync(
    join(scratch, "images", "b.png"),
    solidPng(LARGE.width, LARGE.height, [160, 96, 64]),
  );
  writeFileSync(join(scratch, "images", "mark.png"), PNG);

  const state = join(root, "state");
  const effortDir = join(state, "efforts", DOCS);
  mkdirSync(effortDir, { recursive: true });
  const ops = [
    {
      verb: "open",
      repoRoot: repo,
      scratchDir: scratch,
      title: "docs",
      environment: BOX,
      main: { harness: "claude-t3", threadId: "t-main-docs" },
    },
    {
      verb: "ticket",
      path: join(scratch, "issues", "04-which.md"),
      id: "decision:04",
      title: "Which layout?",
      type: "grilling",
      blockers: [],
    },
    { verb: "documents", paths: LISTED.map((name) => join(scratch, name)) },
  ];
  const lines = ops.map((op, i) =>
    JSON.stringify({ v: 2, at: 1765500000000 + i * 1000, effort: DOCS, writer: "main", op }),
  );
  writeFileSync(join(effortDir, "status.jsonl"), `${lines.join("\n")}\n`);

  // Room 04, resolved with its ADR: its RESOLVED file and the ADR are Documents of ticket 04.
  const address = { harness: "claude-t3", threadId: "t-r4-docs" };
  const roomOps = [
    {
      verb: "create",
      address,
      agent: { provider: "anthropic", model: "claude-opus-5-5" },
      ticket: "decision:04",
      name: "layout",
      kind: "grilling",
      type: "technical",
      resolvedPath: join(scratch, "RESOLVED-04.md"),
    },
    {
      verb: "patch",
      address,
      patch: {
        status: "resolved",
        resolution: { kind: "adr", path: join(scratch, "adr", "0007-board-layout.md") },
      },
    },
  ];
  const roomDir = join(effortDir, "rooms", "04");
  mkdirSync(roomDir, { recursive: true });
  const roomLines = roomOps.map((op, i) =>
    JSON.stringify({
      v: 2,
      at: 1765500010000 + i * 1000,
      effort: DOCS,
      writer: "room:04",
      op,
    }),
  );
  writeFileSync(join(roomDir, "record.jsonl"), `${roomLines.join("\n")}\n`);

  return {
    state,
    scratch,
    imageId: (name) => Buffer.from(join(scratch, "images", name)).toString("base64url"),
    dispose: () => rmSync(root, { recursive: true, force: true }),
  };
}

/** The page path of a Document of the world's effort. */
export function documentPath(document: string, ticket = "main"): string {
  return `/e/${BOX}/${DOCS}/documents/${ticket}/${document}`;
}

/**
 * Goes to `path` inside the page, as a link does: the router follows the
 * history entry, with no load. The fixture's site server answers a path with
 * an extension as a file, so a Document's own address (`…/main/CONTEXT.md`)
 * cannot be loaded from it; and a page load answered by `page.route` loses
 * the loopback address space the daemons need.
 */
export async function goTo(page: Page, path: string): Promise<void> {
  await page.evaluate((to) => {
    const page = globalThis as unknown as {
      history: { pushState(state: null, title: string, url: string): void };
      dispatchEvent(event: unknown): void;
      PopStateEvent: new (type: string) => unknown;
    };
    page.history.pushState(null, "", to);
    page.dispatchEvent(new page.PopStateEvent("popstate"));
  }, path);
}

/** Opens the page paired with `box`, at `path`. */
export async function openDocument(
  page: Page,
  site: string,
  box: TestEnvironment,
  path: string,
): Promise<void> {
  await openPaired(page, site, "/", [box]);
  await goTo(page, path);
}

/** Seam 2's fixtures, with a fresh world each test and the box's state the world's. */
export const test = base.extend<{ world: DocumentWorld }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright's fixture signature.
  world: async ({}, use) => {
    const world = documentWorld();
    await use(world);
    world.dispose();
  },
  boxOptions: async ({ world }, use) => {
    await use({ state: world.state });
  },
});
