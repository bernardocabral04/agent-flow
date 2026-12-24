// The Scrubber (ADR 0002, 0004, 0007; spec "The effort page"; story 61):
// along the bottom of the effort page on the Mac, it moves the page to any
// earlier moment of the effort. The phone has none: it always shows live.
//
//   export interface ScrubberProps {
//     readonly model: EffortModel;           // the live one: its `range` and `moments` span the whole effort
//     readonly at: EpochMs | undefined;      // the moment replayed; undefined for live
//     readonly onSeek: (at: EpochMs | undefined) => void;  // Effort.tsx writes it to `?at=`
//     readonly pending: boolean;             // the model on screen is not yet the one asked for
//     readonly disabled: boolean;            // the Environment is not online: no moment can load
//   }
//
// The effort only changes at its writes (`model.moments`), so the Scrubber
// stops only there: wherever the thumb is let go, the page shows the latest
// write at or before it. The track spans the effort's range, one tick per
// write, coloured by the effort's phase after it. Its end is live; on a
// Finished effort it is the end (its last write), which live shows too.
// What a replayed moment shows (the history Banner, the graph with its drill
// records, no live chips, ETA and NEXT live only) is the model's: the daemon
// compiles the moment (BAN-8), and the page draws it.
//
// - Dragging asks for a moment at most every SEEK_EVERY_MS (each moment is
//   its own fetch), and always for the one it is let go on.
// - From the keyboard, Left and Right step one write, Home goes to the first
//   and End to live.
// - Play steps through the writes from the first (or from the moment shown),
//   one step a beat after each moment has loaded, and stops at live; it gives
//   up on a moment that never loads.
// - Where the page is shows beside the track; screen readers hear it once a
//   drag is let go, not on every move. "Back to live" returns.
//
// Ported from matt-board's `web/src/views/effort/Scrubber.tsx`.

