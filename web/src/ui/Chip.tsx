// The Chip (CHIP-1, CHIP-2; DESIGN "Components"): a fact, never a control. A
// `span` with the classes `chip` and `chip-<tone>`, 20 px high, radius 4,
// 12/500. It is not clickable: wrap it in a link or a Button when it must act.
//
// A look is a ChipTone member and one `.chip-<tone>` rule in ui.css; a new hue
// is a new token in tokens.css. An inline `<Chip>` is only for free text (a
// SHA, an ADR title, a name, a composed line) or a literal one view shows
// (CHIP-15); a chip that words a model enum, or a fixed mark two views show,
// is its own `<Name>Chip` component (CHIP-14).
//
// In a graph node a chip takes CHIP-4's shape: `node` adds the class
// `node-chip` and puts its text in `<span className="node-chip-text">`, so it
// gives way with an ellipsis inside the node's fixed size; give it a `title`
// with the full text.
//
// A chip keeps to one line inside its own box: its text runs sit in
// `<span className="chip-text">`, which ends in an ellipsis when the box is
// narrower than the text, and while it is cut its title holds its full text,
// before its own title if it has one, set as the pointer enters it (ticket
// 46). A chip that holds a whole sentence (the Resolution card's ADR title
// and terms) is `wrap`: it wraps onto as many lines as its text needs, every
// word whole.

import "./ui.css";
import {
  Children,
  type HTMLAttributes,
  type PointerEvent,
  type ReactElement,
  type ReactNode,
} from "react";

/** A chip's look. */
export type ChipTone =
  /** Neutral: the chip fill, muted text. */
  | "default"
  /** Neutral, outlined: a fact with no state (Legacy, read-only, abandoned). */
  | "outline"
  /** A SHA or an id: mono. */
  | "sha"
  /** An agent's logo and model: soft text, mono. */
  | "mark"
  /** Needs you (amber): state text on its tint. */
  | "waiting"
  /** Needs you, outlined: "updated", a Consent ask. */
  | "waiting-outline"
  /** Working (blue): state text on its tint. */
  | "working"
  /** Done (teal): state text on its tint (the ADR chip). */
  | "done"
  /** History (violet): state text on its tint. */
  | "history"
  /** Error (coral): state text on its tint. */
  | "error"
  /** Error, outlined: broken. */
  | "error-outline"
  /** A Ticket type's own hue (ADR 0013, 0049): outlined, tinted. */
  | "type-research"
  | "type-build"
  | "type-domain"
  | "type-technical"
  | "type-experience";

export interface ChipProps extends HTMLAttributes<HTMLSpanElement> {
  readonly tone?: ChipTone;
  /** In a graph node: CHIP-4's `node-chip` shape. */
  readonly node?: boolean;
  /**
   * Wraps onto as many lines as its text needs, never cut: a whole sentence.
   * Not in a graph node, whose chips keep CHIP-4's shape (`node` wins).
   */
  readonly wrap?: boolean;
  readonly children?: ReactNode;
}

export function Chip({
  tone = "default",
  node = false,
  wrap = false,
  className,
  children,
  onPointerEnter,
  ...rest
}: ChipProps) {
  const classes = [
    "chip",
    `chip-${tone}`,
    node ? "node-chip" : null,
    wrap && !node ? "chip-wrap" : null,
    className,
  ]
    .filter(Boolean)
    .join(" ");
  // While its text is cut, the chip's title holds the full text: alone, or
  // before the chip's own title when that title says something else.
  const own = rest.title;
  const titleWhileCut = wrap
    ? onPointerEnter
    : (event: PointerEvent<HTMLSpanElement>) => {
        const chip = event.currentTarget;
        const text = chip.textContent ?? "";
        const cut = [...chip.querySelectorAll<HTMLElement>(".chip-text, .node-chip-text")].some(
          (part) => part.scrollWidth > part.clientWidth,
        );
        const whole = own === undefined ? text : own.includes(text) ? own : `${text}\n${own}`;
        const shown = cut ? whole : own;
        if (shown === undefined) chip.removeAttribute("title");
        else chip.title = shown;
        onPointerEnter?.(event);
      };
  return (
    <span className={classes} onPointerEnter={titleWhileCut} {...rest}>
      {node ? <span className="node-chip-text">{children}</span> : textRuns(children)}
    </span>
  );
}

/** `children` with each run of text in a `chip-text` span; icons stay beside it. */
function textRuns(children: ReactNode): ReactNode {
  const out: ReactNode[] = [];
  let run: (string | number)[] = [];
  const flush = () => {
    if (run.length === 0) return;
    out.push(
      <span key={`t${out.length}`} className="chip-text">
        {run.join("")}
      </span>,
    );
    run = [];
  };
  for (const child of Children.toArray(children)) {
    if (typeof child === "string" || typeof child === "number") run.push(child);
    else {
      flush();
      out.push(child as ReactElement);
    }
  }
  flush();
  return out;
}
