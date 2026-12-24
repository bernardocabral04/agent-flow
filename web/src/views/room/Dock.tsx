// The room's bottom dock (ADR 0007, 0028): the "you are here" strip
// (`YouAreHere`, ticket 76), the staged items as removable chips in the
// order a Send carries them ("4.5 · B", "defer 4.5", "Wrap up · takes rec on
// 4.3, 4.4"), Wrap up, the line of the last refusal, and the Send button.
// A read-only room shows only why its Cards are read-only: no chips, no Wrap
// up, no Send. Ported from matt-board's `Dock.tsx`, `SendButton.tsx` and
// `StagedChips.tsx`.
//
// The Send button's states (ADR 0003, 0007), in order:
//
//   read-only room              → no button (the dock says why)
//   a Send queued               → "Send #N queued", "Offline · Send #N queued"
//                                 while the room is offline (one Send in flight)
//   a Send in flight            → "Sending #N…"
//   working, its thread busy    → "Room is working · unlocks in 4m" (the
//                                 5-minute unlock counts down; the thread
//                                 going idle unlocks it at once)
//   sent, not yet handled       → "Send #N · with the room" (ADR 0046), or
//                                 "Room is offline…"
//   a changed item staged       → "Resolve k changed items ›" (goes to it:
//                                 Keep or Drop)
//   the room offline            → "Queue Send #N (k items)"
//   otherwise                   → "Send #N (k items)"
//
// "Send" is disabled while nothing is staged or the gate would refuse it;
// pressed while an edit is still being written, the Send waits for that
// write. Every state is disabled while the Environment is offline (VW-4). A state that says where the Send stands is
// drawn as a label, not a faded button. The daemon's Send gate is the
// authority: the button agrees with it from the room view (`sends.open`,
// `sends.unlocksAt`).

import { type ReactNode, useEffect, useState } from "react";
import type { CardView } from "../../generated/CardView";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { ReadOnlyReason } from "../../generated/ReadOnlyReason";
import type { RoomView } from "../../generated/RoomView";
import { JOIN, SEND_NUMBER, WITH_THE_ROOM } from "../../generated/words";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { ReadOnlyChip } from "../../ui/ReadOnlyChip";
import { ageText } from "../../ui/time";
import {
  type Staged,
  type StagedChip,
  sentCards,
  stagedChips,
  toggleWrap,
  unstage,
  wrapTargets,
} from "./useStaged";
import { YouAreHere } from "./YouAreHere";

const READ_ONLY_NOTES: Readonly<Record<ReadOnlyReason, string>> = {
  resolved: "This room resolved. Its Cards are read-only.",
  dropped: "This room's ticket was dropped. Its Cards are read-only.",
  finished: "This effort has finished. Its Cards are read-only.",
  legacy: "A matt-board effort, read-only for good. Its Cards take no Send.",
};

/** What the Send button says and does. */
export interface SendButtonState {
  /** Which state: the spec's handle (`data-send`). */
  readonly kind: "send" | "queue" | "queued" | "sending" | "working" | "offline" | "resolve";
  readonly label: string;
  readonly disabled: boolean;
}

/** Whether the room's Record says working and its thread is not idle (live or Offline). */
function lockedWorking(view: RoomView): boolean {
  const status = view.status;
  if (status?.kind === "working") return !status.idle;
  return status?.kind === "offline" && status.record === "working";
}

/** "1 item", "3 items". */
function itemsText(count: number): string {
  return `${count} item${count === 1 ? "" : "s"}`;
}

