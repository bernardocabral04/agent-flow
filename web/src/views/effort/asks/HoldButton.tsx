// "Hold to allow" (ADR 0028; DESIGN `--hold-fill`, `--hold-duration`): a
// Consent ask's allowing answer is sent only after its button is held for one
// second, by the pointer or with Enter or Space held down. Letting go early,
// the pointer leaving the button, or the button losing focus cancels it; a tap
// sends nothing. While
// held, a fill sweeps across the button over `--hold-duration`; with reduced
// motion the fill shows at once without moving (global.css stops the sweep,
// asks.css shows it whole), and the hold still takes its full second.
//
// `data-hold` is `idle` or `holding`, for Seam 2 (VW-5).

import {
  type KeyboardEvent,
  type PointerEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { HOLD_TO_ALLOW } from "../../../generated/words";
import { Icon } from "../../../ui/Icon";

/** How long the hold takes: ADR 0028's one second, tokens.css's `--hold-duration`. */
export const HOLD_MS = 1_000;

/** The keys that hold the button down. */
function isHoldKey(key: string): boolean {
  return key === "Enter" || key === " ";
}

export interface HoldButtonProps {
  /** Called once the hold completes. */
  readonly onHeld: () => void;
  readonly disabled?: boolean;
  /** The note under it, which says how the hold works. */
  readonly describedBy?: string;
}

export function HoldButton({ onHeld, disabled = false, describedBy }: HoldButtonProps) {
  const [holding, setHolding] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const held = useRef(onHeld);
  held.current = onHeld;

  const cancel = useCallback((): void => {
    if (timer.current !== undefined) clearTimeout(timer.current);
    timer.current = undefined;
    setHolding(false);
  }, []);

  const start = useCallback((): void => {
    if (disabled || timer.current !== undefined) return;
    setHolding(true);
    timer.current = setTimeout(() => {
      timer.current = undefined;
      setHolding(false);
      held.current();
    }, HOLD_MS);
  }, [disabled]);

  // A hold never outlives the button, and a disabled button holds nothing.
  useEffect(() => cancel, [cancel]);
  useEffect(() => {
    if (disabled) cancel();
  }, [disabled, cancel]);

  const onPointerDown = (event: PointerEvent<HTMLButtonElement>): void => {
    if (event.button !== 0) return;
    start();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>): void => {
    if (!isHoldKey(event.key)) return;
    // No click from the key: only the full hold sends.
    event.preventDefault();
    if (!event.repeat) start();
  };
  const onKeyUp = (event: KeyboardEvent<HTMLButtonElement>): void => {
    if (!isHoldKey(event.key)) return;
    event.preventDefault();
    cancel();
  };

  return (
    <button
      type="button"
      className="btn btn-primary ask-hold"
      disabled={disabled}
      aria-describedby={describedBy}
      data-ask-hold=""
      data-hold={holding ? "holding" : "idle"}
      onPointerDown={onPointerDown}
      onPointerUp={cancel}
      onPointerCancel={cancel}
      onPointerLeave={cancel}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      onBlur={cancel}
      onContextMenu={(event) => event.preventDefault()}
      onClick={(event) => event.preventDefault()}
    >
      <span className="ask-hold-fill" aria-hidden="true" data-hold-fill="" />
      <span className="ask-hold-label">
        <Icon name="hand" />
        {holding ? "Keep holding…" : HOLD_TO_ALLOW}
      </span>
    </button>
  );
}
