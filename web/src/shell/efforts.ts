// The efforts of every paired Environment in one list (ADR 0028, 0031), as the
// Sidebar shows them; home's view may use the same merge.
//
// Each Environment's home serves its efforts in the compiler's order: the
// effort whose item has waited longest first, then the other efforts that
// need Bernardo, then working, then finished. Merged across Environments in
// that same order: the efforts with waiting items by their oldest item, then
// the unfinished ones, then the finished ones, each Environment's own order
// kept within a rank (the sort is stable).

import type { BrokenEffort } from "../generated/BrokenEffort";
import type { EffortCard } from "../generated/EffortCard";
import type { EffortProject } from "../generated/EffortProject";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { SettledEffort } from "../generated/SettledEffort";
import {
  ABANDONED,
  JOIN,
  LABEL_JOIN,
  LEGACY_CHIP,
  PHASE_WORDS,
  SETTLED,
  SPACE,
  STATE_BADGE_BROKEN,
  STATE_BADGE_MERGED,
  STATE_BADGE_OFFLINE,
  STATE_BADGE_WORKING,
  WAITING_ON_YOU,
} from "../generated/words";
import type { StateBadge } from "../ui/ProjectMark";
import type { EnvironmentHome } from "./homes";

/** An effort's card, with the Environment that served it. */
export interface EffortRow {
  readonly environment: EnvironmentId;
  readonly card: EffortCard;
}

/** An effort on the Settled shelf, with the Environment that served it. */
export interface SettledRow {
  readonly environment: EnvironmentId;
  readonly settled: SettledEffort;
}

/** A broken effort, with the Environment that served it. */
export interface BrokenRow {
  readonly environment: EnvironmentId;
  readonly broken: BrokenEffort;
}

/** The rank of a card in the merged order, and its tie-break. */
function rank(card: EffortCard): [number, number] {
  const oldest = card.waiting.reduce((min, item) => Math.min(min, item.since), Infinity);
  if (card.waiting.length > 0) return [0, oldest];
  if (card.finished === null) return [1, 0];
  return [2, 0];
}

/** Every Environment's efforts in one list, in the compiler's order. */
export function mergeEfforts(homes: readonly EnvironmentHome[]): EffortRow[] {
  const rows: EffortRow[] = [];
  for (const { environment, home } of homes) {
    if (home === undefined) continue;
    for (const card of home.efforts) rows.push({ environment, card });
  }
  return rows.sort((a, b) => {
    const [ra, ta] = rank(a.card);
    const [rb, tb] = rank(b.card);
    return ra - rb || ta - tb;
  });
}

/** Every Environment's Settled shelf, in the catalog's order. */
export function mergeSettled(homes: readonly EnvironmentHome[]): SettledRow[] {
  return homes.flatMap(({ environment, home }) =>
    (home?.settled ?? []).map((settled) => ({ environment, settled })),
  );
}

/** Every Environment's broken efforts, in the catalog's order. */
export function mergeBroken(homes: readonly EnvironmentHome[]): BrokenRow[] {
  return homes.flatMap(({ environment, home }) =>
    (home?.broken ?? []).map((broken) => ({ environment, broken })),
  );
}

/** What names an effort: the effort model, its home card or its Settled row. */
interface Named {
  readonly effort: string;
  readonly name: string | null;
  readonly project: EffortProject | null;
}

/**
 * An effort's name as the daemon compiled it (ADR 0043): its Project's name,
 * or its Repo name, then the `open` write's few words. The page never builds
 * it; a body without one (never served: the protocol adapter fills it) reads
 * as the effort's id.
 */
export function effortName(effort: Named): string {
  return effort.name ?? effort.effort;
}

/** An effort's Project's name, or its Repo name; the effort's name without one. */
export function projectName(effort: Named): string {
  return effort.project?.name ?? effortName(effort);
}

/**
 * An effort in two letters, for the folded strip: the initials of its few
 * words ("rate limiter" → "RL"), which tell efforts of one Project apart;
 * the Project's first two letters when it has none. The strip item's tooltip
 * says the rest: the row's tooltip, then the effort's title.
 */
