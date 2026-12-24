// A ```mermaid fence as its diagram (./diagram.ts; DS-6, ADR 0025), with the
// source one click away and the diagram full size in an overlay. Until the
// library has loaded, and for a fence it will not draw, the block is the plain
// code block (`fallback`). Ported from matt-board's
// `web/src/markdown/MermaidBlock.tsx`.
//
// The drawing is an <img> of a blob URL, never markup in the page. An image
// cannot read the page's CSS variables, so `diagramColors()` resolves the
// tokens when the diagram is drawn; a theme switch (the Sidebar's switch sets
// `<html data-theme>`, or the device's appearance changes under System) draws
// it again in the new theme's colours.
//
// The drawn text asks for Geist, then `system-ui, sans-serif`. An <img> loads
// no font, so the text shows in the device's system sans (ticket 77's
// decision): the renderer sizes its boxes from character-width estimates, not
// from the font, so nothing overflows, and inlining the font would put ~93 KB
// of base64 into every diagram.
//
//   <MermaidBlock code={…} fallback={<pre>…</pre>} />
import {
  type MouseEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { diagramColors, drawDiagram, type SvgRenderer } from "./diagram";

// Module scope, not state: once the first block has paid for the import, every
// later block draws on its first render.
let draw: SvgRenderer | null = null;
let loading: Promise<void> | null = null;
const loadDraw = () => {
  loading ??= import("beautiful-mermaid").then(
    (m) => {
      draw = m.renderMermaidSVG;
    },
    () => {
      // The chunk did not arrive: every fence stays its code block.
      draw = () => {
        throw new Error("beautiful-mermaid unavailable");
      };
    },
  );
  return loading;
};

// --- The theme, as a store: a number that moves on each switch -------------

let themeVersion = 0;

function subscribeTheme(listener: () => void): () => void {
  const bump = () => {
    themeVersion += 1;
    listener();
  };
  const attribute = new MutationObserver(bump);
  attribute.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
  const scheme = window.matchMedia("(prefers-color-scheme: dark)");
  scheme.addEventListener("change", bump);
  return () => {
    attribute.disconnect();
    scheme.removeEventListener("change", bump);
  };
}

/** Moves on each theme switch, so a diagram drawn before it is drawn again. */
function useThemeVersion(): number {
  return useSyncExternalStore(
    subscribeTheme,
    () => themeVersion,
    () => 0,
  );
}

export function MermaidBlock({
  code,
  fallback,
}: {
  readonly code: string;
  readonly fallback: ReactNode;
}) {
  const [ready, setReady] = useState(() => draw !== null);
  const [source, setSource] = useState(false);
  const [open, setOpen] = useState(false);
  const theme = useThemeVersion();

  useEffect(() => {
    if (draw !== null) return;
    let live = true;
    void loadDraw().then(() => {
      if (live) setReady(true);
    });
    return () => {
      live = false;
    };
  }, []);

  // The colours are read when it draws: on the first draw and after each theme switch.
  const svg = useMemo(() => {
    void theme;
    return ready && draw !== null ? drawDiagram(draw, code, diagramColors()) : null;
  }, [code, ready, theme]);
  // The drawing as an image URL (never markup in the page): made after the
  // render, revoked when the drawing changes or the block goes.
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (svg === null) {
      setUrl(null);
      return;
    }
    const next = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    setUrl(next);
    return () => URL.revokeObjectURL(next);
  }, [svg]);

  if (url === null) return <>{fallback}</>;
  return (
    <figure className="md-mermaid" data-mermaid="">
      <div className="md-mermaid-head">
        <span className="md-mermaid-lang">mermaid</span>
        <span className="spacer" />
        <Button
          size="sm"
          variant="ghost"
          pressed={source}
          onClick={() => setSource(!source)}
          data-mermaid-source=""
        >
          <Icon name="code-xml" />
          Source
        </Button>
        {source ? null : (
          <Button size="sm" variant="ghost" onClick={() => setOpen(true)} data-mermaid-expand="">
            Expand
          </Button>
        )}
      </div>
      {source ? (
        fallback
      ) : (
        <button
          type="button"
          className="md-mermaid-view"
          aria-label="Expand diagram"
          onClick={() => setOpen(true)}
          data-mermaid-view=""
        >
          <img className="md-mermaid-img" src={url} alt="Diagram" data-mermaid-diagram="" />
        </button>
      )}
      {open ? <DiagramOverlay url={url} onClose={() => setOpen(false)} /> : null}
    </figure>
  );
}

/** The diagram full size: a modal dialog whose panel fits the whole diagram, Close in its bar. */
function DiagramOverlay({ url, onClose }: { readonly url: string; readonly onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = dialog.current;
    if (el === null) return;
    const active = document.activeElement;
    const back = active instanceof HTMLElement && active !== document.body ? active : null;
    if (!el.open) el.showModal();
    el.querySelector<HTMLButtonElement>("[data-mermaid-close]")?.focus();
    return () => {
      if (el.open) el.close();
      if (back?.isConnected) back.focus();
    };
  }, []);
  // A click anywhere but the bar closes it, the backdrop included.
  const onClick = (event: MouseEvent<HTMLDialogElement>) => {
    if (!(event.target instanceof Element) || event.target.closest("[data-mermaid-bar]") === null) {
      onClose();
    }
  };
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: Escape is the dialog's own cancel
    <dialog
      ref={dialog}
      className="md-mermaid-overlay"
      aria-label="Diagram"
      onClick={onClick}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      data-mermaid-overlay=""
    >
      <div className="md-overlay-bar" data-mermaid-bar="">
        <span className="md-overlay-title">Diagram</span>
        <span className="spacer" />
        <Button size="sm" variant="ghost" onClick={onClose} data-mermaid-close="">
          <Icon name="x" />
          Close
        </Button>
      </div>
      <div className="md-mermaid-panel" data-mermaid-panel="">
        <img className="md-mermaid-full" src={url} alt="Diagram, full size" />
      </div>
    </dialog>
  );
}
