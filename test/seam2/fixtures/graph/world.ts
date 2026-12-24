// The graph's fixture world (ticket 73): real journals for the box's test
// daemon, written as `crates/store/src/journal_write.rs` appends them
// (`{ v, at, effort, writer, op }`), main's in `status.jsonl`, each Orch's in
// `orchs/<name>.jsonl`, each room's in `rooms/<NN>/record.jsonl`, stamped
// relative to `now` (the daemons run on the real clock), with the PR fact
// beside them (`pr.json`, `crates/store/src/pr_fact.rs`'s shape).
//
// The box (`box`):
// - `agents-2026-12-12` ("agents"): every kind of agent on its ticket. Room
//   01 (Claude, a Sub-session) and a helper (Claude, no thread) on decision
//   01; Lane-B1 (OpenAI, Codex in T3, its branch) and Reviewer-B1 (Claude)
//   on B1; the Orch Orch-A (Claude) launched by main, directing B2, whose
//   lane Lane-B2 Orch-A launched; B3 accepted on a verdict whose Reviewer's
//   other provider was unavailable; the PR open with its last check failed;
//   decision 02 resolved by its room into an ADR; research ticket 03, its
//   first helper detached and a second one at work.
// - `lanes-2026-12-12` ("lanes"): every Swimlane: research 01, decisions
//   02 (its room, technical) and 03 (`prototype (experience)` on its header,
//   blocked by 02), the spec, the Group of Orch-A
//   (B1, live), the Stage "Rollout" (B2, live), build B3 merged and B4
//   blocked by B1 and B3, and the PR in ship.
// - `early-2026-12-12` ("early"): one decision ticket, so the build and PR
//   placeholders stand.
// - `broken-2026-12-12` ("broken"): B1 working by main with its lane, then
//   claimed ready by an Orch that does not own it: a broken node with both
//   claims.
// - `replay-2026-12-12` ("replay"): writes spread over three hours, so an
//   earlier moment holds ghosts (decision 03 and the PR recorded later) and
//   main's drill record (B1 STALLED, rung 1).
// - `wide-2026-12-12` ("wide"): a chain of six decisions and six build
//   tickets, wider than a 13-inch Mac at Fit's floor, with decision 06's room
//   waiting on Bernardo (Requires attention) and B4's lane working.
// - `collapse-2026-12-12` ("collapse"): Orch-A's Group all merged (collapsed
//   by default) and Orch-B's with a working lane (open by default).
// - `merged-2026-12-12` ("merged"): B1 merged and the PR merged, so the PR
//   watch never checks it: a PR with no failed check.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Frame } from "../../fake-t3.ts";
import { threadRow, withFields } from "../../fake-t3.ts";
import { BOX, type TestEnvironment } from "../../fixture.ts";

export const AGENTS = "agents-2026-12-12";
export const LANES = "lanes-2026-12-12";
export const EARLY = "early-2026-12-12";
export const BROKEN = "broken-2026-12-12";
export const REPLAY = "replay-2026-12-12";
export const WIDE = "wide-2026-12-12";
export const COLLAPSE = "collapse-2026-12-12";
export const MERGED = "merged-2026-12-12";

/** The agents effort's PR. */
export const PR_URL = "https://github.com/b/orchard/pull/9";
/** The ADR room 02 of the agents effort resolved into. */
export const ADR_PATH = "/home/b/orchard/docs/adr/0003-store.md";
/** A full commit SHA. */
export const SHA = "4be1d0c2a9f0e3b7d6c5a4f3e2d1c0b9a8f7e6d5";
/** Why B3's verdict went without its Reviewer's other provider. */
export const UNAVAILABLE = "codex-t3 refused: quota spent";
/** The PR check's failure as the fixture leaves it (the daemon's own check may replace it). */
export const CHECK_FAILED = "gh: HTTP 502 from api.github.com";
/** Main's drill record on the replay effort: its one row's reason. */
export const STALLED_REASON = "idle 25m; nothing will wake it";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

type Op = Record<string, unknown>;

