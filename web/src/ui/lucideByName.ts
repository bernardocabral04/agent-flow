// A Project's Lucide icon by name (DS-9, DS-7, DS-8, DS-4; ADR 0045): the
// whole Lucide set, as T3 resolves it (`lucideIconByName`: the PascalCase
// export, deprecated aliases included), so every icon T3's picker offers
// draws on the Board. It is DS-9's one exception to `Icon`'s ICONS list.
//
// The whole set is one chunk, about 225 KB gzip: `ProjectMark` alone imports
// this module, and only lazily, when a Project uses a Lucide icon. It ships
// from the page's own origin and is never preloaded. No brand icon is copied
// in: a name this lucide-react does not know is `undefined`, and the mark
// draws `folder-code`, as T3 does.

import type { LucideIcon } from "lucide-react";
import * as Lucide from "lucide-react";

/** Exports of lucide-react that are not icons, though a name could spell them. */
const NOT_ICONS: ReadonlySet<string> = new Set(["Icon", "LucideProvider", "createLucideIcon"]);

/** A kebab-case Lucide name as its PascalCase export: `arrow-down-0-1` → `ArrowDown01`. */
function exportName(name: string): string {
  return name
    .split("-")
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join("");
}

/** Whether a module export is a drawable icon component (lucide-react's are `forwardRef`s). */
function isIcon(value: unknown): value is LucideIcon {
  return typeof value === "object" && value !== null && "$$typeof" in value;
}

/** The Lucide icon named `name` (`rocket`, `circle-alert`, an alias: `alert-circle`), if any. */
export function lucideByName(name: string): LucideIcon | undefined {
  const key = exportName(name.trim());
  if (key === "" || NOT_ICONS.has(key)) return undefined;
  const value: unknown = (Lucide as Readonly<Record<string, unknown>>)[key];
  return isIcon(value) ? value : undefined;
}
