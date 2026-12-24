// A prototype room's Prototype beside the Card (ADR 0001, 0003, 0005, 0007,
// 0012; spec "The room"; User Story 14): the one self-contained file the
// room's Record names, under an "AGENT-MADE · SANDBOXED" label, with
// "Prototype vN", the room's note for that version, Full screen, New tab,
// the question it answers and "Feedback (n)". Ported from matt-board's
// `PrototypePane.tsx`, `PrototypeFullscreen.tsx` and `PrototypeRow.tsx`.
//
// - **Hostile by default.** The Prototype is agent-written. It loads by URL
//   from the Prototype listener, on a short-lived single-use media ticket
//   (`mediaUrl`, ADR 0034), never as `srcdoc`, in an iframe with exactly
//   `sandbox="allow-scripts allow-forms"`, `referrerpolicy="no-referrer"`
//   and no `allow` (`PrototypeFrame`, the one place that builds it). The
//   listener adds ADR 0005's sandbox policy. The Board never posts to the
//   frame and has no `message` listener.
// - **New tab** opens a fresh ticket's URL in a tab whose opener is cut
//   before it leaves the blank page (a ticket opens one request, and the
//   page asks for it only after the click; the tab is opened in the click
//   itself so no browser blocks it).
// - **No referrer** reaches the listener: the frame carries
//   `referrerpolicy="no-referrer"`, and the tab is navigated by this page,
//   whose own policy is `no-referrer` (`web/index.html`). (`window.open`'s
//   `noreferrer` would cut the handle the tab is navigated through.)
// - **A version bump reloads it.** Each frame asks for its own ticket for
//   the version, keyed by the version: a Record write without a bump
//   re-renders the bar and leaves the frame, and his place in it, alone.
// - **Full screen** is a modal `<dialog>` over the whole Board, with its own
//   frame and the feedback panel over its right edge when asked for. The
//   room behind is inert; key presses inside it stay inside it; Close or
//   Escape closes it and gives the keyboard back to what opened it.
// - **On the phone** the Prototype is one labelled row above the dots that
//   opens full screen; every control there is at least 44 px.
// - **Offline**, no ticket can be asked: the pane says the Prototype loads
//   once its Environment is back.

import { type ReactNode, useEffect, useRef, useState } from "react";
import { mediaUrl } from "../../api/media";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { PrototypeView } from "../../generated/PrototypeView";
import { JOIN } from "../../generated/words";
import { MdView, mdToText } from "../../markdown/MdView";
import { Button } from "../../ui/Button";
import { Chip } from "../../ui/Chip";
import { Icon } from "../../ui/Icon";
import { PanelToggle } from "./ThreadPanel";

/** The label every view of the Prototype carries. */
export const AGENT_MADE = `AGENT-MADE${JOIN}SANDBOXED`;
const AGENT_MADE_TITLE =
  "Written by an agent. Sandboxed on the Prototype listener: it cannot act as the Board.";

function AgentMade() {
  return (
    <Chip tone="outline" className="proto-agent-made" title={AGENT_MADE_TITLE} data-proto-label="">
      {AGENT_MADE}
    </Chip>
  );
}

/** Where a frame's URL stands. */
type FrameUrl =
  | { readonly kind: "asking" }
  | { readonly kind: "ready"; readonly url: string }
  | { readonly kind: "failed" };

/**
 * A fresh ticket's URL for `room`'s Prototype at `version`, asked once per
 * version. An answer is kept with the version it was asked for, so the
 * render where the version moves never hands the new frame the old,
 * already spent, ticket.
 */
function usePrototypeUrl(
  environment: EnvironmentId,
  effort: EffortId,
  room: string,
  version: number,
  offline: boolean,
): FrameUrl {
  const [state, setState] = useState<{ version: number; url: FrameUrl } | null>(null);
  useEffect(() => {
    setState(null);
    if (offline) return;
    let current = true;
    mediaUrl(environment, effort, { kind: "prototype", room, version }).then(
      (url) => {
        if (current) setState({ version, url: { kind: "ready", url } });
      },
      () => {
        if (current) setState({ version, url: { kind: "failed" } });
      },
    );
    return () => {
      current = false;
    };
  }, [environment, effort, room, version, offline]);
  return state === null || state.version !== version ? { kind: "asking" } : state.url;
}

interface FrameProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly room: string;
  readonly prototype: PrototypeView;
  readonly offline: boolean;
}

/** The sandboxed frame. Its attributes are the contract; nothing else builds a Prototype iframe. */
function PrototypeFrame({ environment, effort, room, prototype, offline }: FrameProps) {
  const version = prototype.prototype.version;
  const url = usePrototypeUrl(environment, effort, room, version, offline);
  if (offline) {
    return (
      <p className="proto-missing" data-proto-missing="offline">
        The Prototype loads once its Environment is back.
      </p>
    );
  }
  if (url.kind === "failed") {
    return (
      <p className="proto-missing" role="alert" data-proto-missing="failed">
        <Icon name="triangle-alert" />
        The Board could not load this Prototype.
      </p>
    );
  }
  if (url.kind === "asking") {
    return <div className="proto-frame proto-frame-waiting" aria-busy="true" />;
  }
  return (
    <iframe
      key={version}
      className="proto-frame"
      title={`Prototype v${version}`}
      src={url.url}
      sandbox="allow-scripts allow-forms"
      referrerPolicy="no-referrer"
      data-proto-frame={version}
    />
  );
}