/** One world: the box's state folder and when it was written. */
export interface GraphWorld {
  /** The box's state folder (`boxOptions.state`). */
  box: string;
  /** When it was written. */
  now: number;
  /** The replay effort's earlier moment: after main's drill record, before decision 03 and the PR. */
  replayEarly: number;
  dispose(): void;
}

/** A journal line of `writer`'s, at `at`. */
type Line = [at: number, op: Op];

/** A journal of `lines` by `writer`. */
function journal(effort: string, writer: string, lines: Line[]): string {
  return `${lines.map(([at, op]) => JSON.stringify({ v: 2, at, effort, writer, op })).join("\n")}\n`;
}

/** Writes `text` at `path`, its folders made. */
function put(path: string, text: string): void {
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

/** Main's thread id of `effort`. */
export function mainThread(effort: string): string {
  return `t-main-${effort}`;
}

/** An agent's thread id on `effort`. */
export function agentThread(effort: string, name: string): string {
  return `t-${effort}-${name.toLowerCase()}`;
}

/** The `open` write. */
function open(effort: string, words: string): Op {
  return {
    verb: "open",
    repoRoot: "/home/b/orchard",
    scratchDir: "/home/b/orchard/.scratch/e",
    title: words,
    environment: BOX,
    main: { harness: "claude-t3", threadId: mainThread(effort) },
  };
}

/** A ticket write: decision or build ticket `nn`. */
function ticket(
  kind: "decision" | "build",
  nn: string,
  title: string,
  more: { type?: string | null; blockers?: string[]; owns?: string[]; extra?: Op } = {},
): Op {
  const dir = kind === "decision" ? "issues" : "build-issues";
  return {
    verb: "ticket",
    path: `/home/b/orchard/.scratch/e/${dir}/${nn}-${nn}.md`,
    id: `${kind}:${nn}`,
    title,
    type: more.type === undefined ? (kind === "decision" ? "grilling" : null) : more.type,
    blockers: more.blockers ?? [],
    ...(more.owns === undefined ? {} : { owns: more.owns }),
    ...more.extra,
  };
}

/** A `state` write. */
function state(id: string, to: string, more: Op = {}): Op {
  return { verb: "state", ticket: id, state: to, ...more };
}

/** The models the world runs on. */
const OPUS = { provider: "anthropic", model: "claude-opus-5-5" };
const SONNET = { provider: "anthropic", model: "claude-sonnet-5-5" };
const HAIKU = { provider: "anthropic", model: "claude-haiku-5-5" };
const SOL = { provider: "openai", model: "gpt-6.2-sol" };

/** An `attach` write: a Sub-session with its own thread, or a helper. */
function attach(
  effort: string,
  name: string,
  role: "room" | "lane" | "orch" | "reviewer" | "helper",
  id: string,
  agent: Op,
  more: Op = {},
): Op {
  const harness = agent.provider === "openai" ? "codex-t3" : "claude-t3";
  const sub =
    role === "helper"
      ? { agentId: `a-${name.toLowerCase()}` }
      : {
          thread: agentThread(effort, name),
          brief: `/home/b/orchard/.scratch/e/${name}-BRIEF.md`,
        };
  return { verb: "attach", name, role, ticket: id, agent, harness, ...sub, ...more };
}

/** A lane's worktree, branch and base. */
function laneAt(name: string): Op {
  return {
    worktree: `/home/b/orchard/.worktrees/${name.toLowerCase()}`,
    branch: `feat/${name.toLowerCase()}`,
    base: "feat/integration",
  };
}

/** Room `nn` of `effort`, created then waiting on a Card (or resolved). */
function room(
  dir: string,
  effort: string,
  nn: string,
  at: number,
  status: "waiting" | "working" = "waiting",
): void {
  const address = { harness: "claude-t3", threadId: agentThread(effort, `room-${nn}`) };
  put(
    join(dir, "efforts", effort, "rooms", nn, "record.jsonl"),
    journal(effort, `room:${nn}`, [
      [
        at,
        {
          verb: "create",
          address,
          agent: OPUS,
          ticket: `decision:${nn}`,
          name: `room-${nn}`,
          kind: "grilling",
          type: "technical",
          resolvedPath: `/home/b/orchard/.scratch/e/RESOLVED-${nn}.md`,
        },
      ],
      [
        at + 1_000,
        {
          verb: "patch",
          address,
          patch: { status, cards: [{ id: "1.1", round: 1, title: "Pick one" }] },
        },
      ],
    ]),
  );
}

/** Main's Status Record of `effort`. */
function mainRecord(dir: string, effort: string, lines: Line[]): void {
  put(join(dir, "efforts", effort, "status.jsonl"), journal(effort, "main", lines));
}

/** Orch `name`'s Status Record of `effort`. */
function orchRecord(dir: string, effort: string, name: string, lines: Line[]): void {
  put(
    join(dir, "efforts", effort, "orchs", `${name}.jsonl`),
    journal(effort, `orch:${name}`, lines),
  );
}

/** Writes the agents effort. */
function agentsEffort(dir: string, now: number): void {
  const e = AGENTS;
  const t = now - HOUR;
  const at = (minutes: number): number => t + minutes * MINUTE;
  mainRecord(dir, e, [
    [at(0), open(e, "agents")],
    [at(1), ticket("decision", "01", "Which store?")],
    [at(2), attach(e, "Room-01", "room", "decision:01", OPUS)],
    [at(2.5), state("decision:01", "claimed")],
    [at(3), attach(e, "Helper-01", "helper", "decision:01", HAIKU)],
    [at(4), ticket("build", "01", "Core", { owns: ["crates/core/"] })],
    [at(4.1), ticket("build", "02", "Pages", { owns: ["web/"], extra: { group: "Orch-A" } })],
    [at(4.2), ticket("build", "03", "Docs", { owns: ["docs/"] })],
    [at(5), attach(e, "Lane-B1", "lane", "build:01", SOL, laneAt("Lane-B1"))],
    [at(5.5), state("build:01", "working")],
    [at(6), attach(e, "Reviewer-B1", "reviewer", "build:01", OPUS)],
    [at(7), attach(e, "Orch-A", "orch", "build:02", SONNET)],
    [at(7.5), { verb: "delegate", ticket: "build:02", orch: "Orch-A" }],
    [at(8), attach(e, "Lane-B3", "lane", "build:03", SOL, laneAt("Lane-B3"))],
    [at(9), state("build:03", "working")],
    [at(10), state("build:03", "ready", { sha: SHA })],
    [at(11), { verb: "detach", name: "Lane-B3" }],
    [at(12), state("build:03", "accepted", { sha: SHA, otherProviderUnavailable: UNAVAILABLE })],
    [at(13), { verb: "pr-open", url: PR_URL }],
    [at(13.5), ticket("decision", "03", "Prior stores", { type: "research" })],
    [at(13.6), attach(e, "Research-03", "helper", "decision:03", HAIKU)],
    [at(13.7), { verb: "detach", name: "Research-03" }],
    [at(13.8), attach(e, "Research-03b", "helper", "decision:03", SONNET)],
    [at(14), ticket("decision", "02", "Store format")],
    [at(15), attach(e, "Room-02", "room", "decision:02", OPUS)],
    [at(17), state("decision:02", "resolved", { resolution: { kind: "adr", path: ADR_PATH } })],
  ]);
  put(
    join(dir, "efforts", e, "rooms", "02", "record.jsonl"),
    `${journal(e, "room:02", [
      [
        at(15.5),
        {
          verb: "create",
          address: { harness: "claude-t3", threadId: agentThread(e, "Room-02") },
          agent: OPUS,
          ticket: "decision:02",
          name: "room-02",
          kind: "grilling",
          type: "technical",
          resolvedPath: "/home/b/orchard/.scratch/e/RESOLVED-02.md",
        },
      ],
      [
        at(16.5),
        {
          verb: "patch",
          address: { harness: "claude-t3", threadId: agentThread(e, "Room-02") },
          patch: { status: "resolved", resolution: { kind: "adr", path: ADR_PATH } },
        },
      ],
    ])}`,
  );
  orchRecord(dir, e, "Orch-A", [
    [at(7.6), { verb: "group", title: "Pages group" }],
    [at(8), attach(e, "Lane-B2", "lane", "build:02", SOL, laneAt("Lane-B2"))],
    [at(8.5), state("build:02", "working")],
  ]);
  room(dir, e, "01", at(2.2));
  put(
    join(dir, "efforts", e, "pr.json"),
    JSON.stringify({ merged: null, checkFailed: CHECK_FAILED }),
  );
}

/** Writes the lanes effort. */
function lanesEffort(dir: string, now: number): void {
  const e = LANES;
  const at = (minutes: number): number => now - HOUR + minutes * MINUTE;
  mainRecord(dir, e, [
    [at(0), open(e, "lanes")],
    [at(1), ticket("decision", "01", "Prior art", { type: "research" })],
    [at(1.1), ticket("decision", "02", "Layout")],
    [
      at(1.2),
      ticket("decision", "03", "Naming", {
        type: "prototype (experience)",
        blockers: ["decision:02"],
      }),
    ],
    [at(2), attach(e, "Room-02", "room", "decision:02", OPUS)],
    [at(3), ticket("build", "01", "Core", { owns: ["crates/"], extra: { group: "Orch-A" } })],
    [
      at(3.1),
      ticket("build", "02", "Rollout plan", { owns: ["ops/"], extra: { stage: "Rollout" } }),
    ],
    [at(3.2), ticket("build", "03", "Docs", { owns: ["docs/"] })],
    [
      at(3.3),
      ticket("build", "04", "Wire", { owns: ["web/"], blockers: ["build:01", "build:03"] }),
    ],
    [at(4), attach(e, "Orch-A", "orch", "build:01", SONNET)],
    [at(4.5), { verb: "delegate", ticket: "build:01", orch: "Orch-A" }],
    [at(5), attach(e, "Lane-B2", "lane", "build:02", SOL, laneAt("Lane-B2"))],
    [at(5.5), state("build:02", "working")],
    [at(6), state("build:03", "merged", { sha: SHA })],
    [at(7), { verb: "pr-open", url: "https://github.com/b/orchard/pull/11" }],
  ]);
  orchRecord(dir, e, "Orch-A", [
    [at(4.6), { verb: "group", title: "Limiter core" }],
    [at(5), attach(e, "Lane-B1", "lane", "build:01", SOL, laneAt("Lane-B1"))],
    [at(5.2), state("build:01", "working")],
  ]);
  room(dir, e, "02", at(2.1), "working");
}

/** Writes the merged effort: its PR merged, so never checked (no `checkFailed`). */
function mergedEffort(dir: string, now: number): void {
  const e = MERGED;
  const at = (minutes: number): number => now - HOUR + minutes * MINUTE;
  mainRecord(dir, e, [
    [at(0), open(e, "merged")],
    [at(1), ticket("build", "01", "Core", { owns: ["core/"] })],
    [at(2), state("build:01", "merged", { sha: SHA })],
    [at(3), { verb: "pr-open", url: "https://github.com/b/orchard/pull/13" }],
  ]);
  put(
    join(dir, "efforts", e, "pr.json"),
    JSON.stringify({
      merged: { at: at(4), url: "https://github.com/b/orchard/pull/13" },
      checkFailed: null,
    }),
  );
}

/** Writes the early effort. */
function earlyEffort(dir: string, now: number): void {
  const e = EARLY;
  mainRecord(dir, e, [
    [now - HOUR, open(e, "early")],
    [now - HOUR + MINUTE, ticket("decision", "01", "Question")],
  ]);
}

/** Writes the broken effort. */
function brokenEffort(dir: string, now: number): void {
  const e = BROKEN;
  const at = (minutes: number): number => now - HOUR + minutes * MINUTE;
  // An Orch that does not own B1 writes its state, as a writer bug would.
  orchRecord(dir, e, "Orch-X", [
    [at(3), { verb: "group", title: "Rogue" }],
    [at(4), state("build:01", "ready", { sha: SHA })],
  ]);
  // Main's drill record after it lists B1: a broken node still shows no chip.
  mainRecord(dir, e, [
    [at(0), open(e, "broken")],
    [at(1), ticket("build", "01", "Contested", { owns: ["src/"] })],
    [at(1.5), attach(e, "Lane-B1", "lane", "build:01", SOL, laneAt("Lane-B1"))],
    [at(2), state("build:01", "working")],
    [
      at(5),
      {
        verb: "drill",
        code: 1,
        rows: [{ subject: "build:01", diagnosis: "STALLED", rung: 1, reason: STALLED_REASON }],
      },
    ],
  ]);
}

/** The broken effort's moment after main's drill record. */
export function brokenDrilled(now: number): number {
  return now - HOUR + 6 * MINUTE;
}

/** Writes the replay effort; answers its earlier moment. */
function replayEffort(dir: string, now: number): number {
  const e = REPLAY;
  const t = now - 3 * HOUR;
  const at = (minutes: number): number => t + minutes * MINUTE;
  mainRecord(dir, e, [
    [at(0), open(e, "replay")],
    [at(1), ticket("decision", "01", "First")],
    [at(2), state("decision:01", "resolved", { resolution: { kind: "terms-only" } })],
    [at(3), ticket("build", "01", "Core", { owns: ["crates/"] })],
    [at(4), attach(e, "Lane-B1", "lane", "build:01", SOL, laneAt("Lane-B1"))],
    [at(5), state("build:01", "working")],
    [
      at(30),
      {
        verb: "drill",
        code: 1,
        rows: [{ subject: "build:01", diagnosis: "STALLED", rung: 1, reason: STALLED_REASON }],
      },
    ],
    [at(90), ticket("decision", "03", "Late question")],
    [at(100), ticket("build", "02", "Late build", { owns: ["web/"] })],
    [at(120), { verb: "pr-open", url: "https://github.com/b/orchard/pull/12" }],
  ]);
  return at(60);
}

/** Writes the wide effort. */
function wideEffort(dir: string, now: number): void {
  const e = WIDE;
  const at = (minutes: number): number => now - 2 * HOUR + minutes * MINUTE;
  const lines: Line[] = [[at(0), open(e, "wide")]];
  for (let n = 1; n <= 6; n++) {
    const nn = `0${n}`;
    lines.push([
      at(n),
      ticket("decision", nn, `Question ${n}`, {
        blockers: n === 1 ? [] : [`decision:0${n - 1}`],
      }),
    ]);
    if (n < 6) {
      lines.push([
        at(n + 0.5),
        state(`decision:${nn}`, "resolved", { resolution: { kind: "terms-only" } }),
      ]);
    }
  }
  lines.push([at(7), attach(e, "Room-06", "room", "decision:06", OPUS)]);
  for (let n = 1; n <= 6; n++) {
    lines.push([
      at(10 + n),
      ticket("build", `0${n}`, `Build ${n}`, {
        owns: [`part${n}/`],
        blockers: n === 1 ? [] : [`build:0${n - 1}`],
      }),
    ]);
  }
  for (let n = 1; n <= 3; n++)
    lines.push([at(20 + n), state(`build:0${n}`, "merged", { sha: SHA })]);
  lines.push([at(25), attach(e, "Lane-B4", "lane", "build:04", SOL, laneAt("Lane-B4"))]);
  lines.push([at(26), state("build:04", "working")]);
  mainRecord(dir, e, lines);
  room(dir, e, "06", at(7.5));
}

/** Writes the collapse effort. */
function collapseEffort(dir: string, now: number): void {
  const e = COLLAPSE;
  const at = (minutes: number): number => now - HOUR + minutes * MINUTE;
  mainRecord(dir, e, [
    [at(0), open(e, "collapse")],
    [at(1), ticket("decision", "01", "Question")],
    [at(2), state("decision:01", "resolved", { resolution: { kind: "terms-only" } })],
    [at(3), ticket("build", "01", "Quiet", { owns: ["a/"], extra: { group: "Orch-A" } })],
    [at(3.1), ticket("build", "02", "Busy", { owns: ["b/"], extra: { group: "Orch-B" } })],
    [at(4), attach(e, "Orch-A", "orch", "build:01", SONNET)],
    [at(4.1), attach(e, "Orch-B", "orch", "build:02", SONNET)],
    [at(4.5), { verb: "delegate", ticket: "build:01", orch: "Orch-A" }],
    [at(4.6), { verb: "delegate", ticket: "build:02", orch: "Orch-B" }],
    // Its Group all merged, Orch-A is retired: nothing in it is live.
    [at(7), { verb: "detach", name: "Orch-A" }],
  ]);
  orchRecord(dir, e, "Orch-A", [
    [at(5), { verb: "group", title: "Quiet group" }],
    [at(6), state("build:01", "merged", { sha: SHA })],
  ]);
  orchRecord(dir, e, "Orch-B", [
    [at(5), { verb: "group", title: "Busy group" }],
    [at(6), attach(e, "Lane-B2", "lane", "build:02", SOL, laneAt("Lane-B2"))],
    [at(6.5), state("build:02", "working")],
  ]);
}

/** A new world in a temp dir, stamped from `now`. */
export function graphWorld(now = Date.now()): GraphWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-graph-"));
  const box = join(root, "box");
  agentsEffort(box, now);
  lanesEffort(box, now);
  earlyEffort(box, now);
  brokenEffort(box, now);
  const replayEarly = replayEffort(box, now);
  wideEffort(box, now);
  collapseEffort(box, now);
  mergedEffort(box, now);
  return { box, now, replayEarly, dispose: () => rmSync(root, { recursive: true, force: true }) };
}

