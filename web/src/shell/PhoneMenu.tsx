// The phone's drawer (ADR 0007, 0028): the Sidebar over the page. The
// header's menu button opens it, and so does a swipe to the right
// that starts in the screen's left quarter; a swipe to the left, a tap on the
// dimmed page, Escape or any navigation closes it. While it is open the page
// behind is inert, focus starts on its first control and returns to the menu
// button when it closes.
//
// A swipe is a mostly horizontal drag of at least SWIPE_PX. One that starts in
// an input, or inside something that scrolls sideways itself, is that
// element's own, never the drawer's. Ported from matt-board's PhoneMenu.

import { type ReactNode, type RefObject, useEffect, useRef } from "react";
import { Icon } from "../ui/Icon";
import { ShellLink } from "./ShellLink";

const SWIPE_PX = 56;
/** A swipe that opens the drawer starts in this share of the screen's width, from the left. */
const OPEN_FROM = 0.25;

/** Whether a touch on `target` belongs to something that takes horizontal drags itself. */
function ownsSideways(target: EventTarget | null): boolean {
  for (let el = target instanceof Element ? target : null; el !== null; el = el.parentElement) {
    if (el.matches("input, textarea, select, [contenteditable='true']")) return true;
    const x = getComputedStyle(el).overflowX;
    if ((x === "auto" || x === "scroll") && el.scrollWidth > el.clientWidth) return true;
  }
  return false;
}

/** Opens on a swipe to the right from the left quarter; closes on a swipe to the left. */
export function useMenuSwipe(
  enabled: boolean,
  open: boolean,
  setOpen: (open: boolean) => void,
): void {
  useEffect(() => {
    if (!enabled) return;
    let start: { x: number; y: number } | null = null;
    const onStart = (event: TouchEvent) => {
      const touch = event.touches[0];
      start = null;
      if (event.touches.length !== 1 || touch === undefined) return;
      if (!open && (touch.clientX > window.innerWidth * OPEN_FROM || ownsSideways(event.target))) {
        return;
      }
      start = { x: touch.clientX, y: touch.clientY };
    };
    const onEnd = (event: TouchEvent) => {
      const touch = event.changedTouches[0];
      if (start === null || touch === undefined) return;
      const dx = touch.clientX - start.x;
      const dy = Math.abs(touch.clientY - start.y);
      start = null;
      if (Math.abs(dx) < SWIPE_PX || dy > Math.abs(dx) / 2) return;
      if (!open && dx > 0) setOpen(true);
      else if (open && dx < 0) setOpen(false);
    };
    const onCancel = () => {
      start = null;
    };
    document.addEventListener("touchstart", onStart, { passive: true });
    document.addEventListener("touchend", onEnd, { passive: true });
    document.addEventListener("touchcancel", onCancel, { passive: true });
    return () => {
      document.removeEventListener("touchstart", onStart);
      document.removeEventListener("touchend", onEnd);
      document.removeEventListener("touchcancel", onCancel);
    };
  }, [enabled, open, setOpen]);
}

export interface PhoneMenuProps {
  readonly open: boolean;
  readonly onClose: () => void;
  /** One level up from this page; `null` on home. */
  readonly back: string | null;
  /** The menu button, focused again when the drawer closes. */
  readonly returnFocus: RefObject<HTMLButtonElement | null>;
  /** The Sidebar. */
  readonly children?: ReactNode;
}

export function PhoneMenu({ open, onClose, back, returnFocus, children }: PhoneMenuProps) {
  const panel = useRef<HTMLDivElement>(null);
  const wasOpen = useRef(false);

  useEffect(() => {
    if (open) {
      panel.current?.querySelector<HTMLElement>("a[href], button")?.focus();
      wasOpen.current = true;
      const onKey = (event: KeyboardEvent) => {
        if (event.key === "Escape") onClose();
      };
      document.addEventListener("keydown", onKey);
      return () => document.removeEventListener("keydown", onKey);
    }
    if (wasOpen.current) returnFocus.current?.focus();
    wasOpen.current = false;
    return undefined;
  }, [open, onClose, returnFocus]);

  if (!open) return null;
  return (
    <div className="phone-menu" data-phone-menu="">
      {/* The dimmed page: a tap closes the drawer; keyboard users close it with Escape. */}
      <div className="phone-menu-scrim" aria-hidden="true" onClick={onClose} />
      <div
        className="phone-menu-panel"
        id="phone-menu"
        role="dialog"
        aria-modal="true"
        aria-label="Menu"
        ref={panel}
      >
        {back === null ? null : (
          <ShellLink className="phone-menu-back" to={back} data-phone-back="">
            <Icon name="chevron-left" />
            Back
          </ShellLink>
        )}
        {children}
      </div>
    </div>
  );
}
