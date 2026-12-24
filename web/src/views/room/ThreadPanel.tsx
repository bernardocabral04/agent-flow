// A Card's thread (ADR 0003, 0007; spec "The room"; User Story 17): the
// messages the room and Bernardo exchanged on the Card shown, each from its
// safe tree, then his staged replies ("goes with the next Send"), then the
// composer. A reply is staged like any other item (`stageReply` in
// `useStaged.ts`) and goes out in the next numbered Send. Ported from
// matt-board's `web/src/views/room/ThreadPanel.tsx`.
//
// - On the Mac it is the side panel that pushes the room aside, so the Card
//   stays whole beside it; on the phone it opens inline under the Card. It
//   follows the Card shown; Escape or × closes it.
// - The credential check is the daemon's (ADR 0005): a refused reply is said
//   in the panel and its words come back to the box. A reply taken leaves the
//   box; a refused write gives it back.
// - A read-only room, or a Card in a Send the room has not handled, shows the
//   thread without the composer. While the Environment is offline nothing
//   stages, so the composer is disabled.
//
// The panel's pieces (`ThreadMessages`, `Composer`, `PanelHead`) are shared
// with the Prototype's feedback thread (`FeedbackPanel.tsx`).

import { type FormEvent, type ReactNode, type Ref, useEffect, useRef, useState } from "react";
import type { Card } from "../../generated/Card";
import type { CardMd } from "../../generated/CardMd";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { MdRoot } from "../../generated/MdRoot";
import type { ThreadEntry } from "../../generated/ThreadEntry";
import { JOIN, SPACE, THREAD_NEW } from "../../generated/words";
import { MdView } from "../../markdown/MdView";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { timeText } from "../../ui/time";
import { type EditHooks, type Staged, stageReply } from "./useStaged";

/** Which thread a piece draws: its `data-<hook>-*` attributes. */
export type ThreadHook = "thread" | "feedback";

/** How a thread shows: the Mac's side panel, inline on the phone, or over the full-screen Prototype. */
export type ThreadVariant = "panel" | "inline" | "overlay";

/** "Thread (n)": the room's messages on the Card and his staged replies. */
export function threadCount(card: Card, staged: Staged): number {
  return card.thread.length + (staged.items.cards[card.id]?.replies.length ?? 0);
}

/**
 * "Thread (n)" under the Card, or "Feedback (n)" on the Prototype: opens and
 * closes its panel. After the room asked back on a Card he sent (ADR 0046)
 * it counts the room's entries since that Send instead, `Thread (1 new)`, in
 * an amber outline.
 */
export function PanelToggle({
  hook,
  count,
  fresh = 0,
  open,
  controls,
  onToggle,
}: {
  hook: ThreadHook;
  count: number;
  /** The room's entries since the Send it asked back on. */
  fresh?: number;
  open: boolean;
  /** The panel's element id. */
  controls: string;
  onToggle: () => void;
}) {
  return (
    <Button
      size="sm"
      className={fresh > 0 ? "panel-toggle-new" : undefined}
      pressed={open}
      aria-expanded={open}
      aria-controls={open ? controls : undefined}
      onClick={onToggle}
      {...{ [`data-${hook}-toggle`]: "", [`data-${hook}-new`]: fresh > 0 ? fresh : undefined }}
    >
      <Icon name="message-square" />
      {hook === "thread" ? "Thread" : "Feedback"} (
      {fresh > 0 ? `${fresh}${SPACE}${THREAD_NEW}` : count})
    </Button>
  );
}

/** The panel's head: its title and ×. */
export function PanelHead({
  hook,
  title,
  onClose,
}: {
  hook: ThreadHook;
  title: string;
  onClose: () => void;
}) {
  return (
    <header className="thread-head">
      <h2 className="thread-title">{title}</h2>
      <Button
        size="sm"
        variant="ghost"
        className="thread-close"
        aria-label={`Close ${hook === "thread" ? "the thread" : "the feedback"}`}
        title="Close (Esc)"
        onClick={onClose}
        {...{ [`data-${hook}-close`]: "" }}
      >
        <Icon name="x" />
      </Button>
    </header>
  );
}

