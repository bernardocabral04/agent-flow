// One image of a tree full size (ADR 0012; spec "Documents and images"): a
// modal dialog over the whole Board, with a bar holding the count, Previous
// and Next across the tree's images, the original one link away and Close,
// then the image fitted on black with its alt text as caption. Ported from
// matt-board's `web/src/markdown/ImageViewer.tsx`.
//
// The page behind is inert while it is open. Escape, Close or a click outside
// the bar closes it, and focus goes back where it was; ← and → step. While it
// is open every key press is its own, wherever focus has gone (a click on the
// bar's label moves it to the page): it listens on the window in the capture
// phase and stops each key there, so a view's own keys never see them.
//
// An image is loaded through a media ticket (ADR 0034; `api/media.ts`): an
// `<img>` cannot carry the proof's header, so each one shown asks its own URL,
// and a ticket opens one request. The viewer's picture and its "Open
// original" link therefore each hold their own ticket. The link's is minted
// again before its ticket lapses and after each click, so it always opens.
//
//   <ImageViewer environment={…} effort={…} images={[{ image, alt }]}
//                index={0} onIndex={…} onClose={…} />
import { type MouseEvent, useEffect, useRef, useState } from "react";
import { mediaUrl } from "../api/media";
import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { ImageId } from "../generated/ImageId";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";

/** One image the viewer steps through. */
export interface ViewedImage {
  /** The image, as the `image` route and `media-ticket` name it. */
  readonly image: ImageId;
  readonly alt: string;
}

export interface ImageViewerProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly images: readonly ViewedImage[];
  readonly index: number;
  readonly onIndex: (index: number) => void;
  readonly onClose: () => void;
}

/** Where an image's URL stands. */
export type ImageUrl =
  | { readonly kind: "loading" }
  | { readonly kind: "ready"; readonly url: string }
  /** The ticket was refused, or the Environment cannot be reached. */
  | { readonly kind: "failed" };

const LOADING: ImageUrl = { kind: "loading" };

/** Which image a minted URL is for: one asked for another image is never shown. */
interface Minted {
  readonly key: string;
  readonly url: ImageUrl;
}

/** The URL `minted` holds for `key`, or none yet. */
function forKey(minted: Minted | null, key: string): ImageUrl | null {
  return minted !== null && minted.key === key ? minted.url : null;
}

/**
 * A URL for `image` of `effort` on `environment`, asked once per mount and
 * per image (a ticket opens one request); loading until it comes, and never
 * the last image's URL while the next one's is asked.
 */
export function useImageUrl(
  environment: EnvironmentId,
  effort: EffortId,
  image: ImageId | null,
): ImageUrl {
  const key = JSON.stringify([environment, effort, image]);
  const [minted, setMinted] = useState<Minted | null>(null);
  useEffect(() => {
    if (image === null) return;
    let current = true;
    mediaUrl(environment, effort, { kind: "image", image }).then(
      (url) => {
        if (current) setMinted({ key, url: { kind: "ready", url } });
      },
      () => {
        if (current) setMinted({ key, url: { kind: "failed" } });
      },
    );
    return () => {
      current = false;
    };
  }, [environment, effort, image, key]);
  return forKey(minted, key) ?? LOADING;
}

/**
 * How often the link's ticket is minted again: inside the daemon's ticket
 * life (60 s, `crates/daemon/src/tickets.rs`), so the link never holds a
 * lapsed one.
 */
const LINK_REFRESH_MS = 40_000;

/**
 * A URL for the "Open original" link, kept fresh: minted again before its
 * ticket lapses and after each use; the last one stays until the next comes.
 */
function useOriginalUrl(
  environment: EnvironmentId,
  effort: EffortId,
  image: ImageId,
): { url: string | undefined; spent: () => void } {
  const key = JSON.stringify([environment, effort, image]);
  const [generation, setGeneration] = useState(0);
  const [minted, setMinted] = useState<Minted | null>(null);
  useEffect(() => {
    void generation;
    let current = true;
    mediaUrl(environment, effort, { kind: "image", image }).then(
      (url) => {
        if (current) setMinted({ key, url: { kind: "ready", url } });
      },
      () => undefined,
    );
    const refresh = setTimeout(() => setGeneration((n) => n + 1), LINK_REFRESH_MS);
    return () => {
      current = false;
      clearTimeout(refresh);
    };
  }, [environment, effort, image, key, generation]);
  const url = forKey(minted, key);
  return {
    url: url?.kind === "ready" ? url.url : undefined,
    // Once the browser has followed it (the default action runs after this
    // event's handlers), the spent ticket is replaced.
    spent: () => setTimeout(() => setGeneration((n) => n + 1), 0),
  };
}

