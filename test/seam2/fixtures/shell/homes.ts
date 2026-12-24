// The homes shell.spec.ts serves in place of the daemons' own (ticket 70). The
// daemon's home is still ticket 38's stub (no efforts, no Settled shelf until
// ticket 47), so the spec lets each `home` request reach its
// daemon through the gate and the device session, then replaces the stub's
// lists with these, keeping the daemon's own `now`, `environment` and
// `sidebarFolded`. Each is typed as the generated `Home`, so a change to the
// model fails the typecheck here first.
//
// What they hold, ages counted back from the daemon's `now`:
// - the box: the effort `alpha-2026-12-12` waiting on room 04 (2 h) and on
//   ask 2 (30 m), a Finished effort, a Legacy effort and an abandoned one on
//   the Settled shelf;
// - the Mac: the effort `beta-2026-12-12` waiting on ask 1 (3 h), the item
//   that has waited longest of all.
//
// Each effort is named as the daemon compiles it (ticket 23): `alpha` belongs
// to the T3 Project `Work / Acme`, the others have none and go by their Repo
// name; each name joins the Project's (or the Repo name) to its `open` title.

import type { AttentionItem } from "../../../../web/src/generated/AttentionItem.ts";
import type { EffortCard } from "../../../../web/src/generated/EffortCard.ts";
import type { EffortProject } from "../../../../web/src/generated/EffortProject.ts";
import type { Home } from "../../../../web/src/generated/Home.ts";
import type { NodePhase } from "../../../../web/src/generated/NodePhase.ts";
import type { SettledEffort } from "../../../../web/src/generated/SettledEffort.ts";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** The box's effort in the common fixtures. */
export const ALPHA = "alpha-2026-12-12";
/** The Mac's effort in the common fixtures. */
export const BETA = "beta-2026-12-12";
/** The box's Finished effort. */
export const GAMMA = "gamma-2026-11-30";
/** The box's Legacy effort, on its Settled shelf. */
export const LEGACY = "matt-board-old-2026-10-01";
/** The box's abandoned effort, on its Settled shelf. */
export const ABANDONED = "epsilon-2026-11-02";

/** The T3 Project `alpha` belongs to. */
export const ACME: EffortProject = {
  id: "5a7e2c1d-0000-4000-8000-00000000acme",
  name: "Work / Acme",
  mark: { kind: "lucide", name: "rocket", color: "violet" },
  monogram: { text: "WA", color: "sky" },
};

/** No Project: the Repo name `repo`, with the folder. */
export function noProject(repo: string): EffortProject {
  return { id: null, name: repo, mark: { kind: "folder" }, monogram: null };
}

/** The effort name the daemon compiles: the Project's name, then the `open` title. */
export function effortName(project: EffortProject, subtitle: string | null): string {
  return subtitle === null ? project.name : `${project.name} · ${subtitle}`;
}

/** The Project of the efforts these homes serve, by effort: `alpha`'s, else none. */
function projectOf(effort: string, repo: string): EffortProject {
  return effort === ALPHA ? ACME : noProject(repo);
}

/** An item waiting on room `room` of `effort`. */
function roomItem(effort: string, title: string, room: string, since: number): AttentionItem {
  return {
    id: `${effort}/room/${room}`,
    effort,
    effortTitle: title,
    since,
    where: "board",
    subject: {
      kind: "room",
      room: {
        room,
        ticket: `decision:${room}`,
        label: room,
        title: "Which one?",
        name: `room-${Number(room)}`,
        kind: "grilling",
        type: "technical",
        agent: { provider: "anthropic", model: "claude-opus-5-5" },
        nextCard: null,
        openCards: [],
        prototype: null,
        offline: false,
      },
    },
  };
}

/** An item waiting on ask `ask` of `effort`. */
function askItem(effort: string, title: string, ask: number, since: number): AttentionItem {
  return {
    id: `${effort}/ask/${ask}`,
    effort,
    effortTitle: title,
    since,
    where: "board",
    subject: { kind: "ask", ask, askKind: "hard-stop", ticket: null, title: "Allow a force-push?" },
  };
}

/** An effort's card, waiting on `waiting`. */
function card(
  environment: string,
  effort: string,
  repo: string,
  subtitle: string,
  waiting: AttentionItem[],
  finishedAt: number | null,
  dot?: NodePhase,
): EffortCard {
  const project = projectOf(effort, repo);
  return {
    effort,
    environment,
    name: effortName(project, subtitle),
    project,
    subtitle,
    phase: finishedAt === null ? "decisions" : "finished",
    dot: dot ?? (waiting.length > 0 ? "waiting" : finishedAt === null ? "working" : "done"),
    waiting,
    mainLive: true,
    eta: null,
    next: null,
    preview: { lanes: [], nodes: [], edges: [] },
    subSessions: { open: 0, cap: 10 },
    finished:
      finishedAt === null ? null : { at: finishedAt, url: "https://github.com/b/gamma/pull/1" },
    openedAt: finishedAt ?? 0,
    lastWriteAt: finishedAt ?? 0,
  };
}