/** The room's and his messages, then his staged ones. */
export function ThreadMessages({
  hook,
  environment,
  effort,
  entries,
  trees,
  staged,
  roomName,
  empty,
}: {
  hook: ThreadHook;
  environment: EnvironmentId;
  effort: EffortId;
  entries: readonly ThreadEntry[];
  /** One tree per entry. */
  trees: readonly MdRoot[];
  /** His staged texts, in order. */
  staged: readonly string[];
  /** Who the room's messages are from. */
  roomName: string;
  /** What an empty thread says. */
  empty: string;
}) {
  const now = Date.now();
  if (entries.length === 0 && staged.length === 0) {
    return (
      <p className="thread-empty" {...{ [`data-${hook}-empty`]: "" }}>
        {empty}
      </p>
    );
  }
  return (
    <ol className="thread-messages">
      {entries.map((entry, i) => {
        const tree = trees[i];
        return (
          <li
            // biome-ignore lint/suspicious/noArrayIndexKey: a thread is append-only, so a position is stable
            key={i}
            className={`thread-message thread-message-${entry.who}`}
            {...{ [`data-${hook}-entry`]: entry.who }}
          >
            <span className="thread-who">
              {entry.who === "user" ? "You" : roomName}
              {JOIN}
              {timeText(entry.at, now)}
            </span>
            {tree === undefined ? null : (
              <MdView tree={tree} environment={environment} effort={effort} />
            )}
          </li>
        );
      })}
      {staged.map((text, i) => (
        <li
          // biome-ignore lint/suspicious/noArrayIndexKey: staged texts are positional
          key={`staged-${i}`}
          className="thread-message thread-message-staged"
          {...{ [`data-${hook}-staged`]: "" }}
        >
          <span className="thread-who">You{JOIN}staged, goes with the next Send</span>
          <p className="thread-staged-text">{text}</p>
        </li>
      ))}
    </ol>
  );
}

/** The box and its Stage button, with the refusal of the last staging when there is one. */
export function Composer({
  hook,
  label,
  placeholder,
  stageLabel,
  draft,
  onDraft,
  disabled,
  refusal,
  onStage,
  inputRef,
}: {
  hook: ThreadHook;
  label: string;
  placeholder: string;
  stageLabel: string;
  draft: string;
  onDraft: (text: string) => void;
  /** Nothing can stage now (offline, or a Send in flight). */
  disabled: boolean;
  refusal: string | null;
  onStage: (text: string) => void;
  inputRef?: Ref<HTMLTextAreaElement>;
}) {
  const submit = (event: FormEvent): void => {
    event.preventDefault();
    const text = draft.trim();
    if (text !== "") onStage(text);
  };
  return (
    <form className="thread-composer" onSubmit={submit}>
      <textarea
        ref={inputRef}
        className="thread-input"
        aria-label={label}
        placeholder={placeholder}
        value={draft}
        rows={3}
        maxLength={20_000}
        disabled={disabled}
        onChange={(event) => onDraft(event.target.value)}
        {...{ [`data-${hook}-input`]: "" }}
      />
      {refusal === null ? null : (
        <p className="thread-refusal" role="alert" {...{ [`data-${hook}-refusal`]: "" }}>
          <Icon name="triangle-alert" className="thread-refusal-icon" />
          <span>{refusal}</span>
        </p>
      )}
      <Button
        type="submit"
        size="sm"
        className="thread-stage"
        disabled={disabled || draft.trim() === ""}
        {...{ [`data-${hook}-stage`]: "" }}
      >
        {stageLabel}
      </Button>
    </form>
  );
}

/**
 * Stages `text` through `staged`, for `card` when it is a Card's: the box
 * empties once the edit is taken, and the words come back with the refusal
 * when the daemon refuses the write, unless he has typed in the box since
 * (`draft`, the box's words now): those stay. Answers the refusal to show,
 * and the box's `onDraft`, which lets the refusal go as he types again.
 */
export function useStaging(staged: Staged, draft: string, onDraft: (text: string) => void) {
  const [refused, setRefused] = useState(false);
  const box = useRef(draft);
  box.current = draft;
  const stage = (
    edit: Parameters<Staged["edit"]>[0],
    card: string | undefined,
    text: string,
  ): void => {
    setRefused(false);
    const hooks: EditHooks = {
      onRefused: () => {
        if (box.current === "") onDraft(text);
        setRefused(true);
      },
    };
    if (staged.edit(edit, card, hooks)) onDraft("");
  };
  const refusal = refused && staged.error !== null ? staged.error.line : null;
  const typed = (text: string): void => {
    setRefused(false);
    onDraft(text);
  };
  return { stage, refusal, onDraft: typed };
}

