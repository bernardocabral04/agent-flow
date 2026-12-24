// The cross-view fixture world (ticket 80): one world every cross-view spec
// opens (`keyboard`, `views-agree`, `themes`, `phone`), so each view stands
// in its fullest state: an effort with every kind of item, rich Cards, a
// Prototype room, Documents and the daemon's own Banners on the box, and an
// effort waiting on the Mac.
//
// Real journals for the two test daemons, written as
// `crates/store/src/journal_write.rs` appends them (`{ v, at, effort,
// writer, op }`), stamped relative to `now` because the daemons run on the
// real clock (no test clock in Seam 2).
//
// The box (`state.box`), `cross-2026-12-14` ("cross views"), its scratch dir a
// real folder (`scratch`):
//
// | node | what | Requires attention |
// |---|---|---|
// | decision:04 | room 04 waiting on Cards 4.1 (A B, rec B, a thread of two) and 4.2 (A B, rec A); its thread idle once `showThreads` runs | yes, 30 min |
// | decision:05 | room 05 waiting on Card 5.1; its thread never in T3: an offline room | yes, 50 min |
// | decision:06 | Prototype room 06 waiting on Card 6.1, the Prototype `proto/send-button.html`; its thread idle | yes, 10 min |
// | decision:07 | no room: ready to start | no |
// | build:01 | stopped by main's hard stop, ask 1 (A B, rec A) | yes, 40 min |
//
// Main's thread is never in the fake T3, so the daemon serves Main down (and,
// once its reach has read T3's descriptor, Harness unverified): the effort
// page's Banners. Main lists `CONTEXT.md` and `spec.md` as Documents, and its
// NEXT carries a bold word.
//
// The Mac (`state.mac`), `remote-2026-12-14` ("remote work"): decision:03,
// its room 03 waiting since two hours (the longest wait of all), its thread
// never in the Mac's T3.

import { appendFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { BrowserContext, Page } from "@playwright/test";
import { type Frame, threadRow, withFields } from "../../fake-t3.ts";
import { BOX, expect, MAC, openPaired, type TestEnvironment } from "../../fixture.ts";
import { ALLOWED_DEVICE, UNLISTED_DEVICE } from "../../whois.ts";
import { servePrototypes } from "../room-context/world.ts";

/** The box's effort. */
export const CROSS = "cross-2026-12-14";
/** The Mac's effort. */
export const REMOTE = "remote-2026-12-14";

/** The pages of the world's views. */
export const PATHS = {
  home: "/",
  effort: `/e/${BOX}/${CROSS}`,
  room: (nn: string) => `/e/${BOX}/${CROSS}/rooms/${nn}`,
  remoteRoom: `/e/${MAC}/${REMOTE}/rooms/03`,
  document: (name: string) => `/e/${BOX}/${CROSS}/documents/main/${name}`,
  environments: "/environments",
  pair: "/environments/add",
  devices: `/environments/${BOX}/devices`,
  settings: "/settings",
} as const;

/** Room `NN`'s T3 thread. */
export const roomThread = (nn: string): string => `t-cross-${nn}`;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** How long each item had waited when the world was written. */
export const WAITED = {
  remote03: 2 * HOUR,
  room05: 50 * MINUTE,
  ask1: 40 * MINUTE,
  room04: 30 * MINUTE,
  room06: 10 * MINUTE,
} as const;

/** One world: a state folder per Environment. */
export interface CrossWorld {
  /** The box's state folder (`boxOptions.state`). */
  box: string;
  /** The Mac's state folder (`macOptions.state`). */
  mac: string;
  /** The box effort's scratch dir. */
  scratch: string;
  /** When it was written. */
  now: number;
  dispose(): void;
}

type Op = Record<string, unknown>;

/** Writes `text` at `path`, its folders made. */
function put(path: string, text: string): void {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

/** A journal of `ops` by `writer`, each at its own time. */
function journal(effort: string, writer: string, ops: [number, Op][]): string {
  return `${ops.map(([at, op]) => JSON.stringify({ v: 2, at, effort, writer, op })).join("\n")}\n`;
}

const option = (letter: string, text: string) => ({ letter, text });

/** A Card with options A and B, recommending A. */
function simpleCard(id: string, title: string): Frame {
  return {
    id,
    round: 1,
    title,
    options: [option("A", "Yes"), option("B", "No")],
    recommendation: { option: "A", text: "Yes", why: "It is simpler." },
  };
}

/** The Prototype room 06 shows: a page with one control of its own. */
const PROTOTYPE_HTML = `<!doctype html>
<html><head><meta charset="utf-8"><title>Send button</title></head>
<body><h1>Send button</h1><button type="button">Send</button></body></html>
`;

/** Decision ticket `NN` of a scratch dir. */
function decision(scratch: string, nn: string, title: string, type = "grilling"): Op {
  const path = join(scratch, "issues", `${nn}-${nn}.md`);
  put(path, `# ${nn}: ${title}\n`);
  return { verb: "ticket", path, id: `decision:${nn}`, title, type, blockers: [] };
}

/** Room `NN`'s Record: created a minute before `since`, then `patch` at `since`. */
function room(
  state: string,
  effort: string,
  scratch: string,
  nn: string,
  since: number,
  kind: "grilling" | "prototype",
  patch: Frame,
): void {
  const address = { harness: "claude-t3", threadId: roomThread(nn) };
  const create: Op = {
    verb: "create",
    address,
    agent: { provider: "anthropic", model: "claude-opus-5-5" },
    ticket: `decision:${nn}`,
    name: `room-${nn}`,
    kind,
    type: kind === "prototype" ? "experience" : "technical",
    resolvedPath: join(scratch, `RESOLVED-${nn}.md`),
  };
  put(
    join(state, "efforts", effort, "rooms", nn, "record.jsonl"),
    journal(effort, `room:${nn}`, [
      [since - MINUTE, create],
      [since, { verb: "patch", address, patch }],
    ]),
  );
}

/** A new world in a temp dir, stamped from `now`. */
export function crossWorld(now = Date.now()): CrossWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-cross-"));
  const box = join(root, "box");
  const mac = join(root, "mac");

  // The box's effort, opened three hours ago.
  const repo = join(root, "repo");
  const scratch = join(repo, ".scratch", "e");
  put(
    join(scratch, "CONTEXT.md"),
    "# Glossary\n\n**Board**: the one web UI. See [the spec](spec.md) and [the outside docs](https://example.com/docs).\n",
  );
  put(join(scratch, "spec.md"), "# Spec\n\nOne [external](https://example.com/x) link.\n");
  const proto = join(scratch, "proto", "send-button.html");
  put(proto, PROTOTYPE_HTML);
  const opened = now - 3 * HOUR;
  const status: [number, Op][] = [
    [
      opened,
      {
        verb: "open",
        repoRoot: repo,
        scratchDir: scratch,
        title: "cross views",
        environment: BOX,
        main: { harness: "claude-t3", threadId: "t-main-cross" },
      },
    ],
    [opened + 1_000, decision(scratch, "04", "How long do journals keep history?")],
    [opened + 2_000, decision(scratch, "05", "Which transport?")],
    [opened + 3_000, decision(scratch, "06", "Send button", "prototype")],
    [opened + 4_000, decision(scratch, "07", "Which clock?")],
    [
      opened + 5_000,
      {
        verb: "ticket",
        path: join(scratch, "build-issues", "01-core.md"),
        id: "build:01",
        title: "Core",
        type: null,
        blockers: [],
      },
    ],
    [
      opened + 6_000,
      { verb: "documents", paths: [join(scratch, "CONTEXT.md"), join(scratch, "spec.md")] },
    ],
    [opened + 7_000, { verb: "next", line: "read **this** before room 04" }],
    [
      now - WAITED.ask1,
      {
        verb: "ask-open",
        kind: "hard-stop",
        ticket: "build:01",
        card: {
          title: "Which region?",
          body: "The deploy needs a region.",
          options: [option("A", "eu-west"), option("B", "us-east")],
          recommendation: { option: "A", text: "eu-west", why: "Closest to the box." },
        },
      },
    ],
  ];
  put(join(scratch, "build-issues", "01-core.md"), "# 01: Core\n");
  put(join(box, "efforts", CROSS, "status.jsonl"), journal(CROSS, "main", status));

  room(box, CROSS, scratch, "04", now - WAITED.room04, "grilling", {
    status: "waiting",
    cards: [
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
    ],
  });
  room(box, CROSS, scratch, "05", now - WAITED.room05, "grilling", {
    status: "waiting",
    cards: [simpleCard("5.1", "Which transport?")],
  });
  room(box, CROSS, scratch, "06", now - WAITED.room06, "prototype", {
    status: "waiting",
    cards: [simpleCard("6.1", "Does the Send button read right?")],
    prototype: {
      question: "How does the Send button read?",
      branch: "UI",
      file: proto,
      version: 1,
      note: "Three states.",
      feedback: [{ who: "agent", text: "Tell me what reads **wrong**." }],
    },
  });

  // The Mac's effort, opened five hours ago.
  const remoteScratch = join(root, "remote", ".scratch", "e");
  const remoteOpened = now - 5 * HOUR;
  put(
    join(mac, "efforts", REMOTE, "status.jsonl"),
    journal(REMOTE, "main", [
      [
        remoteOpened,
        {
          verb: "open",
          repoRoot: join(root, "remote"),
          scratchDir: remoteScratch,
          title: "remote work",
          environment: MAC,
          main: { harness: "claude-t3", threadId: "t-main-remote" },
        },
      ],
      [remoteOpened + 1_000, decision(remoteScratch, "03", "Which region?")],
    ]),
  );
  room(mac, REMOTE, remoteScratch, "03", now - WAITED.remote03, "grilling", {
    status: "waiting",
    cards: [simpleCard("3.1", "Frankfurt?")],
  });

  return { box, mac, scratch, now, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

/** Appends one write of main's to the box effort's Status Record, as the `status` verb does. */
export function writeStatus(box: TestEnvironment, op: Op): void {
  const line = { v: 2, at: Date.now(), effort: CROSS, writer: "main", op };
  appendFileSync(join(box.stateDir, "efforts", CROSS, "status.jsonl"), `${JSON.stringify(line)}\n`);
}

/** Appends one patch to the box room `NN`'s Record, as the room's command does. */
export function patchRoom(box: TestEnvironment, nn: string, patch: Frame): void {
  const line = {
    v: 2,
    at: Date.now(),
    effort: CROSS,
    writer: `room:${nn}`,
    op: { verb: "patch", address: { harness: "claude-t3", threadId: roomThread(nn) }, patch },
  };
  appendFileSync(
    join(box.stateDir, "efforts", CROSS, "rooms", nn, "record.jsonl"),
    `${JSON.stringify(line)}\n`,
  );
}

/** Logs a Send of Bernardo's to the box room `NN` (its Send log, as `store::send_log` writes it): queued until delivered. */
export function logSend(box: TestEnvironment, nn: string, n: number, card: string): void {
  const line = {
    type: "send",
    v: 2,
    n,
    at: Date.now(),
    address: { harness: "claude-t3", threadId: roomThread(nn) },
    actions: [{ kind: "answer", card, answer: { kind: "accept" } }],
  };
  appendFileSync(
    join(box.stateDir, "efforts", CROSS, "rooms", nn, "sends.jsonl"),
    `${JSON.stringify(line)}\n`,
  );
}

/**
 * The gate refuses this browser from now on: whois maps its address to a
 * known device not on the Allowed-device list, so each page of `environment`
 * shows the Forbidden view (`forbidden.spec.ts`'s refusal).
 */
export function refuseTheDevice(environment: TestEnvironment): void {
  environment.whois.set({ ...UNLISTED_DEVICE, ip: ALLOWED_DEVICE.ip });
}

/** Waits until `environment`'s daemon reaches its fake T3 (its log starts afresh on each start). */
export async function reachAnswers(environment: TestEnvironment): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (!environment.daemonLogs().includes("t3 reach answers")) {
    if (Date.now() > deadline) {
      throw new Error(`${environment.id} never reached T3:\n${environment.daemonLogs()}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** Shows rooms 04 and 06's threads idle in the box's T3 (room 05 and main stay absent). */
export async function showThreads(box: TestEnvironment): Promise<void> {
  await reachAnswers(box);
  for (const nn of ["04", "06"]) {
    box.t3.setThread(withFields(threadRow("dispatch"), { id: roomThread(nn) }));
  }
}

/**
 * Goes to `path` inside the page, as a link does: the router follows the
 * history entry, with no load. A Document's own address (`…/CONTEXT.md`)
 * cannot be loaded from the fixture's site server, which answers a path with
 * an extension as a file (`fixtures/document/world.ts`'s `goTo`).
 */
export async function goTo(page: Page, path: string): Promise<void> {
  await page.evaluate((to) => {
    const g = globalThis as unknown as {
      history: { pushState(state: null, title: string, url: string): void };
      dispatchEvent(event: unknown): void;
      PopStateEvent: new (type: string) => unknown;
    };
    g.history.pushState(null, "", to);
    g.dispatchEvent(new g.PopStateEvent("popstate"));
  }, path);
}

/**
 * Opens `path` on `page` paired with both Environments, once the box shows
 * its rooms' threads and serves its Prototype through the serve stand-in. A
 * Document's path is reached from home, as a link does.
 */
export async function openCross(
  page: Page,
  site: string,
  box: TestEnvironment,
  mac: TestEnvironment,
  path: string,
): Promise<void> {
  await showThreads(box);
  await servePrototypes(page.context() as BrowserContext, box);
  if (path.includes("/documents/")) {
    await openPaired(page, site, "/", [box, mac]);
    await goTo(page, path);
  } else {
    await openPaired(page, site, path, [box, mac]);
  }
}

/**
 * What each view of the world shows once its data is in (each selector's
 * first match visible), so a sweep never runs over a view still loading and
 * passes over fewer controls than it holds.
 */
export const SETTLED = {
  home: [`[data-home-effort="${BOX}/${CROSS}"]`, `[data-home-effort="${MAC}/${REMOTE}"]`],
  effort: ['[data-banner="main-down"]', "[data-ask-option]", '[data-node="decision:04"]'],
  room: ['[data-card="4.1"] [data-card-option]'],
  prototype: ["[data-proto-frame]"],
  /** The phone shows the Prototype as a row that opens it full screen. */
  phonePrototype: ["[data-proto-row]"],
  remoteRoom: ['[data-card="3.1"] [data-card-option]'],
  document: ['[data-md-link="document"]'],
  /** Every Environment's panel with its devices and its Remove. */
  environments: [BOX, MAC].flatMap((environment) => [
    `[data-view="environments"] [data-environment-panel="${environment}"] [data-device]`,
    `[data-view="environments"] [data-environment-panel="${environment}"] [data-environment-remove]`,
  ]),
  devices: ['[data-view="devices"] [data-device]'],
  pair: ["[data-pair-paste-form]"],
  /** The theme switch, both Environments' lines, and this device's pushes choice. */
  settings: [
    '[data-view="settings"] [data-theme-choice="light"]',
    ...[BOX, MAC].map(
      (environment) => `[data-view="settings"] [data-settings-environment="${environment}"]`,
    ),
    '[data-view="settings"] [data-settings-choose="on"], [data-view="settings"] [data-settings-pushes]',
  ],
  forbidden: ['[data-view="forbidden"] [data-forbidden-retry]'],
} as const satisfies Record<string, readonly string[]>;

/** A view of the world, by what shows it settled. */
export type Settled = keyof typeof SETTLED;

/** Waits until `view` shows everything `SETTLED` names for it. */
export async function settled(page: Page, view: Settled): Promise<void> {
  for (const selector of SETTLED[view]) {
    await expect(page.locator(selector).first(), `${view}: ${selector}`).toBeVisible();
  }
}