/** An effort on the Settled shelf. */
function settled(
  environment: string | null,
  effort: string,
  repo: string,
  flags: Partial<SettledEffort["flags"]>,
): SettledEffort {
  const project = noProject(repo);
  return {
    effort,
    environment,
    name: effortName(project, null),
    project,
    subtitle: null,
    flags: { finished: null, abandoned: null, settled: null, legacy: false, ...flags },
    preview: { lanes: [], nodes: [], edges: [] },
  };
}

/** The box's home, over the daemon's own. */
export function boxHome(real: Home): Home {
  const room = roomItem(ALPHA, effortName(ACME, "rate limiter"), "04", real.now - 2 * HOUR);
  const ask = askItem(ALPHA, effortName(ACME, "rate limiter"), 2, real.now - 30 * MINUTE);
  return {
    ...real,
    efforts: [
      card(real.environment, ALPHA, "alpha", "rate limiter", [room, ask], null),
      card(real.environment, GAMMA, "gamma", "csv import", [], real.now - 24 * HOUR),
    ],
    broken: [],
    settled: [
      // A Legacy effort that never finished: abandoned for good (`at` null).
      settled(null, LEGACY, "matt-board-old", {
        legacy: true,
        abandoned: { at: null, mainDownSince: null },
      }),
      settled(real.environment, ABANDONED, "epsilon", {
        abandoned: { at: real.now - 48 * HOUR, mainDownSince: null },
      }),
    ],
  };
}

/** The Mac's home, over the daemon's own. */
export function macHome(real: Home): Home {
  const ask = askItem(BETA, "beta · header contract", 1, real.now - 3 * HOUR);
  return {
    ...real,
    efforts: [card(real.environment, BETA, "beta", "header contract", [ask], null)],
    broken: [],
    settled: [],
  };
}

/**
 * The efforts `everyState` serves: each one's served dot, the state its row
 * names in words, and its State badge (ADR 0050), `null` for none.
 */
export const STATE_ROWS: readonly {
  effort: string;
  dot: NodePhase;
  word: string;
  badge: "working" | "merged" | null;
}[] = [
  { effort: ALPHA, dot: "waiting", word: "waiting", badge: null },
  { effort: "delta-2026-12-01", dot: "working", word: "working", badge: "working" },
  { effort: "eta-2026-12-02", dot: "ready-to-start", word: "ready to start", badge: null },
  { effort: "theta-2026-12-03", dot: "next", word: "next", badge: null },
  { effort: "iota-2026-12-04", dot: "done", word: "done", badge: null },
  { effort: GAMMA, dot: "done", word: "merged", badge: "merged" },
];

/** The box's broken effort, and why. */
export const BROKEN = "kappa-2026-12-05";
export const BROKEN_ERROR = "status.jsonl line 1: no readable open";

/** The box's home with `alpha` waiting and a broken effort. */
export function withBroken(real: Home): Home {
  const home = boxHome(real);
  return {
    ...home,
    broken: [{ effort: BROKEN, error: BROKEN_ERROR, since: real.now - HOUR }],
  };
}

/**
 * The box's home while Bernardo's Send to room 04 is outstanding: the
 * daemon's attention leaves the room out (ticket 19), so `alpha` waits only
 * on ask 2 and its rolled-up phase is working.
 */
export function sendOutstanding(real: Home): Home {
  const home = boxHome(real);
  return {
    ...home,
    efforts: home.efforts.map((c) =>
      c.effort === ALPHA
        ? {
            ...c,
            dot: "working",
            waiting: c.waiting.filter((item) => item.subject.kind !== "room"),
          }
        : c,
    ),
  };
}

/** The box's home with one effort in each state, `alpha` waiting on room 04 first. */
export function everyState(real: Home): Home {
  const room = roomItem(ALPHA, effortName(ACME, "rows"), "04", real.now - 2 * HOUR);
  return {
    ...real,
    efforts: STATE_ROWS.map(({ effort, dot, word }) =>
      card(
        real.environment,
        effort,
        effort.split("-")[0] ?? effort,
        "rows",
        effort === ALPHA ? [room] : [],
        word === "merged" ? real.now - 24 * HOUR : null,
        dot,
      ),
    ),
    broken: [],
    settled: [],
  };
}

/** A home with nothing in it, at `now`: the base a seeded snapshot builds on. */
export function emptyHome(environment: string, now: number): Home {
  return {
    now,
    environment,
    efforts: [],
    broken: [],
    settled: [],
    sidebarFolded: false,
  };
}

/** The box's Legacy effort that merged before the Cutover: not abandoned. */
export const LEGACY_MERGED = "matt-board-done-2026-09-01";

/** The box's home with a merged Legacy effort on its Settled shelf too. */
export function withLegacyMerged(real: Home): Home {
  const home = boxHome(real);
  return {
    ...home,
    settled: [
      ...home.settled,
      settled(null, LEGACY_MERGED, "matt-board-done", {
        legacy: true,
        finished: { at: real.now - 90 * 24 * HOUR, url: "https://github.com/b/mb/pull/3" },
      }),
    ],
  };
}
