// Where one Environment stands for this device, in one word (ADR 0031, 0034;
// CONTEXT "Offline environment"): what the Sidebar's Environments, the
// Environment list and the devices page show beside its name.
//
// - `live`: it answered `hello` on a protocol the page speaks; "behind" when
//   it speaks N−1, or its Release is older than the newest Release another
//   paired Environment reported (ADR 0034 "Versions").
// - `connecting`: its first `hello` is in flight.
// - `offline`: it cannot be reached, "offline since …" (its mark is kept
//   through a retry's `connecting`, `shell/homes.tsx`).
// - `needs-release`: it speaks a protocol the page does not.
// - `clock`: it refused this device's proof for its clock (ticket 86); the
//   Environment stays paired, and this device's clock needs fixing.
// - `pair-again`: a 401 cleared its key; this device pairs again.
// - `forbidden`: the gate refused this device (ADR 0007).
//
// Folded, a state is one dot (ADR 0050): `DOT_LOOK` names its look and
// `stateWords` its words, the dot's accessible name and tooltip.

import type { Connection } from "../../api/client";
import type { EpochMs } from "../../generated/EpochMs";
import type { EnvironmentHome, OfflineMark } from "../../shell/homes";
import type { EnvironmentRow } from "../../store/environments";
import type { DotState } from "../../ui/Dot";
import { offlineText } from "../../ui/OfflineChip";

/** An Environment's state, as `data-environment-state` names it. */
export type EnvironmentState =
  | { kind: "live"; behind: boolean }
  | { kind: "connecting" }
  | { kind: "offline"; since: EpochMs | null }
  | { kind: "needs-release"; since: EpochMs | null }
  | { kind: "clock"; line: string }
  | { kind: "pair-again" }
  | { kind: "forbidden" };

/** `a` is an older Release than `b` (dotted numbers; anything else never is). */
export function olderVersion(a: string, b: string): boolean {
  const parse = (text: string): number[] | null => {
    const parts = text.replace(/^v/, "").split(/[.+-]/).slice(0, 3).map(Number);
    return parts.length === 3 && parts.every(Number.isInteger) ? parts : null;
  };
  const left = parse(a);
  const right = parse(b);
  if (left === null || right === null) return false;
  for (const [i, x] of left.entries()) {
    const y = right[i];
    if (y !== undefined && x !== y) return x < y;
  }
  return false;
}

/**
 * The newest Release among the Environments "behind" compares with: paired
 * with this device and answering it now (main's ruling on Q2). A row this
 * device must pair again with, or one offline, holds a version it last said,
 * which may be stale; it never makes a live one "behind".
 */
export function newestVersion(homes: readonly EnvironmentHome[]): string | null {
  let newest: string | null = null;
  for (const { row, connection } of homes) {
    if (row.state !== "paired" || connection?.kind !== "online") continue;
    if (newest === null || olderVersion(newest, row.version)) newest = row.version;
  }
  return newest;
}

/** The state of `row`, from its connection and its kept Offline mark. */
export function environmentState(
  row: EnvironmentRow,
  connection: Connection | null,
  offline: OfflineMark | null,
  newest: string | null,
): EnvironmentState {
  if (row.state === "pair-again" || connection?.kind === "pair-again")
    return { kind: "pair-again" };
  switch (connection?.kind) {
    case "forbidden":
      return { kind: "forbidden" };
    case "online":
      return {
        kind: "live",
        behind: connection.behind || (newest !== null && olderVersion(row.version, newest)),
      };
    case "offline":
      if (connection.clock !== null) return { kind: "clock", line: connection.clock };
      return offlineState(connection);
    default:
      // A retry's `connecting` keeps the Offline mark it had.
      return offline === null ? { kind: "connecting" } : offlineState(offline);
  }
}

/** An Offline mark as a state: offline since …, or needing a Release. */
function offlineState(mark: OfflineMark): EnvironmentState {
  return { kind: mark.needsRelease ? "needs-release" : "offline", since: mark.since };
}

/** Each of the shell's Environments with its state, in the catalog's order. */
export function environmentStates(
  homes: readonly EnvironmentHome[],
): { home: EnvironmentHome; state: EnvironmentState }[] {
  const newest = newestVersion(homes);
  return homes.map((home) => ({
    home,
    state: environmentState(home.row, home.connection, home.offline, newest),
  }));
}

/** The folded dot of each state (ADR 0050): live and behind the live green;
 * connecting a dashed outline; offline a hollow ring; needs a Release, pair
 * again and not an Allowed device coral; this device's clock off amber. */
export const DOT_LOOK: Readonly<Record<EnvironmentState["kind"], DotState>> = {
  live: "live",
  connecting: "connecting",
  offline: "offline",
  "needs-release": "broken",
  clock: "clock",
  "pair-again": "broken",
  forbidden: "broken",
};

/** The word and meaning of a live or connecting Environment. */
export const STATE_WORDS = {
  live: { word: "live", meaning: "it answers this device" },
  connecting: { word: "connecting", meaning: "asking it for the first time" },
} as const;

/**
 * A state's words: its word, then what it means (`live: it answers this
 * device`), the meaning as its chip words it open (EnvironmentStatus,
 * OfflineChip, EnvironmentBehindChip, EnvironmentStateChip; "pair again"
 * leads, so its chip's closing "pair again" is not said twice), so the
 * folded dot's tooltip and the open chip's say the same.
 */
export function stateWords(state: EnvironmentState): string {
  switch (state.kind) {
    case "live":
      return state.behind
        ? "live, behind: it works, on the protocol before the page's or an older Release than another paired Environment: run a Release there"
        : `${STATE_WORDS.live.word}: ${STATE_WORDS.live.meaning}`;
    case "connecting":
      return `${STATE_WORDS.connecting.word}: ${STATE_WORDS.connecting.meaning}`;
    case "offline":
    case "needs-release":
      return `${offlineText(state.since, state.kind === "needs-release")}: nothing is sent until it is back`;
    case "clock":
      return `this device's clock is off: it refused this device's signature for its clock; set this device's clock: ${state.line}`;
    case "pair-again":
      return "pair again: its pairing with this device ended (revoked, or 30 days unused)";
    case "forbidden":
      return "not an Allowed device: its gate does not know this device as an Allowed device";
  }
}
