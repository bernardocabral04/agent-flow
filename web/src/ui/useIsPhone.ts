// Mac or phone: below 760 px wide the phone shell applies (DESIGN "Type":
// base 15, every control at least 44 px). tokens.css raises its sizes at the
// same width (`max-width: 759.98px`); a component that renders a different
// tree on the phone (the drawer, a Banner's compact text, BAN-5) asks this hook.

import { useSyncExternalStore } from "react";

/** The phone shell applies below this many CSS px. */
export const PHONE_BELOW_PX = 760;

/** The media query of the phone shell: the same as tokens.css's. */
export const PHONE_QUERY = `(max-width: ${PHONE_BELOW_PX - 0.02}px)`;

function subscribe(onChange: () => void): () => void {
  const query = window.matchMedia(PHONE_QUERY);
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

/** Whether the phone shell applies; re-renders when the page crosses the width. */
export function useIsPhone(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia(PHONE_QUERY).matches,
    () => false,
  );
}