/** New tab: a fresh ticket's URL in a new tab with no opener. */
function NewTab({ environment, effort, room, prototype, offline }: FrameProps) {
  const open = (): void => {
    const tab = window.open("", "_blank");
    if (tab === null) return;
    tab.opener = null;
    const version = prototype.prototype.version;
    mediaUrl(environment, effort, { kind: "prototype", room, version }).then(
      (url) => tab.location.replace(url),
      () => tab.close(),
    );
  };
  return (
    <Button
      size="sm"
      className="proto-newtab"
      disabled={offline}
      title="Open the Prototype in a new tab"
      onClick={open}
      data-proto-newtab=""
    >
      New tab
      <Icon name="arrow-up-right" />
    </Button>
  );
}

/** The Prototype full screen: a modal dialog with its own frame and the feedback panel when open. */
function FullScreen({
  frame,
  phone,
  feedback,
  onClose,
}: {
  frame: FrameProps;
  phone: boolean;
  feedback: PrototypePaneProps["feedback"];
  onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = dialog.current;
    if (el !== null && !el.open) el.showModal();
    return () => {
      if (el?.open) el.close();
    };
  }, []);
  const { prototype } = frame;
  const version = prototype.prototype.version;
  const question = mdToText(prototype.md.question);
  return (
    <dialog
      ref={dialog}
      className={phone ? "proto-full proto-full-phone" : "proto-full"}
      aria-label={`Prototype v${version}, full screen`}
      onKeyDown={(event) => {
        // The room's J/K and the side panel's Escape never see a key pressed here.
        event.stopPropagation();
      }}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      data-proto-fullscreen=""
    >
      <div className="proto-bar proto-full-bar">
        <AgentMade />
        <span className="proto-version" data-proto-version={version}>
          Prototype v{version}
        </span>
        <span className="proto-full-question" title={question} data-proto-question="">
          <MdView
            tree={prototype.md.question}
            environment={frame.environment}
            effort={frame.effort}
            inline
            links={false}
          />
        </span>
        {phone ? null : <span className="proto-hint">Esc to close</span>}
        <span className="proto-bar-actions">
          <PanelToggle
            hook="feedback"
            count={feedback.count}
            open={feedback.open}
            controls={feedback.controls}
            onToggle={feedback.onToggle}
          />
          <NewTab {...frame} />
          <Button size="sm" onClick={onClose} data-proto-close="">
            <Icon name="x" />
            Close
          </Button>
        </span>
      </div>
      <div className="proto-full-body">
        <PrototypeFrame {...frame} />
        {feedback.open ? feedback.panel : null}
      </div>
    </dialog>
  );
}

export interface PrototypePaneProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  /** The room's number. */
  readonly room: string;
  readonly prototype: PrototypeView;
  /** The phone: a labelled row opening full screen. */
  readonly phone: boolean;
  /** The Environment is offline: no ticket can be asked. */
  readonly offline: boolean;
  /** Full screen is open. */
  readonly full: boolean;
  readonly onFull: (open: boolean) => void;
  /** "Feedback (n)": its count, whether its panel is open, the panel's id, and the panel shown in full screen. */
  readonly feedback: {
    readonly count: number;
    readonly open: boolean;
    readonly controls: string;
    readonly onToggle: () => void;
    readonly panel: ReactNode;
  };
}

export function PrototypePane({
  environment,
  effort,
  room,
  prototype,
  phone,
  offline,
  full,
  onFull,
  feedback,
}: PrototypePaneProps) {
  const frame: FrameProps = { environment, effort, room, prototype, offline };
  const version = prototype.prototype.version;
  // What opened full screen gets the keyboard back when it closes.
  const opener = useRef<HTMLSpanElement>(null);
  const wasFull = useRef(full);
  useEffect(() => {
    if (wasFull.current && !full) opener.current?.querySelector("button")?.focus();
    wasFull.current = full;
  }, [full]);
  const fullScreen = full ? (
    <FullScreen frame={frame} phone={phone} feedback={feedback} onClose={() => onFull(false)} />
  ) : null;

  if (phone) {
    return (
      <>
        <span className="proto-row-slot" ref={opener}>
          <button
            type="button"
            className="proto-row"
            aria-label={`Prototype v${version}: open full screen`}
            onClick={() => onFull(true)}
            data-proto-row=""
          >
            <Icon name="maximize-2" />
            <span className="proto-row-main">
              <span className="proto-row-title">
                <span className="proto-version" data-proto-version={version}>
                  Prototype v{version}
                </span>
                <AgentMade />
              </span>
              <MdView
                className="proto-row-note"
                tree={prototype.md.note}
                environment={environment}
                effort={effort}
                inline
                links={false}
              />
            </span>
            <Icon name="chevron-right" />
          </button>
        </span>
        {fullScreen}
      </>
    );
  }

  return (
    <section className="proto-pane" aria-label="Prototype" data-proto-pane="">
      <div className="proto-bar">
        <AgentMade />
        <span className="proto-version" data-proto-version={version}>
          Prototype v{version}
        </span>
        <span className="proto-note" data-proto-note="">
          <MdView tree={prototype.md.note} environment={environment} effort={effort} inline />
        </span>
        <span className="proto-bar-actions">
          <span ref={opener}>
            <Button size="sm" onClick={() => onFull(true)} data-proto-full="">
              <Icon name="maximize-2" />
              Full screen
            </Button>
          </span>
          <NewTab {...frame} />
        </span>
      </div>
      <PrototypeFrame {...frame} />
      <div className="proto-foot">
        {/* What the room asks of this Prototype: his feedback answers it. */}
        <span className="proto-question" data-proto-question="">
          <MdView tree={prototype.md.question} environment={environment} effort={effort} inline />
        </span>
        <PanelToggle
          hook="feedback"
          count={feedback.count}
          open={feedback.open}
          controls={feedback.controls}
          onToggle={feedback.onToggle}
        />
      </div>
      {fullScreen}
    </section>
  );
}
