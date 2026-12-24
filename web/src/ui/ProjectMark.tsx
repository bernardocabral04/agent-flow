// The Project mark (DS-7, DS-8, DS-9, CHIP-5, CHIP-7; ADR 0043, 0044, 0045,
// 0047; after ProviderMark's precedent): the one primitive that draws an
// effort's Project as T3 draws it, in a square of a token size (16 px in
// rows, the breadcrumb and home's eyebrow; 22 px in the folded strip) at a
// 25 % radius. It draws, by the served mark:
//
// - an image: the Project's icon bytes, fetched once per Environment and hash
//   by `api/projectIcon` and drawn contained; bytes that fail to fetch or to
//   decode draw the derived monogram for the session;
// - a Lucide icon in its colour, resolved by name through `lucideByName`, the
//   whole Lucide set in one lazy chunk only this file imports; a name it does
//   not know draws `folder-code`, as T3 does;
// - an emoji, as text in its square;
// - a monogram: its letters in its colour on a 14 % tint of it;
// - for no Project, a neutral `folder` on the chip fill.
//
// A colour is the `--project-<colour>` token of T3's colour. The letters and
// the emoji are SVG text in the square's own 24 × 24 box, so they scale with
// it. Beside the Project's name the mark is `aria-hidden` (its image's alt
// empty); with a `label` it is `role="img"` named by it.
//
// Loading (ADR 0047): while the image's bytes or the Lucide chunk load, the
// mark is `data-project-mark="loading"` from its first render. For
// `--skeleton-delay` it is an empty square holding its space; then the
// skeleton shows: the chip fill pulsing on the working dot's keyframe, every
// skeleton on one clock through a negative animation delay taken from the
// page's time. When the mark arrives it cross-fades in `--duration-press`.
// Under reduced motion the skeleton is still and the handover instant
// (global.css), the delay still applying. Bytes already in memory draw at
// once; the folder never loads. Each state carries `data-project-mark`.
//
// The State badge (ADR 0050): an effort's state on the mark's bottom-right
// corner, cut out of it by a `--badge-ring` ring in the colour its row sets
// (`--badge-cut`, under `--badge-cut-over` while the row is hovered or
// current): working a blue dot pulsing on `--loop-pulse` (still under reduced
// motion), merged a teal check, broken a coral dot, its Environment offline a
// hollow ring. It has no word: the row names the state. It carries
// `data-state-badge`.

