// The Prototype's feedback thread (ADR 0003, 0007; spec "The room"; User
// Story 17): the room's and Bernardo's notes on the Prototype, each from its
// safe tree, then his staged notes ("goes with the next Send"), then the
// composer. A note is staged like any other item (`stageProto` in
// `useStaged.ts`) and goes out in the next Send as `prototype-feedback`.
// Ported from matt-board's `web/src/views/room/FeedbackPanel.tsx`.
//
// On the Mac it is the side panel beside the Prototype, like a Card's
// thread; in full screen (and so on the phone) it lies over the Prototype's
// right edge, inside the full-screen dialog. Escape closes the side panel;
// in full screen Escape belongs to the full-screen view. The credential
// check is the daemon's: a refused note is said here and its words come
// back. A read-only room shows the thread without the composer.

import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { PrototypeView } from "../../generated/PrototypeView";
import {
  Composer,
  PanelHead,
  PanelShell,
  ThreadMessages,
  useEscapeCloses,
  useFocusOnOpen,
  useStaging,
} from "./ThreadPanel";
import { type Staged, stageProto } from "./useStaged";

/** The panel's title, and its name for the page. */
export const FEEDBACK_TITLE = "Feedback on the Prototype";

/** "Feedback (n)": the room's notes and his staged ones. */
export function feedbackCount(prototype: PrototypeView, staged: Staged): number {
  return prototype.prototype.feedback.length + staged.items.proto.length;
}

export interface FeedbackPanelProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  /** The element id ("Feedback (n)" controls it). */
  readonly id: string;
  readonly prototype: PrototypeView;
  /** Who the room's notes are from. */
  readonly roomName: string;
  /** The room's staged items, to stage a note. */
  readonly staged: Staged;
  /** No note can be staged: a read-only room. */
  readonly locked: boolean;
  /** The Mac's side panel, or over the full-screen Prototype. */
  readonly variant: "panel" | "overlay";
  /** His draft (kept by the page while the panel closes or full screen toggles). */
  readonly draft: string;
  readonly onDraft: (text: string) => void;
  readonly onClose: () => void;
  /** Just opened: move the keyboard into it, then call `onFocused`. */
  readonly focus: boolean;
  readonly onFocused: () => void;
}

export function FeedbackPanel({
  environment,
  effort,
  id,
  prototype,
  roomName,
  staged,
  locked,
  variant,
  draft,
  onDraft,
  onClose,
  focus,
  onFocused,
}: FeedbackPanelProps) {
  const staging = useStaging(staged, draft, onDraft);
  const refs = useFocusOnOpen(focus, onFocused);
  useEscapeCloses(onClose, variant === "panel");
  return (
    <PanelShell
      variant={variant}
      id={id}
      label={FEEDBACK_TITLE}
      className="thread-feedback"
      panelRef={refs.panel}
      data={{ "data-feedback": "" }}
    >
      <PanelHead hook="feedback" title={FEEDBACK_TITLE} onClose={onClose} />
      <ThreadMessages
        hook="feedback"
        environment={environment}
        effort={effort}
        entries={prototype.prototype.feedback}
        trees={prototype.md.feedback}
        staged={staged.items.proto}
        roomName={roomName}
        empty="No feedback on the Prototype yet."
      />
      {locked ? null : (
        <Composer
          hook="feedback"
          label="Feedback message"
          placeholder="A note on the Prototype…"
          stageLabel="Stage feedback"
          draft={draft}
          onDraft={staging.onDraft}
          disabled={staged.disabled || staged.busy}
          refusal={staging.refusal}
          onStage={(text) => staging.stage((items) => stageProto(items, text), undefined, text)}
          inputRef={refs.box}
        />
      )}
    </PanelShell>
  );
}
