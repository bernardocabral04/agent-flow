// The Count (DESIGN "Components"): an amber pill with charcoal text, 600; zero
// is neutral; not known yet (`null`) is a dash, never a reassuring zero. It is
// 20 px, or 16 px with 12 px text in a Sidebar row (`size="row"`, ADR 0050). Its
// text is the number, and `data-count` carries it (absent while unknown) for
// the specs. It is a fact, never a control: wrap it in a link to act.

import "./ui.css";

/** A Count's height: the default 20 px, or a Sidebar row's 16 px. */
export type CountSize = "default" | "row";

export interface CountProps {
  /** How many; `null` while not known. */
  readonly n: number | null;
  /** Spoken after the number ("waiting"). */
  readonly label?: string;
  readonly size?: CountSize;
  readonly className?: string;
}

export function Count({ n, label, size = "default", className }: CountProps) {
  const classes = [
    "count",
    size === "row" ? "count-row" : null,
    n === null || n === 0 ? "count-zero" : null,
    className,
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <span className={classes} data-count={n ?? undefined}>
      {n ?? "–"}
      {label === undefined ? null : <span className="visually-hidden"> {label}</span>}
    </span>
  );
}