/** The button for `view` with `count` items staged at `now`; null for a read-only room. */
export function sendButtonState(
  view: RoomView,
  count: number,
  opts: {
    readonly now: number;
    readonly next: number;
    readonly sending: number | null;
    /** A Send this page made that the daemon answered queued, before the room view shows it. */
    readonly queued: number | null;
    /** How many staged items are flagged changed. */
    readonly changed: number;
    /** The Environment is not online. */
    readonly offline: boolean;
  },
): SendButtonState | null {
  if (view.readOnly !== null) return null;
  const state = ((): SendButtonState => {
    const sends = view.sends;
    const unlocksAt = sends.unlocksAt;
    const unlocked = sends.open || (unlocksAt !== null && opts.now >= unlocksAt);
    const queued = sends.queued ?? opts.queued;
    if (queued !== null) {
      const where = view.status?.kind === "offline" ? `Offline${JOIN}` : "";
      return { kind: "queued", label: `${where}Send #${queued} queued`, disabled: true };
    }
    if (opts.sending !== null) {
      return { kind: "sending", label: `Sending #${opts.sending}…`, disabled: true };
    }
    if (lockedWorking(view) && !unlocked) {
      // Whole minutes, rounded up: "unlocks in 1m" until it does.
      const left = unlocksAt === null ? 0 : Math.ceil((unlocksAt - opts.now) / 60_000) * 60_000;
      const unlock = unlocksAt === null ? "" : `${JOIN}unlocks in ${ageText(left)}`;
      return { kind: "working", label: `Room is working${unlock}`, disabled: true };
    }
    const idle = view.status?.kind === "working" && view.status.idle;
    const outstanding = sends.sends.find((s) => s.outstanding);
    if (!idle && !unlocked && outstanding !== undefined) {
      return view.status?.kind === "offline"
        ? { kind: "offline", label: "Room is offline…", disabled: true }
        : {
            kind: "working",
            label: `${SEND_NUMBER}${outstanding.n}${JOIN}${WITH_THE_ROOM}`,
            disabled: true,
          };
    }
    if (opts.changed > 0) {
      return {
        kind: "resolve",
        label: `Resolve ${opts.changed} changed item${opts.changed === 1 ? "" : "s"} ›`,
        disabled: false,
      };
    }
    const items = count === 0 ? "" : ` (${itemsText(count)})`;
    const queue = view.status?.kind === "offline";
    return {
      kind: queue ? "queue" : "send",
      label: `${queue ? "Queue Send" : "Send"} #${opts.next}${items}`,
      // An edit still being written does not hold it: the Send waits for the write.
      disabled: count === 0 || !unlocked,
    };
  })();
  return opts.offline ? { ...state, disabled: true } : state;
}

/**
 * The time now, read again each time the countdown to `at` crosses a whole
 * minute (its words change then) and at `at` itself (the button unlocks);
 * never again once `at` has passed or is `null`.
 */
function useNowUntil(at: number | null): number {
  const [now, setNow] = useState(Date.now);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each tick's `now` arms the next tick.
  useEffect(() => {
    if (at === null) return;
    const left = at - Date.now();
    if (left <= 0) return;
    // To the next whole minute of the countdown, a moment after it.
    const wait = (left % 60_000 || 60_000) + 50;
    const timer = setTimeout(() => setNow(Date.now()), wait);
    return () => clearTimeout(timer);
  }, [at, now]);
  return now;
}

export interface DockProps {
  readonly environment: EnvironmentId;
  readonly view: RoomView;
  readonly cards: readonly CardView[];
  readonly staged: Staged;
  /** The Card shown: a refusal of its own edit is said on it, any other here. */
  readonly shown: string | null;
  /** Go to the first item staged on a Card that changed. */
  readonly onResolve: () => void;
}