export function ImageViewer({
  environment,
  effort,
  images,
  index,
  onIndex,
  onClose,
}: ImageViewerProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const shown = images[index];
  const last = images.length - 1;
  const image = shown?.image ?? null;
  const picture = useImageUrl(environment, effort, image);
  const original = useOriginalUrl(environment, effort, image ?? "");
  // The URL whose load failed: the route refused it.
  const [failed, setFailed] = useState<string | null>(null);

  useEffect(() => {
    const el = dialog.current;
    if (el === null) return;
    const active = document.activeElement;
    const back = active instanceof HTMLElement && active !== document.body ? active : null;
    if (!el.open) el.showModal();
    focusClose(el);
    return () => {
      if (el.open) el.close();
      if (back?.isConnected) back.focus();
    };
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      event.stopPropagation();
      if (event.key === "Escape") onClose();
      else if (event.key === "ArrowLeft" && index > 0) onIndex(index - 1);
      else if (event.key === "ArrowRight" && index < last) onIndex(index + 1);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [index, last, onIndex, onClose]);

  // Stepping can disable the button that had focus (Next on the last image): focus stays in the viewer.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs on each step, by design
  useEffect(() => {
    const el = dialog.current;
    if (el !== null && !el.contains(document.activeElement)) focusClose(el);
  }, [index]);

  // A click anywhere but the bar closes it, the backdrop included.
  const onClick = (event: MouseEvent<HTMLDialogElement>) => {
    if (
      !(event.target instanceof Element) ||
      event.target.closest("[data-image-viewer-bar]") === null
    ) {
      onClose();
    }
  };

  if (shown === undefined) return null;
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: every key is handled on the window while the viewer is open
    <dialog
      ref={dialog}
      className="md-image-viewer"
      data-image-viewer=""
      aria-label={shown.alt === "" ? "Image" : `Image: ${shown.alt}`}
      onClick={onClick}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <div className="md-overlay-bar" data-image-viewer-bar="">
        <span className="md-overlay-title" data-image-viewer-count="">
          {images.length > 1 ? `Image ${index + 1} of ${images.length}` : "Image"}
        </span>
        <span className="spacer" />
        {images.length > 1 ? (
          <>
            <Button
              size="sm"
              variant="ghost"
              disabled={index === 0}
              onClick={() => onIndex(index - 1)}
              data-image-viewer-previous=""
            >
              <Icon name="chevron-left" />
              Previous
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={index === last}
              onClick={() => onIndex(index + 1)}
              data-image-viewer-next=""
            >
              Next
              <Icon name="chevron-right" />
            </Button>
          </>
        ) : null}
        <a
          className="btn btn-ghost btn-sm"
          href={original.url}
          aria-disabled={original.url === undefined}
          target="_blank"
          rel="noopener noreferrer"
          referrerPolicy="no-referrer"
          onClick={original.spent}
          onAuxClick={original.spent}
          data-image-viewer-original=""
        >
          Open original
          <Icon name="arrow-up-right" />
        </a>
        <Button size="sm" variant="ghost" onClick={onClose} data-image-viewer-close="">
          <Icon name="x" />
          Close
        </Button>
      </div>
      <figure className="md-image-panel" data-image-viewer-panel="">
        {picture.kind === "ready" && failed !== picture.url ? (
          <img
            className="md-image-full"
            src={picture.url}
            alt={shown.alt}
            onError={() => setFailed(picture.url)}
            data-image-viewer-image=""
          />
        ) : picture.kind !== "loading" ? (
          <span
            className="md-image-missing"
            role="img"
            aria-label={unavailable(shown.alt)}
            data-image-viewer-unavailable=""
          >
            <span aria-hidden="true">{unavailable(shown.alt)}</span>
          </span>
        ) : null}
        {shown.alt === "" ? null : (
          <figcaption className="md-image-caption" data-image-viewer-caption="">
            {shown.alt}
          </figcaption>
        )}
      </figure>
    </dialog>
  );
}

/** Puts focus on the viewer's Close. */
function focusClose(viewer: HTMLDialogElement): void {
  viewer.querySelector<HTMLButtonElement>("[data-image-viewer-close]")?.focus();
}

/** What an image the route refused says, never a broken icon (ADR 0012). */
export function unavailable(alt: string): string {
  return alt === "" ? "Image unavailable" : `Image unavailable: ${alt}`;
}
