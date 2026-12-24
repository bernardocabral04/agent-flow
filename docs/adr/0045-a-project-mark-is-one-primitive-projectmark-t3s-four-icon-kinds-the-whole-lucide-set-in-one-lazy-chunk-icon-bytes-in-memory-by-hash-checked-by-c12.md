---
status: accepted
ticket: decision:04 (effort agent-flow-2026-12-15, Room 04)
date: 2026-12-15
amends: 0043 (the page side of a Project's icon); adds DS-7, VW-7, DS-8 and C12 to the recipe
---

# A Project mark is one primitive, ProjectMark: T3's four icon kinds, the whole Lucide set in one lazy chunk, icon bytes in memory by hash, checked by C12

ADR 0043 brings each effort's **Project** to the Board, with T3's icon: an image served by hash at `GET /api/projects/:project/icon/:hash`, an explicit Lucide, emoji or monogram icon carried as data, and T3's derived monogram when there is no icon. The pattern contract had no rule for drawing it. DS-3 allows only Lucide icons, through `web/src/ui/Icon.tsx` and its `ICONS` list. DS-4 loads nothing from another origin. Nothing said which component draws a **Project mark**, how its bytes are fetched, what shows while they load or when they fail, or how drift is caught.

## The rules

- **One primitive.** `ProjectMark` (`web/src/ui/ProjectMark.tsx`, `<ProjectMark project=… size=… label?=…/>`) is the only code that draws a Project mark. It follows the `ProviderMark` precedent. It draws T3's four kinds: an image, a Lucide icon, an emoji (as text in the mark's square), and the monogram. No view draws a Project's icon itself.
- **Every Lucide icon T3 offers.** T3's picker offers the whole Lucide set by name ("Search all Lucide icons", `apps/web/src/components/settings/ProjectIconPickerDialog.tsx` at `v0.1.16-nightly.20261211.6055`). T3 resolves a name in one lazy chunk (`apps/web/src/lib/lucideIconByName.ts`: `import * as Lucide`, lookup by PascalCase export, deprecated aliases included).
  - The Board does the same in `web/src/ui/lucideByName.ts`. It is the one exception to DS-3's `ICONS`: imported lazily, and only by `ProjectMark`, drawn at the Board's stroke of 1.75.
  - The chunk measured about 910 KB minified and 225 KB gzip (2,181 icons, lucide-react 1.90). It is served from the page's own origin (DS-4), loaded only when a Project uses a Lucide icon, and never preloaded.
- **Fallbacks.**
  - A Lucide name the Board's lucide-react does not know draws `folder-code`, as T3 does. T3 ships lucide-react 0.564, and Lucide 1.0 dropped the brand icons.
  - No icon, or an image that fails, draws the compiled monogram (ADR 0043).
  - No Project draws the neutral folder (CONTEXT "Project mark").
  - `folder-code` and the folder join `ICONS`, so a fallback never waits on the chunk.
- **Fetching the bytes.** Only `web/src/api/projectIcon.ts` fetches a Project's icon. It uses a byte method `client.ts` gains (VW-3; inside `web/src/api/`, so VW-6 holds), and makes one `blob:` URL per Environment and hash.
  - The URL is kept in memory for the session, never revoked, and never stored in the browser (BST-1).
  - A failed fetch or a failed decode (`onError`) is kept for the session, and the mark draws the monogram.
  - An Environment offline after a reload therefore shows the monogram, because VW-4's last known state has no icon bytes.
- **While it loads.** Until the image's bytes or the Lucide chunk arrive, the mark is a skeleton loop in its own square, so nothing shifts. It is still under `prefers-reduced-motion` (`global.css`). The new loop joins DESIGN.md "Motion" and `tokens.css` in one commit (DS-2). Its form, rhythm and fill are Room 03's (ticket 03), shown there in its prototype.
- **Size, colour, name.**
  - The mark's size is a token size (Room 03 settles which) in a square box, `object-fit: contain`.
  - Its colour is a `--project-<colour>` token for each of T3's 18 `ProjectIconColor` values, mapped in a `Readonly<Record<ProjectIconColor, string>>` (CHIP-5). Room 03 sets their light and dark values.
  - Beside the Project's name the mark is `aria-hidden` with `alt=""`. Alone (the folded Sidebar strip) it is `role="img"` with the Project's name as `aria-label` (CHIP-7).
  - Each state carries `data-project-mark="image|lucide|emoji|monogram|folder|loading"` for Seam 2 (VW-5).

## The recipe rows