export function Dock({ environment, view, cards, staged, shown, onResolve }: DockProps) {
  const unlocksAt = view.sends.unlocksAt;
  const now = useNowUntil(unlocksAt);
  const strip: ReactNode = <YouAreHere environment={environment} strip={view.strip} />;
  if (view.readOnly !== null) {
    return (
      <section className="room-dock" aria-label="Staged items and Send" data-dock="">
        {strip}
        <p className="room-dock-note" data-dock-read-only={view.readOnly}>
          <ReadOnlyChip reason={view.readOnly} />
          <span>{READ_ONLY_NOTES[view.readOnly]}</span>
        </p>
      </section>
    );
  }
  const chips = stagedChips(staged.items, cards, staged.changed);
  const wrapOn = staged.items.wrap !== null;
  const sent = sentCards(view);
  const canWrap = wrapOn || wrapTargets(staged.items, cards, sent).length > 0;
  const locked = staged.disabled || staged.busy;
  const button = sendButtonState(view, staged.count, {
    now,
    next: staged.next,
    sending: staged.sending,
    queued: staged.queued,
    changed: staged.changed.length,
    offline: staged.disabled,
  });
  return (
    <section className="room-dock" aria-label="Staged items and Send" data-dock="">
      {strip}
      <div className="room-dock-row">
        <span className="room-dock-count" data-dock-count={chips.length}>
          {chips.length === 0 ? "Nothing staged" : `${chips.length} staged`}
        </span>
        <StagedChips
          chips={chips}
          disabled={locked}
          onRemove={(chip) => staged.edit((items) => unstage(items, chip.ref))}
        />
        <span className="room-dock-actions">
          {/* A refused Send or edit: said beside Wrap up and Send, where he acts
              next; a Card's refused edit is said on that Card while it shows. */}
          {staged.error === null ||
          (staged.error.card !== null && staged.error.card === shown) ? null : (
            <span className="room-dock-refusal" role="alert" data-dock-refusal="">
              <Icon name="triangle-alert" />
              <span>{staged.error.line}</span>
            </span>
          )}
          <Button
            className="room-dock-wrap"
            pressed={wrapOn}
            disabled={!canWrap || locked}
            title="Tell the room to take its own recommendation on every open Card and post its Resolution card"
            onClick={() => staged.edit((items) => toggleWrap(items, cards, sent))}
            data-wrap-up=""
          >
            Wrap up
          </Button>
          {button === null ? null : (
            <Button
              variant={button.kind === "send" || button.kind === "queue" ? "primary" : "default"}
              className={
                button.kind === "send" || button.kind === "queue" || button.kind === "resolve"
                  ? "room-send"
                  : "room-send room-send-status"
              }
              disabled={button.disabled}
              title={
                button.kind === "resolve"
                  ? "Keep or drop the item staged on a Card that changed"
                  : undefined
              }
              // Pressing Send keeps the keyboard where it is until the click,
              // then lets go of it: words still in an own-words box stage, and
              // the Send waits for that write, so it carries them.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                if (button.kind === "resolve") {
                  onResolve();
                  return;
                }
                const active = document.activeElement;
                if (active instanceof HTMLElement) active.blur();
                staged.send();
              }}
              data-send={button.kind}
            >
              {button.kind === "send" || button.kind === "queue" ? <Icon name="send" /> : null}
              {button.kind === "working" || button.kind === "queued" ? <Icon name="clock" /> : null}
              {button.label}
            </Button>
          )}
        </span>
      </div>
    </section>
  );
}

/** The staged items as removable chips; an item whose Card changed is marked. */
function StagedChips({
  chips,
  disabled,
  onRemove,
}: {
  chips: readonly StagedChip[];
  disabled: boolean;
  onRemove: (chip: StagedChip) => void;
}) {
  if (chips.length === 0) return null;
  return (
    <ul className="room-staged-chips" aria-label="Staged items" data-staged-chips="">
      {chips.map((chip) => (
        <li
          key={chip.key}
          className="room-staged-chip"
          data-staged-chip={chip.key}
          data-changed={chip.changed ? "" : undefined}
        >
          {chip.changed ? (
            <Icon name="triangle-alert" label="Card changed since you staged this" size="chip" />
          ) : null}
          <span className="room-staged-chip-label" data-staged-label="">
            {chip.label}
          </span>
          <button
            type="button"
            className="room-staged-chip-remove"
            aria-label={`Unstage ${chip.label}`}
            title="Unstage"
            disabled={disabled}
            onClick={() => onRemove(chip)}
            data-staged-remove=""
          >
            <Icon name="x" size="chip" />
          </button>
        </li>
      ))}
    </ul>
  );
}
