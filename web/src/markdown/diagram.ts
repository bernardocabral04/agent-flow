// A ```mermaid fence drawn as its diagram, in the token colours (DS-6, ADR 0025).
//
// beautiful-mermaid draws flowchart, state, sequence, class and ER diagrams
// synchronously and without a DOM. It throws on a header it does not know and on
// source it cannot parse; the throw is the hand-off, so such a fence stays the
// code block it was.
//
// The drawing is shown as an <img> of a blob URL, so what an agent wrote in a
// label never becomes markup in the Board. An image cannot read the page's CSS
// variables, so the colours are resolved here, at render time, from the tokens
// in styles/tokens.css: nothing is hard-coded, and a diagram drawn after a theme
// switch takes the new theme's values. DESIGN.md: nodes on card, lines in muted,
// text in fg; no lime.
import type { RenderOptions } from "beautiful-mermaid";

/** `renderMermaidSVG`, passed in so this module never imports the library: it stays a lazy chunk. */
export type SvgRenderer = (code: string, options: RenderOptions) => string;

/** Which token feeds each of the renderer's colour slots. */
const DIAGRAM_TOKENS = {
  bg: "--card",
  fg: "--fg",
  line: "--muted",
  accent: "--muted",
  muted: "--muted",
  surface: "--card",
  border: "--line-strong",
} as const satisfies Partial<Record<keyof RenderOptions, `--${string}`>>;

/**
 * The token whose first family the drawn text asks for. The drawing is an <img>,
 * which loads no font: the text falls back to the system font. Ticket 77 decides
 * whether that is enough.
 */
const DIAGRAM_FONT = "--font-ui";

/** The first family of a font list, unquoted: the renderer quotes the name it is given. */
const firstFamily = (list: string): string =>
  (list.split(",")[0] ?? "").trim().replace(/^["']|["']$/g, "");

/**
 * The renderer's colours, read from the tokens as they resolve right now inside
 * `scope` (the page's body by default). A token's declared value is its
 * `light-dark()` text, so each one is resolved as a real colour on a probe
 * element that inherits the active colour scheme.
 */
export function diagramColors(scope: Element = document.body): RenderOptions {
  const probe = document.createElement("span");
  probe.hidden = true;
  scope.append(probe);
  try {
    const resolve = (token: string): string => {
      probe.style.color = `var(${token})`;
      return getComputedStyle(probe).color;
    };
    const colors: RenderOptions = {};
    for (const [slot, token] of Object.entries(DIAGRAM_TOKENS)) {
      colors[slot as keyof typeof DIAGRAM_TOKENS] = resolve(token);
    }
    colors.font = firstFamily(getComputedStyle(scope).getPropertyValue(DIAGRAM_FONT));
    return colors;
  } finally {
    probe.remove();
  }
}

// The library asks a font service for its default font from inside the SVG. An
// image loads nothing anyway (DS-4), so the import is dropped.
const stripRemoteFonts = (svg: string) => svg.replace(/^[ \t]*@import\b[^\n]*\n/gm, "");

/** The drawn SVG, or null when the fence is not a diagram beautiful-mermaid draws. */
export function drawDiagram(
  render: SvgRenderer,
  code: string,
  colors: RenderOptions = diagramColors(),
): string | null {
  if (code.trim() === "") return null;
  try {
    return stripRemoteFonts(render(code, colors));
  } catch {
    return null;
  }
}
