// The theme (BST-1; DESIGN "Themes"): the one thing the browser keeps outside
// IndexedDB, the localStorage key `agent-flow:theme`, read before the first
// paint. `vite.config.ts` also builds this file alone as the classic
// `/theme.js`, which `web/index.html` runs synchronously in its head, so the
// stored theme is on <html> before anything renders; the page's bundle runs it
// again (`main.tsx`), to the same result. So it imports nothing, and applying
// a theme twice changes nothing.
//
// - `dark` or `light` sets `<html data-theme>`, which overrides the device's
//   appearance (`tokens.css`);
// - `system` (nothing stored) removes it, so the device's appearance rules.
//
// The two `theme-color` metas of `index.html` carry each theme's page colour
// and a `data-scheme`. An explicit theme makes its own meta apply everywhere
// and the other nowhere; `system` gives the light one `(prefers-color-scheme:
// light)` and the dark one its negation, so a device that states no
// preference gets dark (DESIGN "Themes", as `tokens.css`). So the browser's chrome follows the active theme with no colour
// literal here (DS-1).
//
// Carry-forward 24, decided by ticket 69: the theme and the Banner folds are
// owned by the browser store (this file and `folds.ts`), not the daemon's
// `display` route.

/** A theme choice. */
export type Theme = "dark" | "light" | "system";

/** The localStorage key (BST-1). */
export const THEME_KEY = "agent-flow:theme";

/** The stored choice; `system` when nothing (or nothing valid) is stored. */
export function storedTheme(): Theme {
  let value: string | null = null;
  try {
    value = localStorage.getItem(THEME_KEY);
  } catch {
    // Storage refused (a private window): the device's appearance rules.
  }
  return value === "dark" || value === "light" ? value : "system";
}

/** Stores `theme` and applies it at once. */
export function setTheme(theme: Theme): void {
  try {
    if (theme === "system") localStorage.removeItem(THEME_KEY);
    else localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Storage refused: the choice lasts this page only.
  }
  applyTheme(theme);
}

/** Applies `theme` to <html> and the `theme-color` metas. */
export function applyTheme(theme: Theme): void {
  const root = document.documentElement;
  if (theme === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
  for (const meta of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
    const scheme = meta.dataset.scheme;
    if (scheme === undefined) continue;
    if (theme === "system") {
      meta.media =
        scheme === "light" ? "(prefers-color-scheme: light)" : "not (prefers-color-scheme: light)";
    } else meta.media = scheme === theme ? "all" : "not all";
  }
}

applyTheme(storedTheme());