import "./ui.css";
import {
  type CSSProperties,
  type ReactNode,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { projectIconFailed, useProjectIcon } from "../api/projectIcon";
import type { EffortProject } from "../generated/EffortProject";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { Monogram } from "../generated/Monogram";
import type { ProjectIconColor } from "../generated/ProjectIconColor";
import type { ProjectMarkKind } from "../generated/ProjectMarkKind";
import { Icon } from "./Icon";
import type { lucideByName as LucideByName } from "./lucideByName";

/** Each T3 colour's token. */
const COLORS: Readonly<Record<ProjectIconColor, string>> = {
  gray: "var(--project-gray)",
  red: "var(--project-red)",
  orange: "var(--project-orange)",
  amber: "var(--project-amber)",
  yellow: "var(--project-yellow)",
  lime: "var(--project-lime)",
  green: "var(--project-green)",
  emerald: "var(--project-emerald)",
  teal: "var(--project-teal)",
  cyan: "var(--project-cyan)",
  sky: "var(--project-sky)",
  blue: "var(--project-blue)",
  indigo: "var(--project-indigo)",
  violet: "var(--project-violet)",
  purple: "var(--project-purple)",
  fuchsia: "var(--project-fuchsia)",
  pink: "var(--project-pink)",
  rose: "var(--project-rose)",
};

/** What the mark draws now: a served kind, or loading. */
export type ProjectMarkState = ProjectMarkKind | "loading";

/** A mark's size: in a row, the breadcrumb or the eyebrow (16), or in the folded strip (22). */
export type ProjectMarkSize = "row" | "strip";

/** An effort's State badge on the mark's corner (ADR 0050); its words are `words.rs`'s. */
export type StateBadge = "working" | "merged" | "broken" | "offline";

// --- The Lucide chunk: loaded once, on the first Lucide mark ---------------

let lucide: typeof LucideByName | undefined;
let lucideLoad: Promise<void> | undefined;

/**
 * Loads the Lucide chunk once. A chunk that fails to load knows no name for
 * the session: every Lucide mark then draws `folder-code`, never an endless
 * skeleton.
 */
function loadLucide(): Promise<void> {
  lucideLoad ??= import("./lucideByName").then(
    (chunk) => {
      lucide = chunk.lucideByName;
    },
    () => {
      lucide = () => undefined;
    },
  );
  return lucideLoad;
}

/** Whether the Lucide chunk is in memory; re-renders once it loads. */
function useLucide(wanted: boolean): boolean {
  const [loaded, setLoaded] = useState(lucide !== undefined);
  useEffect(() => {
    if (!wanted || loaded) return;
    let live = true;
    void loadLucide().then(() => {
      if (live && lucide !== undefined) setLoaded(true);
    });
    return () => {
      live = false;
    };
  }, [wanted, loaded]);
  return loaded || lucide !== undefined;
}

// --- The skeleton's timing (ADR 0047) ---------------------------------------

/** A CSS time token's value in milliseconds (`200ms`, `1.6s`). */
function tokenMs(name: string): number {
  const text = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const value = Number.parseFloat(text);
  if (Number.isNaN(value)) return 0;
  return text.endsWith("ms") ? value : value * 1000;
}

/** How the skeleton stands: not yet shown, pulsing, or fading out at the handover. */
type Skeleton = "hidden" | "shown" | "out";

/** Whether this device asks for reduced motion: no loop, no fade (global.css). */
function reducedMotion(): boolean {
  return matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * The skeleton of a mark that is `loading`: hidden for `--skeleton-delay`
 * from each load's start (a mark that loads again waits again), then shown at
 * the page's clock. When the mark arrives the skeleton stops where its pulse
 * stands and fades out from that opacity (`from`), never jumping back to
 * full; under reduced motion it goes at once, since no fade ends to take it
 * away. Both run before paint, so no frame shows a stale skeleton.
 */
function useSkeleton(loading: boolean): {
  skeleton: Skeleton;
  phase: number;
  from: string | null;
  waited: boolean;
  ref: RefObject<HTMLSpanElement | null>;
  gone: () => void;
} {
  const ref = useRef<HTMLSpanElement>(null);
  const [shownAt, setShownAt] = useState<number | null>(null);
  const [from, setFrom] = useState<string | null>(null);
  const [waited, setWaited] = useState(loading);
  useLayoutEffect(() => {
    if (!loading) {
      if (reducedMotion()) setShownAt(null);
      else if (ref.current !== null) setFrom(getComputedStyle(ref.current).opacity);
      return;
    }
    setWaited(true);
    setShownAt(null);
    setFrom(null);
    const timer = setTimeout(() => setShownAt(performance.now()), tokenMs("--skeleton-delay"));
    return () => clearTimeout(timer);
  }, [loading]);
  const skeleton: Skeleton =
    shownAt === null ? "hidden" : loading || from === null ? "shown" : "out";
  return {
    skeleton,
    phase: shownAt ?? 0,
    from,
    waited,
    ref,
    gone: () => {
      setShownAt(null);
      setFrom(null);
    },
  };
}

// --- The mark --------------------------------------------------------------

export interface ProjectMarkProps {
  /** The effort's Project as served; `null` for none (the folder). */
  readonly project: EffortProject | null;
  /** The Environment serving it, whose icon route holds its image. */
  readonly environment: EnvironmentId | null;
  /** 16 px (default) or the folded strip's 22 px. */
  readonly size?: ProjectMarkSize;
  /**
   * Its accessible name when it stands alone or beside the title only; the
   * mark is then `role="img"`. Without it, the mark sits beside the
   * Project's name and is hidden from assistive technology.
   */
  readonly label?: string;
  /** The effort's State badge on the corner; none by default. */
  readonly badge?: StateBadge | null;
}

export function ProjectMark({
  project,
  environment,
  size = "row",
  label,
  badge = null,
}: ProjectMarkProps) {
  const mark = project?.mark ?? { kind: "folder" as const };
  const image = mark.kind === "image" ? mark.hash : null;
  const icon = useProjectIcon(environment, project?.id ?? null, image);
  const lucideLoaded = useLucide(mark.kind === "lucide");

  // What it draws now: an image that failed draws the derived monogram; an
  // image or a Lucide icon not yet in memory is loading.
  const monogram: Monogram | null =
    mark.kind === "monogram" ? { text: mark.text, color: mark.color } : (project?.monogram ?? null);
  let state: ProjectMarkState = mark.kind;
  if (mark.kind === "image") {
    state = icon === undefined ? "loading" : icon.kind === "url" ? "image" : "monogram";
  } else if (mark.kind === "lucide" && !lucideLoaded) {
    state = "loading";
  }
  if (state === "monogram" && monogram === null) state = "folder";

  const { skeleton, phase, from, waited, ref, gone } = useSkeleton(state === "loading");
  const arrived = waited && state !== "loading" ? " project-mark-in" : "";

  let drawn: ReactNode = null;
  let color: ProjectIconColor | null = null;
  switch (state) {
    case "image":
      if (icon?.kind === "url" && image !== null && environment !== null) {
        drawn = (
          <img
            className={`project-mark-image${arrived}`}
            src={icon.url}
            alt=""
            draggable={false}
            onError={() => projectIconFailed(environment, image)}
          />
        );
      }
      break;
    case "lucide": {
      if (mark.kind !== "lucide") break;
      color = mark.color;
      const Drawn = lucide?.(mark.name);
      drawn =
        Drawn === undefined ? (
          <Icon name="folder-code" className={`project-mark-glyph${arrived}`} />
        ) : (
          <Drawn
            className={`icon project-mark-glyph${arrived}`}
            aria-hidden="true"
            focusable="false"
            data-icon={mark.name}
          />
        );
      break;
    }
    case "emoji":
      if (mark.kind !== "emoji") break;
      drawn = <Letters className="project-mark-emoji" text={mark.emoji} size={EMOJI_SIZE} />;
      break;
    case "monogram":
      if (monogram === null) break;
      color = monogram.color;
      drawn = (
        <Letters
          className={`project-mark-letters${arrived}`}
          text={monogram.text}
          size={LETTER_SIZES[Math.min([...monogram.text].length, 3)] ?? LETTER_SIZE_MIN}
        />
      );
      break;
    case "folder":
      drawn = <Icon name="folder" className="project-mark-glyph" />;
      break;
    case "loading":
      break;
  }

  const style =
    color === null ? undefined : ({ "--project-mark-color": COLORS[color] } as CSSProperties);
  const classes = `project-mark project-mark-${size} project-mark-is-${state}`;
  const named =
    label === undefined
      ? { "aria-hidden": true as const }
      : { role: "img" as const, "aria-label": label };

  return (
    <span className={classes} style={style} data-project-mark={state} {...named}>
      {drawn}
      {skeleton === "hidden" ? null : (
        <span
          ref={ref}
          className={`project-mark-skeleton project-mark-skeleton-${skeleton}`}
          style={
            skeleton === "shown"
              ? { animationDelay: `${-phase}ms` }
              : ({ "--skeleton-from": from } as CSSProperties)
          }
          data-project-mark-skeleton={skeleton}
          onAnimationEnd={skeleton === "out" ? gone : undefined}
        />
      )}
      {badge === null ? null : <Badge badge={badge} />}
    </span>
  );
}

/** The State badge: a dot, a ring or the merged check, cut out of the mark's corner. */
function Badge({ badge }: { badge: StateBadge }) {
  return (
    <span
      className={`project-mark-badge project-mark-badge-${badge}`}
      aria-hidden="true"
      data-state-badge={badge}
    >
      {badge === "merged" ? <Icon name="check" className="project-mark-badge-check" /> : null}
    </span>
  );
}

/** An emoji's size in the mark's 24 × 24 box. */
const EMOJI_SIZE = 18;
/** A monogram's letter size in the 24 × 24 box, by its count of letters (1, 2, 3 or more). */
const LETTER_SIZES: readonly number[] = [14, 14, 11, 9];
const LETTER_SIZE_MIN = 9;

/** Text in the mark's square, centred in its 24 × 24 box: a monogram's letters or an emoji. */
function Letters({ text, size, className }: { text: string; size: number; className: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <text x="12" y="12" textAnchor="middle" dominantBaseline="central" fontSize={size}>
        {text}
      </text>
    </svg>
  );
}
