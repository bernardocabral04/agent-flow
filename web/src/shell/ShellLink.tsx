// A link the shell draws: a real `<a href>` to a path of the Board (the
// router's `pathOf`, a `#` allowed), followed in the page with `navigate` on a
// plain click; a modified click (a new tab, a new window) is the browser's.
// The router's own `Link` takes no class or label, which the shell's rows need.

import type { AnchorHTMLAttributes, MouseEvent, ReactNode } from "react";
import { navigate } from "../router";

export interface ShellLinkProps extends Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "href"> {
  /** The Board path it goes to. */
  readonly to: string;
  readonly children?: ReactNode;
}

export function ShellLink({ to, onClick, children, ...rest }: ShellLinkProps) {
  const follow = (event: MouseEvent<HTMLAnchorElement>): void => {
    onClick?.(event);
    if (event.defaultPrevented) return;
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    navigate(to);
  };
  return (
    <a href={to} onClick={follow} {...rest}>
      {children}
    </a>
  );
}