/** Escape closes a panel, unless something on top (a dialog) took it. */
export function useEscapeCloses(onClose: () => void, on: boolean): void {
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!on) return;
    const onKey = (event: KeyboardEvent): void => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (document.querySelector("dialog[open]") !== null) return;
      close.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [on]);
}

/** Moves the keyboard into the panel once, when it was just opened: the box, else ×. */
export function useFocusOnOpen(
  focus: boolean,
  onFocused: () => void,
): { box: Ref<HTMLTextAreaElement>; panel: Ref<HTMLElement> } {
  const box = useRef<HTMLTextAreaElement>(null);
  const panel = useRef<HTMLElement>(null);
  const done = useRef(onFocused);
  done.current = onFocused;
  useEffect(() => {
    if (!focus) return;
    const input = box.current;
    if (input !== null && !input.disabled) input.focus();
    else panel.current?.querySelector<HTMLButtonElement>(".thread-close")?.focus();
    done.current();
  }, [focus]);
  return { box, panel };
}

/** The thread panel's element: an aside beside the room, or a section in the page's flow. */
export function PanelShell({
  variant,
  id,
  label,
  className,
  panelRef,
  data,
  children,
}: {
  variant: ThreadVariant;
  id: string;
  label: string;
  className: string;
  panelRef: Ref<HTMLElement>;
  data: Readonly<Record<string, string>>;
  children: ReactNode;
}) {
  const classes = `thread thread-${variant} ${className}`;
  return variant === "inline" ? (
    <section
      id={id}
      ref={panelRef}
      className={classes}
      aria-label={label}
      {...data}
      data-thread-variant={variant}
    >
      {children}
    </section>
  ) : (
    <aside
      id={id}
      ref={panelRef}
      className={classes}
      aria-label={label}
      {...data}
      data-thread-variant={variant}
    >
      {children}
    </aside>
  );
}

export interface ThreadPanelProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  /** The element id ("Thread (n)" controls it). */
  readonly id: string;
  /** The Card shown. */
  readonly card: Card;
  readonly md: CardMd;
  /** How the thread names the Card: its id, or "Resolution" (`cardName`). */
  readonly name: string;
  /** Who the room's messages are from. */
  readonly roomName: string;
  /** The room's staged items, to stage a reply. */
  readonly staged: Staged;
  /** No reply can be staged: a read-only room, or the Card is in a Send not yet handled. */
  readonly locked: boolean;
  /** The Mac's side panel, or inline under the Card on the phone. */
  readonly variant: "panel" | "inline";
  /** His reply draft for this Card (kept by the page while he moves between Cards). */
  readonly draft: string;
  readonly onDraft: (text: string) => void;
  readonly onClose: () => void;
  /** Just opened: move the keyboard into it, then call `onFocused`. */
  readonly focus: boolean;
  readonly onFocused: () => void;
}

export function ThreadPanel({
  environment,
  effort,
  id,
  card,
  md,
  name,
  roomName,
  staged,
  locked,
  variant,
  draft,
  onDraft,
  onClose,
  focus,
  onFocused,
}: ThreadPanelProps) {
  const title = `Thread${JOIN}${name}`;
  const staging = useStaging(staged, draft, onDraft);
  const refs = useFocusOnOpen(focus, onFocused);
  useEscapeCloses(onClose, true);
  const replies = staged.items.cards[card.id]?.replies.map((r) => r.text) ?? [];
  return (
    <PanelShell
      variant={variant}
      id={id}
      label={title}
      className="thread-card"
      panelRef={refs.panel}
      data={{ "data-thread": card.id }}
    >
      <PanelHead hook="thread" title={title} onClose={onClose} />
      <ThreadMessages
        hook="thread"
        environment={environment}
        effort={effort}
        entries={card.thread}
        trees={md.thread}
        staged={replies}
        roomName={roomName}
        empty="No messages on this Card yet."
      />
      {locked ? null : (
        <Composer
          hook="thread"
          label="Thread message"
          placeholder={
            card.resolution === null ? `Reply on ${name}…` : "Reply on the Resolution card…"
          }
          stageLabel="Stage reply"
          draft={draft}
          onDraft={staging.onDraft}
          disabled={staged.disabled || staged.busy}
          refusal={staging.refusal}
          onStage={(text) => staging.stage((items) => stageReply(items, card, text), card.id, text)}
          inputRef={refs.box}
        />
      )}
    </PanelShell>
  );
}
