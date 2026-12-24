// The one chip shape (CHIP-9); every worded chip wraps it.
import type { ReactNode } from "react";

export function Chip({ children, ...rest }: { children: ReactNode; [k: string]: unknown }) {
  return (
    <span className="chip" {...rest}>
      {children}
    </span>
  );
}