export function abbreviation(title: string, subtitle: string | null): string {
  const words = (subtitle ?? "").split(/[\s\-·]+/).filter((word) => /\p{L}|\p{N}/u.test(word));
  const [first = "", second = ""] = words;
  const letters =
    words.length >= 2
      ? `${first[0] ?? ""}${second[0] ?? ""}`
      : words.length === 1
        ? first.slice(0, 2)
        : title.slice(0, 2);
  return letters.toUpperCase();
}

/** An effort's `open` title for its one-line row: the title main wrote, else its name. */
export function effortTitle(effort: Named & { readonly subtitle: string | null }): string {
  return effort.subtitle ?? effortName(effort);
}

// --- The Sidebar row's State badge and words (ADR 0050) ---------------------

/** Each State badge's state, in words (CHIP-10). */
const BADGE_WORDS: Readonly<Record<StateBadge, string>> = {
  working: STATE_BADGE_WORKING,
  merged: STATE_BADGE_MERGED,
  broken: STATE_BADGE_BROKEN,
  offline: STATE_BADGE_OFFLINE,
};

/**
 * What a Sidebar row knows of its effort's state: its State badge, drawn from
 * the served state and the page's knowing its Environment is offline (which
 * takes precedence), and the state in words: `offline` first while it is,
 * then the effort's own last known state.
 */
export interface RowState {
  readonly badge: StateBadge | null;
  readonly words: string;
}

/** A row's state: its badge, offline over its own; its words, offline before its own. */
function rowState(own: StateBadge | null, words: readonly string[], offline: boolean): RowState {
  return {
    badge: offline ? "offline" : own,
    words: (offline ? [BADGE_WORDS.offline, ...words] : words).join(JOIN),
  };
}

/** The state of an effort's card: merged once Finished, else its rolled-up phase; working has the badge. */
export function cardState(card: EffortCard, offline: boolean): RowState {
  if (card.finished !== null) return rowState("merged", [BADGE_WORDS.merged], offline);
  const own = card.dot === "working" ? "working" : null;
  return rowState(own, [PHASE_WORDS[card.dot]], offline);
}

/** The state of a broken effort: broken and why. */
export function brokenState(broken: BrokenEffort, offline: boolean): RowState {
  return rowState("broken", [`${BADGE_WORDS.broken}${LABEL_JOIN}${broken.error}`], offline);
}

/**
 * The state of a Settled effort: merged once Finished, then abandoned or
 * settled. A Legacy one has no badge, offline or not (it has no
 * Environment), and says where it came from, then abandoned, merged or
 * settled: `matt-board · abandoned`.
 */
export function settledState(settled: SettledEffort, offline: boolean): RowState {
  const { flags } = settled;
  const kept = flags.abandoned !== null ? ABANDONED : SETTLED;
  if (flags.legacy) {
    const own =
      flags.abandoned !== null ? ABANDONED : flags.finished !== null ? BADGE_WORDS.merged : SETTLED;
    return { badge: null, words: `${LEGACY_CHIP}${JOIN}${own}` };
  }
  return flags.finished !== null
    ? rowState("merged", [BADGE_WORDS.merged, kept], offline)
    : rowState(null, [kept], offline);
}

/**
 * A row's tooltip (ADR 0050): its Project's name (or what names it without
 * one), the Environment running it, and its state, `Work / Basalticware /
 * Bakery · on the box · working`. A Legacy effort has no Environment.
 */
export function rowTooltip(name: string, environment: string | null, state: RowState): string {
  return [name, environment === null ? null : `on ${environment}`, state.words]
    .filter((part) => part !== null)
    .join(JOIN);
}

/** A row's accessible name: its tooltip, then its title, then its Count while anything waits. */
export function rowName(tooltip: string, title: string, waiting: number): string {
  return [tooltip, title, waiting > 0 ? `${waiting}${SPACE}${WAITING_ON_YOU}` : null]
    .filter((part) => part !== null)
    .join(JOIN);
}