import "./effort.css";
import { type KeyboardEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { EffortModel } from "../../generated/EffortModel";
import type { EpochMs } from "../../generated/EpochMs";
import { EFFORT_PHASE_WORDS, JOIN } from "../../generated/words";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { momentText } from "./Banners";

export interface ScrubberProps {
  readonly model: EffortModel;
  readonly at: EpochMs | undefined;
  readonly onSeek: (at: EpochMs | undefined) => void;
  readonly pending: boolean;
  readonly disabled: boolean;
}

/** While dragging, ask for a new moment at most this often. */
const SEEK_EVERY_MS = 200;
/** Play's beat: how long each moment shows once loaded. */
const PLAY_STEP_MS = 700;
/** Play stops if a moment has not loaded in this long. */
const PLAY_GIVE_UP_MS = 15_000;

/** A spot on the track: a moment, or live (`undefined`). */
type Spot = EpochMs | undefined;

/**
 * Whether the effort has finished, from its writes (never from `flags`,
 * which are those of the moment shown), so the track keeps its end while
 * replaying.
 */
function hasFinished(model: EffortModel): boolean {
  return model.moments.some((m) => m.phase === "finished");
}

/** The moment to show for a spot `t` on the track: the latest write at or before it, or live at the end. */
function snap(t: number, stops: readonly number[], end: number): Spot {
  if (t >= end) return undefined;
  let best = stops[0];
  for (const s of stops) if (s <= t) best = s;
  return best;
}

export function Scrubber({ model, at, onSeek, pending, disabled }: ScrubberProps) {
  const finished = hasFinished(model);
  // Every distinct write time, oldest first.
  const writes = useMemo(
    () => [...new Set(model.moments.map((m) => m.at))].sort((a, b) => a - b),
    [model.moments],
  );
  const start = model.range.start;
  const end = finished ? (writes.at(-1) ?? model.range.end) : model.range.end;
  // The moments it stops at: every write before the end (the end itself is live).
  const stops = useMemo(() => writes.filter((t) => t < end), [writes, end]);
  const span = end - start;
  const usable = !disabled && span > 0 && stops.length > 0;

  // While dragging, the thumb follows the pointer (snapped) ahead of the page.
  const [drag, setDrag] = useState<{ to: Spot } | null>(null);
  const [playing, setPlaying] = useState(false);
  // The last moment whose model came in: play steps on from it.
  const [loaded, setLoaded] = useState<{ at: Spot } | null>(null);
  const shown = drag !== null ? drag.to : at;

  // Throttled seeking: the first move asks at once, later ones at most every
  // SEEK_EVERY_MS, the last always.
  const lastSeek = useRef(0);
  const trailing = useRef<{ timer: ReturnType<typeof setTimeout>; to: Spot } | null>(null);
  const sent = useRef<{ to: Spot } | null>(null);
  const seekNow = useCallback(
    (to: Spot) => {
      if (trailing.current !== null) clearTimeout(trailing.current.timer);
      trailing.current = null;
      lastSeek.current = Date.now();
      if (sent.current !== null && sent.current.to === to) return;
      sent.current = { to };
      onSeek(to);
    },
    [onSeek],
  );
  const seekSoon = useCallback(
    (to: Spot) => {
      const wait = lastSeek.current + SEEK_EVERY_MS - Date.now();
      if (wait <= 0) return seekNow(to);
      if (trailing.current !== null) clearTimeout(trailing.current.timer);
      trailing.current = { timer: setTimeout(() => seekNow(to), wait), to };
    },
    [seekNow],
  );
  /** Let go: ask for the last moment now, and let the URL lead again. */
  const settle = useCallback(() => {
    if (trailing.current !== null) seekNow(trailing.current.to);
    setDrag(null);
  }, [seekNow]);
  // What was asked follows the URL (Back to live, a link, play).
  useEffect(() => {
    sent.current = { to: at };
  }, [at]);
  useEffect(
    () => () => {
      if (trailing.current !== null) clearTimeout(trailing.current.timer);
    },
    [],
  );

  const go = useCallback(
    (to: Spot) => {
      setPlaying(false);
      setDrag(null);
      seekNow(to);
    },
    [seekNow],
  );

  useEffect(() => {
    if (!pending) setLoaded({ at });
  }, [pending, at]);

  // No moment can load while the Environment is away: play stops where it is.
  useEffect(() => {
    if (disabled) setPlaying(false);
  }, [disabled]);

  // Play: once the moment shown has loaded, wait a beat and step to the next
  // write (live after the last).
  useEffect(() => {
    if (!playing) return;
    if (loaded === null || loaded.at !== at) {
      const giveUp = setTimeout(() => setPlaying(false), PLAY_GIVE_UP_MS);
      return () => clearTimeout(giveUp);
    }
    const timer = setTimeout(() => {
      const next = at === undefined ? undefined : stops.find((s) => s > at);
      if (next === undefined) {
        setPlaying(false);
        seekNow(undefined);
      } else seekNow(next);
    }, PLAY_STEP_MS);
    return () => clearTimeout(timer);
  }, [playing, loaded, at, stops, seekNow]);

  const togglePlay = (): void => {
    if (playing) {
      setPlaying(false);
      return;
    }
    setDrag(null);
    setPlaying(true);
    // From live (or past the last write) play starts at the first write.
    if (at === undefined || stops.find((s) => s > at) === undefined) seekNow(stops[0]);
  };

  const onInput = (value: number): void => {
    setPlaying(false);
    const to = snap(value, stops, end);
    setDrag({ to });
    seekSoon(to);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    // Where the page is, as a stop (a link may name a time between two writes).
    const here = shown === undefined ? end : (snap(shown, stops, end) ?? end);
    let to: Spot | null;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowDown":
        to = stops.findLast((s) => s < here) ?? stops[0];
        break;
      case "ArrowRight":
      case "ArrowUp":
        to = shown === undefined ? undefined : stops.find((s) => s > here);
        break;
      case "Home":
        to = stops[0];
        break;
      case "End":
        to = undefined;
        break;
      default:
        to = null;
    }
    if (to === null) return;
    event.preventDefault();
    go(to);
  };

  const value = shown === undefined ? end : Math.min(Math.max(shown, start), end);
  // A track spanning no time still reads live at its end: the thumb sits at the right.
  const min = span > 0 ? start : end - 1;
  const endWord = finished ? "end" : "live";
  const now = Date.now();
  // Where the page is, with the effort's phase there: the ticks say it by colour only.
  const phaseAt = (t: number): string => {
    let phase = model.moments[0]?.phase;
    for (const m of model.moments) if (m.at <= t) phase = m.phase;
    return phase === undefined ? "" : `${JOIN}${EFFORT_PHASE_WORDS[phase]}`;
  };
  const whereAt = (t: Spot): string =>
    t === undefined
      ? finished
        ? `${endWord}${JOIN}${momentText(end, now)}`
        : endWord
      : `${momentText(t, now)}${phaseAt(t)}`;
  // Announced: where the page is, held while a drag is under way.
  const announced = useRef("");
  if (drag === null) announced.current = whereAt(at);
  // Re-drawn only when the effort's writes or range change.
  const ticks = useMemo(
    () =>
      model.moments.map((m, i) => (
        <span
          // Moments are in write order; two may share a time.
          // biome-ignore lint/suspicious/noArrayIndexKey: the list is the effort's writes, in order
          key={i}
          className={`scrub-tick scrub-tick-${m.phase}`}
          style={{ left: `${(span > 0 ? ((m.at - start) / span) * 100 : 0).toFixed(3)}%` }}
        />
      )),
    [model.moments, start, span],
  );

  return (
    <section
      className="scrubber"
      aria-label="Scrubber"
      aria-busy={pending}
      data-scrubber=""
      data-scrub-at={at ?? "live"}
    >
      <Button
        size="sm"
        variant="ghost"
        className="scrub-play"
        aria-label={playing ? "Pause" : "Play"}
        title={playing ? "Pause the replay" : "Replay the effort write by write"}
        disabled={!usable}
        onClick={togglePlay}
        data-scrub-play=""
      >
        <Icon name={playing ? "pause" : "play"} />
      </Button>
      <div className="scrub-track">
        <div className="scrub-ticks" aria-hidden="true">
          {ticks}
        </div>
        <input
          className="scrub-input"
          type="range"
          aria-label="Replay moment"
          aria-valuetext={
            shown === undefined ? endWord : `replaying ${momentText(shown, now)}${phaseAt(shown)}`
          }
          min={min}
          max={end}
          step={1}
          value={value}
          disabled={!usable}
          onChange={(event) => onInput(Number(event.currentTarget.value))}
          onPointerUp={settle}
          onPointerCancel={settle}
          onLostPointerCapture={settle}
          onKeyUp={settle}
          onBlur={settle}
          onKeyDown={onKeyDown}
          data-scrub-input=""
        />
      </div>
      <span className="scrub-info" aria-hidden="true" data-scrub-info="">
        {whereAt(shown)}
      </span>
      <span className="visually-hidden" role="status">
        {announced.current}
      </span>
      {at === undefined ? null : (
        <Button size="sm" onClick={() => go(undefined)} data-scrub-live="">
          <Icon name="rotate-ccw" />
          {finished ? "Back to the end" : "Back to live"}
        </Button>
      )}
    </section>
  );
}
