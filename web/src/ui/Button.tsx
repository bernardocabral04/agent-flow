// The Board's button (DESIGN "Components"). A real <button> (`type="button"`
// unless told otherwise), so Tab reaches it, Enter and Space press it, and it
// shows the lime focus ring. Heights 30 (default) and 24 (small); on the phone
// every button is at least 44 px each way (the tokens raise `--control-h` and
// `--target-min` there).
//
// - primary: lime fill, charcoal text, 600 (a charcoal edge on light). One per
//   view: Send.
// - default: card fill, strong line.
// - ghost: no edge, muted text.
// - warn: amber edge and text.
// - danger: coral edge and text over a faint coral tint.

import "./ui.css";
import type { ButtonHTMLAttributes, ReactNode } from "react";

export type ButtonVariant = "default" | "primary" | "ghost" | "warn" | "danger";
export type ButtonSize = "md" | "sm";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  readonly variant?: ButtonVariant;
  readonly size?: ButtonSize;
  /** A toggle's pressed state (sets `aria-pressed`). */
  readonly pressed?: boolean;
  readonly children?: ReactNode;
}

export function Button({
  variant = "default",
  size = "md",
  pressed,
  type = "button",
  className,
  children,
  ...rest
}: ButtonProps) {
  const classes = ["btn", `btn-${variant}`, size === "sm" ? "btn-sm" : null, className]
    .filter(Boolean)
    .join(" ");
  return (
    <button type={type} className={classes} aria-pressed={pressed} {...rest}>
      {children}
    </button>
  );
}