| ID | Rule | Example | Check | Planned |
|---|---|---|---|---|
| DS-7 | A Project mark is drawn only by `ProjectMark` (`web/src/ui/ProjectMark.tsx`): `<ProjectMark project=… size=… label?=…/>`. It draws T3's four kinds: an image (a `blob:` URL from VW-7), a Lucide icon, an emoji and the monogram. A Lucide name resolves through `web/src/ui/lucideByName.ts`, the one exception to DS-3's `ICONS`: the whole Lucide set in one chunk, imported lazily and only by `ProjectMark`, at stroke 1.75; a name it does not know draws `folder-code`, as T3 does. No icon, or an image that fails, draws the compiled monogram (ADR 0043); no Project draws the neutral folder. A colour is a `--project-<colour>` token per T3 colour, mapped in a `Readonly<Record<ProjectIconColor, string>>`. While the bytes or the chunk load, the mark is a skeleton loop (DESIGN "Motion"), still under reduced motion. Its size is a token size in a square box, `object-fit: contain`. Beside the Project's name it is `aria-hidden` with `alt=""`; alone it is `role="img"` with the Project's name as `aria-label` (CHIP-7). Each state carries `data-project-mark="image\|lucide\|emoji\|monogram\|folder\|loading"`. | none | review | web/src/ui/ProjectMark.tsx |
| VW-7 | A Project's icon bytes are fetched only by `web/src/api/projectIcon.ts`: the Project icon route (ADR 0043) through the client's byte method (VW-3), made into one `blob:` URL per Environment and hash, kept in memory for the session and never stored (BST-1). A failed fetch is kept for the session, and the mark draws the monogram. | none | review | web/src/api/projectIcon.ts |
| DS-8 | Only `ProjectMark`, `web/src/api/projectIcon.ts` and `web/src/markdown/**` draw an `<img>` or make a `blob:` URL, and only `ProjectMark` imports `ui/lucideByName`. | web/src/markdown/MermaidBlock.tsx | C12 | web/src/markdown/MermaidBlock.tsx |

**C12 (DS-8)** joins "How the checks run". There is no `<img` and no `URL.createObjectURL(` in `web/src/**/*.{ts,tsx}` outside `web/src/ui/ProjectMark.tsx`, `web/src/api/projectIcon.ts` and `web/src/markdown/**`. There is no import of `lucideByName` outside `web/src/ui/ProjectMark.tsx`.
- Comments are not read. Two comments name `<img>` today: `web/src/api/media.ts` and `web/src/generated/TicketQuery.ts`.
- Its ledger `docs/agents/ledgers/C12.txt` starts empty, because nothing offends today.
- `scripts/conformance.test.ts` gains its good and bad samples.

Sizes and the accessible name stay `review`: a text check cannot judge them.

## Considered options

- **An image-only `ProjectImage`, each view choosing between it, `Icon` and a monogram.** Rejected. The fallback order would be repeated in the Sidebar, the home cards and the breadcrumb, and they would drift apart.
- **Storing the icon bytes in IndexedDB** (`web/src/store/`), so an offline Environment keeps its logos after a reload. Rejected. It adds a table and an eviction rule for a rare case that the monogram already covers.
- **Only the names in `ICONS`, with the monogram for any other.** Rejected after auditing T3: Bernardo wants every icon T3 offers to show.
- **`lucide-react/dynamic` (`DynamicIcon`).** Rejected. It emits one chunk per icon (about 1,700 to 1,900 files in `web/dist`); T3 rejected it for the same reason.
- **The monogram for an unknown Lucide name.** Rejected for `folder-code`, which matches T3.
- **The monogram at once while the image loads, swapped for the image.** Rejected. The letters and then the logo would flash on every first render, in three surfaces at once.
- **`review` only, with no conformance check.** Rejected. A view with its own `<img>` is exactly the drift review misses, and the check is cheap.

## Consequences

- The recipe (`docs/agents/patterns.md`) gains DS-7, VW-7, DS-8 and C12. `scripts/conformance.ts` gains C12, and `docs/agents/ledgers/C12.txt` starts empty. LEDGER-COUNT is unchanged.
- `web/src/api/client.ts` gains a byte method for a device-signed route that answers bytes.
- DESIGN.md "Motion" gains the skeleton loop, which replaces "Nothing else loops". `tokens.css` gains its token and the `--project-<colour>` tokens, with values from Room 03.
- Ticket 03 (Room 03) settles the skeleton's form, the mark's sizes and radius, and the colour tokens' values.