/** A thread of `effort`'s, idle on the fake T3: the recorded `dispatch` thread row under its id. */
export function idleThread(thread: string): Frame {
  return withFields(threadRow("dispatch"), { id: thread });
}

/** Every thread the agents effort names, idle: main's, the room's, each Sub-session's. */
export function agentsThreads(): Frame[] {
  return [
    mainThread(AGENTS),
    agentThread(AGENTS, "Room-01"),
    agentThread(AGENTS, "Lane-B1"),
    agentThread(AGENTS, "Reviewer-B1"),
    agentThread(AGENTS, "Orch-A"),
    agentThread(AGENTS, "Lane-B2"),
  ].map(idleThread);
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
 * Shows every thread of the agents effort idle on the fake T3, once the box
 * reaches T3 (a thread pushed before T3's shell snapshot would be lost under it).
 */
export async function showAgentsThreads(box: TestEnvironment): Promise<void> {
  await reachAnswers(box);
  for (const thread of agentsThreads()) box.t3.setThread(thread);
}

// ---------------------------------------------------------------------------
// The live drill's world (ticket 73 with 62's watchdog): efforts in their
// build, whose rows the daemon's own watchdog computes once main is linked on
// the fake T3. Kept apart from `graphWorld`, so the graph's cases see no live
// row.
//
// - `slot-2026-12-13` ("slot"): Lane-B1 on OpenAI works B1; B2 is pinned to
//   OpenAI and ready to start beside it (QUEUED, the OpenAI lane slot); B3
//   is ready at its SHA since 12 minutes ago, its lane idle (READY-UNREVIEWED,
//   asking main to review it).
// - `cap-2026-12-13` ("cap"): ten lanes on Claude hold the ten Sub-sessions
//   of the cap; B11 is ready to start (QUEUED, the Sub-session cap).
// - `overlap-2026-12-13` ("overlap"): Lane-B1 works B1, which owns `core/`;
//   B2 owns `core/api.ts` and is ready to start (QUEUED, an overlapping lane).
// - `ask-2026-12-13` ("ask"): Lane-B1 works B1 (the build has begun); main
//   has an FYI ask open, which names no ticket; B2 is ready to start (QUEUED,
//   stopped by an ask).

export const SLOT = "slot-2026-12-13";
export const CAP = "cap-2026-12-13";
export const OVERLAP = "overlap-2026-12-13";
export const ASK = "ask-2026-12-13";
/** How long ago the slot effort's B3 reported ready. */
export const READY_AGO = 12 * MINUTE;

/** The live drill's world. */
export interface LiveWorld {
  box: string;
  now: number;
  /** Every thread the live efforts name: each main's and each lane's. */
  threads: string[];
  dispose(): void;
}

/** A new live drill world in a temp dir, stamped from `now`. */
export function liveWorld(now = Date.now()): LiveWorld {
  const root = mkdtempSync(join(tmpdir(), "af-seam2-live-"));
  const box = join(root, "box");
  const threads: string[] = [];
  const at = (minutes: number): number => now - HOUR + minutes * MINUTE;

  // The OpenAI lane slot, and a ticket ready but unreviewed.
  mainRecord(box, SLOT, [
    [at(0), open(SLOT, "slot")],
    [at(1), ticket("build", "01", "Core", { owns: ["core/"] })],
    [at(1.1), ticket("build", "02", "Pinned", { owns: ["pinned/"], extra: { pin: SOL } })],
    [at(1.2), ticket("build", "03", "Docs", { owns: ["docs/"] })],
    [at(2), attach(SLOT, "Lane-B1", "lane", "build:01", SOL, laneAt("Lane-B1"))],
    [at(2.5), state("build:01", "working")],
    [at(3), attach(SLOT, "Lane-B3", "lane", "build:03", SONNET, laneAt("Lane-B3"))],
    [at(3.5), state("build:03", "working")],
    [now - READY_AGO, state("build:03", "ready", { sha: SHA })],
  ]);
  threads.push(mainThread(SLOT), agentThread(SLOT, "Lane-B1"), agentThread(SLOT, "Lane-B3"));

  // The Sub-session cap: ten lanes, then one more ticket ready to start.
  const lines: Line[] = [[at(0), open(CAP, "cap")]];
  threads.push(mainThread(CAP));
  for (let n = 1; n <= 10; n++) {
    const id = `build:${String(n).padStart(2, "0")}`;
    const name = `Lane-B${n}`;
    lines.push([
      at(1 + n / 100),
      ticket("build", String(n).padStart(2, "0"), `Part ${n}`, { owns: [`part${n}/`] }),
    ]);
    lines.push([at(2 + n / 100), attach(CAP, name, "lane", id, SONNET, laneAt(name))]);
    lines.push([at(3 + n / 100), state(id, "working")]);
    threads.push(agentThread(CAP, name));
  }
  lines.push([at(4), ticket("build", "11", "One too many", { owns: ["extra/"] })]);
  mainRecord(box, CAP, lines);

  // An overlap: B2's file sits in the directory B1's lane owns.
  mainRecord(box, OVERLAP, [
    [at(0), open(OVERLAP, "overlap")],
    [at(1), ticket("build", "01", "Core", { owns: ["core/"] })],
    [at(1.1), ticket("build", "02", "Api", { owns: ["core/api.ts"] })],
    [at(2), attach(OVERLAP, "Lane-B1", "lane", "build:01", SONNET, laneAt("Lane-B1"))],
    [at(2.5), state("build:01", "working")],
  ]);
  threads.push(mainThread(OVERLAP), agentThread(OVERLAP, "Lane-B1"));

  // An ask: an FYI names no ticket, so it stops every dispatch.
  mainRecord(box, ASK, [
    [at(0), open(ASK, "ask")],
    [at(1), ticket("build", "01", "Core", { owns: ["core/"] })],
    [at(1.1), ticket("build", "02", "Docs", { owns: ["docs/"] })],
    [at(2), attach(ASK, "Lane-B1", "lane", "build:01", SONNET, laneAt("Lane-B1"))],
    [at(2.5), state("build:01", "working")],
    [
      at(3),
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
  ]);
  threads.push(mainThread(ASK), agentThread(ASK, "Lane-B1"));

  return { box, now, threads, dispose: () => rmSync(root, { recursive: true, force: true }) };
}
